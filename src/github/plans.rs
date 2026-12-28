//! A plan is a selection, never a transfer permission. Keep only validated inputs
//! in the profile. Resolve storage and local evidence anew on every review.
use crate::{catalog, discover, locations::Registry, releases, runtime::Shared};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) mod checks;

const KEY: &str = "github-plans-v1";
const DOCUMENT_CAP: u64 = 256 * 1024;
const ZIP_CAP: u64 = 512 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Plan {
    repo: String,
    commit: String,
    reference: String,
    tag: String,
    docs: Vec<String>,
    source: bool,
}

pub(super) fn document(path: &str) -> bool {
    let leaf = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    path.len() <= 200
        && path
            .split('/')
            .all(|s| s == s.trim() && !s.contains(" .") && releases::filename(&s.replace(' ', "_")))
        && (matches!(
            leaf.as_str(),
            "readme" | "license" | "licence" | "copying" | "notice"
        ) || matches!(
            leaf.rsplit_once('.'),
            Some((_, "md" | "mdx" | "rst" | "txt" | "adoc"))
        ))
}

impl Plan {
    fn parse(input: &Value) -> Result<Self> {
        let mut plan: Plan = serde_json::from_value(input["plan"].clone())?;
        plan.commit.make_ascii_lowercase();
        plan.docs.sort();
        plan.validate()?;
        Ok(plan)
    }

    fn validate(&self) -> Result<()> {
        let (owner, name) = self
            .repo
            .split_once('/')
            .context("Choose an owner and project.")?;
        ensure!(
            owner.len() <= 39
                && name.len() <= 100
                && !owner.starts_with('-')
                && !owner.ends_with('-')
                && owner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !name.contains('+')
                && releases::filename(owner)
                && releases::filename(name),
            "Unsupported repository or Windows folder name."
        );
        ensure!(
            releases::revision(&self.commit) && self.commit != "0".repeat(40),
            "Enter the full 40-character commit ID."
        );
        for label in [&self.tag, &self.reference] {
            ensure!(
                label.is_empty()
                    || (label.len() <= 180
                        && !label.contains("..")
                        && label.split('/').all(discover::valid)),
                "Unsupported branch or tag. Open a commit link instead."
            );
        }
        if releases::revision(&self.reference) {
            ensure!(
                self.reference.eq_ignore_ascii_case(&self.commit),
                "The commit differs from the pasted link."
            );
        }
        ensure!(
            self.source || !self.docs.is_empty(),
            "Choose a document or the source ZIP."
        );
        ensure!(
            self.docs.len() <= 8,
            "Select up to eight documents per plan."
        );
        let mut seen = Vec::<String>::new();
        for path in &self.docs {
            ensure!(
                document(path),
                "Use a relative text document path with simple Windows filenames. Check the spelling and extension."
            );
            let key = format!("{}/", path.to_ascii_lowercase());
            ensure!(
                !seen
                    .iter()
                    .any(|v| v.starts_with(&key) || key.starts_with(v)),
                "Two documents would share a file or folder name. Check the paths."
            );
            seen.push(key);
        }
        Ok(())
    }

    fn review(&self, root: &Path, local: &Value) -> Result<Value> {
        let repo = &self.repo;
        let sha = &self.commit;
        let folder = format!("Additions/GitHub/Snapshots/{repo}/{sha}");
        let previous = local["commit"].as_str();
        let same = previous.is_some_and(|v| v.eq_ignore_ascii_case(sha));
        let mut files = Vec::new();
        let (mut known, mut unknown, mut maximum) = (0, 0, 0);
        let paths = self
            .docs
            .iter()
            .map(String::as_str)
            .map(Some)
            .chain(self.source.then_some(None));
        for path in paths {
            let (name, relative, url, cap, record) = if let Some(doc) = path {
                // Document validation admits only unreserved characters, spaces and plus signs.
                let encoded = doc.replace(' ', "%20").replace('+', "%2B");
                let guide = &local["guide"];
                (
                    doc,
                    format!("{folder}/docs/{doc}"),
                    format!("https://raw.githubusercontent.com/{repo}/{sha}/{encoded}"),
                    DOCUMENT_CAP,
                    (guide["path"] == doc).then_some(guide),
                )
            } else {
                (
                    "Source ZIP",
                    format!("{folder}/source.zip"),
                    format!("https://codeload.github.com/{repo}/zip/{sha}"),
                    ZIP_CAP,
                    local["source"].is_object().then_some(&local["source"]),
                )
            };
            let (destination, occupied) = destination(root, &relative)?;
            // A guide linked through a moving branch may have been saved at a
            // different time from the ZIP. Never deduct it from the pinned total.
            let related = record.is_some_and(|r| r["reference"] == "main");
            let status = match record {
                None => "unknown",
                Some(_) if !same => "different",
                Some(r) if related && r["status"] == "present" => "related",
                Some(r) if r["status"] == "present" => "present",
                Some(r) if r["status"] == "missing" => "missing",
                Some(_) => "changed",
            };
            // A previous revision's byte count cannot estimate a new transfer.
            let size = record
                .filter(|_| same && !related)
                .and_then(|r| r["size"].as_u64());
            let over = size.is_some_and(|n| n > cap);
            if status != "present" {
                if let Some(bytes) = size {
                    known += bytes;
                } else {
                    unknown += 1;
                }
                maximum += cap;
            }
            files.push(json!({"name":name, "url":url, "destination":destination, "occupied":occupied,
                "status":status, "bytes":size, "limit":cap, "over":over,
                "localFile":record.map(|r| &r["leaf"]), "localRef":record.map(|r| &r["reference"])}));
        }
        Ok(json!({"plan":self,"previous":previous,"files":files,
            "known":known,"unknown":unknown,"maximum":maximum,
            "requests":checks::requests(self), "metadataLimit":checks::LIMIT}))
    }
}

fn destination(root: &Path, relative: &str) -> Result<(std::path::PathBuf, bool)> {
    catalog::validate(relative)?;
    catalog::plain(root)?;
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        catalog::plain(&path)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    catalog::plain(Path::new(&partial))?;
    let occupied = path.try_exists()? || Path::new(&partial).try_exists()?;
    Ok((path, occupied))
}

fn read(s: &Shared) -> Result<Vec<Plan>> {
    let plans: Vec<Plan> = serde_json::from_value(discover::read(s, KEY)?)?;
    ensure!(plans.len() <= 48, "Unexpected number of project plans.");
    for plan in &plans {
        plan.validate()?;
    }
    Ok(plans)
}

pub(crate) fn saved(s: &Shared) -> Result<Value> {
    Ok(serde_json::to_value(read(s)?)?)
}

pub(super) fn command(s: &Shared, op: &str, input: &Value) -> Result<Value> {
    let plan = Plan::parse(input)?;
    if op == "reviewPlan" {
        let root = Registry::read(s)?.default_root(s, "GitHub")?;
        let mut local = Value::Null;
        for item in discover::queue(s)? {
            if item.role == "GitHub"
                && let Some(repo) = item.link.strip_prefix("https://github.com/")
                && repo.eq_ignore_ascii_case(&plan.repo)
            {
                local = super::inspect(&s.root, repo, false)?;
                break;
            }
        }
        let mut view = plan.review(&root, &local)?;
        checks::attach(s, &plan, &mut view)?;
        view["githubRoot"] = json!(root);
        return Ok(view);
    }
    ensure!(
        !s.preview && !s.temporary && input["approved"] == true,
        "Confirm the plan change in your regular profile."
    );
    let _guard = s.gate.lock().unwrap();
    let mut plans = read(s)?;
    if op == "savePlan" {
        if !plans.contains(&plan) {
            ensure!(
                plans.len() < 48,
                "You have 48 saved plans. Remove an old plan first."
            );
            plans.insert(0, plan);
        }
    } else {
        ensure!(op == "forgetPlan", "Unknown plan action.");
        plans.retain(|v| *v != plan);
    }
    s.db.put(KEY, &serde_json::to_string(&plans)?)?;
    Ok(serde_json::to_value(plans)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn example() -> Plan {
        Plan {
            repo: "Sample/Example".into(),
            commit: "a".repeat(40),
            reference: "main".into(),
            tag: "v1".into(),
            docs: vec!["docs/Setup + install.md".into()],
            source: true,
        }
    }

    #[test]
    fn pins_and_windows_document_paths_are_unambiguous() -> Result<()> {
        let mut plan = example();
        plan.validate()?;
        for invalid in ["main", "deadbeef", &"0".repeat(40), &"g".repeat(40)] {
            plan.commit = invalid.into();
            assert!(plan.validate().is_err());
        }
        plan.commit = "b".repeat(40);
        plan.reference = "a".repeat(40);
        assert!(plan.validate().is_err());
        for repo in [
            "Owner/CON",
            "a/b/../x",
            "o/.evil",
            "NUL/repo",
            "not:a/url",
            "a/example\\test",
        ] {
            let mut p = example();
            p.repo = repo.into();
            assert!(p.validate().is_err());
        }
        for path in [
            "a.cmd",
            "README.html",
            "../a.md",
            "a//a.md",
            "foo\\.md",
            "c:/a.md",
            "NUL.md",
            "con .txt",
            "a/LPT2/b.md",
            "a.md:bad.md",
            "%2e%2e/a.md",
            "foo.md ",
            "abc./a.md",
            "<script>.md",
            "a\u{202e}d.md",
        ] {
            assert!(!document(path), "{path}");
        }
        for path in [
            "README",
            "LICENSE",
            "COPYING",
            "docs/a+b.mdx",
            "Quick Start.rst",
        ] {
            assert!(document(path));
        }
        for paths in [
            vec![],
            vec!["a.md", "A.md"],
            vec!["LICENSE/guide.md", "license"],
            vec!["README.md"; 9],
        ] {
            let mut p = example();
            p.source = false;
            p.docs = paths.into_iter().map(String::from).collect();
            assert!(p.validate().is_err());
        }
        Ok(())
    }

    #[test]
    fn review_has_no_filesystem_side_effects_or_moving_urls() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut plan = example();
        let first = plan.review(tmp.path(), &Value::Null)?;
        assert_eq!(first["unknown"], 2);
        assert_eq!(first["maximum"], ZIP_CAP + DOCUMENT_CAP);
        let doc = &first["files"][0];
        assert_eq!(
            doc["url"],
            format!(
                "https://raw.githubusercontent.com/Sample/Example/{}/docs/Setup%20%2B%20install.md",
                plan.commit
            )
        );
        assert_eq!(
            first["files"][1]["url"],
            format!(
                "https://codeload.github.com/Sample/Example/zip/{}",
                plan.commit
            )
        );
        plan.reference = "moved".into();
        assert_eq!(
            plan.review(tmp.path(), &Value::Null)?["files"],
            first["files"]
        );
        assert_eq!(fs::read_dir(tmp.path())?.count(), 0);
        let path = Path::new(doc["destination"].as_str().unwrap());
        fs::create_dir_all(path.parent().unwrap())?;
        let partial = path.with_extension("md.part");
        fs::write(&partial, b"interrupted")?;
        assert_eq!(
            plan.review(tmp.path(), &Value::Null)?["files"][0]["occupied"],
            true
        );
        fs::write(path, b"existing")?;
        assert_eq!(
            plan.review(tmp.path(), &Value::Null)?["files"][0]["occupied"],
            true
        );
        assert_eq!(fs::read(path)?, b"existing");
        assert_eq!(fs::read(partial)?, b"interrupted");
        Ok(())
    }

    #[test]
    fn compare_only_same_revision_and_known_path() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut plan = example();
        let mut local = json!({"commit":plan.commit,
            "source":{"size":ZIP_CAP + 1,"status":"missing"},
            "guide":{"path":plan.docs[0],"size":4012,"status":"present"}});
        let v = plan.review(tmp.path(), &local)?;
        assert_eq!(v["files"][0]["status"], "present");
        assert_eq!(v["files"][1]["status"], "missing");
        assert_eq!(v["files"][1]["over"], true);
        assert_eq!(v["known"], ZIP_CAP + 1);
        assert_eq!(v["maximum"], ZIP_CAP);
        local["guide"]["reference"] = json!("main");
        let branch = plan.review(tmp.path(), &local)?;
        assert_eq!(branch["files"][0]["status"], "related");
        assert_eq!(branch["unknown"], 1);
        assert_eq!(branch["maximum"], ZIP_CAP + DOCUMENT_CAP);
        plan.docs[0] = "README.md".into();
        assert_eq!(
            plan.review(tmp.path(), &local)?["files"][0]["status"],
            "unknown"
        );
        plan.commit = "b".repeat(40);
        let next = plan.review(tmp.path(), &local)?;
        assert_eq!(next["files"][1]["status"], "different");
        assert_eq!(next["known"], 0);
        assert_eq!(next["unknown"], 2);
        Ok(())
    }
}
