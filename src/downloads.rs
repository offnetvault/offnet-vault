//! Local download organization. Entries reference stable catalog or addition IDs.
//! Never edit manifests, consent records, or partial files from these actions.
use crate::{catalog::Item, discover, runtime::Shared};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Layout {
    pub order: Vec<String>,
    pub later: Vec<String>,
    #[serde(default)]
    pub paused: Vec<String>,
    pub hidden: Vec<String>,
    pub(crate) revision: u64,
}

impl Layout {
    pub fn read(s: &Shared) -> Result<Self> {
        Ok(s.db
            .get("download-layout")?
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }
    pub fn held(&self, id: &str) -> bool {
        self.later.iter().chain(&self.hidden).any(|v| v == id)
    }
}
pub fn update(s: &Shared, input: &Value) -> Result<Value> {
    let _guard = s.gate.lock().unwrap();
    ensure!(!s.preview, "Use the regular app to change the queue.");
    let mut view = Layout::read(s)?;
    ensure!(
        input["revision"].as_u64() == Some(view.revision),
        "The queue changed. Refresh before editing it."
    );
    let id = input["id"].as_str().context("Missing item")?;
    let extras = discover::queue(s)?;
    let added = extras.iter().any(|x| x.id == id);
    ensure!(added || s.catalog.item(id).is_ok(), "Item not found.");
    let mut job = s.job.lock().unwrap();
    let active = job.active && job.ids.iter().any(|k| k == id);
    let op = input["op"].as_str().unwrap_or_default();
    ensure!(
        !active
            || (matches!(op, "later" | "pause")
                && added
                && !job.verify
                && !job.backup
                && !job.recovery
                && input["seq"].as_i64() == Some(job.seq)),
        "This item is in use. Refresh the queue."
    );
    match op {
        "move" => {
            let before = input["before"].as_str().context("Missing position")?;
            ensure!(
                added
                    && !job.active
                    && id != before
                    && (before.is_empty() || extras.iter().any(|x| x.id == before))
            );
            view.order
                .retain(|k| k != id && extras.iter().any(|x| x.id == *k));
            for x in &extras {
                if x.id != id && !view.order.contains(&x.id) {
                    view.order.push(x.id.clone());
                }
            }
            let pos = view
                .order
                .iter()
                .position(|k| k == before)
                .unwrap_or(view.order.len());
            view.order.insert(pos, id.to_string());
        }
        "later" | "hide" | "restore" | "pause" => {
            ensure!(
                op != "pause" || (active && added),
                "This transfer has finished. Refresh the queue."
            );
            view.paused.retain(|k| k != id);
            if op == "pause" {
                view.paused.push(id.into());
            }
            ensure!(
                added || op != "hide",
                "Originals always remain on the checklist."
            );
            view.later.retain(|k| k != id);
            view.hidden.retain(|k| k != id);
            if op == "later" {
                view.later.push(id.to_string());
            }
            if op == "hide" {
                view.hidden.push(id.to_string());
            }
        }
        _ => anyhow::bail!("Unknown queue action"),
    }
    view.revision += 1;
    s.db.put("download-layout", &serde_json::to_string(&view)?)?;
    if active && !job.deferred.iter().any(|k| k == id) {
        job.deferred.push(id.into());
    }
    Ok(json!(view))
}

// Classify saved reports without probing a host or exposing raw request URLs.
// These labels only affect display, never the engine's retry or approval rules.
fn transfer_reason(note: &str) -> &'static str {
    let text = note.to_ascii_lowercase();
    let has = |s: &str| text.contains(s);
    if has("checksum mismatch") {
        "integrity"
    } else if has("low disk") {
        "space"
    } else if has("timed out") || has("deadline has elapsed") || has("operation timeout") {
        "timeout"
    } else if has("404 not found") || has("responded with 410 ") {
        "missing"
    } else if has("429 too many") {
        "limit"
    } else if has("responded with 5") {
        "server"
    } else if has("responded with 4") {
        "refused"
    } else if has("dns error")
        || has("failed to lookup address")
        || has("name resolution")
        || has("os error 11001")
    {
        "dns"
    } else if has("tcp connect error")
        || has("connection reset")
        || has("connection refused")
        || has("network is unreachable")
        || has("network is down")
        || has("error trying to connect")
        || has("os error 10051")
        || has("os error 10065")
    {
        "connection"
    } else {
        "other"
    }
}

#[test]
fn saved_transfer_reasons_do_not_guess_connectivity() {
    for (msg, label) in [
        (
            "error sending request: dns error: failed to lookup address",
            "dns",
        ),
        (
            "tcp connect error: A socket operation failed (os error 10051)",
            "connection",
        ),
        (
            "Connection timed out. Saved bytes kept. tcp connect error",
            "timeout",
        ),
        ("source responded with 503 Service Unavailable", "server"),
        ("source responded with 403 Forbidden", "refused"),
        ("source responded with 404 Not Found", "missing"),
        ("source responded with 429 Too Many Requests", "limit"),
        ("Low disk space", "space"),
        ("checksum mismatch", "integrity"),
        ("unrecognized certificate", "other"),
    ] {
        assert_eq!(transfer_reason(msg), label);
    }
}

// Identify the last attempted download of each file. A scan cannot turn a
// previous 404 into a successful transfer. Completed items are filtered by disk state.
pub fn issues(s: &Shared) -> Result<Value> {
    s.db.search_db(|db|{
        let mut q=db.prepare("SELECT item,path,queue_files.state,queue_files.seq,note,retries FROM queue_files JOIN transfers USING(seq) WHERE transfers.kind IN ('fetch','schedule') ORDER BY queue_files.seq DESC,pos")?;
        let mut seen=HashSet::<String>::new();
        let mut issues=BTreeMap::new();
        let mut rows=q.query([])?;
        while let Some(row)=rows.next()?{
            let path:String=row.get(1)?;
            if !seen.insert(path){continue;}
            let state:String=row.get(2)?;
            if matches!(state.as_str(),"unavailable"|"stopped"|"damaged"){
                let item:String=row.get(0)?;
                let note:String=row.get(4)?;
                let reason = transfer_reason(&note);
                issues.entry(item).or_insert(json!({"seq":row.get::<_,i64>(3)?,"state":state,"reason":reason,"retries":row.get::<_,u64>(5)?}));
            }
        }
        Ok(json!(issues))
    })
}

// Bind a one-batch grant to exact files and order, even on power recovery.
// General discovery stays off when a user approves from Restricted mode.
pub fn scope(ids: &[String], extras: &[Item]) -> Result<String> {
    let selected: Vec<_> = ids
        .iter()
        .map(|id| {
            extras
                .iter()
                .find(|x| x.id == *id && x.group == "extras")
                .context("Choose only reviewed additions.")
        })
        .collect::<Result<_>>()?;
    Ok(blake3::hash(&serde_json::to_vec(&selected)?)
        .to_hex()
        .to_string())
}

#[derive(Debug)]
pub struct Deferred;
impl std::fmt::Display for Deferred {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Saved for later")
    }
}
impl std::error::Error for Deferred {}
pub fn check_item(job: &crate::runtime::Job) -> Result<()> {
    if !job.deferred.is_empty() && job.deferred.contains(&job.current) {
        return Err(Deferred.into());
    }
    Ok(())
}
