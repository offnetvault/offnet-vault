//! Small, resumable per-book semantic indexes. The reader supplies all text.
//! Never accept model URLs, embedding vectors or local file names from the UI.
use crate::{
    answer,
    catalog::{self, Item},
    engine,
    launcher::Target,
    reader,
    research::{self, Source},
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::Mutex, time::Duration};

const WIDTH: usize = 1024;
const LIMIT: usize = 30000;
const REV: &str = "qwen3-last-2x560-v1";
static WORK: Mutex<()> = Mutex::new(());

#[derive(Default, Serialize, Debug, PartialEq)]
struct Progress {
    id: String,
    signature: String,
    pos: usize,
    total: usize,
    skipped: usize,
    passages: usize,
}
struct Piece {
    path: String,
    part: usize,
    title: String,
    excerpt: String,
}
struct Hit {
    score: f32,
    id: String,
    path: String,
    part: usize,
    title: String,
    checksum: String,
}

// Keep the original two windows byte-for-byte compatible with old indexes.
// Extra windows sample the rest of the extracted text, up to the final one.
struct Window<'a> {
    text: &'a str,
    start: usize,
    number: usize,
}
fn windows(text: &str, wide: bool) -> Vec<Window<'_>> {
    let mut rest = text.trim();
    let mut out = Vec::new();
    let mut number = 0;
    while !rest.is_empty() {
        let mut end = rest
            .char_indices()
            .take_while(|(i, _)| *i < 1000)
            .nth(559)
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or_else(|| rest.floor_char_boundary(rest.len().min(1000)));
        if end < rest.len()
            && let Some(boundary) = rest[..end].rfind(' ')
            && boundary > end / 2
        {
            end = boundary;
        }
        let piece = rest[..end].trim();
        if !piece.is_empty() {
            number += 1;
            out.push(Window {
                text: piece,
                start: piece.as_ptr() as usize - text.as_ptr() as usize,
                number,
            });
        }
        if !wide && number == 2 {
            break;
        }
        rest = rest[end..].trim_start();
    }
    if out.len() <= 6 {
        return out;
    }
    let tail = out.len() - 2;
    let mut next = 0;
    out.into_iter()
        .enumerate()
        .filter_map(|(idx, w)| {
            if idx < 2 {
                return Some(w);
            }
            if next < 4 && idx == 1 + (next + 1) * tail / 4 {
                next += 1;
                Some(w)
            } else {
                None
            }
        })
        .collect()
}

pub fn excerpts(text: &str) -> Vec<String> {
    windows(text, false)
        .into_iter()
        .map(|x| x.text.to_owned())
        .collect()
}

pub(crate) fn contains_excerpt(text: &str, expected: &str) -> bool {
    windows(text, true).iter().any(|p| p.text == expected)
}

fn wider_signature(base: &str) -> String {
    checksum(&format!("qwen3-spread-6x560-v1:{base}"))
}

fn profile_signature(base: &str, wide: bool) -> String {
    if wide {
        wider_signature(base)
    } else {
        base.to_owned()
    }
}

fn citation(text: &str, part: usize, pin: &str) -> Result<(String, Value)> {
    let windows = windows(text, part >= 2);
    let window = windows.get(part).context("Indexed passage unavailable.")?;
    ensure!(
        checksum(window.text) == pin,
        "Indexed text changed. Clear that book's index and rebuild."
    );
    let start = text[..window.start].chars().count() + 1;
    let end = start + window.text.chars().count() - 1;
    Ok((
        window.text.to_owned(),
        json!({"passage":window.number,"start":start,"end":end,"sha256":pin}),
    ))
}

fn checksum(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn identity(s: &Shared, book: &Item) -> Result<String> {
    let f = &book.files[0];
    let stamp = catalog::stamp(&f.paths(&s.root)?.0.metadata()?);
    let model = &s.catalog.item("embed")?.files[0];
    Ok(checksum(&format!(
        "{REV}:{}:{}:{stamp}",
        model.digest, f.digest
    )))
}

fn progress(db: &Connection, id: &str) -> Result<Option<Progress>> {
    Ok(db
        .query_row(
            "SELECT signature,pos,total,skipped,passages FROM search_book WHERE id=?1",
            [id],
            |r| {
                Ok(Progress {
                    id: id.into(),
                    signature: r.get(0)?,
                    pos: r.get(1)?,
                    total: r.get(2)?,
                    skipped: r.get(3)?,
                    passages: r.get(4)?,
                })
            },
        )
        .optional()?)
}

fn info(s: &Shared, id: &str) -> Result<Value> {
    let book = research::volume(s, id)?;
    let signature = identity(s, book)?;
    let saved = s.db.search_db(|db| {
        let ids = db
            .prepare("SELECT id FROM search_book ORDER BY id")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.iter()
            .map(|k| progress(db, k)?.context("Missing index"))
            .collect::<Result<Vec<_>>>()
    })?;
    let old = saved.iter().find(|r| r.id == id);
    let wide = wider_signature(&signature);
    let coverage = if old.is_some_and(|r| r.signature == wide) {
        "wide"
    } else {
        "intro"
    };
    let profiles = json!({"wide":wide,"intro":signature});
    let signature = profiles[coverage].as_str().unwrap();
    let total = if let Some(record) = old.filter(|x| x.signature == signature) {
        record.total
    } else {
        reader::read(&s.root, &book.files[0], "", 3)?.count
    };
    ensure!(total > 0, "This volume has no article listing.");
    Ok(
        json!({"id":id,"signature":signature,"total":total,"limit":LIMIT,"saved":saved,"profiles":profiles,"coverage":coverage,"vectorBytes":WIDTH}),
    )
}

fn compact(input: &[f32]) -> Result<Vec<u8>> {
    ensure!(
        input.len() == WIDTH && input.iter().all(|x| x.is_finite()),
        "Unexpected embedding shape."
    );
    let peak = input.iter().map(|x| x.abs()).fold(0f32, f32::max);
    ensure!(peak > 0., "Empty embedding.");
    Ok(input
        .iter()
        .map(|x| ((x / peak * 127.).round() as i8) as u8)
        .collect())
}
fn similarity(a: &[u8], b: &[u8]) -> Result<f32> {
    ensure!(
        a.len() == WIDTH && b.len() == WIDTH,
        "Damaged search index. Clear this index and rebuild."
    );
    let (mut sum, mut na, mut nb) = (0i32, 0i32, 0i32);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (x as i8 as i32, y as i8 as i32);
        sum += x * y;
        na += x * x;
        nb += y * y;
    }
    ensure!(na > 0 && nb > 0, "Invalid vector in index.");
    Ok((sum as f32 / ((na as f32) * (nb as f32)).sqrt()).clamp(-1., 1.))
}
#[derive(Deserialize)]
struct Reply {
    data: Vec<Vector>,
}
#[derive(Deserialize)]
struct Vector {
    index: usize,
    embedding: Vec<f32>,
}
fn decode(bytes: &[u8], n: usize) -> Result<Vec<Vec<u8>>> {
    let mut reply: Reply =
        serde_json::from_slice(bytes).context("Expected a list of local embeddings.")?;
    ensure!(reply.data.len() == n, "Incorrect embedding count.");
    reply.data.sort_by_key(|x| x.index);
    reply
        .data
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            ensure!(row.index == i, "Unexpected embedding order.");
            compact(&row.embedding)
        })
        .collect()
}
async fn embed(t: &Target, input: &[String]) -> Result<Vec<Vec<u8>>> {
    ensure!(
        !input.is_empty()
            && input.len() <= 8
            && input.iter().all(|s| !s.is_empty() && s.len() <= 2000)
    );
    ensure!(
        answer::managed_ready(t).await,
        "The embedding session ended. Launch it again."
    );
    let mut response = answer::local_client()?
        .post(format!("http://127.0.0.1:{}/v1/embeddings", t.port))
        .bearer_auth(&t.key)
        .timeout(Duration::from_secs(100))
        .json(&json!({"model":t.alias,"input":input,"encoding_format":"float"}))
        .send()
        .await
        .context("The local embedding server did not respond.")?;
    ensure!(
        response.status().is_success(),
        "Embedding request failed with HTTP {}. Progress is preserved.",
        response.status().as_u16()
    );
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            data.len() + chunk.len() <= 512 * 1024,
            "Embedding response too large."
        );
        data.extend_from_slice(&chunk);
    }
    decode(&data, input.len())
}
fn vectors(s: &Shared, session: &str, inputs: &[String]) -> Result<Vec<Vec<u8>>> {
    let target = s.launcher.embeddings(session)?;
    let v = tokio::runtime::Handle::current().block_on(embed(&target, inputs))?;
    s.launcher.embeddings(session)?;
    Ok(v)
}
fn commit(
    db: &mut Connection,
    record: &Progress,
    pieces: &[Piece],
    vectors: &[Vec<u8>],
    next: usize,
    skipped: usize,
) -> Result<Progress> {
    ensure!(pieces.len() == vectors.len() && next > record.pos && next <= record.total);
    let tx = db.transaction()?;
    let old = progress(&tx, &record.id)?;
    ensure!(
        old.as_ref().map_or(record.pos == 0, |x| x == record),
        "Index changed. Refresh it."
    );
    // Keep tally and cursor in the same transaction as the vectors. Counting
    // every stored row after each small batch would scale quadratically.
    let mut count = record.passages;
    for (p, vector) in pieces.iter().zip(vectors) {
        ensure!(vector.len() == WIDTH);
        count+=tx.execute("INSERT OR IGNORE INTO search_passage(id,path,part,title,checksum,vector) VALUES(?,?,?,?,?,?)",
            params![record.id,p.path,p.part,p.title,checksum(&p.excerpt),vector])?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO search_book(id,signature,pos,total,skipped,passages) VALUES(?,?,?,?,?,?)",
        params![
            record.id,
            record.signature,
            next,
            record.total,
            record.skipped + skipped,
            count
        ],
    )?;
    let result = progress(&tx, &record.id)?.context("Index disappeared")?;
    tx.commit()?;
    Ok(result)
}
fn remove(db: &mut Connection, id: &str, req: &Value) -> Result<Value> {
    let tx = db.transaction()?;
    let old = progress(&tx, id)?.context("No index to clear.")?;
    ensure!(
        req["signature"] == old.signature && req["pos"] == old.pos,
        "Index changed. Review it again."
    );
    tx.execute("DELETE FROM search_passage WHERE id=?", [id])?;
    tx.execute("DELETE FROM search_book WHERE id=?", [id])?;
    tx.commit()?;
    Ok(json!({"removed":old.passages}))
}

fn batch(s: &Shared, session: &str, id: &str, v: &Value) -> Result<Value> {
    let book = research::volume(s, id)?;
    let asset = &book.files[0];
    let _fp = engine::open(&asset.paths(&s.root)?.0, false)?;
    let wide = match v.get("coverage").and_then(Value::as_str).unwrap_or("intro") {
        "wide" => true,
        "intro" => false,
        _ => anyhow::bail!("Unknown index coverage."),
    };
    let signature = profile_signature(&identity(s, book)?, wide);
    ensure!(
        v["signature"] == signature,
        "Book changed. Review indexing again."
    );
    let pos = v["pos"].as_u64().context("Missing starting position")? as usize;
    ensure!(
        pos < LIMIT,
        "This book has reached the current index limit."
    );
    let old = s.db.search_db(|db| progress(db, id))?;
    ensure!(
        old.as_ref()
            .map_or(pos == 0, |r| r.signature == signature && r.pos == pos),
        "Index changed. Refresh the book."
    );
    let list = reader::read(&s.root, asset, &pos.to_string(), 3)?;
    let record = old.unwrap_or(Progress {
        id: id.to_string(),
        signature,
        pos,
        total: list.count,
        ..Default::default()
    });
    ensure!(
        record.total == list.count && pos < record.total,
        "No further titles available."
    );
    let max_end = record.total.min(LIMIT);
    let reviewed_end = if let Some(end) = v.get("end") {
        usize::try_from(end.as_u64().context("Invalid run boundary")?)?
    } else {
        max_end
    };
    ensure!(
        reviewed_end > pos && reviewed_end <= max_end,
        "Review the index range again."
    );
    let next = (pos + 4).min(reviewed_end);
    ensure!(list.hits.len() >= next - pos, "Incomplete title list.");
    let mut skipped = 0;
    let mut pieces = Vec::new();
    let mut seen = HashSet::new();
    for [title, path] in list.hits.into_iter().take(next - pos) {
        let Ok((path, text)) = research::article_text(&s.root, book, &path) else {
            skipped += 1;
            continue;
        };
        if text.trim().is_empty() || !seen.insert(path.clone()) {
            skipped += 1;
            continue;
        }
        let title = title.chars().take(180).collect::<String>();
        let excerpts = if wide {
            windows(&text, true)
                .into_iter()
                .map(|p| p.text.to_owned())
                .collect()
        } else {
            excerpts(&text)
        };
        for (part, excerpt) in excerpts.into_iter().enumerate() {
            pieces.push(Piece {
                path: path.clone(),
                part,
                title: title.clone(),
                excerpt,
            });
        }
    }
    let inputs = pieces
        .iter()
        .map(|p| format!("{}\n{}", p.title, p.excerpt))
        .collect::<Vec<_>>();
    let mut output = Vec::with_capacity(inputs.len());
    for chunk in inputs.chunks(8) {
        output.extend(vectors(s, session, chunk)?);
    }
    ensure!(
        profile_signature(&identity(s, book)?, wide) == record.signature,
        "Book changed during indexing."
    );
    s.launcher.embeddings(session)?;
    let updated =
        s.db.search_db(|db| commit(db, &record, &pieces, &output, next, skipped))?;
    Ok(json!(updated))
}
fn nearest(db: &Connection, id: &str, query: &[u8]) -> Result<Vec<Hit>> {
    let mut sql = db.prepare(
        "SELECT path,part,title,checksum,vector FROM search_passage WHERE id=? ORDER BY path,part",
    )?;
    let mut rows = sql.query([id])?;
    let mut best: Vec<Hit> = vec![];
    while let Some(row) = rows.next()? {
        let score = similarity(query, row.get_ref(4)?.as_blob()?)?;
        if best.len() >= 12 && score <= best.last().unwrap().score {
            continue;
        }
        let path: String = row.get(0)?;
        if let Some(i) = best.iter().position(|r| r.path == path) {
            if best[i].score >= score {
                continue;
            }
            best.remove(i);
        }
        best.push(Hit {
            id: id.into(),
            score,
            path,
            part: row.get(1)?,
            title: row.get(2)?,
            checksum: row.get(3)?,
        });
        best.sort_by(|a, b| b.score.total_cmp(&a.score));
        best.truncate(12);
    }
    Ok(best)
}
// Keep one result per selected book when possible. Fill the remaining
// positions by similarity and return the final list in score order.
fn across_books(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut seen = HashSet::new();
    let mut must = Vec::new();
    let mut other = Vec::new();
    for hit in hits {
        if seen.insert(hit.id.clone()) {
            must.push(hit)
        } else {
            other.push(hit)
        }
    }
    must.extend(other.into_iter().take(12usize.saturating_sub(must.len())));
    must.sort_by(|a, b| b.score.total_cmp(&a.score));
    must
}
fn search(s: &Shared, v: &Value, session: &str) -> Result<Value> {
    let ids: Vec<String> = serde_json::from_value(v["books"].clone())?;
    ensure!(
        (1..=6).contains(&ids.len()) && ids.iter().collect::<HashSet<_>>().len() == ids.len(),
        "Choose one to six indexed books."
    );
    let q = research::question(v)?;
    let mut books = Vec::new();
    for id in &ids {
        let book = research::volume(s, id)?;
        let record =
            s.db.search_db(|db| progress(db, id))?
                .context("Index this book first.")?;
        let base = identity(s, book)?;
        ensure!(
            record.passages > 0
                && (record.signature == base || record.signature == wider_signature(&base)),
            "Index missing or stale for {}. Review the book before searching.",
            book.name
        );
        books.push(record);
    }
    let request = format!(
        "Instruct: Given a question, retrieve relevant passages that answer the question\nQuery: {q}"
    );
    let query = vectors(s, session, &[request])?
        .pop()
        .context("No query vector")?;
    let mut hits = Vec::new();
    for record in &books {
        hits.extend(s.db.search_db(|db| nearest(db, &record.id, &query))?);
    }
    let mut locations = Vec::new();
    let mut sources = Vec::new();
    let mut scores = Vec::new();
    for h in across_books(hits) {
        let book = research::volume(s, &h.id)?;
        let (path, text) = research::article_text(&s.root, book, &h.path)?;
        ensure!(
            path == h.path,
            "The indexed article moved. Rebuild the book index."
        );
        let (piece, location) = citation(&text, h.part, &h.checksum)?;
        locations.push(location);
        scores.push(h.score);
        sources.push(Source {
            id: h.id,
            path,
            title: h.title,
            excerpt: piece,
        })
    }
    Ok(json!({"sources":sources,"scores":scores,"books":books,"locations":locations}))
}
pub fn command(s: &Shared, v: &Value) -> Result<Value> {
    ensure!(!s.preview, "Semantic search requires the regular app.");
    let _slot = WORK
        .try_lock()
        .map_err(|_| anyhow::anyhow!("A semantic search or indexing request is running."))?;
    let id = v["id"].as_str().unwrap_or_default();
    if v["action"] == "semanticInfo" {
        return info(s, id);
    }
    ensure!(v["consent"] == true, "Review the local operation first.");
    if v["action"] == "semanticClear" {
        ensure!(s.catalog.item(id)?.kind == "read");
        return s.db.search_db(|db| remove(db, id, v));
    }
    ensure!(
        !s.job.lock().unwrap().active,
        "Wait for the current drive task to finish."
    );
    let session = v["session"]
        .as_str()
        .context("Select the embedding model.")?;
    s.launcher.embeddings(session)?;
    match v["action"].as_str() {
        Some("semanticBatch") => batch(s, session, id, v),
        Some("semanticSearch") => search(s, v, session),
        _ => anyhow::bail!("Unexpected semantic action."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_windows_keep_intro_and_find_a_late_answer() -> Result<()> {
        let body = format!(
            "   {}{}    ",
            "日本語 🌊 a short introduction. ".repeat(750),
            "The maintenance key is kept in the west office."
        );
        let intro = excerpts(&body);
        let spread = windows(&body, true);
        assert_eq!(spread.len(), 6);
        assert!(intro.iter().all(|s| !s.contains("west office")));
        assert_eq!(spread[0].text, intro[0]);
        assert_eq!(spread[1].text, intro[1]);
        assert!(spread[5].text.ends_with("west office."));
        assert!(spread[5].number > 6);
        assert!(spread.windows(2).all(|v| v[0].number < v[1].number));
        for (i, w) in spread.iter().enumerate() {
            let (quote, loc) = citation(&body, i, &checksum(w.text))?;
            let start = loc["start"].as_u64().unwrap() as usize;
            let end = loc["end"].as_u64().unwrap() as usize;
            assert_eq!(
                body.chars()
                    .skip(start - 1)
                    .take(end - start + 1)
                    .collect::<String>(),
                quote
            );
            assert!(contains_excerpt(&body, &quote));
            assert!(quote.len() <= 1004 && quote.chars().count() <= 560);
        }
        assert!(citation(&body, 5, "stale").is_err());
        assert!(citation(&body, 6, &checksum(spread[5].text)).is_err());
        assert_eq!(profile_signature("old", false), "old");
        assert_ne!(profile_signature("old", true), "old");
        assert_eq!(windows("small", true).len(), 1);
        assert!(windows("   ", true).is_empty());
        Ok(())
    }
    #[test]
    fn conflicting_manuals_survive_global_result_limit() -> Result<()> {
        // Controlled vectors exercise ranking and exact source recovery without a model.
        let dir = tempfile::tempdir()?;
        let store =
            crate::store::Store::open(&dir.path().join("samples.db"), &catalog::Catalog::open()?)?;
        let query = {
            let mut v = vec![0; WIDTH];
            v[0] = 90;
            v
        };
        let manuals = [
            "The reset button is on the left.",
            "The reset button is on the right.",
        ];
        let mut all = Vec::new();
        store.search_db(|db| {
            for (i, statement) in manuals.iter().enumerate() {
                let id = format!("manual-{i}");
                let count = if i == 0 { 14 } else { 1 };
                let pieces = (0..count)
                    .map(|n| Piece {
                        path: format!("A/reset-{n}"),
                        part: 0,
                        title: "Where is the reset button?".into(),
                        excerpt: statement.to_string(),
                    })
                    .collect::<Vec<_>>();
                let mut vector = query.clone();
                if i > 0 {
                    vector[1] = 20
                }
                let record = Progress {
                    id: id.clone(),
                    signature: format!("v{i}"),
                    total: count,
                    ..Default::default()
                };
                commit(db, &record, &pieces, &vec![vector; count], count, 0)?;
                all.extend(nearest(db, &id, &query)?);
            }
            Ok(())
        })?;
        assert_eq!(all.len(), 13);
        let ranked = across_books(all);
        assert_eq!(ranked.len(), 12);
        assert!(ranked.windows(2).all(|h| h[0].score >= h[1].score));
        for (i, statement) in manuals.iter().enumerate() {
            let hit = ranked
                .iter()
                .find(|r| r.id == format!("manual-{i}"))
                .unwrap();
            assert_eq!(citation(statement, hit.part, &hit.checksum)?.0, *statement);
            assert!(citation(manuals[1 - i], hit.part, &hit.checksum).is_err());
        }
        Ok(())
    }
    #[test]
    fn bounded_windows_and_normalized_vectors() -> Result<()> {
        let text = "日本語と熱🌊 ".repeat(800);
        let rows = excerpts(&text);
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|p| text.contains(p) && p.len() <= 1004 && p.chars().count() <= 560)
        );
        assert!(compact(&vec![0.; WIDTH]).is_err());
        assert!(compact(&vec![f32::NAN; WIDTH]).is_err());
        assert!(compact(&[1.]).is_err());
        let mut a = vec![0.; WIDTH];
        a[0] = 1.;
        let mut b = vec![0.; WIDTH];
        b[1] = 1.;
        let record = json!({"data":[{"index":1,"embedding":b},{"index":0,"embedding":a}]});
        let vectors = decode(&serde_json::to_vec(&record)?, 2)?;
        assert_eq!(vectors[0][0], 127);
        assert_eq!(similarity(&vectors[0], &vectors[1])?, 0.);
        let mut bad = record.clone();
        bad["data"][1]["index"] = json!(1);
        assert!(decode(&serde_json::to_vec(&bad)?, 2).is_err());
        assert!(decode(&serde_json::to_vec(&record)?, 3).is_err());
        Ok(())
    }
    #[test]
    fn resume_rank_and_erase_one_book() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let catalog = catalog::Catalog::open()?;
        let path = tmp.path().join("test.db");
        let store = crate::store::Store::open(&path, &catalog)?;
        let record = Progress {
            id: "one".into(),
            signature: "stamp".into(),
            total: 12,
            ..Default::default()
        };
        let p = |path: &str, part| Piece {
            path: path.into(),
            part,
            title: "Title".into(),
            excerpt: "Excerpt".into(),
        };
        let pieces = vec![p("wrong", 0), p("right", 0), p("right", 1)];
        let mut x = vec![0; WIDTH];
        x[0] = 90;
        let mut y = vec![0; WIDTH];
        y[1] = 70;
        let vectors = vec![y.clone(), y.clone(), x.clone()];
        store.search_db(|db| {
            let mut bad = vectors.clone();
            bad[1].clear();
            assert!(commit(db, &record, &pieces, &bad, 4, 2).is_err());
            assert!(progress(db, "one")?.is_none());
            let res = commit(db, &record, &pieces, &vectors, 4, 2)?;
            assert_eq!(res.passages, 3);
            let again = commit(db, &res, &pieces, &vectors, 8, 0)?;
            assert_eq!(again.passages, 3);
            assert!(commit(db, &record, &pieces, &vectors, 4, 2).is_err());
            commit(
                db,
                &Progress {
                    id: "two".into(),
                    signature: "sig".into(),
                    total: 4,
                    ..Default::default()
                },
                &pieces,
                &vectors,
                4,
                2,
            )?;
            Ok(())
        })?;
        drop(store);
        let store = crate::store::Store::open(&path, &catalog)?;
        store.search_db(|db| {
            let p = progress(db, "one")?.unwrap();
            assert_eq!(p.pos, 8);
            let hits = nearest(db, "one", &x)?;
            assert_eq!(hits.len(), 2);
            assert_eq!((&*hits[0].path, hits[0].part), ("right", 1));
            assert!(remove(db, "one", &json!({"signature":"old","pos":4})).is_err());
            remove(db, "one", &json!({"signature":"stamp","pos":8}))?;
            assert!(progress(db, "one")?.is_none());
            assert_eq!(nearest(db, "two", &x)?.len(), 2);
            Ok(())
        })
    }
}
