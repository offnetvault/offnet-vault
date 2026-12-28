//! Inventory and evidence for local backups. Never infer a backup from a
//! storage assignment, a file length or a successful job on a different drive.
use super::*;
use crate::{
    addition_checks::Inspections, catalog::Item, discover, downloads, locations, verification,
};

pub(super) fn additions(s: &Shared) -> Result<Vec<(Item, Value)>> {
    let layout = downloads::Layout::read(s)?;
    let checks = Inspections::read(s)?;
    let marks = s.db.marks()?;
    let mut result = Vec::new();
    for it in discover::queue(s)? {
        let status = discover::extra_status(s, &it, &marks)
            .map(|r| r.0)
            .unwrap_or("conflict");
        let check = checks.check(s, &it, status)?;
        let state = match status {
            "disconnected" => "disconnected",
            "partial" => "partial",
            "queued" => "missing",
            "conflict" => "conflict",
            _ if check["level"] == "warning" => "blocked",
            _ if layout.held(&it.id) || layout.paused.contains(&it.id) => "held",
            "verified" => "verified",
            _ => "unchecked",
        };
        let row = json!({"index":it.id,"id":it.id,"name":it.name,"role":it.role,"state":state,
            "location":check["location"],"size":it.files.iter().map(|f|f.size).sum::<u64>(),
            "files":it.files,"path":it.files[0].path});
        result.push((it, row));
    }
    Ok(result)
}
pub(super) fn include(s: &Shared, spec: &Selection, list: &mut Vec<Entry>) -> Result<Vec<Item>> {
    if spec.additions.is_empty() {
        return Ok(vec![]);
    }
    let mut rows = additions(s)?;
    let mut saved = Vec::new();
    for id in &spec.additions {
        let i = rows
            .iter()
            .position(|(it, _)| &it.id == id)
            .context("Unknown addition. Refresh the backup list.")?;
        let (it, row) = rows.swap_remove(i);
        ensure!(
            row["state"] == "verified",
            "An addition is unavailable or needs attention. Refresh the backup list."
        );
        let root = locations::root(s, id)?;
        for f in &it.files {
            let (path, _) = f.paths(&root)?;
            list.push(Entry {
                asset: f.clone(),
                source: Payload::File(path),
            });
        }
        saved.push(it);
    }
    Ok(saved)
}

// A matching receipt is evidence of a past read, never a fresh check.
// Use the actual file ID (includes volume) in addition to the reviewed drive.
fn key(serial: u32, f: &Asset) -> String {
    format!("backup-check-v1-{serial}-{}", digest(f.path.as_bytes()))
}
fn fingerprint(file: &fs::File, f: &Asset) -> Result<Option<Value>> {
    let m = file.metadata()?;
    let stamp = catalog::stamp(&m);
    if stamp == 0 || m.len() != f.size {
        return Ok(None);
    }
    Ok(verification::file_id(file).map(|id| json!([id, stamp, m.len(), f.method, f.digest])))
}
pub(super) fn forget(s: &Shared, serial: u32, f: &Asset) -> Result<()> {
    s.db.put(&key(serial, f), "null")
}
pub(super) fn remember(s: &Shared, serial: u32, f: &Asset, handle: &fs::File) -> Result<()> {
    if let Some(value) = fingerprint(handle, f)? {
        s.db.put(
            &key(serial, f),
            &json!({"checked":now(),"file":value}).to_string(),
        )?;
    }
    Ok(())
}
pub(super) fn prior(s: &Shared, serial: u32, root: &Path, f: &Asset) -> Result<Option<u64>> {
    let Some(data) = s.db.get(&key(serial, f))? else {
        return Ok(None);
    };
    let value: Value = serde_json::from_str(&data)?;
    let Some(at) = value["checked"].as_u64() else {
        return Ok(None);
    };
    let (path, _) = paths(f, root)?;
    let file = engine::open(&path, false)?;
    Ok(fingerprint(&file, f)?
        .filter(|fp| fp == &value["file"])
        .map(|_| at))
}

pub(super) fn evidence(entries: &[Entry], root: &Path) -> Result<String> {
    let mut hash = blake3::Hasher::new();
    for e in entries {
        let (dest, tmp) = paths(&e.asset, root)?;
        let src = match &e.source {
            Payload::File(p) => Some(p),
            Payload::Bytes(_) => None,
        };
        for p in src.into_iter().chain([&dest, &tmp]) {
            let meta = if p.try_exists()? && p.is_file() {
                let handle = engine::open(p, false)?;
                let m = handle.metadata()?;
                Some((verification::file_id(&handle), m.len(), catalog::stamp(&m)))
            } else {
                None
            };
            hash.update(&serde_json::to_vec(&(p, meta))?);
        }
    }
    Ok(hash.finalize().to_hex().to_string())
}
