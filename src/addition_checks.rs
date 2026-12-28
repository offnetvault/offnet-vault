//! Local checks for reviewed additions. A downloaded checksum never certifies
//! the uploader, and a published checksum alone cannot verify local bytes.
use crate::{catalog::Item, discover, runtime::Shared};
use anyhow::Result;
use serde_json::{Value, json};

pub(crate) struct Inspections {
    pub locations: crate::locations::Registry,
    pub security: crate::security::Records,
    pub reviews: Value,
    pub tags: Value,
    pub observations: Value,
}

impl Inspections {
    pub fn read(s: &Shared) -> Result<Self> {
        let mut reviews = discover::read(s, "reviews")?;
        let mut tags = discover::read(s, "tagReviews")?;
        for review in [&mut reviews, &mut tags]
            .into_iter()
            .flat_map(|v| v.as_array_mut().into_iter().flatten())
        {
            if review["kind"] == "github"
                && crate::provenance::held(
                    &s.db,
                    "github",
                    review["repo"].as_str().unwrap_or_default(),
                    review["tag"].as_str().unwrap_or_default(),
                )?
            {
                review["held"] = json!(true);
            }
        }
        Ok(Self {
            locations: crate::locations::Registry::read(s)?,
            security: crate::security::Records::read(s)?,
            reviews,
            tags,
            observations: discover::read(s, "observations")?,
        })
    }

    // Called for validated extra items only. Use the exact release, including
    // all shards. Source conflicts must survive replacement of the review cache.
    pub fn check(&self, s: &Shared, it: &Item, status: &str) -> Result<Value> {
        let github = it.role == "GitHub";
        let kind = if github { "github" } else { "models" };
        let repo = it.link.splitn(4, '/').nth(3).unwrap_or_default();
        let route = if github {
            "/releases/download/"
        } else {
            "/resolve/"
        };
        let tag = it.files[0]
            .url
            .strip_prefix(&it.link)
            .and_then(|s| s.strip_prefix(route))
            .and_then(|s| s.split('/').next())
            .unwrap_or_default();
        let tag = percent_encoding::percent_decode_str(tag).decode_utf8()?;
        let latest = find(&self.observations, kind, repo);
        let tagged = self.tags.as_array().into_iter().flatten().find(|r| {
            github
                && r["requestedTag"] == tag.as_ref()
                && r["tag"] == r["requestedTag"]
                && r["repo"]
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(repo))
        });
        let (review, seen) = if let Some(r) = tagged {
            (r, &r["observation"])
        } else {
            (find(&self.reviews, kind, repo), latest)
        };
        let same = review["tag"] == tag.as_ref();
        let (exact, matched, differences) = compare_files(it, review, same);
        let continuity = &review["continuity"];
        let source = if continuity["stage"] == "blocked"
            || review["disabled"] == true
            || crate::provenance::held(&s.db, kind, repo, &tag)?
        {
            "blocked"
        } else if same && !exact {
            "changed"
        } else if !exact
            || continuity["version"] != 1
            || !matches!(
                continuity["stage"].as_str(),
                Some("match" | "new" | "first")
            )
        {
            "unknown"
        } else if seen["available"] != true
            || !review["token"].is_string()
            || seen["inspection"] != review["token"]
            || seen["versions"][0]["tag"] != review["tag"]
        {
            "outdated"
        } else {
            "matched"
        };
        let reports = (github && source == "matched")
            .then(|| review["advisories"].as_array().map(Vec::len))
            .flatten();
        let root = self.locations.for_item(s, &it.id).ok();
        let status = if root.is_none() {
            "disconnected"
        } else {
            status
        };
        let local: Vec<Value> = it
            .files
            .iter()
            .map(|a| {
                root.as_ref()
                    .map_or(Value::Null, |p| self.security.view(p, a))
            })
            .collect();
        let suspicious = it
            .files
            .iter()
            .any(|a| crate::security::filename_risk(a.filename()));
        let reason = match status {
            "disconnected" => "disconnected",
            "conflict" => "conflict",
            "legacy split part" => "incomplete",
            _ if suspicious => "filename",
            _ if local.iter().any(|a| a["hold"] == true) => "local",
            _ if matches!(source, "blocked" | "changed") => "source",
            _ if source != "matched" => "limited",
            _ if reports.unwrap_or(0) > 0 => "advisories",
            "verified" | "on disk" if local.iter().any(|v| v["stale"] == true) => "stale",
            _ if local.iter().any(|v| v["defender"] == "inconclusive") => "unclear",
            _ if github => "software",
            "verified" => "matched",
            _ => "pending",
        };
        let level = match reason {
            "disconnected" | "conflict" | "incomplete" | "source" | "local" | "filename" => {
                "warning"
            }
            "matched" => "passed",
            _ => "caution",
        };
        // Keep evidence for display bound to this exact inspection. Popularity
        // and signature filenames never participate in a trust decision.
        let current = source == "matched";
        let evidence = if current { review } else { &Value::Null };
        let info = &evidence["info"];
        let signatures = crate::provenance::companions(evidence, &it.files);
        let comparison = json!({
            "state":continuity["stage"], "issues":continuity["issues"],"matched":matched,"total":it.files.len(),"differences":differences,
            "previous":continuity["previousVersion"],"previousAt":continuity["previousAt"],
            "priorId":continuity["previousId"],"recordId":review["sourceId"],"reviewTag":review["tag"],"reviewAt":review["at"],
            "available":seen["available"],"checked":seen["checked"],"latest":latest["versions"][0]["tag"],"requestedTag":review["requestedTag"],
            "fork":info["fork"],"author":evidence["author"],"signatureNames":signatures,
            "legacySignatures":evidence["signatureFiles"].is_array() && evidence["signatureListing"]!=1,
            "advisories":if github {&evidence["advisories"]}else{&Value::Null}
        });
        let ready = !github
            && current
            && reason == "pending"
            && matches!(status, "queued" | "partial")
            && it.files.iter().all(|f| {
                f.method == "sha256"
                    && f.digest.len() == 64
                    && f.digest.bytes().all(|v| v.is_ascii_hexdigit())
                    && f.filename().to_ascii_lowercase().ends_with(".gguf")
            });
        Ok(
            json!({"location":self.locations.assigned(s,&it.id)?, "security":local, "nameRisk":suspicious, "ready":ready,"revision":tag,"comparison":comparison,"signatures":signatures.as_ref().map(Vec::len),
            "community":{"downloads":info["downloads"].as_u64(),"stars":info["stars"].as_u64()},
            "license":info["license"].as_str(),"level":level,"reason":reason,"status":status,"source":source,
            "identity":current && continuity["identityMatch"]==true,
            "reports":reports,"inspected":evidence["at"]}),
        )
    }
}

fn find<'a>(entries: &'a Value, kind: &str, repo: &str) -> &'a Value {
    entries
        .as_array()
        .and_then(|list| {
            list.iter().find(|r| {
                r["kind"] == kind
                    && r["repo"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(repo))
            })
        })
        .unwrap_or(&Value::Null)
}

// Compare the selected release only. Changed or absent parts of a split model
// cannot borrow evidence from another quantization in the same repository.
fn compare_files(it: &Item, review: &Value, same: bool) -> (bool, Option<usize>, Vec<Value>) {
    if !same {
        return (false, None, vec![]);
    }
    let found = review["options"]
        .as_array()
        .and_then(|options| options.iter().find(|x| x["id"] == it.id));
    let files = found
        .and_then(|v| v["files"].as_array())
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut diffs = vec![];
    let mut matched = 0;
    for (index, file) in it.files.iter().enumerate() {
        let observed = files.get(index).unwrap_or(&Value::Null);
        let field = if observed.is_null() {
            "missing"
        } else if observed["url"] != file.url {
            "url"
        } else if observed["method"] != file.method {
            "method"
        } else if observed["size"] != file.size {
            "size"
        } else if observed["digest"] != file.digest {
            "checksum"
        } else {
            matched += 1;
            continue;
        };
        if diffs.len() < 6 {
            diffs.push(json!({"name":file.filename(),"field":field,"expectedSize":file.size,"seenSize":observed["size"],
            "expectedHash":file.digest,"seenHash":observed["digest"]}));
        }
    }
    if files.len() > it.files.len() {
        diffs.push(json!({"field":"count","name":it.files[0].filename()}));
    }
    (
        matched == it.files.len() && matched == files.len(),
        Some(matched),
        diffs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_and_revisions_do_not_share_file_evidence() -> Result<()> {
        let model = json!({"id":"test/example","sha":"e".repeat(40),"siblings":[
            {"rfilename":"demo-Q4_K_M.gguf","size":4,"lfs":{"sha256":"1".repeat(64)}},
            {"rfilename":"demo-Q8_0.gguf","size":8,"lfs":{"sha256":"2".repeat(64)}}]});
        let review = crate::releases::model("test/example", &model)?;
        let item: Item = serde_json::from_value(review["options"][0].clone())?;
        assert_eq!(compare_files(&item, &review, true), (true, Some(1), vec![]));
        assert_eq!(compare_files(&item, &review, false), (false, None, vec![]));
        for (field, value, reason) in [
            ("size", json!(99), "size"),
            ("method", json!("other"), "method"),
            (
                "url",
                review["options"][1]["files"][0]["url"].clone(),
                "url",
            ),
            ("digest", json!("b".repeat(64)), "checksum"),
        ] {
            let mut different = review.clone();
            different["options"][0]["files"][0][field] = value;
            let (exact, count, diffs) = compare_files(&item, &different, true);
            assert!(!exact);
            assert_eq!(count, Some(0));
            assert_eq!(diffs[0]["field"], reason);
            assert_eq!(diffs[0]["name"], item.files[0].filename());
        }
        let mut other = review;
        other["options"].as_array_mut().unwrap().remove(0);
        assert_eq!(compare_files(&item, &other, true).2[0]["field"], "missing");
        Ok(())
    }
}
