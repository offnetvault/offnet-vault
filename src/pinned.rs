//! Inspect the exact original GitHub pin. Never call "latest", add a release,
//! select an alternative or pass an asset URL into the metadata client.
use crate::{catalog::Asset, discover, net, releases, runtime::Shared};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{SystemTime, UNIX_EPOCH},
};

struct Target<'a> {
    repo: &'a str,
    tag: &'a str,
    asset: &'a Asset,
}
impl<'a> Target<'a> {
    fn parse(f: &'a Asset) -> Option<Self> {
        let (repo, suffix) = f
            .url
            .strip_prefix("https://github.com/")?
            .split_once("/releases/download/")?;
        let (tag, name) = suffix.split_once('/')?;
        if !discover::repo(repo)
            || !discover::valid(tag)
            || name != f.filename()
            || f.method != "sha256"
        {
            return None;
        }
        Some(Self {
            repo,
            tag,
            asset: f,
        })
    }
    fn endpoints(&self) -> [String; 3] {
        let base = format!("https://api.github.com/repos/{}", self.repo);
        [
            base.clone(),
            format!("{base}/releases/tags/{}", self.tag),
            format!("{base}/security-advisories?state=published&per_page=20"),
        ]
    }
    fn compare(
        &self,
        project: &Value,
        release: Option<&Value>,
        advisories: Option<&Value>,
    ) -> Result<Value> {
        let f = self.asset;
        let owner = self
            .repo
            .split_once('/')
            .context("Missing project owner")?
            .0;
        ensure!(
            project["full_name"]
                .as_str()
                .is_some_and(|x| x.eq_ignore_ascii_case(self.repo))
                && project["owner"]["login"]
                    .as_str()
                    .is_some_and(|x| x.eq_ignore_ascii_case(owner))
                && project["owner"]["id"].as_u64().is_some_and(|n| n > 0)
                && project["id"].as_u64().is_some_and(|n| n > 0),
            "GitHub returned a different or incomplete repository identity."
        );
        let mut out = json!({"repo":self.repo,"tag":self.tag,"file":f.filename(),"pin":f.digest,"bytes":f.size,
            "projectId":project["id"],"ownerId":project["owner"]["id"],"fork":project["fork"],
            "at":SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            "advisories":advisories.and_then(Value::as_array).map(|list|list.len().min(20)),
            "status":"release-404"});
        let Some(release) = release else {
            return Ok(out);
        };
        ensure!(
            release["tag_name"] == self.tag && releases::release_link(self.repo, self.tag, release),
            "The returned release does not match the original repository and tag."
        );
        let normalized = releases::github(self.repo, project, release, &Value::Null)?;
        let files = release["assets"]
            .as_array()
            .context("Missing release files")?;
        let matching = files
            .iter()
            .filter(|a| {
                a["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(f.filename()))
            })
            .collect::<Vec<_>>();
        out["published"] = release["published_at"].clone();
        let status = match matching.as_slice() {
            [] => "absent",
            [asset] => {
                let hash = asset["digest"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("sha256:"))
                    .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
                out["reportedBytes"] = json!(asset["size"].as_u64());
                out["reportedDigest"] = json!(hash);
                if asset["name"] != f.filename() || asset["browser_download_url"] != f.url {
                    "wrong-url"
                } else if normalized["disabled"] != false || asset["state"] != "uploaded" {
                    "unavailable"
                } else if asset["size"] != f.size {
                    "wrong-size"
                } else if let Some(d) = hash {
                    if !d.eq_ignore_ascii_case(&f.digest) {
                        "wrong-digest"
                    } else if normalized["options"]
                        .as_array()
                        .is_some_and(|opts| opts.iter().any(|o| o["files"][0]["url"] == f.url))
                    {
                        "match"
                    } else {
                        "unavailable"
                    }
                } else {
                    "no-digest"
                }
            }
            _ => "ambiguous",
        };
        out["status"] = json!(status);
        Ok(out)
    }
}

pub fn preview(f: &Asset) -> Option<Value> {
    let t = Target::parse(f)?;
    Some(json!({"repo":t.repo,"tag":t.tag,"endpoints":t.endpoints()}))
}

async fn record(s: &Shared, url: &str, epoch: u64) -> Result<Value> {
    net::controlled(s, epoch, true, async {
        let reply = net::github_metadata(s, url).await?;
        let mime = reply
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("");
        ensure!(
            matches!(mime, "application/json" | "application/vnd.github+json"),
            "Expected a GitHub JSON response."
        );
        ensure!(
            reply.content_length().is_none_or(|n| n <= 6_000_000),
            "Oversized GitHub response."
        );
        Ok(serde_json::from_slice(
            &net::bytes(s, reply, 6_000_000).await?,
        )?)
    })
    .await
}

pub async fn check(s: &Shared, input: &Value) -> Result<Value> {
    let epoch = s.epochs.load(SeqCst);
    ensure!(
        !s.preview && s.online.load(SeqCst) == 2,
        "Use Online mode for a public metadata request."
    );
    ensure!(
        input["approved"] == true,
        "Review the three endpoints before checking a release."
    );
    let item = s
        .catalog
        .item(input["id"].as_str().context("Select an original item")?)?;
    let f = item
        .files
        .iter()
        .find(|f| {
            input["path"] == f.path && input["source"] == f.url && input["digest"] == f.digest
        })
        .context("Original source changed. Reopen File evidence.")?;
    let t = Target::parse(f).context("Choose an original GitHub release asset.")?;
    let endpoints = t.endpoints();
    ensure!(
        input["endpoints"] == json!(endpoints),
        "The listed endpoints changed. Reopen the review."
    );
    let project = record(s, &endpoints[0], epoch).await?;
    // Stop before further requests if the provider returns a different account.
    t.compare(&project, None, None)?;
    let release = match record(s, &endpoints[1], epoch).await {
        Ok(value) => Some(value),
        Err(e) if net::source_code(&e) == Some(404) => None,
        Err(e) => return Err(e),
    };
    let advisories = record(s, &endpoints[2], epoch).await.ok();
    ensure!(
        s.online.load(SeqCst) == 2 && s.epochs.load(SeqCst) == epoch,
        "Network mode changed."
    );
    t.compare(&project, release.as_ref(), advisories.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_exact_catalog_versions() -> Result<()> {
        let c = crate::catalog::Catalog::open()?;
        assert_eq!(c.files().filter(|f| preview(f).is_some()).count(), 26);
        let f = &c.item("kobold")?.files[0];
        let t = Target::parse(f).unwrap();
        let project = json!({"full_name":t.repo,"owner":{"login":"LostRuins","id":4},"id":12});
        let release = json!({"tag_name":t.tag,"html_url":format!("https://github.com/{}/releases/tag/{}",t.repo,t.tag),
            "prerelease":false,"draft":false,"assets":[{"name":f.filename(),"size":f.size,"state":"uploaded","browser_download_url":f.url,"digest":format!("sha256:{}",f.digest)}]});
        let status = |r: &Value| t.compare(&project, Some(r), None).unwrap()["status"].clone();
        assert_eq!(status(&release), "match");
        assert_eq!(t.compare(&project, None, None)?["status"], "release-404");
        for (field, value, reason) in [
            ("digest", json!(null), "no-digest"),
            (
                "digest",
                json!(format!("sha256:{}", "b".repeat(64))),
                "wrong-digest",
            ),
            ("size", json!(42), "wrong-size"),
            ("name", json!("other.exe"), "absent"),
            ("state", json!("new"), "unavailable"),
            (
                "browser_download_url",
                json!("https://github.com/other/file"),
                "wrong-url",
            ),
        ] {
            let mut changed = release.clone();
            changed["assets"][0][field] = value;
            assert_eq!(status(&changed), reason);
        }
        let mut changed = release.clone();
        changed["assets"]
            .as_array_mut()
            .unwrap()
            .push(release["assets"][0].clone());
        assert_eq!(status(&changed), "ambiguous");
        changed["tag_name"] = json!("v0");
        assert!(t.compare(&project, Some(&changed), None).is_err());
        assert!(t.compare(&json!({}), None, None).is_err());
        Ok(())
    }
}
