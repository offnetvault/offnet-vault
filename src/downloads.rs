//! Local download organization. Entries reference stable catalog or addition IDs.
//! Never edit manifests, consent records, or partial files from these actions.
//! Only cancel() deletes files, and only what one unfinished download saved.
use crate::{
    catalog::{Catalog, Item, plain, stamp},
    discover,
    locations::Registry,
    runtime::Shared,
};
use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    path::Path,
};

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

// Opens only while no other program has the file open, so a cancelled download
// is not left half deleted.
fn unused(path: &Path) -> Result<File> {
    plain(path)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let busy = || anyhow!("Another program is using {name}. Close that program and try again.");
    let file = options.open(path).map_err(|e| {
        if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
            busy()
        } else {
            anyhow!(e).context(format!("Could not open {name}"))
        }
    })?;
    #[cfg(not(windows))]
    crate::engine::hold(&file, true).map_err(|_| busy())?;
    Ok(file)
}

// Give up one unfinished download: delete what it saved and take it off the
// list. The owner has just confirmed this exact amount. Complete titles,
// conflicts and running downloads are refused.
pub fn cancel(s: &Shared, input: &Value) -> Result<Value> {
    let _guard = s.gate.lock().unwrap();
    ensure!(
        !s.preview && !s.temporary && input["approved"] == true,
        "Confirm this in the regular app."
    );
    Catalog::ensure_root(&s.root)?;
    let id = input["id"].as_str().context("Missing item")?;
    let extras = discover::queue(s)?;
    let item = match extras.iter().find(|x| x.id == id) {
        Some(item) => item,
        None => s.catalog.item(id)?,
    };
    let listed = |ids: &[String]| ids.iter().any(|k| k == id);
    ensure!(
        !s.plan
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|p| listed(&p.ids)),
        "This title is part of your download schedule. Cancel the schedule first."
    );
    let active = {
        let job = s.job.lock().unwrap();
        let other = job.verify || job.backup || job.recovery || job.restore_set || job.local_copy;
        let paused = listed(&job.deferred);
        ensure!(
            !job.active || !other && (paused || !listed(&job.ids)),
            "Pause the running job first, then cancel this download."
        );
        ensure!(
            !job.active || job.current != id,
            "This download is still pausing. Try again in a moment."
        );
        job.active
    };
    // A running job of this app already holds the lock.
    plain(&s.root.join("Kit"))?;
    let _lock = (!active)
        .then(|| crate::engine::open(&s.root.join("Kit/.transfer.lock"), true))
        .transpose()?;
    let places = Registry::read(s)?;
    let _folder = places.locks(&[id.to_owned()])?;
    let root = places.for_item(s, id)?;
    let marks = s.db.marks()?;
    let (mut bytes, mut finished, mut saved) = (0, 0, Vec::new());
    for f in &item.files {
        let (dest, part) = f.paths(&root)?;
        let done = dest.try_exists()?;
        let started = part.try_exists()?;
        if !done && !started {
            continue;
        }
        let path = if done { dest } else { part };
        let m = unused(&path)?.metadata()?;
        ensure!(
            m.is_file()
                && done != started
                && (m.len() == f.size || started && m.len() < f.size)
                && marks
                    .get(&f.path)
                    .is_none_or(|&(time, ok)| ok || time != stamp(&m)),
            "A file here does not match this download. Nothing was deleted. Review it first."
        );
        bytes += m.len();
        finished += usize::from(done);
        saved.push((f.path.as_str(), path));
    }
    ensure!(
        finished < item.files.len(),
        "This download is complete. Nothing was deleted."
    );
    ensure!(
        input["bytes"] == bytes && input["finished"] == finished,
        "This download changed. Open it again to see what would be deleted."
    );
    let mut gone = Vec::new();
    let result = saved.iter().try_for_each(|(name, path)| -> Result<()> {
        fs::remove_file(path).with_context(|| format!("Could not delete {}", path.display()))?;
        gone.push(*name);
        // Folders of this title go once they are empty. The ones all titles share stay.
        for folder in path.ancestors().skip(1) {
            if folder.parent().is_none_or(|up| up == root) || fs::remove_dir(folder).is_err() {
                break;
            }
        }
        Ok(())
    });
    // Also forget their checks. A deleted file is not a missing one.
    s.db.forget_files(&gone)?;
    result?;
    s.db.cancel_download(id, active)?;
    let mut view = Layout::read(s)?;
    for list in [&mut view.paused, &mut view.later, &mut view.hidden] {
        list.retain(|k| k != id);
    }
    if item.group == "extras" {
        view.hidden.push(id.into());
    }
    view.revision += 1;
    s.db.put("download-layout", &serde_json::to_string(&view)?)?;
    let mut job = s.job.lock().unwrap();
    if !job.active && listed(&job.ids) {
        job.message.clear();
        job.error = false;
    }
    s.db.event(&format!(
        "Download cancelled for {}. {bytes} bytes deleted.",
        item.name
    ));
    Ok(json!({"layout":view,"bytes":bytes}))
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
