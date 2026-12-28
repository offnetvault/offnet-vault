//! Search one on-disk volume per request so the UI can show progress and stop between books.
use crate::{
    catalog::Item,
    reader::{self, safe_path},
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path, sync::LazyLock};

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub path: String,
    pub title: String,
    pub excerpt: String,
}

pub(crate) fn question(v: &Value) -> Result<&str> {
    let q = v["question"].as_str().unwrap_or_default().trim();
    ensure!(
        (2..=240).contains(&q.chars().count())
            && q.len() <= 512
            && !q.chars().any(char::is_control),
        "Use a single question or search phrase of 2–240 characters."
    );
    Ok(q)
}
fn words(q: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for t in q.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if t.is_empty()
            || matches!(
                t,
                "a" | "an"
                    | "the"
                    | "in"
                    | "on"
                    | "and"
                    | "it"
                    | "of"
                    | "to"
                    | "at"
                    | "is"
                    | "are"
                    | "was"
                    | "where"
                    | "what"
                    | "who"
                    | "why"
                    | "can"
                    | "do"
                    | "does"
                    | "how"
                    | "when"
                    | "i"
                    | "my"
                    | "for"
                    | "from"
                    | "with"
                    | "about"
                    | "tell"
                    | "me"
            )
            || terms.iter().any(|x| x == t)
        {
            continue;
        }
        terms.push(t.to_string());
        if terms.len() == 10 {
            break;
        }
    }
    terms
}

fn plain_text(bytes: &[u8], html: bool) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(1024 * 1024)]);
    if !html {
        return text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    static DROP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<!--.*?-->|<head\b[^>]*>.*?</head\s*>|<script\b[^>]*>.*?</script\s*>|<style\b[^>]*>.*?</style\s*>|<nav\b[^>]*>.*?</nav\s*>|<svg\b[^>]*>.*?</svg\s*>").unwrap()
    });
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"&(#x[0-9a-fA-F]{1,6}|#[0-9]{1,7}|amp|lt|gt|quot|apos|nbsp|ndash|mdash|rsquo|lsquo|ldquo|rdquo);").unwrap()
    });
    let cleaned = DROP.replace_all(&text, " ");
    let stripped = TAGS.replace_all(&cleaned, " ");
    let unescaped = ENTITY.replace_all(&stripped, |cap: &Captures| {
        let name = &cap[1];
        let ch = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            "ndash" => '–',
            "mdash" => '—',
            "rsquo" | "lsquo" => '’',
            "ldquo" | "rdquo" => '"',
            x => x
                .strip_prefix("#x")
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .or_else(|| x[1..].parse::<u32>().ok())
                .and_then(char::from_u32)
                .unwrap_or(' '),
        };
        if ch.is_control() {
            " ".to_owned()
        } else {
            ch.to_string()
        }
    });
    unescaped.split_whitespace().collect::<Vec<_>>().join(" ")
}

// Prefer coverage of all terms, adjacent phrases and exact words. A common
// English plural counts, but "art" must not match "partial".
fn relevance(text: &str, terms: &[String]) -> u32 {
    if terms.is_empty() {
        return 0;
    }
    let lower = text.to_lowercase();
    let tokens: Vec<_> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let exact = terms
        .iter()
        .filter(|term| tokens.contains(&term.as_str()))
        .count() as u32;
    let covered = terms
        .iter()
        .filter(|term| {
            if !term.is_ascii() {
                return lower.contains(term.as_str());
            }
            tokens.iter().any(|w| {
                *w == term.as_str()
                    || (term.len() >= 3
                        && (w.strip_suffix('s') == Some(term.as_str())
                            || (w.len() >= 3 && term.strip_suffix('s') == Some(*w))))
            })
        })
        .count() as u32;
    if covered == 0 {
        return 0;
    }
    let phrase = terms.len() > 1 && tokens.windows(terms.len()).any(|w| w == terms);
    covered * 16 + exact * 2 + if phrase { 12 } else { 0 }
}
fn rank(s: &Source, terms: &[String]) -> u32 {
    let title = s.title.to_lowercase();
    let direct = title.trim() == terms.join(" ");
    relevance(&s.excerpt, terms) * 3 + relevance(&title, terms) + if direct { 24 } else { 0 }
}

// Pick a character-bounded passage, never split a UTF-8 code point.
fn passage(text: &str, terms: &[String]) -> Option<String> {
    let mut best = None;
    let mut high = 0;
    let tokens = text.split_whitespace().take(36000).collect::<Vec<_>>();
    for start in (0..tokens.len()).step_by(38) {
        let part = tokens[start..(start + 72).min(tokens.len())].join(" ");
        let excerpt = part.chars().take(640).collect::<String>();
        let score = relevance(&excerpt, terms);
        if score > high {
            best = Some(excerpt);
            high = score;
            if score == terms.len() as u32 * 18 + if terms.len() > 1 { 12 } else { 0 } {
                break;
            }
        }
    }
    best
}
pub(crate) fn article_text(root: &Path, book: &Item, path: &str) -> Result<(String, String)> {
    let mut current = path.to_string();
    for _ in 0..3 {
        ensure!(safe_path(&current));
        let doc = reader::read(root, &book.files[0], &current, 0)?;
        if !doc.redirect.is_empty() {
            current = doc.redirect;
            continue;
        }
        let mime = doc.mime.split(';').next().unwrap_or("").trim();
        ensure!(matches!(mime, "text/html" | "text/plain"));
        let text = plain_text(&doc.data, mime == "text/html");
        return Ok((current, text));
    }
    anyhow::bail!("Too many article redirects")
}
fn extract(root: &Path, book: &Item, path: &str, terms: &[String]) -> Result<(String, String)> {
    let (current, text) = article_text(root, book, path)?;
    Ok((
        current,
        passage(&text, terms).context("No relevant text found")?,
    ))
}
fn collect(root: &Path, book: &Item, q: &str, deep: bool) -> Result<Value> {
    let mut terms = words(q);
    if terms.is_empty() {
        terms.push(q.to_lowercase());
    }
    let query = terms.join(" ");
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    let mut attempts = 0;
    let mut used_full = false;
    let search = reader::search(root, book, &query, false)?;
    let has_full = search["full"].as_bool().unwrap_or(false);
    let titles = search["title"].as_bool().unwrap_or(false);
    ensure!(has_full || titles, "No searchable index in this edition.");
    for full in [false, true] {
        if full && (!titles || !has_full || (!deep && results.len() >= 3)) {
            break;
        }
        let limit = if !deep {
            10
        } else if titles && has_full && !full {
            6
        } else {
            14
        };
        used_full |= full || !titles;
        let hits = if full {
            reader::search(root, book, &query, true)?
        } else {
            search.clone()
        };
        for pair in hits["results"].as_array().context("No index entries")? {
            let Some(path) = pair[1].as_str() else {
                continue;
            };
            if seen.contains(path) {
                continue;
            }
            if attempts >= limit || (!deep && results.len() >= 3) {
                break;
            }
            attempts += 1;
            let Ok((actual, excerpt)) = extract(root, book, path, &terms) else {
                continue;
            };
            if !seen.insert(actual.clone()) {
                continue;
            }
            let title = pair[0]
                .as_str()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(&actual)
                .chars()
                .take(240)
                .collect();
            results.push(Source {
                id: book.id.clone(),
                title,
                path: actual,
                excerpt,
            });
        }
    }
    results.sort_by_cached_key(|s| std::cmp::Reverse(rank(s, &terms)));
    results.truncate(if deep { 6 } else { 3 });
    let scores = results
        .iter()
        .map(|s| rank(s, &terms))
        .collect::<Vec<u32>>();
    Ok(
        json!({"sources":results,"scores":scores,"terms":terms,"full":has_full,"searchedFull":used_full}),
    )
}
pub(crate) fn volume<'a>(s: &'a Shared, id: &str) -> Result<&'a Item> {
    let book = s.catalog.item(id)?;
    ensure!(
        book.kind == "read" && book.files.len() == 1 && book.files[0].path.ends_with(".zim"),
        "Choose a readable ZIM archive."
    );
    let (d, t) = book.files[0].paths(&s.root)?;
    let m = d.metadata().context("Archive unavailable")?;
    ensure!(
        m.len() == book.files[0].size && !t.exists(),
        "Archive is incomplete."
    );
    let marks = s.db.marks()?;
    ensure!(
        !marks
            .get(&book.files[0].path)
            .is_some_and(|&(ts, good)| !good && ts == crate::catalog::stamp(&m)),
        "Archive failed its checksum."
    );
    Ok(book)
}
pub fn search(s: &Shared, input: &Value) -> Result<Value> {
    let q = question(input)?;
    let book = volume(s, input["id"].as_str().unwrap_or_default())?;
    collect(&s.root, book, q, input["deep"] == true)
}

// A tab can stay open for days. Reproduce each reviewed excerpt from its
// original article before the first network call, even for a local server.
pub fn check_sources(s: &Shared, q: &str, sources: &[Source]) -> Result<()> {
    let mut terms = words(q);
    if terms.is_empty() {
        terms.push(q.to_lowercase());
    }
    let mut seen = HashSet::new();
    for src in sources {
        ensure!(
            seen.insert((&src.id, &src.path)),
            "Choose distinct articles."
        );
        let book = volume(s, &src.id)?;
        let (path, text) = article_text(&s.root, book, &src.path)
            .context("Could not reopen a selected article. Search again before sending.")?;
        ensure!(
            path == src.path
                && (passage(&text, &terms).as_ref() == Some(&src.excerpt)
                    || crate::semantic::contains_excerpt(&text, &src.excerpt)),
            "A selected passage changed. No text sent. Search again and review the sources."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefer_phrases_titles_and_whole_words() {
        let terms = words("solar system");
        assert!(
            relevance("The Solar System", &terms) > relevance("Solar power and its system", &terms)
        );
        assert_eq!(relevance("partial", &words("art")), 0);
        assert!(relevance("tuples", &words("tuple")) > 0);
        let mut s = Source {
            id: "wiki".into(),
            title: "Other".into(),
            path: "Solar".into(),
            excerpt: "Solar system".into(),
        };
        let initial = rank(&s, &terms);
        s.title = "Solar System".into();
        assert!(rank(&s, &terms) > initial);
        assert!(
            passage(
                &format!(
                    "Solar power system {} The solar system",
                    "more ".repeat(100)
                ),
                &terms
            )
            .unwrap()
            .contains("solar system")
        );
    }
    #[test]
    fn focus_and_entities() {
        let words = words("What is the Solar System?");
        assert_eq!(words, vec!["solar", "system"]);
        let text=plain_text(b"<head><style>hidden</style></head><script>secret</script><nav>next</nav><!--hidden--><p>Solar&nbsp;System &#38; stars &#x2605;</p>",true);
        assert_eq!(text, "Solar System & stars ★");
        let filler = "nothing ".repeat(110);
        assert!(
            passage(&(filler + &text), &words)
                .unwrap()
                .contains("Solar System")
        );
        assert!(passage("unrelated", &words).is_none());
        assert!(safe_path("A/Solar_System") && !safe_path("../A"));
        assert!(question(&json!({"question":"\n"})).is_err());
    }
    #[test]
    #[ignore = "optional read-only check of a local ZIM"]
    fn python_sources() -> Result<()> {
        let cat = crate::catalog::Catalog::open()?;
        let v = collect(
            Path::new("X:/OfflineVault"),
            cat.item("devdocs-6")?,
            "tuple",
            true,
        )?;
        ensure!(
            v["sources"][0]["excerpt"]
                .as_str()
                .is_some_and(|x| x.to_lowercase().contains("tuple"))
        );
        Ok(())
    }
}
