//! Inventory of separate repairs and explicit, local-only recovery of missing files.
use crate::{
    backup,
    catalog::{self, Asset, Catalog, Marks, plain, stamp},
    engine,
    runtime::{Job, Progress, Shared},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::atomic::Ordering::SeqCst};

const RESERVE: u64 = 5_000_000_000;

pub fn repair_asset(f: &Asset) -> Asset {
    let mut copy = f.clone();
    copy.path = format!("Repairs/{}", f.path);
    copy
}

fn stage(s: &Shared, f: &Asset) -> Result<PathBuf> {
    let (dest, _) = f.paths(&s.root)?;
    let path = dest.with_file_name(format!("{}.vaultcopy", f.filename()));
    plain(&path)?;
    Ok(path)
}
pub fn has_stage(s: &Shared, f: &Asset) -> Result<bool> {
    Ok(stage(s, f)?.try_exists()?)
}

fn copy_info(s: &Shared, f: &Asset, marks: &Marks) -> Result<(&'static str, u64, u64)> {
    let (d, t) = f.paths(&s.root)?;
    let full = d.try_exists()?;
    let part = t.try_exists()?;
    if !full && !part {
        return Ok(("none", 0, 0));
    }
    let meta = fs::metadata(if full { &d } else { &t })?;
    let n = meta.len();
    let ts = stamp(&meta);
    let state = if !meta.is_file() || (full && part) || n > f.size || (full && n != f.size) {
        "conflict"
    } else if part {
        if n == f.size { "pending" } else { "partial" }
    } else {
        match marks.get(&f.path) {
            Some(&(t, true)) if ts == t && ts != 0 => "verified",
            Some(&(t, false)) if ts == t && ts != 0 => "damaged",
            _ => "present",
        }
    };
    Ok((state, n, ts))
}
fn stage_info(s: &Shared, f: &Asset) -> Result<Option<(u64, u64)>> {
    let p = stage(s, f)?;
    if !p.try_exists()? {
        return Ok(None);
    }
    let m = p.metadata()?;
    ensure!(
        m.is_file() && m.len() <= f.size,
        "Unexpected local recovery file."
    );
    Ok(Some((m.len(), stamp(&m))))
}
pub fn inventory(s: &Shared) -> Result<Value> {
    Catalog::ensure_root(&s.root)?;
    let marks = s.db.marks()?;
    let (_, summary, originals) = catalog::inspect(&s.catalog, &s.root, &marks);
    let mut rows = Vec::new();
    for (idx, (f, original)) in s.catalog.files().zip(originals).enumerate() {
        let copy = repair_asset(f);
        let (status, n, _) = copy_info(s, &copy, &marks).unwrap_or(("blocked", 0, 0));
        let staged = stage_info(s, f);
        let blocked = staged.is_err();
        let staged = staged.ok().flatten().map(|x| x.0);
        if !blocked
            && staged.is_none()
            && status == "none"
            && original["state"] != "conflict"
            && original["state"] != "partial"
        {
            continue;
        }
        rows.push(json!({"index":idx,"original":original,"repair":status,"bytes":n,
            "path":copy.path,"staged":staged,"blocked":blocked,"method":f.method,"digest":f.digest}));
    }
    Ok(json!({"rows":rows,"summary":summary,"free":fs2::available_space(&s.root)?}))
}

fn review(s: &Shared, idx: usize) -> Result<Value> {
    Catalog::ensure_root(&s.root)?;
    let f = s.catalog.files().nth(idx).context("Unknown catalog file")?;
    let (dest, partial) = f.paths(&s.root)?;
    ensure!(
        !dest.try_exists()? && !partial.try_exists()?,
        "An original or partial already exists. Neither will be replaced."
    );
    let copy = repair_asset(f);
    let (status, _, ts) = copy_info(s, &copy, &s.db.marks()?)?;
    ensure!(
        status == "verified",
        "Verify this repair copy before restoring it."
    );
    let staged = stage_info(s, f)?;
    let remaining = f.size - staged.map_or(0, |v| v.0);
    let free = fs2::available_space(&s.root)?;
    let key = serde_json::to_vec(&(&s.token, idx, &f.path, &f.digest, ts, staged))?;
    let token = blake3::hash(&key).to_hex().to_string();
    Ok(
        json!({"index":idx,"from":copy.path,"to":f.path,"size":f.size,"needed":remaining,
        "digest":f.digest,"method":f.method,"enough":free>=remaining+RESERVE,"token":token}),
    )
}

fn recover(s: &Shared, idx: usize, token: &str) -> Result<()> {
    plain(&s.root.join("Kit"))?;
    let _lock = engine::open(&s.root.join("Kit/.transfer.lock"), true)?;
    let plan = review(s, idx)?;
    ensure!(
        plan["token"] == token && plan["enough"] == true,
        "Recovery changed. Review the files and space again."
    );
    let f = s.catalog.files().nth(idx).context("Unknown file")?;
    let source = repair_asset(f).paths(&s.root)?.0;
    let mut progress = Progress::new(s, "", f, 1, 1);
    backup::restore_one(&s.root, f, source, |phase, n| {
        let stage = match phase {
            "Copying to backup" => "Restoring locally",
            "Verifying backup" => "Verifying restored file",
            "Finishing backup" => "Finishing recovery",
            _ => phase,
        };
        progress.update(stage, n)
    })?;
    let dest = f.paths(&s.root)?.0;
    s.db.mark(&f.path, stamp(&dest.metadata()?), true)?;
    Ok(())
}
pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    let index = input["index"]
        .as_u64()
        .context("Choose a catalog file")?
        .try_into()?;
    let _gate = s.gate.lock().unwrap();
    if input["action"] == "restoreReview" {
        return review(s, index);
    }
    ensure!(
        input["action"] == "restoreMissing" && !s.preview,
        "Recovery is disabled in preview."
    );
    let plan = review(s, index)?;
    ensure!(
        !s.job.lock().unwrap().active
            && !s.diagnosing.load(SeqCst)
            && s.plan.lock().unwrap().is_none(),
        "Wait for an idle archive without a schedule."
    );
    ensure!(
        input["confirm"] == true && input["token"] == plan["token"],
        "Review this repair copy again."
    );
    ensure!(plan["enough"] == true, "Keep 5 GB free after recovery.");
    let (_, summary, _) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
    ensure!(!summary.blocked, "Another program is using the archive.");
    let token = plan["token"].as_str().unwrap().to_owned();
    s.pause.store(false, SeqCst);
    *s.job.lock().unwrap() = Job {
        active: true,
        verify: true,
        recovery: true,
        phase: "Preparing local recovery".into(),
        ..Default::default()
    };
    let worker = s.clone();
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            recover(&worker, index, &token)
        }))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("Local recovery worker stopped.")));
        let _gate = worker.gate.lock().unwrap();
        let (error, message) = match result {
            Ok(()) => (
                false,
                format!(
                    "Restored and verified {}. The repair copy was kept.",
                    plan["to"].as_str().unwrap()
                ),
            ),
            Err(_) if worker.pause.load(SeqCst) => (
                false,
                "Local recovery paused. Review the saved copy in Recovery to continue.".into(),
            ),
            Err(e) => (
                true,
                format!("Local recovery stopped. {e:#}")
                    .chars()
                    .take(380)
                    .collect(),
            ),
        };
        worker.db.event(&message);
        *worker.job.lock().unwrap() = Job {
            message,
            error,
            ..Default::default()
        };
    });
    Ok(json!({"ok":true}))
}
