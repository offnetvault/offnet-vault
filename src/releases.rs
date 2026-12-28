//! Normalize provider metadata into a review. Network access stays in discover.rs.
use crate::{
    catalog::{Asset, Item},
    discover::{profile, repo, valid},
};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

pub(crate) fn filename(s: &str) -> bool {
    if !valid(s) {
        return false;
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "NUL" | "PRN" | "CON" | "AUX" | "CONIN$" | "CONOUT$"
    ) && !((stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.len() == 4
        && stem.as_bytes()[3].is_ascii_digit())
}
pub(crate) fn revision(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub(crate) fn tag(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 180
        && !s.chars().any(char::is_control)
        && !s.split('/').any(|p| p.is_empty() || p == "." || p == "..")
}
fn hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub(crate) fn projection(path: &str) -> bool {
    let s = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    s.contains("mmproj") || s.contains("projector")
}
fn shard(path: &str) -> Option<(&str, usize, usize)> {
    static SPLIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(.+)-([0-9]{5})-of-([0-9]{5})\.gguf$").unwrap());
    let c = SPLIT.captures(path)?;
    Some((c.get(1)?.as_str(), c[2].parse().ok()?, c[3].parse().ok()?))
}
fn asset(name: &str, url: String, bytes: u64, digest: &str) -> Option<Asset> {
    if !filename(name) || !(1..=2_000_000_000_000).contains(&bytes) || !hash(digest) {
        return None;
    }
    Some(Asset {
        path: name.into(),
        url,
        size: bytes,
        method: "sha256".into(),
        digest: digest.to_ascii_lowercase(),
    })
}
fn identity(files: &[Asset]) -> String {
    let url = &files[0].url;
    let hash = if files.len() == 1 {
        blake3::hash(url.as_bytes())
    } else {
        blake3::hash(format!("complete-set/{url}").as_bytes())
    };
    format!("extra-{}", &hash.to_hex()[..24])
}
fn item(owner: &str, github: bool, name: &str, mut files: Vec<Asset>) -> Item {
    let source = if github { "GitHub" } else { "Models" };
    let origin = if github {
        "github.com"
    } else {
        "huggingface.co"
    };
    let id = identity(&files);
    let bytes = files.iter().map(|f| f.size).sum();
    let note = if files.len() > 1 {
        "Complete numbered GGUF set. Keep all parts together."
    } else if !github && projection(name) {
        "Vision adapter. A compatible base model is required."
    } else {
        "Published SHA-256. Review the publisher before use."
    };
    for f in &mut files {
        f.path = format!("Additions/{source}/{id}/{}", f.path);
    }
    Item {
        id: id.clone(),
        package: id,
        group: "extras".into(),
        kind: "extra".into(),
        name: format!("{owner} / {name}"),
        role: source.into(),
        link: format!("https://{origin}/{owner}"),
        note: note.into(),
        bytes,
        files,
    }
}

// Preserve older single-part selections on disk, but never present them as complete models.
pub(crate) fn old_part(x: &Item) -> bool {
    x.role == "Models"
        && x.files.len() == 1
        && x.files[0].filename().to_ascii_lowercase().contains("-of-")
}
pub(crate) fn check_item(x: &Item) -> Result<()> {
    ensure!(
        (1..=256).contains(&x.files.len()) && x.id.starts_with("extra-") && x.group == "extras"
    );
    ensure!(x.id == identity(&x.files));
    let (host, scope) = match x.role.as_str() {
        "Models" => ("huggingface.co", "resolve/"),
        "GitHub" => ("github.com", "releases/download/"),
        _ => anyhow::bail!("Unknown addition source"),
    };
    let name = x
        .link
        .strip_prefix(&format!("https://{host}/"))
        .context("Invalid addition origin")?;
    ensure!(repo(name));
    let mut group = None;
    let mut total = 0;
    for (i, f) in x.files.iter().enumerate() {
        let leaf = f.filename();
        ensure!(
            filename(leaf)
                && f.method == "sha256"
                && hash(&f.digest)
                && (1..=2_000_000_000_000).contains(&f.size)
        );
        ensure!(f.path == format!("Additions/{}/{}/{leaf}", x.role, x.id));
        let route = f
            .url
            .strip_prefix(&format!("{}/{scope}", x.link))
            .context("Wrong repository")?;
        let (ver, path) = route.split_once('/').context("Missing revision")?;
        ensure!(path.rsplit('/').next() == Some(leaf));
        if host == "huggingface.co" {
            ensure!(
                revision(ver)
                    && path.split('/').all(filename)
                    && leaf.to_ascii_lowercase().ends_with(".gguf")
            );
            if x.files.len() > 1 {
                let (base, index, count) = shard(route).context("Unrecognized GGUF part")?;
                ensure!(
                    index == i + 1 && count == x.files.len() && group.get_or_insert(base) == &base,
                    "Incomplete GGUF set"
                );
            }
        } else {
            ensure!(x.files.len() == 1 && tag(ver) && path == leaf);
        }
        total += f.size;
    }
    ensure!(total == x.bytes);
    Ok(())
}

pub(crate) fn model(name: &str, r: &Value) -> Result<Value> {
    ensure!(repo(name));
    let canonical = r["id"]
        .as_str()
        .or_else(|| r["modelId"].as_str())
        .context("Missing model identity")?;
    ensure!(
        canonical.eq_ignore_ascii_case(name),
        "The publisher or repository changed. Check the new identity separately."
    );
    if let Some(author) = r["author"].as_str() {
        ensure!(
            name.split('/')
                .next()
                .is_some_and(|owner| owner.eq_ignore_ascii_case(author)),
            "Model author differs from the repository account."
        );
    }
    let source_id = r["_id"].as_str().filter(|x| valid(x));
    let rev = r["sha"]
        .as_str()
        .filter(|s| revision(s))
        .context("Expected a pinned model revision")?;
    let mut choices = Vec::new();
    let mut skipped = Vec::new();
    let mut parts: BTreeMap<&str, Vec<(usize, usize, Asset)>> = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut invalid = HashSet::new();
    let restricted = r["private"] == true
        || r["gated"] == true
        || r["gated"]
            .as_str()
            .is_some_and(|s| !s.is_empty() && s != "false");
    for file in r["siblings"].as_array().context("No model file listing")? {
        let path = file["rfilename"].as_str().unwrap_or("");
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".gguf") {
            continue;
        }
        let split = shard(path);
        let leaf = path.rsplit('/').next().unwrap_or("");
        let size = file["size"]
            .as_u64()
            .or_else(|| file["lfs"]["size"].as_u64())
            .unwrap_or_default();
        let sha = file["lfs"]["sha256"].as_str().unwrap_or("");
        let value = asset(
            leaf,
            format!("https://huggingface.co/{name}/resolve/{rev}/{path}"),
            size,
            sha,
        );
        let problem = if restricted {
            Some("Access restrictions. Review the license on the publisher page.")
        } else if path.len() > 512 || !path.split('/').all(filename) {
            Some("Unsupported file path")
        } else if !seen.insert(lower.clone()) {
            Some("Duplicate filename")
        } else if split.is_none()
            && (lower.contains("-of-") || lower.contains(".part") || lower.contains("-split-"))
        {
            Some("Unrecognized split pattern")
        } else if value.is_none() || file["lfs"]["size"].as_u64().is_some_and(|v| v != size) {
            Some("Missing SHA-256 or inconsistent size")
        } else {
            None
        };
        if let Some(message) = problem {
            if let Some((base, _, _)) = split {
                invalid.insert(base);
            }
            skipped.push(json!({"file":path,"reason":message}));
            continue;
        }
        let f = value.context("Missing metadata")?;
        if let Some((base, i, n)) = split {
            parts.entry(base).or_default().push((i, n, f));
        } else {
            choices.push(item(name, false, path, vec![f]));
        }
    }
    for (base, mut list) in parts {
        list.sort_by_key(|x| x.0);
        if !invalid.contains(base)
            && (2..=256).contains(&list.len())
            && list
                .iter()
                .enumerate()
                .all(|(j, (i, n, _))| *i == j + 1 && *n == list.len())
        {
            choices.push(item(
                name,
                false,
                &format!("{base}.gguf"),
                list.into_iter().map(|part| part.2).collect(),
            ));
        } else {
            skipped.push(json!({"file":base,"reason":"Incomplete or conflicting split set. All numbered parts need valid hashes and sizes."}));
        }
    }
    choices.sort_by_key(|x| (projection(x.files[0].filename()), x.bytes));
    Ok(
        json!({"kind":"models","repo":name,"tag":rev,"sourceId":source_id,"info":profile("models",name,r),"restricted":restricted,"options":choices,"excluded":skipped}),
    )
}

pub(crate) fn release_link(name: &str, ver: &str, r: &Value) -> bool {
    r["html_url"]
        .as_str()
        .and_then(|s| s.strip_prefix("https://github.com/"))
        .and_then(|s| s.split_once("/releases/tag/"))
        .is_some_and(|(project, tag)| {
            project.eq_ignore_ascii_case(name)
                && !tag.contains(['?', '#', '\\'])
                && percent_encoding::percent_decode_str(tag)
                    .decode_utf8()
                    .is_ok_and(|t| t == ver)
        })
}

pub(crate) fn github(name: &str, project: &Value, r: &Value, advisories: &Value) -> Result<Value> {
    ensure!(
        repo(name)
            && project["full_name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name)),
        "Repository identity changed. Inspect the new owner separately."
    );
    let ver = r["tag_name"]
        .as_str()
        .filter(|s| tag(s))
        .context("Missing release tag")?;
    let owner = name.split_once('/').context("Missing owner")?.0;
    ensure!(
        project["owner"]["login"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(owner)),
        "Repository owner does not match the inspected account."
    );
    let owner_id = project["owner"]["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("Missing account ID")?;
    let repo_id = project["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("Missing repository ID")?;
    ensure!(
        release_link(name, ver, r),
        "The release page does not match this repository and tag."
    );
    let disabled = project["archived"] == true
        || project["disabled"] == true
        || r["draft"] != false
        || r["prerelease"] != false;
    let mut options = Vec::new();
    let mut excluded = Vec::new();
    let mut signatures = Vec::new();
    let assets = r["assets"].as_array().context("Missing release files")?;
    // A case-insensitive filesystem cannot distinguish two assets with the
    // same name. Don't let the first record win based on provider ordering.
    let mut counts = BTreeMap::new();
    for name in assets.iter().filter_map(|f| f["name"].as_str()) {
        *counts.entry(name.to_ascii_lowercase()).or_insert(0usize) += 1;
    }
    for f in assets {
        let file = f["name"].as_str().unwrap_or("");
        let sha = f["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .unwrap_or("");
        let size = f["size"].as_u64().unwrap_or_default();
        let url = f["browser_download_url"].as_str().unwrap_or("");
        let matches = url
            .strip_prefix(&format!("https://github.com/{name}/releases/download/"))
            .and_then(|p| p.split_once('/'))
            .is_some_and(|(t, n)| {
                n == file
                    && percent_encoding::percent_decode_str(t)
                        .decode_utf8()
                        .is_ok_and(|t| t == ver)
            });
        let attachment = [".sig", ".asc", ".minisig", ".sigstore", ".bundle"]
            .iter()
            .any(|x| file.to_ascii_lowercase().ends_with(x));
        // Only list a companion actually uploaded under this repository and tag.
        // This records a listing. No signature is fetched or verified.
        if attachment
            && !disabled
            && matches
            && filename(file)
            && size > 0
            && f["state"] == "uploaded"
            && counts.get(&file.to_ascii_lowercase()) == Some(&1)
        {
            signatures.push(file);
        }
        let opt = asset(file, url.into(), size, sha);
        let reason = if disabled {
            Some("Archived, disabled or non-stable release")
        } else if !matches || !filename(file) {
            Some("File URL does not match the exact repository, tag and name")
        } else if counts.get(&file.to_ascii_lowercase()) != Some(&1) {
            Some("Duplicate asset")
        } else if f["state"] != "uploaded" {
            Some("Upload incomplete")
        } else if opt.is_none() {
            Some("Missing published SHA-256 or file size")
        } else {
            None
        };
        if let Some(text) = reason {
            excluded.push(json!({"file":file,"reason":text}));
        } else {
            options.push(item(
                name,
                true,
                file,
                vec![opt.context("Invalid download")?],
            ));
        }
    }
    let reports = advisories.as_array().map(|list| {
        list.iter()
            .take(20)
            .map(|a| json!({"title":a["summary"],"id":a["ghsa_id"],"severity":a["severity"]}))
            .collect::<Vec<_>>()
    });
    Ok(
        json!({"kind":"github","repo":name,"tag":ver,"sourceId":format!("{owner_id}/{repo_id}"),"info":profile("github",name,project),"published":r["published_at"],"author":r["author"]["login"],"disabled":disabled,"options":options,"excluded":excluded,"advisories":reports,"signatureListing":1,"signatureFiles":signatures}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gguf(file: &str) -> Value {
        json!({"rfilename":file,"size":12,"lfs":{"size":12,"sha256":"a".repeat(64)}})
    }
    fn info(files: Vec<Value>) -> Value {
        json!({"id":"owner/model","sha":"e".repeat(40),"siblings":files})
    }
    #[test]
    fn split_only_as_a_complete_ordered_set() -> Result<()> {
        let a = gguf("Q4/demo-Q4-00001-of-00002.gguf");
        let b = gguf("Q4/demo-Q4-00002-of-00002.gguf");
        let v = model(
            "owner/model",
            &info(vec![b.clone(), a.clone(), gguf("mmproj-F16.gguf")]),
        )?;
        let mut options: Vec<Item> = serde_json::from_value(v["options"].clone())?;
        assert_eq!(options.len(), 2);
        let bundle = &mut options[0];
        check_item(bundle)?;
        assert_eq!(bundle.bytes, 24);
        assert_eq!(bundle.files.len(), 2);
        assert!(bundle.files[0].filename().contains("00001"));
        assert_eq!(
            Path::new(&bundle.files[0].path).parent(),
            Path::new(&bundle.files[1].path).parent()
        );
        let old = item(
            "owner/model",
            false,
            "old",
            vec![
                asset(
                    bundle.files[0].filename(),
                    bundle.files[0].url.clone(),
                    12,
                    &"a".repeat(64),
                )
                .unwrap(),
            ],
        );
        assert!(old_part(&old));
        check_item(&old)?;
        assert_ne!(old.id, bundle.id);
        bundle.files.swap(0, 1);
        assert!(check_item(bundle).is_err());
        let mut no_hash = b.clone();
        no_hash["lfs"]["sha256"] = Value::Null;
        for group in [
            vec![a.clone()],
            vec![a.clone(), a.clone(), b],
            vec![a.clone(), no_hash],
            vec![a.clone(), gguf("Q4/demo-Q4-00002-of-00003.gguf")],
            vec![gguf("odd-01-of-02.gguf")],
        ] {
            let m = model("owner/model", &info(group))?;
            assert!(m["options"].as_array().unwrap().is_empty());
            assert!(!m["excluded"].as_array().unwrap().is_empty());
        }
        Ok(())
    }
    use std::path::Path;
    #[test]
    fn reject_unreviewable_files() -> Result<()> {
        for f in [
            "../bad.gguf",
            "NUL.gguf",
            "AUX.gguf",
            "a/b/../../ok.gguf",
            "ok.gguf?x=1",
        ] {
            assert_eq!(
                model("owner/model", &info(vec![gguf(f)]))?["options"],
                json!([])
            );
        }
        let mut v = info(vec![gguf("model.gguf")]);
        v["gated"] = json!("manual");
        assert_eq!(model("owner/model", &v)?["options"], json!([]));
        assert!(model("another/model", &v).is_err());
        Ok(())
    }
    #[test]
    fn release_binding_and_evidence() -> Result<()> {
        let project = json!({"full_name":"org/tool","id":2,"owner":{"login":"org","id":6},"archived":false,"fork":true});
        let file = json!({"browser_download_url":"https://github.com/org/tool/releases/download/v2/tool.exe","name":"tool.exe","size":12,"state":"uploaded","digest":format!("sha256:{}","7".repeat(64))});
        let mut r = json!({"tag_name":"v2","html_url":"https://github.com/org/tool/releases/tag/v2","draft":false,"prerelease":false,"assets":[file.clone(),{"name":"tool.exe.sig"}]});
        let v = github("org/tool", &project, &r, &Value::Null)?;
        assert!(v["advisories"].is_null());
        assert_eq!(v["sourceId"], "6/2");
        let mut duplicate = r.clone();
        duplicate["assets"][1] = file.clone();
        duplicate["assets"][1]["name"] = json!("TOOL.EXE");
        duplicate["assets"][1]["browser_download_url"] =
            json!("https://github.com/org/tool/releases/download/v2/TOOL.EXE");
        assert_eq!(
            github("org/tool", &project, &duplicate, &Value::Null)?["options"],
            json!([])
        );
        let mut wrong = r.clone();
        wrong["html_url"] = json!("https://github.com/org/tool/releases/tag/v3");
        assert!(github("org/tool", &project, &wrong, &Value::Null).is_err());
        let mut moved = project.clone();
        moved["owner"]["login"] = json!("other");
        assert!(github("org/tool", &moved, &r, &Value::Null).is_err());
        assert_eq!(v["info"]["fork"], true);
        assert_eq!(v["signatureFiles"], json!([]));
        assert_eq!(v["signatureListing"], 1);
        let companion = json!({"name":"tool.exe.sig","size":70,"state":"uploaded",
            "browser_download_url":"https://github.com/org/tool/releases/download/v2/tool.exe.sig"});
        r["assets"][1] = companion.clone();
        assert_eq!(
            github("org/tool", &project, &r, &Value::Null)?["signatureFiles"],
            json!(["tool.exe.sig"])
        );
        for (field, value) in [
            ("state", json!("open")),
            ("size", json!(0)),
            (
                "browser_download_url",
                json!("https://github.com/org/tool/releases/download/v1/tool.exe.sig"),
            ),
            (
                "browser_download_url",
                json!("https://github.com/else/tool/releases/download/v2/tool.exe.sig"),
            ),
        ] {
            r["assets"][1] = companion.clone();
            r["assets"][1][field] = value;
            assert_eq!(
                github("org/tool", &project, &r, &Value::Null)?["signatureFiles"],
                json!([])
            );
        }
        let o: Item = serde_json::from_value(v["options"][0].clone())?;
        check_item(&o)?;
        assert!(github("other/tool", &project, &r, &json!([])).is_err());
        for (key, val) in [
            (
                "browser_download_url",
                "https://github.com/org/tool/releases/download/v1/tool.exe",
            ),
            (
                "browser_download_url",
                "https://github.com/org/other/releases/download/v2/tool.exe",
            ),
            ("state", "open"),
            ("digest", "sha256:bad"),
        ] {
            r["assets"][0] = file.clone();
            r["assets"][0][key] = json!(val);
            assert_eq!(
                github("org/tool", &project, &r, &json!([]))?["options"],
                json!([])
            );
        }
        r["assets"][0] = file;
        r["prerelease"] = json!(true);
        let blocked = github("org/tool", &project, &r, &json!([]))?;
        assert_eq!(blocked["options"], json!([]));
        assert_eq!(blocked["advisories"], json!([]));
        Ok(())
    }
}
