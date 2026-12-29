//! A review authorizes one exact selection. Persist the queue only after confirmation.
use crate::{
    catalog::{self, Asset, Catalog},
    discover,
    planner::Plan,
    runtime::{Shared, mode_name},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::Path,
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};

pub struct Review {
    created: Instant,
    binding: blake3::Hash,
    token: String,
}
impl Review {
    fn bind(payload: &Value) -> Result<blake3::Hash> {
        // Free space can change between clicks. The actual paths, revision,
        // selected bytes and capacity decision are still part of the binding.
        let mut stable = payload.clone();
        if let Some(loc) = stable.get_mut("storage").and_then(Value::as_object_mut) {
            loc.remove("places");
        }
        Ok(blake3::hash(&serde_json::to_vec(&stable)?))
    }
    fn check(self, token: &Value, payload: &Value) -> Result<()> {
        ensure!(
            token.as_str() == Some(self.token.as_str())
                && self.created.elapsed() < Duration::from_secs(600)
                && self.binding == Self::bind(payload)?,
            "This review expired or changed. Review the selection again."
        );
        Ok(())
    }
}

fn disk(path: &Path) -> Result<Option<(u64, u64)>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let m = path.metadata()?;
    ensure!(m.is_file(), "Expected a regular file");
    Ok(Some((m.len(), catalog::stamp(&m))))
}

fn evidence(reviews: &Value, observations: &Value, f: &Asset) -> Value {
    for entry in reviews.as_array().into_iter().flatten() {
        let Some(file) = entry["options"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|item| item["files"].as_array().into_iter().flatten())
            .find(|a| a["url"] == f.url && a["method"] == f.method)
        else {
            continue;
        };
        let conflict = file["size"] != f.size || file["digest"] != f.digest;
        let checked = if entry["requestedTag"].is_string() {
            Some(&entry["observation"])
        } else {
            observations.as_array().into_iter().flatten().find(|o| {
                o["kind"] == entry["kind"]
                    && o["repo"]
                        .as_str()
                        .zip(entry["repo"].as_str())
                        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
            })
        };
        let blocked = conflict
            || entry["held"] == true
            || entry["continuity"]["stage"] == "blocked"
            || entry["disabled"] == true;
        let current = !blocked
            && entry["continuity"]["version"] == 1
            && matches!(
                entry["continuity"]["stage"].as_str(),
                Some("first" | "new" | "match")
            )
            && entry["token"].is_string()
            && checked.is_some_and(|o| {
                o["available"] == true
                    && o["inspection"] == entry["token"]
                    && o["versions"][0]["tag"] == entry["tag"]
            });
        let exact = if current { entry } else { &Value::Null };
        let sig = crate::provenance::companions(exact, std::slice::from_ref(f));
        return json!({"repo":entry["repo"],"kind":entry["kind"],"tag":entry["tag"],"at":entry["at"],
            "identity":current && entry["continuity"]["identityMatch"]==true,"current":current,
            "stage":if blocked{json!("blocked")}else{entry["continuity"]["stage"].clone()},
            "license":exact["info"]["license"],"companions":sig,
            "reports":exact["advisories"].as_array().map(Vec::len)});
    }
    Value::Null
}

// Choices from a reviewed model listing that are not in the queue yet. They are
// only saved once the owner approves this exact download.
fn chosen(s: &Shared, input: &Value, ids: &[String]) -> Result<Vec<catalog::Item>> {
    let Some(review) = input.get("pick").filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    ensure!(
        !s.preview && s.online.load(SeqCst) == 2,
        "Use Online mode to choose files from a listing."
    );
    let queue = discover::queue(s)?;
    let new: Vec<_> = ids
        .iter()
        .filter(|id| !queue.iter().any(|x| x.id == **id))
        .map(|id| discover::candidate(s, &json!({"review":review,"key":id})))
        .collect::<Result<_>>()?;
    ensure!(
        new.iter().all(|x| x.role == "Models"),
        "Only models can be chosen this way."
    );
    Ok(new)
}

fn snapshot(
    s: &Shared,
    ids: &[String],
    plan: Option<&Plan>,
    new: &[catalog::Item],
) -> Result<Value> {
    Catalog::ensure_root(&s.root)?;
    ensure!(
        !ids.is_empty()
            && ids.len() <= 1024
            && ids.iter().collect::<HashSet<_>>().len() == ids.len(),
        "Choose distinct items."
    );
    let mut extra = s.supplemental(ids)?;
    extra.extend_from_slice(new);
    let marks = s.db.marks()?;
    let mut inspections = crate::addition_checks::Inspections::read(s)?;
    for item in new {
        inspections.locations.add_item(s, item)?;
    }
    let inspections = inspections;
    let reviews = &inspections.reviews;
    let mut checks = json!({});
    let mut files = Vec::new();
    let mut selected = Vec::new();
    for id in ids {
        let item = if plan.is_some() {
            s.catalog.item(id)?
        } else {
            s.catalog
                .item(id)
                .or_else(|_| extra.iter().find(|x| x.id == *id).context("Unknown item"))?
        };
        if item.group == "extras" {
            selected.push(item);
            let state = discover::status_in(s, item, &marks, &inspections.locations)?.0;
            checks[id] = inspections.check(s, item, state)?;
        }
        let folder = inspections.locations.for_item(s, id)?;
        for f in &item.files {
            let (dest, partial) = f.paths(&folder)?;
            let complete = disk(&dest)?;
            let part = disk(&partial)?;
            let mark = complete.and_then(|(n, time)| {
                marks
                    .get(&f.path)
                    .filter(|(ts, _)| n == f.size && *ts > 0 && *ts == time)
                    .map(|&(_, ok)| ok)
            });
            let conflict = complete.is_some_and(|(n, _)| n != f.size || part.is_some())
                || part.is_some_and(|(n, _)| n > f.size)
                || mark == Some(false);
            let saved = if conflict {
                0
            } else {
                complete.or(part).map_or(0, |(n, _)| n)
            };
            let mirrors = s
                .catalog
                .pieces
                .get(f.filename())
                .filter(|m| m.sha256 == f.digest)
                .map(|m| &m.mirrors);
            let mut facts = evidence(&inspections.tags, &Value::Null, f);
            if facts.is_null() {
                facts = evidence(reviews, &inspections.observations, f);
            }
            if item.group != "extras" && crate::provenance::asset_hold(&s.db, f)? {
                facts = json!({"stage":"blocked","current":false});
            }
            files.push(json!({"security":inspections.security.view(&folder,f),"nameRisk":crate::security::filename_risk(f.filename()),"item":id,"name":item.name,"group":item.group,"role":item.role,"asset":f,
                "destination":dest,"partial":partial,"mirrors":mirrors,"complete":complete,"part":part,
                "githubPin":if s.catalog.item(id).is_ok(){crate::pinned::preview(f)}else{None},"authenticode":crate::signer::supported(f),"saved":saved,"mark":mark,"conflict":conflict,"evidence":facts}));
        }
    }
    let mut storage = if selected.len() == ids.len() {
        crate::locations::review(s, &inspections.locations, &selected, &files)?
    } else {
        Value::Null
    };
    // A folder change is saved with the queue entry, so it needs one first.
    if let Some(movable) = storage["movable"].as_array_mut() {
        movable.retain(|id| !new.iter().any(|x| *id == x.id));
    }
    Ok(
        json!({"storage":storage,"unsaved":new.iter().map(|x|&x.id).collect::<Vec<_>>(),"ids":ids,"plan":plan,"files":files,"checks":checks,"root":s.root,"mode":mode_name(s.online.load(SeqCst)),
        "epoch":s.epochs.load(SeqCst),"cap":s.cap.load(SeqCst)}),
    )
}

pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    let _guard = s.gate.lock().unwrap();
    let action = input["action"].as_str().context("Missing action")?;
    if action == "storeInfo" {
        Catalog::ensure_root(&s.root)?;
        // Only local records. A past copy is not a claim about a mounted disk.
        let history=crate::backup::records(s).ok().map(|records|records.into_iter()
            .filter(|r|r["state"]=="complete")
            .map(|r|json!({"indices":r["selection"]["indices"],"drive":r["selection"]["drive"],"finished":r["finished"]}))
            .collect::<Vec<_>>());
        return Ok(json!({"reserve":crate::locations::SPARE, "history":history,
            "layout":crate::downloads::Layout::read(s)?, "issues":crate::downloads::issues(s)?}));
    }
    let plan: Option<Plan> = serde_json::from_value(input["plan"].clone())?;
    let ids: Vec<String> = if let Some(p) = plan.as_ref() {
        ensure!(
            input.get("ids").is_none() && !p.paused,
            "Review a single active schedule."
        );
        p.check()?;
        p.ids.clone()
    } else {
        serde_json::from_value(input["ids"].clone())?
    };
    if action == "fileEvidence" {
        ensure!(plan.is_none() && ids.len() == 1, "Select one item.");
        let mut data = snapshot(s, &ids, None, &[])?;
        data["defenderAvailable"] = json!(crate::security::available());
        return Ok(data);
    }
    let once = input["onlySelected"] == true;
    if once {
        ensure!(
            plan.is_none() && ids.iter().all(|id| id.starts_with("extra-")),
            "This permission covers reviewed additions only."
        );
    }
    let new = chosen(s, input, &ids)?;
    ensure!(
        new.is_empty() || (plan.is_none() && input["storeOnly"] != true),
        "Approve this model on its own first."
    );
    let mut view = snapshot(s, &ids, plan.as_ref(), &new)?;
    view["onlySelected"] = json!(once);
    if input["storeOnly"] == true {
        let layout = crate::downloads::Layout::read(s)?;
        ensure!(
            plan.is_none()
                && !once
                && ids.iter().all(|id| s.catalog.item(id).is_ok()
                    && !layout.held(id)
                    && !layout.paused.contains(id)),
            "Choose available catalog items. Restore items set aside in Downloads first."
        );
        // Bind the guided selection separately from a normal queue review.
        view["storeOnly"] = json!(true);
        view["queueRevision"] = json!(layout.revision);
    }
    if ids.iter().any(|id| id.starts_with("extra-")) {
        view["queueRevision"] = json!(crate::downloads::Layout::read(s)?.revision);
    }
    if action == "reviewDownload" {
        let token = hex::encode(rand::random::<[u8; 32]>());
        *s.approval.lock().unwrap() = Some(Review {
            created: Instant::now(),
            binding: Review::bind(&view)?,
            token: token.clone(),
        });
        view["token"] = json!(token);
        return Ok(view);
    }
    ensure!(
        input["approved"] == true
            && matches!(
                (action, plan.is_some()),
                ("schedule", true) | ("fetch", false)
            ),
        "Review the sources and approve this transfer first."
    );
    let review = s
        .approval
        .lock()
        .unwrap()
        .take()
        .context("Open a new download review.")?;
    let current = view;
    review.check(&input["token"], &current)?;
    ensure!(
        !current["checks"]
            .as_object()
            .unwrap()
            .values()
            .any(|c| c["level"] == "warning"),
        "Addition blocked. Review the file and its source before continuing."
    );
    ensure!(
        !current["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["evidence"]["stage"] == "blocked"),
        "A publisher or release mismatch was detected. Review the source before downloading."
    );
    // Odd names and local file warnings are advice in Download & Store. The
    // owner has to confirm them on their own, not only the whole selection.
    ensure!(
        input["storeOnly"] != true
            || input["warned"] == true
            || !current["files"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["nameRisk"] == true || f["security"]["hold"] == true),
        "Confirm the file warning before downloading."
    );
    if let Some(p) = plan {
        s.arm_locked(p)?
    } else {
        ensure!(
            s.plan.lock().unwrap().is_none(),
            "Cancel the download schedule before starting a separate queue."
        );
        discover::save_and_start(s, &new, || {
            if once {
                s.approved_batch_locked(ids, None)
            } else {
                s.start_locked(ids, false, false, false)
            }
        })?;
    }
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_bound_review() -> Result<()> {
        let value = json!({"ids":["a","b"],"files":[{"url":"https://example.invalid/a","digest":"abc","size":33}],"plan":null});
        let review = || Review {
            created: Instant::now(),
            binding: Review::bind(&value).unwrap(),
            token: "ok".into(),
        };
        let token = json!("ok");
        review().check(&token, &value)?;
        assert!(review().check(&json!("other"), &value).is_err());
        let mut expired = review();
        expired.created -= Duration::from_secs(601);
        assert!(expired.check(&token, &value).is_err());
        for key in ["url", "digest", "size"] {
            let mut changed = value.clone();
            changed["files"][0][key] = json!("different");
            assert!(review().check(&token, &changed).is_err());
        }
        Ok(())
    }
    #[test]
    fn signature_names_are_specific() {
        let mut asset = Asset {
            path: "Tool/a.exe".into(),
            url: "https://github.com/org/tool/releases/download/v1/a.exe".into(),
            method: "sha256".into(),
            digest: "a".repeat(64),
            size: 10,
        };
        let mut reviews = json!([{"kind":"github","token":"abc","options":[{"files":[asset]}],"repo":"org/tool","tag":"v1",
            "continuity":{"stage":"first","version":1},"advisories":[],"signatureListing":1,
            "signatureFiles":["a.exe.sig","a.exe.other.asc","b.exe.asc"]}]);
        let seen = json!([{"kind":"github","repo":"org/tool","inspection":"abc","available":true,"versions":[{"tag":"v1"}]}]);
        let latest = evidence(&reviews, &seen, &asset);
        assert_eq!(latest["companions"], json!(["a.exe.sig"]));
        assert_eq!(latest["reports"], 0);
        let expired = evidence(&reviews, &Value::Null, &asset);
        assert_eq!(expired["current"], false);
        assert!(expired["reports"].is_null() && expired["companions"].is_null());
        reviews[0]["signatureListing"] = Value::Null;
        assert!(evidence(&reviews, &seen, &asset)["companions"].is_null());
        asset.size += 1;
        assert_eq!(evidence(&reviews, &seen, &asset)["stage"], "blocked");
        asset.size -= 1;
        asset.url = asset.url.replace("/v1/", "/v2/");
        assert!(evidence(&reviews, &seen, &asset).is_null());
    }
}
