//! Git tree metadata only. No contents, blobs, archive fetches or client-provided
//! request URLs. Every operation consumes an in-memory, plan-specific permission.
use super::{DOCUMENT_CAP, Plan};
use crate::{discover, net, provenance, releases, runtime::Shared};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) const LIMIT: usize = 6_000_000;
const HISTORY: &str = "github-plan-checks-v1";
const TAG_ID: &str = "{annotated-tag-id}";

pub(crate) struct Permit {
    token: String,
    plan: Plan,
    epoch: u64,
    created: Instant,
}

fn branch(p: &Plan) -> bool {
    !p.reference.is_empty() && !releases::revision(&p.reference)
}

// Keep the request preview and the network operation on a single ordered list.
// GitHub resolves a commit to its root tree. Check that tree's own ID below.
pub(super) fn requests(p: &Plan) -> Vec<String> {
    let base = format!("https://api.github.com/repos/{}", p.repo);
    let mut list = vec![
        base.clone(),
        format!("{base}/git/commits/{}", p.commit),
        format!("{base}/git/trees/{}?recursive=1", p.commit),
    ];
    if branch(p) {
        list.push(format!(
            "{base}/git/ref/heads/{}",
            p.reference.replace('+', "%2B")
        ));
    }
    if !p.tag.is_empty() {
        let tag = p.tag.replace('+', "%2B");
        list.extend([
            format!("{base}/git/ref/tags/{tag}"),
            format!("{base}/git/tags/{TAG_ID}"),
            format!("{base}/releases/tags/{}", tag.replace('/', "%2F")),
            format!("{base}/security-advisories?state=published&per_page=20"),
        ]);
    }
    list
}

struct Batch<'a> {
    s: &'a Shared,
    epoch: u64,
    remaining: usize,
}

impl Batch<'_> {
    async fn read(&mut self, url: &str) -> Result<Value> {
        ensure!(
            self.remaining > 0,
            "Plan metadata reached its total byte limit."
        );
        #[cfg(test)]
        ensure!(
            self.s.fixture_port.is_some(),
            "A loopback fixture is required."
        );
        let bytes = net::controlled(self.s, self.epoch, true, async {
            let response = net::github_metadata(self.s, url).await?;
            ensure!(
                response.status().as_u16() == 200
                    && response
                        .content_length()
                        .is_none_or(|n| n <= self.remaining as u64),
                "Incomplete response or plan metadata exceeds the remaining limit."
            );
            net::bytes(self.s, response, self.remaining).await
        })
        .await?;
        self.remaining -= bytes.len();
        serde_json::from_slice(&bytes).context("Unreadable project metadata.")
    }
}

fn revision(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|v| releases::revision(v) && !v.bytes().all(|b| b == b'0'))
        .context("Missing or invalid Git object ID.")
}

fn source_id(project: &Value, p: &Plan) -> Result<String> {
    let owner = p.repo.split_once('/').unwrap().0;
    ensure!(
        project["full_name"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case(&p.repo))
            && project["owner"]["login"]
                .as_str()
                .is_some_and(|v| v.eq_ignore_ascii_case(owner))
            && project["private"] == false
            && project["disabled"] != true,
        "Repository or owner changed, or this project is unavailable."
    );
    let id = |v: &Value| {
        v.as_u64()
            .filter(|n| *n != 0)
            .context("Missing repository or owner ID.")
    };
    Ok(format!(
        "{}/{}",
        id(&project["owner"]["id"])?,
        id(&project["id"])?
    ))
}

fn check_tree(p: &Plan, root: &str, tree: &Value) -> Result<Value> {
    ensure!(
        revision(&tree["sha"])?.eq_ignore_ascii_case(root),
        "The file tree does not belong to this commit."
    );
    ensure!(
        tree["truncated"] == false,
        "GitHub returned a partial tree. Missing paths cannot be established."
    );
    let rows = tree["tree"].as_array().context("Missing file tree.")?;
    let mut docs = Vec::new();
    for path in &p.docs {
        let mut matches = rows.iter().filter(|r| {
            r["path"]
                .as_str()
                .is_some_and(|v| v.eq_ignore_ascii_case(path))
        });
        let mut doc = json!({"name":path,"status":"missing"});
        if let Some(row) = matches.next() {
            let status = if matches.next().is_some() {
                "ambiguous"
            } else if row["path"] != *path {
                "case"
            } else if row["type"] != "blob" || row["mode"] != "100644" {
                "unsupported"
            } else {
                doc["blob"] = json!(revision(&row["sha"])?);
                match row["size"].as_u64() {
                    Some(n) => {
                        doc["bytes"] = json!(n);
                        if n > DOCUMENT_CAP { "over" } else { "listed" }
                    }
                    None if row["size"].is_null() => "unknown",
                    None => bail!("Invalid document size."),
                }
            };
            doc["status"] = json!(status);
        }
        docs.push(doc);
    }
    // Filename and tree-mode signals only. Never treat a manifest as proof
    // that dependencies are installed or that an LFS payload is present.
    let mut hints = std::collections::BTreeSet::new();
    for r in rows {
        let name = r["path"]
            .as_str()
            .context("Malformed tree entry.")?
            .rsplit('/')
            .next()
            .unwrap_or("");
        if r["mode"] == "160000" || r["type"] == "commit" {
            hints.insert("submodule");
        }
        match name.to_ascii_lowercase().as_str() {
            ".gitmodules" => {
                hints.insert("submodule");
            }
            ".gitattributes" => {
                hints.insert("attributes");
            }
            "dockerfile"
            | "compose.yaml"
            | "compose.yml"
            | "docker-compose.yml"
            | "docker-compose.yaml" => {
                hints.insert("container");
            }
            "requirements.txt" | "pyproject.toml" | "pipfile" => {
                hints.insert("python");
            }
            "package.json" | "package-lock.json" | "yarn.lock" => {
                hints.insert("node");
            }
            "cargo.toml" => {
                hints.insert("rust");
            }
            _ => {}
        }
    }
    Ok(json!({"tree":root,"docs":docs,"hints":hints}))
}

fn history(s: &Shared) -> Result<Vec<Value>> {
    let rows: Vec<Value> = serde_json::from_value(discover::read(s, HISTORY)?)?;
    ensure!(rows.len() <= 24, "Unexpected plan check history.");
    Ok(rows)
}

fn key(p: &Plan) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(p)?).to_hex().to_string())
}

pub(super) fn attach(s: &Shared, p: &Plan, view: &mut Value) -> Result<()> {
    let key = key(p)?;
    let Ok(rows) = history(s) else {
        view["historyUnavailable"] = json!(true);
        return Ok(());
    };
    if let Some(entry) = rows.into_iter().find(|v| v["key"] == key) {
        view["check"] = entry;
    }
    Ok(())
}

fn continuity(s: &Shared, p: &Plan, id: &str, tree: Option<&str>) -> Result<()> {
    ensure!(
        provenance::github_identity(&s.db, &p.repo)?.is_none_or(|v| v == id),
        "Owner or repository ID differs from your source history. Check the publisher."
    );
    for entry in history(s)? {
        if entry["repo"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case(&p.repo))
        {
            ensure!(
                entry["sourceId"] == id,
                "Owner or repository ID changed since an earlier plan check."
            );
            if let Some(root) = tree
                && entry["commit"] == p.commit
            {
                ensure!(
                    entry["tree"] == root,
                    "The same commit returned a different file tree."
                );
            }
        }
    }
    Ok(())
}

async fn inspect(s: &Shared, p: &Plan, epoch: u64) -> Result<(Value, Option<Value>)> {
    let urls = requests(p);
    let mut batch = Batch {
        s,
        epoch,
        remaining: LIMIT,
    };
    let project = batch.read(&urls[0]).await?;
    let id = source_id(&project, p)?;
    continuity(s, p, &id, None)?;
    let commit = batch.read(&urls[1]).await?;
    ensure!(
        commit["sha"] == p.commit,
        "GitHub returned a different commit."
    );
    let root = revision(&commit["tree"]["sha"])?;
    continuity(s, p, &id, Some(root))?;
    let mut report = check_tree(p, root, &batch.read(&urls[2]).await?)?;
    report["sourceId"] = json!(id);
    report["repo"] = json!(p.repo);
    report["commit"] = json!(p.commit);
    report["key"] = json!(key(p)?);
    report["archived"] = json!(project["archived"] == true);
    let mut i = 3;
    if branch(p) {
        let result = batch.read(&urls[i]).await;
        i += 1;
        match result {
            Err(e) if net::source_code(&e) == Some(404) => report["branchMissing"] = json!(true),
            Err(e) => return Err(e),
            Ok(r) => {
                ensure!(
                    r["ref"] == format!("refs/heads/{}", p.reference)
                        && r["object"]["type"] == "commit",
                    "GitHub returned a different branch."
                );
                report["branchCommit"] = json!(revision(&r["object"]["sha"])?);
            }
        }
    }
    let mut release = None;
    if !p.tag.is_empty() {
        let r = batch.read(&urls[i]).await?;
        ensure!(
            r["ref"] == format!("refs/tags/{}", p.tag),
            "GitHub returned a different tag."
        );
        let target = revision(&r["object"]["sha"])?;
        let tag_commit = match r["object"]["type"].as_str() {
            Some("commit") => target.to_owned(),
            Some("tag") => {
                let annotation = batch.read(&urls[i + 1].replace(TAG_ID, target)).await?;
                ensure!(
                    annotation["sha"] == target
                        && annotation["tag"] == p.tag
                        && annotation["object"]["type"] == "commit",
                    "Unsupported or mismatched annotated tag."
                );
                revision(&annotation["object"]["sha"])?.to_owned()
            }
            _ => bail!("The tag does not identify a commit."),
        };
        report["tagCommit"] = json!(tag_commit);
        if tag_commit == p.commit {
            let exact = batch.read(&urls[i + 2]).await?;
            ensure!(
                exact["tag_name"] == p.tag,
                "Release tag changed. Check the exact version."
            );
            let notices = batch.read(&urls[i + 3]).await?;
            ensure!(notices.is_array(), "Unexpected advisory listing.");
            let canonical = project["full_name"]
                .as_str()
                .context("Missing repository.")?;
            let mut review = releases::github(canonical, &project, &exact, &notices)?;
            review["requestedTag"] = json!(p.tag);
            release = Some(review);
        }
    }
    report["received"] = json!(LIMIT - batch.remaining);
    Ok((report, release))
}

pub(crate) async fn command(s: &Shared, input: &Value) -> Result<Value> {
    let epoch = s.epochs.load(SeqCst);
    ensure!(
        !s.preview && !s.temporary && s.online.load(SeqCst) == 2,
        "Use Online mode in the regular app to check project metadata."
    );
    let plan = Plan::parse(input)?;
    if input["action"] == "reviewGithubPlan" {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let view = json!({"token":token,"requests":requests(&plan),"limit":LIMIT});
        *s.github_permit.lock().unwrap() = Some(Permit {
            token,
            plan,
            epoch,
            created: Instant::now(),
        });
        return Ok(view);
    }
    ensure!(
        input["action"] == "checkGithubPlan" && input["approved"] == true,
        "Confirm the plan check first."
    );
    let grant = s
        .github_permit
        .lock()
        .unwrap()
        .take()
        .context("Open the request review again.")?;
    ensure!(
        grant.plan == plan
            && grant.epoch == epoch
            && input["token"] == grant.token
            && grant.created.elapsed() < Duration::from_secs(300),
        "The selection, connection or approval changed. Review the requests again."
    );
    let response = inspect(s, &plan, epoch).await;
    let _guard = s.gate.lock().unwrap();
    ensure!(
        s.epochs.load(SeqCst) == epoch && s.online.load(SeqCst) == 2,
        "Network mode changed. Check stopped."
    );
    let (mut report, release) = match response {
        Ok(result) => result,
        Err(e) => {
            if !plan.tag.is_empty() {
                discover::fail_tag(s, &plan.repo, &plan.tag)?;
            }
            return Err(e);
        }
    };
    continuity(
        s,
        &plan,
        report["sourceId"].as_str().context("Missing identity.")?,
        report["tree"].as_str(),
    )?;
    let review = if let Some(r) = release {
        let saved = discover::store_review(s, r)?;
        report["releaseBlocked"] =
            json!(saved["disabled"] == true || saved["continuity"]["stage"] == "blocked");
        Some(saved)
    } else {
        if !plan.tag.is_empty() {
            discover::fail_tag(s, &plan.repo, &plan.tag)?;
        }
        None
    };
    report["at"] = json!(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs());
    let mut rows = history(s)?;
    rows.retain(|row| row["key"] != report["key"]);
    rows.insert(0, report.clone());
    rows.truncate(24);
    s.db.put(HISTORY, &serde_json::to_string(&rows)?)?;
    Ok(json!({"check":report,"release":review}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog::Catalog, store::Store, transfer_test::fixture};
    use axum::{
        Json, Router,
        http::{StatusCode, Uri},
        response::IntoResponse,
    };
    use std::sync::{Arc, Mutex, atomic::AtomicUsize};

    fn plan() -> Value {
        json!({"repo":"fixture/code","commit":"a".repeat(40),"reference":"main","tag":"v7",
            "docs":["README.md","docs/start.md"],"source":true})
    }

    #[test]
    fn reject_truncation_aliases_and_non_text_entries() -> Result<()> {
        let p = Plan::parse(&json!({"plan":plan()}))?;
        let root = "1".repeat(40);
        let mut tree = json!({"sha":root,"truncated":true,"tree":[]});
        assert!(check_tree(&p, &root, &tree).is_err());
        tree["truncated"] = json!(false);
        assert!(check_tree(&p, &"2".repeat(40), &tree).is_err());
        assert_eq!(
            check_tree(&p, &root, &tree)?["docs"][0]["status"],
            "missing"
        );
        let doc = json!({"path":"README.md","sha":"c".repeat(40),"mode":"100644","type":"blob","size":DOCUMENT_CAP});
        for (field, value, status) in [
            ("path", json!("readme.md"), "case"),
            ("mode", json!("120000"), "unsupported"),
            ("mode", json!("100755"), "unsupported"),
            ("type", json!("commit"), "unsupported"),
            ("size", json!(DOCUMENT_CAP + 1), "over"),
            ("size", Value::Null, "unknown"),
            ("size", json!(DOCUMENT_CAP), "listed"),
        ] {
            tree["tree"] = json!([doc]);
            tree["tree"][0][field] = value;
            assert_eq!(check_tree(&p, &root, &tree)?["docs"][0]["status"], status);
        }
        tree["tree"] = json!([doc, doc]);
        assert_eq!(
            check_tree(&p, &root, &tree)?["docs"][0]["status"],
            "ambiguous"
        );
        Ok(())
    }

    #[tokio::test]
    async fn offline_plan_check_requires_one_use_approval_and_pins_exact_release() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        std::fs::create_dir(root.join("Kit"))?;
        std::fs::write(
            root.join("Kit/catalog.json"),
            include_bytes!("../../../assets/catalog.json"),
        )?;
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let mode = Arc::new(AtomicUsize::new(0));
        let choice = mode.clone();
        let app=Router::new().fallback(move |uri:Uri|{
            let path=uri.to_string();
            seen.lock().unwrap().push(path.clone());
            let case=choice.load(SeqCst);
            async move {
                let data=match path.strip_prefix("/repos/fixture/code").unwrap() {
                    ""=>json!({"full_name":"fixture/code","id":201,"owner":{"login":"fixture","id":if case==1{991}else{992}},"private":false}),
                    s if s==format!("/git/commits/{}","a".repeat(40))=>{
                        if case==5{return StatusCode::TEMPORARY_REDIRECT.into_response()}
                        if case==6{tokio::time::sleep(Duration::from_millis(800)).await;}
                        if case==7{return "x".repeat(LIMIT+1).into_response()}
                        json!({"sha":if case==2{"b"}else{"a"}.repeat(40),"tree":{"sha":"1".repeat(40)}})
                    }
                    s if s==format!("/git/trees/{}?recursive=1","a".repeat(40))=>json!({"sha":"1".repeat(40),"truncated":false,
                        "tree":[{"path":"README.md","type":"blob","mode":"100644","sha":"2".repeat(40),"size":400},
                            {"path":"modules/tool","type":"commit","mode":"160000"},{"path":"src/Dockerfile"},{"path":".gitattributes"}]}),
                    "/git/ref/heads/main"=>json!({"ref":"refs/heads/main","object":{"type":"commit","sha":"b".repeat(40)}}),
                    "/git/ref/tags/v7"=>json!({"ref":"refs/tags/v7","object":{"type":"tag","sha":"d".repeat(40)}}),
                    s if s==format!("/git/tags/{}","d".repeat(40))=>json!({"sha":"d".repeat(40),"tag":"v7","object":{"type":"commit","sha":if case==3{"c"}else{"a"}.repeat(40)}}),
                    "/releases/tags/v7"=>json!({"tag_name":"v7","draft":false,"prerelease":false,
                        "html_url":"https://github.com/fixture/code/releases/tag/v7",
                        "assets":[{"browser_download_url":"https://github.com/fixture/code/releases/download/v7/tool.zip",
                        "name":"tool.zip","state":"uploaded","size":50,"digest":format!("sha256:{}",if case==4{"8"}else{"3"}.repeat(64))}]}),
                    "/security-advisories?state=published&per_page=20"=>json!([]),
                    _=>return StatusCode::NOT_FOUND.into_response()
                };
                Json(data).into_response()
            }
        });
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let port = socket.local_addr()?.port();
        let worker = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let open = || -> Result<Shared> {
            let cat = Catalog::open()?;
            let db = Store::open(&root.join("test.sqlite"), &cat)?;
            fixture(root.to_owned(), cat, db, port)
        };
        let s = open()?;
        let review = json!({"action":"reviewGithubPlan","plan":plan()});
        let mut req = json!({"action":"checkGithubPlan","plan":plan(),"approved":true});
        let save = json!({"op":"savePlan","plan":plan(),"approved":true});
        crate::github::command(&s, &save)?;
        let saved = s.db.get(super::super::KEY)?;
        assert!(command(&s, &review).await.is_err());
        s.settings("online", 0)?;
        assert!(command(&s, &req).await.is_err());
        req["token"] = command(&s, &review).await?["token"].clone();
        s.github_permit.lock().unwrap().as_mut().unwrap().created -= Duration::from_secs(301);
        assert!(command(&s, &req).await.is_err());
        req["token"] = command(&s, &review).await?["token"].clone();
        req["approved"] = json!(false);
        assert!(command(&s, &req).await.is_err());
        req["approved"] = json!(true);
        let before = command(&s, &review).await?;
        req["token"] = before["token"].clone();
        req["plan"]["source"] = json!(false);
        assert!(command(&s, &req).await.is_err());
        req["plan"] = plan();
        assert!(command(&s, &req).await.is_err());
        req["token"] = command(&s, &review).await?["token"].clone();
        s.settings("restricted", 0)?;
        s.settings("online", 0)?;
        assert!(command(&s, &req).await.is_err());
        assert!(calls.lock().unwrap().is_empty());
        req["token"] = command(&s, &review).await?["token"].clone();
        let result = command(&s, &req).await?;
        assert!(command(&s, &req).await.is_err());
        let expected: Vec<_> = before["requests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                v.as_str()
                    .unwrap()
                    .trim_start_matches("https://api.github.com")
                    .replace(TAG_ID, &"d".repeat(40))
            })
            .collect();
        assert_eq!(*calls.lock().unwrap(), expected);
        let report = &result["check"];
        assert_eq!(report["branchCommit"], "b".repeat(40));
        assert_eq!(report["tagCommit"], plan()["commit"]);
        assert_eq!(
            report["hints"],
            json!(["attributes", "container", "submodule"])
        );
        assert_eq!(report["docs"][0]["bytes"], 400);
        assert_eq!(report["docs"][1]["status"], "missing");
        assert_eq!(result["release"]["sourceId"], "992/201");
        assert_eq!(result["release"]["requestedTag"], "v7");
        let initial = s.db.get(HISTORY)?;
        for case in [1, 2, 5, 7] {
            mode.store(case, SeqCst);
            req["token"] = command(&s, &review).await?["token"].clone();
            assert!(command(&s, &req).await.is_err());
            assert_eq!(s.db.get(HISTORY)?, initial);
        }
        mode.store(6, SeqCst);
        req["token"] = command(&s, &review).await?["token"].clone();
        let (out, _) = tokio::join!(command(&s, &req), async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            s.settings("offline", 0).unwrap()
        });
        assert!(out.is_err());
        assert_eq!(s.db.get(HISTORY)?, initial);
        drop(s);
        let s = open()?;
        let local = json!({"op":"reviewPlan","plan":plan()});
        let cached = crate::github::command(&s, &local)?;
        assert_eq!(cached["check"], *report);
        let mut changed = local.clone();
        changed["plan"]["source"] = json!(false);
        assert!(crate::github::command(&s, &changed)?["check"].is_null());
        s.settings("online", 0)?;
        mode.store(3, SeqCst);
        req["token"] = command(&s, &review).await?["token"].clone();
        let mismatch = command(&s, &req).await?;
        assert!(mismatch["release"].is_null());
        assert_eq!(mismatch["check"]["tagCommit"], "c".repeat(40));
        assert_eq!(
            discover::cached(&s)?["tagReviews"][0]["observation"]["available"],
            false
        );
        mode.store(4, SeqCst);
        req["token"] = command(&s, &review).await?["token"].clone();
        assert_eq!(command(&s, &req).await?["check"]["releaseBlocked"], true);
        assert!(discover::queue(&s)?.is_empty());
        assert_eq!(s.db.get(super::super::KEY)?, saved);
        assert!(!root.join("Additions").exists());
        // The plan token and an expired release review cannot queue anything.
        let mut add = json!({"action":"addRelease","repo":"fixture/code","tag":"v7",
            "review":req["token"],"key":result["release"]["options"][0]["id"],"digest":"3".repeat(64)});
        assert!(discover::command(&s, &add).await.is_err());
        add["review"] = result["release"]["token"].clone();
        assert!(discover::command(&s, &add).await.is_err());
        mode.store(0, SeqCst);
        req["token"] = command(&s, &review).await?["token"].clone();
        let current = command(&s, &req).await?;
        assert!(discover::queue(&s)?.is_empty());
        add["review"] = current["release"]["token"].clone();
        discover::command(&s, &add).await?;
        let items = discover::queue(&s)?;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].files.len(), 1);
        assert_eq!(items[0].files[0].filename(), "tool.zip");
        assert!(!s.job.lock().unwrap().active);
        assert!(!root.join("Additions").exists());
        assert_eq!(s.db.get(super::super::KEY)?, saved);
        worker.abort();
        Ok(())
    }
}
