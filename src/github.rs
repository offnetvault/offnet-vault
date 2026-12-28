//! Read-only companion records for an existing GitHub addition.
//! Resolve names from the validated queue, never a path supplied by the client or guide.
use crate::{catalog, discover, releases, runtime::Shared};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

pub(crate) mod plans;

fn read_small(path: &Path, limit: u64) -> Result<Vec<u8>> {
    catalog::plain(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.len() <= limit,
        "Unexpected record type or size."
    );
    let mut data = Vec::new();
    catalog::probe_reader(path)?
        .take(limit + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 == meta.len(),
        "The record changed. Reopen this project."
    );
    Ok(data)
}
fn part(dir: &Path, files: &[Value], leaf: &str, read: bool) -> Result<Value> {
    let mut matches = files.iter().filter(|row| row["path"] == leaf);
    let Some(row) = matches.next() else {
        return Ok(Value::Null);
    };
    ensure!(matches.next().is_none(), "Ambiguous local file record.");
    let size = row["bytes"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("Missing file size.")?;
    let digest = row["sha256"]
        .as_str()
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("Missing local checksum.")?;
    let path = dir.join(leaf);
    catalog::plain(&path)?;
    let status = match fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == size => "present",
        Ok(_) => "changed",
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
        Err(e) => return Err(e.into()),
    };
    let mut result = json!({"leaf":leaf,"size":size,"sha256":digest,"status":status});
    if read {
        ensure!(
            status == "present",
            "The guide is missing or its size changed."
        );
        let bytes = read_small(&path, 262144)?;
        ensure!(
            hex::encode(Sha256::digest(&bytes)).eq_ignore_ascii_case(digest),
            "Guide changed since the local record was saved. Reading stopped."
        );
        result["text"] = json!(String::from_utf8(bytes).context("Expected a UTF-8 text guide.")?);
    }
    Ok(result)
}
fn inspect(root: &Path, repo: &str, read: bool) -> Result<Value> {
    ensure!(discover::repo(repo), "Invalid repository.");
    let (_, name) = repo.split_once('/').context("Missing project.")?;
    let mut dir = root.to_path_buf();
    catalog::plain(&dir)?;
    for leaf in ["Additions", "GitHub", &repo.replace('/', "-")] {
        dir.push(leaf);
        catalog::plain(&dir)?;
    }
    let record = dir.join("Archive record.json");
    if !record.try_exists()? {
        return Ok(json!({"available":false}));
    }
    let data: Value = serde_json::from_slice(&read_small(&record, 65536)?)?;
    ensure!(
        data["repository"] == repo,
        "The local archive names a different project."
    );
    let rev = data["source_commit"]
        .as_str()
        .filter(|s| releases::revision(s))
        .context("No full source commit recorded.")?;
    let files = data["files"]
        .as_array()
        .context("Missing companion file list.")?;
    let source = part(
        &dir,
        files,
        &format!("{name}-main-{}.zip", &rev[..12]),
        false,
    )?;
    let mut guide = part(&dir, files, "Quickstart.original.mdx", read)?;
    // A local filename alone cannot identify a guide. Only use an exact repository
    // path from the matching record, never follow a link from the JSON.
    if let Some(row) = files
        .iter()
        .find(|row| row["path"] == "Quickstart.original.mdx")
        && let Some(url) = row["source"].as_str()
        && let Some(tail) = url.strip_prefix(&format!("https://github.com/{repo}/blob/"))
        && let Some((reference, path)) = tail
            .split(['?', '#'])
            .next()
            .and_then(|v| v.split_once('/'))
        && (reference == "main" || reference.eq_ignore_ascii_case(rev))
        && plans::document(path)
    {
        guide["path"] = json!(path);
        guide["reference"] = json!(reference);
    }
    ensure!(!read || guide["text"].is_string(), "No guide saved.");
    Ok(json!({"available":true,"commit":rev,"source":source,"guide":guide}))
}
pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    if let Some(op @ ("reviewPlan" | "savePlan" | "forgetPlan")) = input["op"].as_str() {
        return plans::command(s, op, input);
    }
    let id = input["id"]
        .as_str()
        .context("Choose a saved GitHub release.")?;
    let item = discover::queue(s)?
        .into_iter()
        .find(|x| x.role == "GitHub" && x.id == id)
        .context("Reopen the saved GitHub release.")?;
    let repo = item
        .link
        .strip_prefix("https://github.com/")
        .context("Unexpected project address.")?;
    let read = match input["op"].as_str() {
        Some("summary") => false,
        Some("guide") => true,
        _ => anyhow::bail!("Choose a project or its saved guide."),
    };
    inspect(&s.root, repo, read)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_record_and_guide_are_bounded_and_read_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let repo = "Example/Demo";
        assert_eq!(inspect(root, repo, false)?["available"], false);
        for name in [
            "../Demo",
            "Example/Foo/../Other",
            "Example/X:foo",
            "Example/X\\guide",
        ] {
            assert!(inspect(root, name, false).is_err())
        }
        let p = root.join("Additions/GitHub/Example-Demo");
        fs::create_dir_all(&p)?;
        let leaf = "Quickstart.original.mdx";
        let guide = p.join(leaf);
        let text = "<script>example</script>";
        fs::write(&guide, text)?;
        let file = p.join("Archive record.json");
        let mut record = json!({"repository":repo,"source_commit":"a".repeat(40),"files":[
            {"path":leaf,"source":"https://github.com/Example/Demo/blob/main/docs/setup.mdx?x=ignore#one","bytes":text.len(),"sha256":hex::encode(Sha256::digest(text))},
            {"path":"Demo-main-aaaaaaaaaaaa.zip","bytes":60,"sha256":"b".repeat(64)},
            {"path":"../../outside","bytes":1}]});
        fs::write(&file, record.to_string())?;
        let brief = inspect(root, repo, false)?;
        assert_eq!(brief["source"]["status"], "missing");
        assert_eq!(brief["guide"]["path"], "docs/setup.mdx");
        assert_eq!(brief["guide"]["reference"], "main");
        record["files"][0]["source"] =
            json!("https://other.invalid/Example/Demo/blob/main/docs/setup.mdx");
        fs::write(&file, record.to_string())?;
        assert!(inspect(root, repo, false)?["guide"]["path"].is_null());
        assert!(brief["guide"]["text"].is_null());
        assert_eq!(inspect(root, repo, true)?["guide"]["text"], text);
        fs::write(&guide, "0".repeat(text.len()))?;
        assert!(inspect(root, repo, true).is_err());
        fs::write(&guide, "short")?;
        assert_eq!(inspect(root, repo, false)?["guide"]["status"], "changed");
        record["repository"] = json!("Other/Demo");
        fs::write(&file, record.to_string())?;
        assert!(inspect(root, repo, false).is_err());
        fs::write(&file, vec![0; 65537])?;
        assert!(inspect(root, repo, false).is_err());
        Ok(())
    }
}
