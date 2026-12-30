//! Internet features require an explicit Online setting and a manual refresh.
//! Discoveries cannot modify the embedded catalog. Only assets with pinned SHA-256 enter the queue.
use crate::{catalog::Item, net, newer, releases, runtime::Shared};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{SystemTime, UNIX_EPOCH},
};
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub(crate) fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 160
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}
pub(crate) fn repo(s: &str) -> bool {
    s.split('/').count() == 2 && s.split('/').all(valid)
}
pub(crate) fn read(s: &Shared, k: &str) -> Result<Value> {
    Ok(serde_json::from_str(
        &s.db.get(k)?.unwrap_or_else(|| "[]".into()),
    )?)
}

pub fn extra_status(
    s: &Shared,
    it: &Item,
    marks: &crate::catalog::Marks,
) -> Result<(&'static str, u64)> {
    status_in(s, it, marks, &crate::locations::Registry::read(s)?)
}
pub(crate) fn status_in(
    s: &Shared,
    it: &Item,
    marks: &crate::catalog::Marks,
    locations: &crate::locations::Registry,
) -> Result<(&'static str, u64)> {
    let (status, stored, _, _) = file_info(s, it, marks, locations)?;
    Ok((status, stored))
}

fn file_info(
    s: &Shared,
    it: &Item,
    marks: &crate::catalog::Marks,
    locations: &crate::locations::Registry,
) -> Result<(&'static str, u64, u64, crate::catalog::SavedFiles)> {
    let mut library = crate::catalog::SavedFiles::default();
    let (mut stored, mut present, mut verified) = (0, 0, 0);
    let mut latest = 0;
    let root = match locations.for_item(s, &it.id) {
        Ok(p) => p,
        Err(_) => {
            library.offline = it.files.len() as u64;
            return Ok(("disconnected", 0, 0, library));
        }
    };
    for f in &it.files {
        let (d, p) = f.paths(&root)?;
        if d.try_exists()? {
            let m = d.metadata()?;
            if !m.is_file() || m.len() != f.size || p.try_exists()? {
                library.conflicts += 1;
                continue;
            }
            latest = latest.max(crate::catalog::stamp(&m) / 1_000_000_000);
            present += 1;
            stored += f.size;
            if let Some(&(ts, ok)) = marks.get(&f.path)
                && ts > 0
                && ts == crate::catalog::stamp(&m)
            {
                if !ok {
                    library.conflicts += 1;
                    continue;
                }
                verified += 1;
                library.record("verified", f.size, false);
            } else {
                library.record("present", f.size, false);
            }
        } else if p.try_exists()? {
            let m = p.metadata()?;
            if !m.is_file()
                || m.len() > f.size
                || marks
                    .get(&f.path)
                    .is_some_and(|&(ts, ok)| !ok && ts > 0 && ts == crate::catalog::stamp(&m))
            {
                library.conflicts += 1;
                continue;
            }
            stored += m.len();
            library.partial += 1;
        } else if marks.get(&f.path).is_some_and(|&(ts, ok)| ok && ts > 0) {
            library.missing += 1;
        }
    }
    if library.conflicts > 0 {
        return Ok(("conflict", 0, 0, library));
    }
    Ok((
        if releases::old_part(it) {
            "legacy split part"
        } else if verified == it.files.len() {
            "verified"
        } else if present == it.files.len() {
            "on disk"
        } else if stored > 0 {
            "partial"
        } else {
            "queued"
        },
        stored,
        latest,
        library,
    ))
}
// A local shelf refresh only needs the additions and their checks. Keep
// discovery history, review tokens and model comparisons out of this path.
// A download the owner took off the list doesn't count as their newer copy.
fn compared_titles(s: &Shared, extras: &[Item], observations: &Value) -> Result<Vec<Value>> {
    let layout = crate::downloads::Layout::read(s)?;
    let kept: Vec<Item> = extras
        .iter()
        .filter(|x| !layout.hidden.contains(&x.id))
        .cloned()
        .collect();
    Ok(newer::lines(&s.catalog, &kept, observations))
}
pub fn shelf(s: &Shared) -> Result<Value> {
    let entries = queue(s)?;
    let marks = s.db.marks()?;
    let inspections = crate::addition_checks::Inspections::read(s)?;
    let lines = compared_titles(s, &entries, &inspections.observations)?;
    let mut rows = Vec::new();
    for item in entries {
        let (status, bytes, updated, library) =
            file_info(s, &item, &marks, &inspections.locations)?;
        let check = inspections.check(s, &item, status)?;
        rows.push(
            json!({"item":item,"check":check,"stored":bytes,"updated":updated,"library":library}),
        );
    }
    Ok(
        json!({"rows":rows,"layout":crate::downloads::Layout::read(s)?,"issues":crate::downloads::issues(s)?,
            "newer":lines.into_iter().filter(|x|x["state"]=="newer").collect::<Vec<_>>()}),
    )
}

pub fn cached(s: &Shared) -> Result<Value> {
    let extras = queue(s)?;
    let mut status = json!({});
    let marks = s.db.marks()?;
    let inspections = crate::addition_checks::Inspections::read(s)?;
    let mut checks = json!({});
    let mut stored = json!({});
    let mut roots = json!({});
    for it in &extras {
        let (state, bytes, _, _) = file_info(s, it, &marks, &inspections.locations)?;
        // A disconnected drive still has an assigned destination. Never substitute the primary root.
        roots[&it.id] = json!(inspections.locations.assigned(s, &it.id).ok());
        stored[&it.id] = json!(bytes);
        status[&it.id] = json!(state);
        checks[&it.id] = inspections.check(s, it, state)?;
    }
    let mut feed = json!({"github":read(s,"github")?,"models":read(s,"models")?,"updates":read(s,"updates")?,
       "observations":inspections.observations,"reviews":inspections.reviews,"tagReviews":inspections.tags,"checks":checks,"searches":read(s,"searches")?,
       "extras":extras,"status":status,"stored":stored,"roots":roots,"layout":crate::downloads::Layout::read(s)?,"issues":crate::downloads::issues(s)?});
    // Keep a damaged optional plan list from hiding Downloads or release checks.
    match crate::github::plans::saved(s) {
        Ok(plans) => feed["githubPlans"] = plans,
        Err(_) => feed["githubPlansUnavailable"] = json!(true),
    }
    feed["generations"] = crate::generations::compare(&s.catalog, &feed);
    feed["newer"] = json!(compared_titles(s, &extras, &inspections.observations)?);
    Ok(feed)
}
pub fn queue(s: &Shared) -> Result<Vec<Item>> {
    let q: Vec<Item> = serde_json::from_value(read(s, "extras")?)?;
    for it in &q {
        releases::check_item(it)?;
    }
    Ok(q)
}
async fn api(s: &Shared, url: &str) -> Result<Value> {
    let e = s.epochs.load(SeqCst);
    net::controlled(s, e, true, async {
        let r = if url.starts_with("https://api.github.com/repos/") {
            net::github_metadata(s, url).await?
        } else {
            net::get(s, url, None).await?
        };
        Ok(serde_json::from_slice(&net::bytes(s, r, 6_000_000).await?)?)
    })
    .await
}
pub(crate) fn profile(kind: &str, name: &str, r: &Value) -> Value {
    if kind == "github" {
        json!({"repo":name,"text":r["description"],"stars":r["stargazers_count"],"license":r["license"]["spdx_id"],"updated":r["pushed_at"],"archived":r["archived"],"fork":r["fork"],"topic":r["language"],"ownerType":r["owner"]["type"],"created":r["created_at"],"disabled":r["disabled"]})
    } else {
        let license = r["tags"].as_array().and_then(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .find_map(|k| k.strip_prefix("license:"))
        });
        json!({"repo":name,"text":r["pipeline_tag"],"stars":r["likes"],"updated":r["createdAt"],"license":license.or_else(||r["cardData"]["license"].as_str()),"revision":r["sha"],"topic":r["library_name"],"downloads":r["downloads"],"gated":r["gated"],"modified":r["lastModified"]})
    }
}
async fn refresh(s: &Shared, kind: &str, input: &Value) -> Result<Value> {
    let term = input["term"].as_str().unwrap_or_default();
    ensure!(
        term.is_empty() || valid(term),
        "Enter one publisher or topic, using letters, numbers or hyphens"
    );
    let mut list = vec![];
    match kind {
        "github" => {
            let d = rusqlite::Connection::open_in_memory()?.query_row(
                "SELECT date('now','-30 days')",
                [],
                |r| r.get::<_, String>(0),
            )?;
            let topic = if term.is_empty() {
                String::new()
            } else {
                format!("+topic:{term}")
            };
            let v=api(s,&format!("https://api.github.com/search/repositories?q=created:%3E{d}+archived:false+fork:false{topic}&sort=stars&order=desc&per_page=30")).await?;
            for it in v["items"]
                .as_array()
                .context("Invalid repositories response")?
            {
                if let Some(name) = it["full_name"].as_str().filter(|n| repo(n)) {
                    list.push(profile(kind, name, it));
                }
            }
        }
        "models" => {
            let query = if term.is_empty() {
                "sort=trendingScore".into()
            } else {
                format!("author={term}&sort=createdAt")
            };
            let v = api(
                s,
                &format!(
                    "https://huggingface.co/api/models?{query}&direction=-1&limit=30&full=true"
                ),
            )
            .await?;
            for it in v.as_array().context("Invalid models response")? {
                if let Some(name) = it["id"].as_str().filter(|n| repo(n)) {
                    list.push(profile(kind, name, it));
                }
            }
        }
        _ => bail!("Choose a publisher or GitHub topic"),
    }
    let _guard = s.gate.lock().unwrap();
    ensure!(s.online.load(SeqCst) == 2, "Online checks stopped.");
    let mut searches: Vec<Value> = serde_json::from_value(read(s, "searches")?)?;
    let prior = searches
        .iter()
        .find(|x| x["kind"] == kind && x["term"] == term)
        .cloned();
    let previous = prior.as_ref().and_then(|v| v["at"].as_u64());
    annotate(&mut list, prior.as_ref());
    let result = json!({"kind":kind,"at":now(),"term":term,"items":list,"previous":previous});
    searches.retain(|x| x["kind"] != kind || x["term"] != term);
    searches.insert(0, result.clone());
    searches.truncate(24);
    s.db.put("searches", &serde_json::to_string(&searches)?)?;
    s.db.put(kind, &result.to_string())?;
    s.db.event(&format!("Refreshed {kind}"));
    Ok(result)
}
fn annotate(rows: &mut [Value], prior: Option<&Value>) {
    let Some(old) = prior.and_then(|p| p["items"].as_array()) else {
        return;
    };
    for row in rows {
        if let Some(x) = old.iter().find(|x| x["repo"] == row["repo"]) {
            if let (Some(a), Some(b)) = (row["stars"].as_i64(), x["stars"].as_i64()) {
                row["growth"] = json!(a - b);
            }
            if let (Some(a), Some(b)) = (row["revision"].as_str(), x["revision"].as_str())
                && a != b
            {
                row["changed"] = json!(true);
            }
        } else {
            row["new"] = json!(true);
        }
    }
}
fn tracked(
    mut records: Vec<Value>,
    kind: &str,
    name: &str,
    version: Option<&str>,
    at: u64,
) -> Vec<Value> {
    let same = |x: &Value| {
        x["kind"] == kind
            && (x["repo"] == name
                || kind == "github"
                    && x["repo"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name)))
    };
    let mut entry = records
        .iter()
        .find(|x| same(x))
        .cloned()
        .unwrap_or_else(|| json!({"kind":kind,"repo":name,"versions":[]}));
    records.retain(|x| !same(x));
    entry["checked"] = json!(at);
    entry["available"] = json!(version.is_some());
    entry["why"] = Value::Null;
    // Only inspecting the files can authorize a new selection. Seeing the same
    // tag again after a failure or a rollback must not revive an old review.
    if version.is_none() || entry["versions"][0]["tag"].as_str() != version {
        entry["inspection"] = Value::Null;
    }
    if let Some(tag) = version {
        let mut history = entry["versions"].as_array().cloned().unwrap_or_default();
        if history.first().is_none_or(|x| x["tag"] != tag) {
            history.insert(0, json!({"tag":tag,"at":at}));
            history.truncate(8);
        }
        entry["versions"] = json!(history);
    }
    records.insert(0, entry);
    records.truncate(240);
    records
}
fn remember(
    s: &Shared,
    kind: &str,
    name: &str,
    version: Option<&str>,
    inspection: Option<&str>,
) -> Result<Value> {
    let old = serde_json::from_value(read(s, "observations")?)?;
    let mut history = tracked(old, kind, name, version, now());
    if let Some(token) = inspection {
        history[0]["repo"] = json!(name);
        history[0]["inspection"] = json!(token);
    }
    s.db.put("observations", &serde_json::to_string(&history)?)?;
    Ok(history[0].clone())
}
// Extra facts for the record of a check that was just written.
fn note(s: &Shared, kind: &str, name: &str, key: &str, value: Value) -> Result<Value> {
    let mut records: Vec<Value> = serde_json::from_value(read(s, "observations")?)?;
    let entry = records
        .iter_mut()
        .find(|x| {
            x["kind"] == kind
                && x["repo"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .context("Missing check record")?;
    entry[key] = value;
    let entry = entry.clone();
    s.db.put("observations", &serde_json::to_string(&records)?)?;
    Ok(entry)
}
// Compare the files Vault knows with this answer, and keep only the result.
fn compared(s: &Shared, kind: &str, name: &str, mut found: Value) -> Result<Value> {
    let records = read(s, "observations")?;
    let old = records.as_array().into_iter().flatten().find(|x| {
        x["kind"] == kind
            && x["repo"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
    });
    found = newer::keep(&old.unwrap_or(&Value::Null)["found"], found);
    found["at"] = json!(now());
    note(s, kind, name, "found", found)
}
fn failure(s: &Shared, error: &anyhow::Error) -> &'static str {
    match net::source_code(error) {
        Some(403 | 429) => "limit",
        Some(401 | 404 | 410 | 451) => "missing",
        Some(_) => "server",
        None if s.at_limit().unwrap_or(false) => "daily",
        None if net::network_timeout(error) || error.is::<reqwest::Error>() => "connection",
        None => "other",
    }
}
async fn latest(s: &Shared, kind: &str, name: &str) -> Result<(String, Value)> {
    let extras = queue(s)?;
    let files = newer::known(&s.catalog, &extras, kind, name);
    if kind == "github" {
        let v = api(
            s,
            &format!("https://api.github.com/repos/{name}/releases/latest"),
        )
        .await?;
        ensure!(
            v["draft"] == false && v["prerelease"] == false,
            "No stable release"
        );
        let tag = v["tag_name"]
            .as_str()
            .filter(|t| releases::tag(t))
            .context("Missing tag")?;
        ensure!(
            releases::release_link(name, tag, &v),
            "Release identity changed"
        );
        let (mut found, open) = newer::github(&files, &v, None);
        // The newest release can lack the saved file. Then ask for earlier ones.
        if open
            && let Ok(mut list) = api(
                s,
                &format!("https://api.github.com/repos/{name}/releases?per_page=20"),
            )
            .await
        {
            found = newer::github(&files, &v, Some(&list)).0;
            // Many test builds can push the saved release off that list. Its
            // date tells whether the newest normal release came later.
            let tags = newer::undated(&found);
            if (1..=3).contains(&tags.len())
                && let Some(all) = list.as_array_mut()
            {
                let known = all.len();
                for tag in &tags {
                    if let Ok(path) = release_path(Some(tag))
                        && let Ok(own) = api(
                            s,
                            &format!("https://api.github.com/repos/{name}/releases/{path}"),
                        )
                        .await
                        && own["tag_name"] == **tag
                    {
                        all.push(own);
                    }
                }
                if all.len() == known + tags.len() {
                    all.push(v.clone());
                    found = newer::github(&files, &v, Some(&list)).0;
                }
            }
        }
        Ok((tag.into(), found))
    } else {
        // Sizes and checksums are only needed when there is a file to compare.
        let detail = if files.is_empty() { "" } else { "?blobs=true" };
        let v = api(
            s,
            &format!("https://huggingface.co/api/models/{name}{detail}"),
        )
        .await?;
        ensure!(
            v["id"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name)),
            "Model identity changed"
        );
        let revision = v["sha"]
            .as_str()
            .filter(|t| releases::revision(t))
            .context("No revision")?;
        Ok((revision.into(), newer::models(&files, &v)))
    }
}
// A tag is data, never a caller-supplied URL. Keep this grammar in sync with github.js.
pub(crate) fn release_path(tag: Option<&str>) -> Result<String> {
    let Some(tag) = tag else {
        return Ok("latest".into());
    };
    ensure!(
        releases::tag(tag) && tag.split('/').all(valid) && !tag.contains(".."),
        "Use a release tag with letters, numbers, dots, hyphens, plus signs, underscores or slashes."
    );
    Ok(format!(
        "tags/{}",
        tag.replace('+', "%2B").replace('/', "%2F")
    ))
}

async fn inspect(
    s: &Shared,
    kind: &str,
    name: &str,
    requested: Option<&str>,
) -> Result<(Value, Value)> {
    let extras = queue(s)?;
    let files = newer::known(&s.catalog, &extras, kind, name);
    if kind == "github" {
        let path = release_path(requested)?;
        let project = api(s, &format!("https://api.github.com/repos/{name}")).await?;
        let release = api(
            s,
            &format!("https://api.github.com/repos/{name}/releases/{path}"),
        )
        .await?;
        if let Some(tag) = requested {
            ensure!(
                release["tag_name"] == tag,
                "GitHub returned a different tag. No file was added."
            );
        }
        let url = format!(
            "https://api.github.com/repos/{name}/security-advisories?state=published&per_page=20"
        );
        let adv = api(s, &url).await.unwrap_or(Value::Null);
        let canonical = project["full_name"]
            .as_str()
            .filter(|r| r.eq_ignore_ascii_case(name))
            .context("Repository identity changed. Inspect the new owner separately.")?;
        let mut review = releases::github(canonical, &project, &release, &adv)?;
        if let Some(tag) = requested {
            review["requestedTag"] = json!(tag);
        }
        Ok((review, newer::github(&files, &release, None).0))
    } else {
        let v = api(
            s,
            &format!("https://huggingface.co/api/models/{name}?blobs=true"),
        )
        .await?;
        Ok((releases::model(name, &v)?, newer::models(&files, &v)))
    }
}
// Exact-tag records carry their own observation. Never feed a historical
// release into the latest-version monitor, even on a failed refresh.
pub(crate) fn fail_tag(s: &Shared, repo: &str, tag: &str) -> Result<()> {
    let mut records = read(s, "tagReviews")?;
    if let Some(r) = records.as_array_mut().and_then(|rows| {
        rows.iter_mut().find(|r| {
            r["requestedTag"] == tag
                && r["repo"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(repo))
        })
    }) {
        r["observation"] = json!({"available":false,"checked":now(),"versions":[]});
        s.db.put("tagReviews", &serde_json::to_string(&records)?)?;
    }
    Ok(())
}
pub(crate) fn store_review(s: &Shared, mut review: Value) -> Result<Value> {
    review["at"] = json!(now());
    let tag = review["tag"].as_str().context("Missing tag")?;
    let kind = review["kind"].as_str().context("Missing kind")?;
    let name = review["repo"].as_str().context("Missing name")?;
    let tagged = review.get("requestedTag").is_some();
    if tagged {
        ensure!(kind == "github" && review["requestedTag"] == tag);
        release_path(Some(tag))?;
    }
    let key = if tagged { "tagReviews" } else { "reviews" };
    let mut records: Vec<Value> = serde_json::from_value(read(s, key)?)?;
    records.retain(|x| {
        (tagged && x["requestedTag"] != tag)
            || x["kind"] != kind
            || !x["repo"]
                .as_str()
                .is_some_and(|r| r.eq_ignore_ascii_case(name))
    });
    ensure!(
        review.to_string().len() <= 2_000_000,
        "Too many files to review at once."
    );
    let extras = queue(s)?;
    let continuity = crate::provenance::inspect(
        &s.db,
        &review,
        s.catalog
            .files()
            .chain(extras.iter().flat_map(|it| &it.files)),
    )?;
    let token = hex::encode(rand::random::<[u8; 16]>());
    if tagged {
        review["observation"] = json!({"available":true,"checked":review["at"],"inspection":token,"versions":[{"tag":tag}]});
    } else {
        remember(s, kind, name, Some(tag), Some(&token))?;
    }
    review["continuity"] = continuity;
    review["token"] = json!(token);
    records.insert(0, review.clone());
    records.truncate(12);
    while records.len() > 1 && serde_json::to_vec(&records)?.len() > 5_000_000 {
        records.pop();
    }
    s.db.put(key, &serde_json::to_string(&records)?)?;
    Ok(review)
}
// Resolve one reviewed file or complete set. Every source check runs here, so a
// choice that is not in the queue yet passes the same rules as an addition.
pub(crate) fn candidate(s: &Shared, input: &Value) -> Result<Item> {
    let token = input["review"]
        .as_str()
        .context("Select a reviewed release")?;
    let tagged = input.get("tag").is_some();
    let records = read(s, if tagged { "tagReviews" } else { "reviews" })?;
    let review = records
        .as_array()
        .and_then(|a| a.iter().find(|v| v["token"] == token))
        .context("This review changed. Reopen it and check the files.")?;
    crate::provenance::allow(review)?;
    let kind = review["kind"].as_str().context("Missing source type")?;
    let name = review["repo"].as_str().context("Missing repository")?;
    let tag = review["tag"].as_str().context("Missing review version")?;
    ensure!(
        !crate::provenance::held(&s.db, kind, name, tag)? && review["disabled"] != true,
        "Source conflict or unavailable release. Inspect the files again."
    );
    let observed;
    let current = if tagged {
        ensure!(
            kind == "github"
                && input["tag"] == tag
                && review["requestedTag"] == tag
                && input["repo"] == name,
            "The requested repository or tag changed. Reopen the review."
        );
        release_path(Some(tag))?;
        Some(&review["observation"])
    } else {
        observed = read(s, "observations")?;
        observed
            .as_array()
            .and_then(|list| list.iter().find(|x| x["kind"] == kind && x["repo"] == name))
    };
    ensure!(
        current.is_some_and(|v| v["available"] == true
            && v["inspection"] == token
            && v["versions"][0]["tag"] == review["tag"]),
        "This version is no longer confirmed. Inspect the files again."
    );
    let choices: Vec<Item> = serde_json::from_value(review["options"].clone())?;
    let candidate = choices
        .into_iter()
        .find(|x| x.id == input["key"])
        .context("No matching reviewed file")?;
    releases::check_item(&candidate)?;
    if kind == "github" {
        let file = &candidate.files[0];
        let link = format!("https://github.com/{name}");
        let path = file
            .url
            .strip_prefix(&format!("{link}/releases/download/"))
            .and_then(|rest| rest.split_once('/'))
            .context("Missing release path")?;
        ensure!(
            candidate.role == "GitHub"
                && candidate.link == link
                && candidate.files.len() == 1
                && percent_encoding::percent_decode_str(path.0).decode_utf8()? == tag
                && (!tagged || input["digest"] == file.digest),
            "The reviewed tag or file checksum changed. Review the release again."
        );
    }
    ensure!(
        !releases::old_part(&candidate),
        "Review the complete split set."
    );
    Ok(candidate)
}
fn add(s: &Shared, input: &Value) -> Result<Value> {
    let candidate = candidate(s, input)?;
    let q = queue(s)?;
    if let Some(old) = q.iter().find(|x| x.id == candidate.id) {
        ensure!(
            serde_json::to_value(&old.files)? == serde_json::to_value(&candidate.files)?,
            "An existing addition has different checksums. Both the saved files and existing queue were preserved."
        );
        return Ok(json!({"ok":true,"duplicate":true}));
    }
    save_with(s, q, &[candidate])?;
    Ok(json!({"ok":true}))
}
fn save_with(s: &Shared, mut q: Vec<Item>, new: &[Item]) -> Result<()> {
    let mut reg = crate::locations::Registry::read(s)?;
    for item in new {
        reg.add_item(s, item)?;
        q.push(item.clone());
    }
    s.db.save_additions(&serde_json::to_string(&q)?, &serde_json::to_string(&reg)?)
}
// Save approved choices, then start them. If the start is refused, the queue
// goes back to what it was. The caller holds the queue lock.
pub(crate) fn save_and_start(
    s: &Shared,
    new: &[Item],
    start: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if new.is_empty() {
        return start();
    }
    let before = queue(s)?;
    let places = crate::locations::Registry::read(s)?;
    save_with(s, before.clone(), new)?;
    start().inspect_err(|_| {
        if let (Ok(q), Ok(reg)) = (
            serde_json::to_string(&before),
            serde_json::to_string(&places),
        ) {
            let _ = s.db.save_additions(&q, &reg);
        }
    })
}
pub async fn command(s: &Shared, input: &Value) -> Result<Value> {
    let epoch = s.epochs.load(SeqCst);
    ensure!(
        !s.preview && s.online.load(SeqCst) == 2,
        "Use Online mode for discovery."
    );
    let kind = input["source"].as_str().unwrap_or_default();
    let action = input["action"].as_str().unwrap_or_default();
    ensure!(
        action == "addRelease" || input["approved"] == true,
        "Review this metadata request first."
    );
    if action == "addRelease" {
        let _guard = s.gate.lock().unwrap();
        ensure!(
            s.online.load(SeqCst) == 2 && s.epochs.load(SeqCst) == epoch,
            "Network mode changed."
        );
        return add(s, input);
    }
    ensure!(matches!(kind, "github" | "models"), "Unknown source");
    let requested = if let Some(tag) = input.get("tag") {
        ensure!(
            action == "release" && kind == "github",
            "Choose a GitHub release."
        );
        let value = tag.as_str().context("Invalid release tag")?;
        release_path(Some(value))?;
        Some(value)
    } else {
        None
    };
    if action == "refresh" {
        return refresh(s, kind, input).await;
    }
    let name = input["repo"].as_str().context("Missing repository")?;
    ensure!(repo(name), "Enter owner/repository.");
    if action == "checkSource" {
        let value = latest(s, kind, name).await;
        let _guard = s.gate.lock().unwrap();
        ensure!(
            s.online.load(SeqCst) == 2 && s.epochs.load(SeqCst) == epoch,
            "Network mode changed."
        );
        return match value {
            Ok((tag, found)) => {
                remember(s, kind, name, Some(&tag), None)?;
                compared(s, kind, name, found)
            }
            Err(error) => {
                remember(s, kind, name, None, None)?;
                note(s, kind, name, "why", json!(failure(s, &error)))
            }
        };
    }
    ensure!(action == "release", "Unknown source action");
    let response = inspect(s, kind, name, requested).await;
    let _guard = s.gate.lock().unwrap();
    ensure!(
        s.online.load(SeqCst) == 2 && s.epochs.load(SeqCst) == epoch,
        "Network mode changed."
    );
    let stored = response.and_then(|(review, found)| {
        let review = store_review(s, review)?;
        if requested.is_none() {
            compared(s, kind, name, found)?;
        }
        Ok(review)
    });
    match stored {
        Ok(review) => Ok(review),
        Err(error) => {
            if let Some(tag) = requested {
                fail_tag(s, name, tag)?;
            } else {
                remember(s, kind, name, None, None)?;
                note(s, kind, name, "why", json!(failure(s, &error)))?;
            }
            Err(error)
        }
    }
}

#[cfg(test)]
pub(crate) fn queue_fixture(app: &Shared) -> Result<()> {
    let model = json!({"id":"test/example","sha":"e".repeat(40),"siblings":[
      {"rfilename":"Q4-00002-of-00002.gguf","size":3,"lfs":{"sha256":"8".repeat(64)}},
      {"rfilename":"Q4-00001-of-00002.gguf","size":4,"lfs":{"sha256":"9".repeat(64)}}]});
    let v = super::releases::model("test/example", &model)?;
    let old = store_review(app, v.clone())?;
    let next = store_review(app, v.clone())?;
    assert_eq!(next["continuity"]["previousAt"], old["at"]);
    assert_eq!(next["continuity"]["previousVersion"], old["tag"]);
    let mut params = json!({"review":old["token"],"key":next["options"][0]["id"]});
    assert!(add(app, &params).is_err());
    params["review"] = next["token"].clone();
    remember(app, "models", "test/example", Some(&"e".repeat(40)), None)?;
    assert_eq!(
        read(app, "observations")?[0]["inspection"],
        params["review"]
    );
    remember(app, "models", "test/example", Some(&"b".repeat(40)), None)?;
    assert!(add(app, &params).is_err());
    remember(app, "models", "test/example", Some(&"e".repeat(40)), None)?;
    assert!(add(app, &params).is_err());
    params["review"] = store_review(app, v.clone())?["token"].clone();
    remember(app, "models", "test/example", None, None)?;
    assert!(add(app, &params).is_err());
    remember(app, "models", "test/example", Some(&"e".repeat(40)), None)?;
    assert!(add(app, &params).is_err());
    let mut changed = v.clone();
    changed["options"][0]["files"][0]["digest"] = json!("b".repeat(64));
    let blocked = store_review(app, changed)?;
    assert_eq!(blocked["continuity"]["stage"], "blocked");
    params["review"] = blocked["token"].clone();
    assert!(add(app, &params).is_err());
    assert!(queue(app)?.is_empty());
    params["review"] = store_review(app, v)?["token"].clone();
    add(app, &params)?;
    assert_eq!(add(app, &params)?["duplicate"], true);
    let entries = queue(app)?;
    assert_eq!(entries.len(), 1);
    let x = &entries[0];
    let report = |s: &Shared| crate::addition_checks::Inspections::read(s)?.check(s, x, "queued");
    let saved = report(app)?;
    assert_eq!(saved["comparison"]["matched"], 2);
    assert_eq!(saved["comparison"]["state"], "match");
    assert!(saved["reports"].is_null() && saved["signatures"].is_null());
    remember(app, "models", "test/example", None, None)?;
    let failed = report(app)?;
    assert_eq!(failed["comparison"]["available"], false);
    assert_eq!(failed["source"], "outdated");
    assert!(failed["reports"].is_null() && failed["inspected"].is_null());
    let mut mismatch = next.clone();
    mismatch["options"][0]["files"][1]["digest"] = json!("4".repeat(64));
    store_review(app, mismatch)?;
    let conflict = report(app)?;
    assert_eq!(conflict["level"], "warning");
    assert_eq!(conflict["comparison"]["matched"], 1);
    assert_eq!(
        conflict["comparison"]["differences"][0]["field"],
        "checksum"
    );
    store_review(app, next)?;
    assert_eq!(report(app)?["source"], "matched");
    let (one, _) = x.files[0].paths(&app.root)?;
    let (two, part) = x.files[1].paths(&app.root)?;
    std::fs::create_dir_all(one.parent().unwrap())?;
    std::fs::write(&one, b"1234")?;
    std::fs::write(&part, b"12")?;
    assert_eq!(extra_status(app, x, &Default::default())?, ("partial", 6));
    let failed = crate::catalog::Marks::from([(
        x.files[1].path.clone(),
        (crate::catalog::stamp(&part.metadata()?), false),
    )]);
    assert_eq!(extra_status(app, x, &failed)?.0, "conflict");
    std::fs::write(two, b"333")?;
    assert_eq!(extra_status(app, x, &Default::default())?.0, "conflict");
    assert_eq!(app.catalog.files().count(), 325);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_preserves_last_known_release_and_separates_providers() {
        let mut entries = tracked(vec![], "github", "org/name", Some("v1"), 5);
        for (at, tag) in [(6, Some("v1")), (7, Some("v2")), (8, None)] {
            entries = tracked(entries, "github", "org/name", tag, at);
        }
        let v = &entries[0];
        assert_eq!(v["available"], false);
        assert_eq!(v["versions"].as_array().unwrap().len(), 2);
        assert_eq!(v["versions"][0]["tag"], "v2");
        let entries = tracked(entries, "models", "org/name", Some("dev"), 9);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1]["versions"][1]["at"], 5);
    }
    #[test]
    fn publisher_changes_require_a_baseline() {
        let mut results = vec![
            json!({"repo":"Q/example","stars":23,"revision":"new"}),
            json!({"repo":"Q/another"}),
        ];
        annotate(&mut results, None);
        assert!(results[1]["new"].is_null());
        annotate(
            &mut results,
            Some(&json!({"items":[{"repo":"Q/example","stars":21,"revision":"old"}]})),
        );
        assert_eq!(results[0]["growth"], 2);
        assert_eq!(results[0]["changed"], true);
        assert_eq!(results[1]["new"], true);
    }
}
