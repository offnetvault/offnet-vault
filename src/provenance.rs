//! Continuity across user-initiated inspections. First observation is local
//! evidence only. It cannot authenticate the publisher or the executable.
use crate::{catalog::Item, store::Store};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default, Serialize, Deserialize)]
struct Record {
    identity: Option<String>,
    versions: Vec<(String, String)>,
    #[serde(default)]
    identity_hold: bool,
    #[serde(default)]
    held_tags: Vec<String>,
    #[serde(default)]
    last_check: Option<u64>,
}

// Compare plan metadata with the saved owner and repository without changing the release history.
pub(crate) fn github_identity(db: &Store, repo: &str) -> Result<Option<String>> {
    let key = format!("source-record-v1/github/{}", repo.to_ascii_lowercase());
    let Some(raw) = db.get(&key)? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<Record>(&raw)?.identity)
}

// The inspection list rotates after 12 repositories. Keep unresolved conflicts
// with the continuity record so that eviction cannot enable a blocked transfer.
pub(crate) fn held(db: &Store, kind: &str, repo: &str, tag: &str) -> Result<bool> {
    let key = format!("source-record-v1/{kind}/{}", repo.to_ascii_lowercase());
    let Some(raw) = db.get(&key)? else {
        return Ok(false);
    };
    let record: Record = serde_json::from_str(&raw)?;
    Ok(record.identity_hold || record.held_tags.iter().any(|v| v == tag))
}

// Original transfers and resumed jobs must respect a prior confirmed source
// conflict even after the larger inspection has rotated out of the display cache.
pub(crate) fn asset_hold(db: &Store, f: &crate::catalog::Asset) -> Result<bool> {
    let (kind, path, separator) = if let Some(path) = f.url.strip_prefix("https://github.com/") {
        ("github", path, "/releases/download/")
    } else if let Some(path) = f.url.strip_prefix("https://huggingface.co/") {
        ("models", path, "/resolve/")
    } else {
        return Ok(false);
    };
    let Some((repo, rest)) = path.split_once(separator) else {
        return Ok(false);
    };
    let Some((tag, _)) = rest.split_once('/') else {
        return Ok(false);
    };
    if !crate::discover::repo(repo) {
        return Ok(false);
    }
    held(
        db,
        kind,
        repo,
        &percent_encoding::percent_decode_str(tag).decode_utf8()?,
    )
}

pub fn inspect<'a>(
    db: &Store,
    review: &Value,
    known: impl Iterator<Item = &'a crate::catalog::Asset>,
) -> Result<Value> {
    let repo = review["repo"]
        .as_str()
        .context("Missing source")?
        .to_ascii_lowercase();
    let kind = review["kind"].as_str().context("Missing provider")?;
    let tag = review["tag"].as_str().context("Missing version")?;
    let key = format!("source-record-v1/{kind}/{repo}");
    let mut baseline: Record = db
        .get(&key)?
        .map(|v| serde_json::from_str(&v))
        .transpose()?
        .unwrap_or_default();
    let id = review["sourceId"].as_str().map(str::to_owned);
    let items: Vec<Item> = serde_json::from_value(review["options"].clone())?;
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let mut matches = 0;
    let pinned: HashMap<_, _> = known
        .filter(|f| f.method == "sha256")
        .map(|f| (&f.url, f))
        .collect();
    for item in &items {
        crate::releases::check_item(item)?;
        for f in &item.files {
            let path = f
                .url
                .strip_prefix(&item.link)
                .context("Invalid source path")?;
            files.push((path, f.size, &f.digest));
            if let Some(previous) = pinned.get(&f.url) {
                if previous.size == f.size && previous.digest.eq_ignore_ascii_case(&f.digest) {
                    matches += 1;
                } else if !warnings.contains(
                    &"An existing catalog or queue entry has different bytes at the same URL.",
                ) {
                    warnings.push(
                        "An existing catalog or queue entry has different bytes at the same URL.",
                    );
                }
            }
        }
    }
    files.sort_unstable();
    let digest = blake3::hash(&serde_json::to_vec(&files)?)
        .to_hex()
        .to_string();
    let previous = baseline.versions.iter().find(|(version, _)| version == tag);
    if baseline.identity.is_some() && baseline.identity != id {
        warnings.push("The provider's repository or owner identifier changed or disappeared.");
    }
    if previous.is_some_and(|(_, last)| *last != digest) {
        warnings.push("The eligible file list, sizes or hashes changed under the same version.");
    }
    let identity_match = baseline.identity.is_some() && id == baseline.identity;
    let stage = if !warnings.is_empty() {
        "blocked"
    } else if files.is_empty() {
        "empty"
    } else if previous.is_some() {
        "match"
    } else if baseline.versions.is_empty() {
        "first"
    } else {
        "new"
    };
    // Retain the most recent accepted version for comparison. Older databases
    // have a version digest but no inspection time.
    let evidence = json!({"previousVersion":baseline.versions.first().map(|x|&x.0),"previousAt":baseline.last_check,"stage":stage,"issues":warnings,"fileCount":files.len(),"pinned":matches,
        "identityMatch":identity_match,"previousId":baseline.identity,"version":1});
    baseline.identity_hold = baseline.identity.is_some() && id != baseline.identity;
    if !warnings.is_empty() {
        if !baseline.held_tags.iter().any(|t| t == tag) {
            baseline.held_tags.push(tag.to_owned());
        }
        db.put(&key, &serde_json::to_string(&baseline)?)?;
    } else if !files.is_empty() {
        baseline.held_tags.retain(|t| t != tag);
        baseline.last_check = review["at"].as_u64();
        baseline.identity = id;
        baseline.versions.retain(|(version, _)| version != tag);
        baseline.versions.insert(0, (tag.to_owned(), digest));
        baseline.versions.truncate(8);
        db.put(&key, &serde_json::to_string(&baseline)?)?;
    }
    Ok(evidence)
}

pub(crate) fn companions<'a>(
    review: &'a Value,
    files: &[crate::catalog::Asset],
) -> Option<Vec<&'a str>> {
    if review["kind"] != "github" || review["signatureListing"] != 1 {
        return None;
    }
    let names = review["signatureFiles"].as_array()?;
    Some(
        names
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| {
                files.iter().any(|file| {
                    name.strip_prefix(file.filename()).is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            ".sig" | ".asc" | ".minisig" | ".sigstore" | ".bundle"
                        )
                    })
                })
            })
            .collect(),
    )
}

pub fn allow(review: &Value) -> Result<()> {
    let evidence = &review["continuity"];
    ensure!(
        evidence["version"] == 1
            && matches!(evidence["stage"].as_str(), Some("match" | "first" | "new")),
        "Source review is outdated or has a conflict. Inspect the source before adding files."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_replacement_and_keep_previous_reference() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("db");
        let c = crate::catalog::Catalog::open()?;
        let db = Store::open(&path, &c)?;
        let build = |rev: &str, sha: &str| {
            crate::releases::model(
                "owner/name",
                &json!({
                    "id":"owner/name","author":"owner","_id":"abcdef1234567890abcdef12","sha":rev.repeat(40),
                    "siblings":[{"rfilename":"demo.gguf","size":123,"lfs":{"sha256":sha.repeat(64)}}]
                }),
            )
        };
        let mut review = build("1", "a")?;
        assert!(allow(&review).is_err());
        let empty = std::iter::empty;
        assert_eq!(inspect(&db, &review, empty())?["stage"], "first");
        drop(db);
        let db = Store::open(&path, &c)?;
        assert_eq!(inspect(&db, &build("2", "a")?, empty())?["stage"], "new");
        for _ in 0..2 {
            let mut replacement = build("1", "b")?;
            replacement["continuity"] = inspect(&db, &replacement, empty())?;
            assert_eq!(replacement["continuity"]["stage"], "blocked");
            assert!(allow(&replacement).is_err());
        }
        for id in [Value::Null, json!("changed")] {
            let mut moved = build("3", "b")?;
            moved["sourceId"] = id;
            assert_eq!(inspect(&db, &moved, empty())?["stage"], "blocked");
        }
        let mut known: Item = serde_json::from_value(review["options"][0].clone())?;
        assert_eq!(inspect(&db, &review, known.files.iter())?["pinned"], 1);
        known.files[0].size += 1;
        assert_eq!(
            inspect(&db, &review, known.files.iter())?["stage"],
            "blocked"
        );
        assert!(asset_hold(&db, &known.files[0])?);
        review["continuity"] = inspect(&db, &review, empty())?;
        assert!(!asset_hold(&db, &known.files[0])?);
        assert_eq!(review["continuity"]["stage"], "match");
        allow(&review)
    }
}
