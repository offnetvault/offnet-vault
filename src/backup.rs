//! Reviewed, additive copies. Backup history is independent from the network queue.
use crate::{
    catalog::{self, Asset, Catalog, plain},
    engine,
    portable::PROGRAM,
    runtime::{Job, Progress, Shared},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering::SeqCst,
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "backup_inventory.rs"]
mod inventory;
#[path = "restore_preview.rs"]
pub(crate) mod restore;

pub struct Review {
    token: String,
    hash: Value,
    created: std::time::Instant,
}

const RESERVE: u64 = 256 * 1024 * 1024;
const DEST: &str = "OffNetVault-Backup";
// Backups made while the app was called Offline Vault keep their folder.
const OLD_DEST: &str = "OfflineVault-Backup";
fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Selection {
    drive: String,
    indices: Vec<usize>,
    #[serde(default)]
    additions: Vec<String>,
    #[serde(default)]
    incremental: bool,
    reader: bool,
}
#[derive(Clone)]
struct Volume {
    base: PathBuf,
    serial: u32,
    label: String,
    format: String,
}

impl Volume {
    fn root(&self) -> PathBuf {
        let there = |name: &str| fs::symlink_metadata(self.base.join(name)).is_ok();
        let old = there(OLD_DEST) && !there(DEST);
        self.base.join(if old { OLD_DEST } else { DEST })
    }
}
// Libraries and download folders stay out of the backup folder. Expects a
// path in lower case.
pub(crate) fn inside_backup(path: &Path) -> bool {
    path.components().any(|part| {
        [DEST, OLD_DEST]
            .iter()
            .any(|name| part.as_os_str() == name.to_lowercase().as_str())
    })
}

// The pages name a drive by its letter on Windows and by its folder on Linux.
fn chosen(drive: &str) -> Result<String> {
    #[cfg(windows)]
    ensure!(
        drive.len() == 1 && drive.as_bytes()[0].is_ascii_uppercase(),
        "Choose a local drive letter."
    );
    #[cfg(not(windows))]
    ensure!(
        drives().iter().any(|d| d == drive),
        "Choose a connected local drive."
    );
    Ok(drive.to_owned())
}
pub(crate) fn drive_path(drive: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("{drive}:\\"))
    } else {
        PathBuf::from(drive)
    }
}
#[cfg(windows)]
fn wide_drive(c: char) -> [u16; 4] {
    [c as u16, 58, 92, 0]
}
#[cfg(windows)]
pub(crate) fn drives() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // SAFETY: drive names are fixed, NUL-terminated UTF-16 strings.
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .filter(|&c| {
            mask & (1 << (c as u8 - b'A')) != 0
                && matches!(unsafe { GetDriveTypeW(wide_drive(c).as_ptr()) }, 2 | 3)
        })
        .map(String::from)
        .collect()
}
#[cfg(not(windows))]
pub(crate) fn drives() -> Vec<String> {
    crate::mounts::list()
        .into_iter()
        .filter_map(|drive| drive.path.into_os_string().into_string().ok())
        .collect()
}
#[cfg(windows)]
fn volume(drive: &str) -> Result<Volume> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
    ensure!(
        drives().iter().any(|d| d == drive),
        "Choose a connected local or removable drive."
    );
    let c = drive.chars().next().context("Choose a drive.")?;
    let mut label = [0u16; 261];
    let mut format = [0u16; 64];
    let mut serial = 0;
    // SAFETY: lengths count UTF-16 code units. Unused outputs are null.
    let ok = unsafe {
        GetVolumeInformationW(
            wide_drive(c).as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            format.as_mut_ptr(),
            format.len() as u32,
        )
    };
    ensure!(ok != 0, "Drive unavailable or locked.");
    let decode = |s: &[u16]| {
        String::from_utf16_lossy(&s[..s.iter().position(|&x| x == 0).unwrap_or(s.len())])
    };
    Ok(Volume {
        base: drive_path(drive),
        serial,
        label: decode(&label),
        format: decode(&format),
    })
}
#[cfg(not(windows))]
fn volume(drive: &str) -> Result<Volume> {
    let found = crate::mounts::list()
        .into_iter()
        .find(|d| d.path == Path::new(drive))
        .context("Choose a connected local or removable drive.")?;
    Ok(Volume {
        base: found.path,
        serial: found.number,
        label: found.label,
        format: found.format.into(),
    })
}
#[cfg(windows)]
pub(crate) fn source_drive(s: &Shared) -> Result<String> {
    let path = s.root.to_string_lossy();
    ensure!(
        path.as_bytes().get(1) == Some(&b':'),
        "Backup requires a local source drive."
    );
    chosen(&path.get(..1).unwrap_or("").to_ascii_uppercase())
}
#[cfg(not(windows))]
pub(crate) fn source_drive(s: &Shared) -> Result<String> {
    let number = crate::mounts::number_of(&s.root);
    crate::mounts::list()
        .into_iter()
        .find(|d| Some(d.number) == number)
        .and_then(|d| d.path.into_os_string().into_string().ok())
        .context("Backup requires a local source drive.")
}
fn destination(s: &Shared, spec: &Selection) -> Result<Volume> {
    let original = volume(&source_drive(s)?)?;
    let v = volume(&chosen(&spec.drive)?)?;
    ensure!(
        original.serial != v.serial && v.serial != 0,
        "Choose a different identifiable volume from the source."
    );
    #[cfg(windows)]
    ensure!(
        matches!(
            v.format.to_ascii_uppercase().as_str(),
            "NTFS" | "EXFAT" | "REFS"
        ),
        "Use NTFS, exFAT or ReFS for large archive files."
    );
    #[cfg(not(windows))]
    ensure!(
        !matches!(v.format.as_str(), "FAT32" | "unknown"),
        "This drive cannot hold files over 4 GB. Use one with exFAT, NTFS or ext4."
    );
    Ok(v)
}

enum Payload {
    File(PathBuf),
    Bytes(Vec<u8>),
}
struct Entry {
    asset: Asset,
    source: Payload,
}
fn metadata_file(path: String, bytes: Vec<u8>) -> Entry {
    Entry {
        asset: Asset {
            path,
            size: bytes.len() as u64,
            digest: digest(&bytes),
            method: "sha256".into(),
            url: String::new(),
        },
        source: Payload::Bytes(bytes),
    }
}
fn portable(list: &mut Vec<Entry>) -> Result<String> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("Program directory missing")?;
    reader_files(list, &exe, dir)
}
fn reader_files(list: &mut Vec<Entry>, exe: &Path, dir: &Path) -> Result<String> {
    let binary = fs::read(exe)?;
    let build = format!(
        "Reader-{}-{}",
        env!("CARGO_PKG_VERSION"),
        &digest(&binary)[..12]
    );
    let mut data = Vec::new();
    // The Linux program holds the whole reader. Windows has files beside it.
    let parts = if cfg!(windows) {
        include_str!("../native/runtime.sha256")
    } else {
        ""
    };
    for line in parts.lines() {
        let (hash, name) = line.split_once(' ').context("Invalid runtime list")?;
        let file = dir.join(name);
        plain(&file)?;
        let bytes = fs::read(&file).with_context(|| format!("Missing reader dependency {name}"))?;
        ensure!(
            digest(&bytes).eq_ignore_ascii_case(hash),
            "Reader dependency failed verification: {name}"
        );
        data.push((name, bytes));
    }
    data.push((
        "COPYING",
        include_bytes!("../native/libzim/COPYING").to_vec(),
    ));
    data.push((
        "RUNTIME.txt",
        if cfg!(windows) {
            include_bytes!("../native/RUNTIME.txt").to_vec()
        } else {
            include_bytes!("../native/RUNTIME-LINUX.txt").to_vec()
        },
    ));
    data.push((
        "THIRD-PARTY-NOTICES.txt",
        include_bytes!("../assets/THIRD-PARTY-NOTICES.txt").to_vec(),
    ));
    let sums = if cfg!(windows) {
        format!("{} {PROGRAM}\r\n{parts}", digest(&binary))
    } else {
        format!("{}  {PROGRAM}\n", digest(&binary))
    };
    data.push(("SHA256SUMS.txt", sums.into_bytes()));
    data.push((PROGRAM, binary));
    if cfg!(windows) {
        data.push(("Open temporary.cmd",b"@echo off\r\nsetlocal\r\necho Temporary Vault settings on this PC. Use http://127.0.0.1:8749/ and stop the service with Ctrl+C.\r\n\"%~dp0OffNetVault.exe\" --root \"%~dp0..\" --preview --temporary --port 8749\r\nif errorlevel 1 pause\r\n".to_vec()));
        data.push(("Read offline.cmd",b"@echo off\r\nsetlocal\r\necho Visit http://127.0.0.1:8748/ on this computer. Press Ctrl+C here to stop.\r\n\"%~dp0OffNetVault.exe\" --root \"%~dp0..\" --preview --port 8748\r\nif errorlevel 1 pause\r\n".to_vec()));
    } else {
        data.push(("Open temporary.sh",b"#!/bin/sh\n# Start with: sh \"Open temporary.sh\"\necho \"Temporary Vault settings on this PC. Use http://127.0.0.1:8749/ and stop the service with Ctrl+C.\"\ncd \"$(dirname \"$0\")\" && exec ./OffNetVault --root \"$PWD/..\" --preview --temporary --port 8749\n".to_vec()));
        data.push(("Read offline.sh",b"#!/bin/sh\n# Start with: sh \"Read offline.sh\"\necho \"Visit http://127.0.0.1:8748/ on this computer. Press Ctrl+C here to stop.\"\ncd \"$(dirname \"$0\")\" && exec ./OffNetVault --root \"$PWD/..\" --preview --port 8748\n".to_vec()));
    }
    for (name, blob) in data {
        list.push(metadata_file(format!("{build}/{name}"), blob))
    }
    Ok(build)
}
fn selected(s: &Shared, spec: &Selection) -> Result<(Vec<Entry>, String)> {
    Catalog::ensure_root(&s.root)?;
    ensure!(
        (!spec.indices.is_empty() || !spec.additions.is_empty())
            && spec.additions.windows(2).all(|p| p[0] < p[1])
            && spec.indices.len() <= 325
            && spec.indices.windows(2).all(|p| p[0] < p[1]),
        "Choose distinct catalog files in order."
    );
    let (_, totals, rows) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
    ensure!(
        !totals.blocked,
        "The source drive is busy with another transfer."
    );
    let all = s.catalog.files().collect::<Vec<_>>();
    let mut list = vec![metadata_file(
        "Kit/catalog.json".into(),
        include_bytes!("../assets/catalog.json").to_vec(),
    )];
    let mut files = Vec::new();
    for &i in &spec.indices {
        let asset = *all.get(i).context("Invalid catalog selection")?;
        ensure!(
            matches!(rows[i]["state"].as_str(), Some("verified" | "present")),
            "{} is missing, incomplete or conflicted.",
            asset.path
        );
        let (path, _) = asset.paths(&s.root)?;
        files.push(json!({"index":i,"path":asset.path,"bytes":asset.size,"method":asset.method,"digest":asset.digest}));
        list.push(Entry {
            asset: asset.clone(),
            source: Payload::File(path),
        });
    }
    let extras = inventory::include(s, spec, &mut list)?;
    let reader = if spec.reader {
        portable(&mut list)?
    } else {
        String::new()
    };
    let mut manifest = json!({"catalog":catalog::ID,"reader":reader,"files":files});
    if !extras.is_empty() {
        manifest["additions"] = json!(extras);
    }
    let data = serde_json::to_vec_pretty(&manifest)?;
    let name = format!("Kit/Sets/{}.json", digest(&data));
    list.push(metadata_file(name, data));
    Ok((list, reader))
}

fn check_folder(root: &Path) -> Result<()> {
    plain(root)?;
    if !root.try_exists()? {
        return Ok(());
    }
    ensure!(root.is_dir(), "Backup folder is unavailable.");
    let kit = root.join("Kit");
    plain(&kit)?;
    let index = kit.join("catalog.json");
    plain(&index)?;
    if index.try_exists()? {
        return Catalog::ensure_root(root);
    }
    // After an interruption only an unfinished index or empty directories may exist.
    for file in fs::read_dir(root)? {
        ensure!(
            file?.file_name() == "Kit",
            "This folder is already in use. No files were changed."
        )
    }
    if kit.try_exists()? {
        for f in fs::read_dir(&kit)? {
            ensure!(
                f?.file_name() == "catalog.json.vaultcopy",
                "Unrecognized backup folder."
            )
        }
    }
    Ok(())
}
fn paths(asset: &Asset, root: &Path) -> Result<(PathBuf, PathBuf)> {
    let (path, legacy) = asset.paths(root)?;
    ensure!(
        !legacy.try_exists()?,
        "An archive download exists at the destination for {}",
        asset.path
    );
    let tmp = path.with_file_name(format!("{}.vaultcopy", asset.filename()));
    plain(&tmp)?;
    Ok((path, tmp))
}
fn classify(root: &Path, f: &Asset) -> Result<(&'static str, u64)> {
    let (dest, tmp) = paths(f, root)?;
    if dest.try_exists()? {
        let m = dest.metadata()?;
        return Ok(if m.is_file() && m.len() == f.size && !tmp.try_exists()? {
            ("recheck", 0)
        } else {
            ("conflict", 0)
        });
    }
    if tmp.try_exists()? {
        let m = tmp.metadata()?;
        return Ok(if m.is_file() && m.len() <= f.size {
            ("resume", f.size - m.len())
        } else {
            ("conflict", 0)
        });
    }
    Ok(("copy", f.size))
}
struct Plan {
    selection: Selection,
    volume: Volume,
    root: PathBuf,
    entries: Vec<Entry>,
    view: Value,
}
fn review(
    s: &Shared,
    spec: Selection,
    v: Volume,
    entries: Vec<Entry>,
    reader: String,
) -> Result<Plan> {
    let reg = crate::locations::Registry::read(s)?;
    for id in &spec.additions {
        let path = reg.for_item(s, id)?;
        ensure!(
            crate::locations::volume(&path)? != v.serial.to_string(),
            "Select a different drive from the additions being copied."
        );
    }
    let root = v.root();
    check_folder(&root)?;
    let mut rows = Vec::new();
    let mut known = 0u64;
    let mut skipped = 0u64;
    let mut content = 0u64;
    let mut known_content = 0u64;
    let (mut total, mut write, mut conflicts) = (0u64, 0u64, 0);
    for e in &entries {
        let f = &e.asset;
        let (mut state, need) = classify(&root, f)?;
        let at = if state == "recheck" {
            inventory::prior(s, v.serial, &root, f)?
        } else {
            None
        };
        let payload = matches!(e.source, Payload::File(_));
        if payload {
            content += 1
        }
        if at.is_some() {
            known += 1;
            if payload {
                known_content += 1
            }
            if spec.incremental {
                state = "unchanged";
                skipped += f.size
            }
        }
        total += f.size;
        write += need;
        if state == "conflict" {
            conflicts += 1
        }
        rows.push(json!({"path":f.path,"size":f.size,"state":state,"checked":at,"payload":payload,"needed":need,"hash":f.digest,"method":f.method}));
    }
    let free = fs2::available_space(&v.base)?;
    let snapshot = inventory::evidence(&entries, &root)?;
    let token = reg.scope(
        &spec.additions,
        digest(&serde_json::to_vec(&(
            &spec, v.serial, &v.label, &v.format, &rows, snapshot,
        ))?),
    )?;
    let view = json!({"known":known,"content":content,"knownContent":known_content,"skipped":skipped,"path":root,"label":v.label,"format":v.format,"total":total,"needed":write,"free":free,"reserve":RESERVE,"conflicts":conflicts,"enough":free>=write+RESERVE,"files":rows,"reader":reader,"token":token});
    Ok(Plan {
        selection: spec,
        volume: v,
        root,
        entries,
        view,
    })
}

// No replace flag. Even a file that appears after review must survive the final rename.
#[cfg(windows)]
pub(crate) fn publish(tmp: &Path, dest: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let a = wide(tmp);
    let b = wide(dest);
    // SAFETY: both path buffers remain live through the call and have trailing NULs.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
#[cfg(not(windows))]
pub(crate) fn publish(tmp: &Path, dest: &Path) -> Result<()> {
    use rustix::{
        fs::{CWD, RenameFlags, renameat_with},
        io::Errno,
    };
    match renameat_with(CWD, tmp, CWD, dest, RenameFlags::NOREPLACE) {
        Ok(()) => {}
        // Some drives cannot do this in one step. A second name for the same
        // file never replaces anything either.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            fs::hard_link(tmp, dest)
                .context("This drive cannot finish a file safely. Nothing was replaced.")?;
            fs::remove_file(tmp)?;
        }
        Err(e) => return Err(std::io::Error::from(e).into()),
    }
    // The new name should also survive a power cut.
    if let Some(folder) = dest.parent() {
        let _ = fs::File::open(folder).and_then(|f| f.sync_all());
    }
    Ok(())
}
#[cfg(test)]
fn copy_one(
    root: &Path,
    e: &Entry,
    update: impl FnMut(&str, u64) -> Result<()>,
) -> Result<fs::File> {
    copy_checked(root, e, false, update)
}
pub(crate) fn restore_one(
    root: &Path,
    f: &Asset,
    source: PathBuf,
    update: impl FnMut(&str, u64) -> Result<()>,
) -> Result<()> {
    let entry = Entry {
        asset: f.clone(),
        source: Payload::File(source),
    };
    copy_checked(root, &entry, true, update).map(drop)
}
// Shared bounded copy loop for backups, recovery and reviewed relocations.
// Compare every saved byte before appending. Verification is the caller's job.
pub(crate) fn append_checked(
    source: &mut dyn Read,
    out: &mut fs::File,
    parent: &Path,
    prefix: u64,
    size: u64,
    reserve: u64,
    mut update: impl FnMut(&str, u64) -> Result<()>,
) -> Result<()> {
    ensure!(
        prefix <= size && out.metadata()?.len() == prefix,
        "Copy length changed."
    );
    out.rewind()?;
    let mut buf = vec![0; 4 * 1024 * 1024];
    let mut n = 0;
    if prefix > 0 {
        let mut saved = vec![0; buf.len()];
        while n < prefix {
            update("Checking saved copy", n)?;
            let len = (prefix - n).min(buf.len() as u64) as usize;
            source.read_exact(&mut buf[..len])?;
            out.read_exact(&mut saved[..len])?;
            ensure!(
                buf[..len] == saved[..len],
                "The saved prefix differs from the source. Both files were kept."
            );
            n += len as u64;
        }
    }
    out.seek(SeekFrom::Start(prefix))?;
    while n < size {
        update("Copying", n)?;
        if (n - prefix).is_multiple_of(128 * 1024 * 1024) {
            ensure!(
                fs2::available_space(parent)? > reserve,
                "Low space. Copy paused safely."
            );
            if n > prefix {
                out.sync_data()?;
            }
        }
        let len = (size - n).min(buf.len() as u64) as usize;
        source.read_exact(&mut buf[..len])?;
        out.write_all(&buf[..len])?;
        n += len as u64;
    }
    out.sync_all()?;
    Ok(())
}
fn copy_checked(
    root: &Path,
    e: &Entry,
    restore: bool,
    mut update: impl FnMut(&str, u64) -> Result<()>,
) -> Result<fs::File> {
    let f = &e.asset;
    let (dest, tmp) = paths(f, root)?;
    let (state, remaining) = classify(root, f)?;
    ensure!(
        state != "conflict",
        "Destination conflict. Existing files were kept."
    );
    if state == "recheck" {
        ensure!(
            !restore,
            "An original appeared during recovery. File preserved."
        );
        let mut existing = engine::open(&dest, false)?;
        ensure!(
            engine::checksum(&mut existing, f, |n| update("Checking backup", n))?,
            "Existing backup checksum failed. File preserved."
        );
        return Ok(existing);
    }
    let mut source: Box<dyn Read + '_> = match &e.source {
        Payload::File(p) => {
            let file = engine::open(p, false)?;
            ensure!(
                file.metadata()?.len() == f.size,
                "Source changed since review."
            );
            Box::new(file)
        }
        Payload::Bytes(data) => Box::new(data.as_slice()),
    };
    let parent = dest.parent().context("Missing parent")?;
    fs::create_dir_all(parent)?;
    paths(f, root)?;
    ensure!(!dest.try_exists()?, "Destination appeared after review.");
    let mut out = engine::open(&tmp, true)?;
    let prefix = f.size - remaining;
    ensure!(
        out.metadata()?.len() == prefix,
        "Temporary copy changed since review."
    );
    append_checked(
        source.as_mut(),
        &mut out,
        parent,
        prefix,
        f.size,
        RESERVE,
        |phase, n| {
            update(
                if phase == "Copying" {
                    "Copying to backup"
                } else {
                    phase
                },
                n,
            )
        },
    )?;
    drop(out);
    let mut verified = crate::locations::read_stage(&tmp)?;
    ensure!(
        verified.metadata()?.len() == f.size,
        "Saved length changed."
    );
    ensure!(
        engine::checksum(&mut verified, f, |n| update("Verifying backup", n))?,
        "Checksum failed. Temporary copy preserved without publishing."
    );
    update("Finishing backup", f.size)?;
    // Only the reader copy holds programs. Some drives decide this themselves.
    #[cfg(not(windows))]
    if f.path.starts_with("Reader-") && (f.path.ends_with(PROGRAM) || f.path.ends_with(".sh")) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
    }
    paths(f, root)?;
    publish(&tmp, &dest)?;
    let handle = engine::open(&dest, false)?;
    ensure!(
        crate::verification::file_id(&verified) == crate::verification::file_id(&handle),
        "Backup changed during publication."
    );
    Ok(handle)
}

type DriveCheck = fn(&Shared, &Plan) -> Result<()>;
fn connected(s: &Shared, plan: &Plan) -> Result<()> {
    let actual = destination(s, &plan.selection)?;
    ensure!(
        actual.serial == plan.volume.serial,
        "Backup drive changed. Review again."
    );
    Ok(())
}
fn run(s: &Shared, plan: &Plan, check: DriveCheck) -> Result<()> {
    check_folder(&plan.root)?;
    let count = plan.entries.len();
    for (idx, entry) in plan.entries.iter().enumerate() {
        ensure!(!s.pause.load(SeqCst), "Backup paused");
        check(s, plan)?;
        plain(&plan.root)?;
        let mut progress = Progress::new(s, "", &entry.asset, idx + 1, count);
        let f = &entry.asset;
        let row = &plan.view["files"][idx];
        let serial = plan.volume.serial;
        if row["state"] == "unchanged" {
            ensure!(
                classify(&plan.root, f)?.0 == "recheck"
                    && inventory::prior(s, serial, &plan.root, f)?
                        .is_some_and(|at| row["checked"] == at),
                "A previously checked backup changed. Review again."
            );
            progress.update("Using previous check", f.size)?;
            continue;
        }
        if row["checked"].is_number() {
            inventory::forget(s, serial, f)?;
        }
        let file = copy_checked(&plan.root, entry, false, |stage, n| {
            progress.update(stage, n)
        })
        .with_context(|| entry.asset.path.clone())?;
        check(s, plan)?;
        inventory::remember(s, serial, f, &file)?;
    }
    Ok(())
}
pub(crate) fn records(s: &Shared) -> Result<Vec<Value>> {
    Ok(serde_json::from_str(
        &s.db.get("local-backups")?.unwrap_or_else(|| "[]".into()),
    )?)
}
fn start(s: &Shared, plan: Plan, token: &Value, check: DriveCheck) -> Result<()> {
    ensure!(!s.preview && !s.temporary, "Preview is read-only.");
    let locks = crate::locations::Registry::read(s)?.locks(&plan.selection.additions)?;
    ensure!(
        !s.job.lock().unwrap().active
            && !s.diagnosing.load(SeqCst)
            && s.plan.lock().unwrap().is_none(),
        "Wait for the current job or test, or cancel the schedule first."
    );
    ensure!(
        plan.view["token"] == *token,
        "The drive or file list changed. Review the backup again."
    );
    ensure!(
        plan.view["enough"] == true && plan.view["conflicts"] == 0,
        "Resolve space or file conflicts before copying."
    );
    let mut history = records(s)?;
    if let Some(last) = history.first_mut()
        && last["state"] == "running"
    {
        last["state"] = json!("interrupted");
    }
    history.insert(0,json!({"selection":plan.selection,"content":plan.view["content"],"skipped":plan.view["skipped"],"volume":plan.volume.serial,"path":plan.root,"label":plan.volume.label,"state":"running","started":now(),"total":plan.view["total"],"needed":plan.view["needed"]}));
    history.truncate(12);
    s.db.put("local-backups", &serde_json::to_string(&history)?)?;
    s.pause.store(false, SeqCst);
    *s.job.lock().unwrap() = Job {
        active: true,
        verify: true,
        backup: true,
        phase: "Preparing backup".into(),
        ..Default::default()
    };
    let worker = s.clone();
    std::thread::spawn(move || {
        let _locks = locks;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&worker, &plan, check)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Backup worker stopped unexpectedly.")));
        let _guard = worker.gate.lock().unwrap();
        let (status, msg) = match result {
            Ok(()) => (
                "complete",
                format!(
                    "Backup complete. {} library files in {}. {}",
                    plan.view["content"],
                    plan.root.display(),
                    if plan.view["skipped"] == 0 {
                        "All files checked this time."
                    } else {
                        "Unchanged files used previous checks."
                    }
                ),
            ),
            Err(_) if worker.pause.load(SeqCst) => (
                "paused",
                "Backup paused. Review the saved selection to resume.".to_owned(),
            ),
            Err(e) => (
                "error",
                format!("Backup stopped. {e:#}").chars().take(500).collect(),
            ),
        };
        history[0]["state"] = json!(status);
        history[0]["finished"] = json!(now());
        history[0]["message"] = json!(msg);
        let stored = worker
            .db
            .put("local-backups", &json!(history).to_string())
            .is_ok();
        worker.db.event(&msg);
        let mut j = worker.job.lock().unwrap();
        j.active = false;
        j.phase.clear();
        j.backup = true;
        j.error = status == "error" || !stored;
        j.message = if stored {
            msg
        } else {
            format!("{msg} Could not save the final backup record.")
        };
    });
    Ok(())
}
pub fn command(s: &Shared, v: &Value) -> Result<Value> {
    let action = v["action"].as_str().unwrap_or("");
    if action == "backupInfo" {
        let src = source_drive(s)?;
        let options = drives()
            .into_iter()
            .filter(|d| *d != src)
            .collect::<Vec<_>>();
        let mut history = records(s)?;
        let running = {
            let job = s.job.lock().unwrap();
            job.active && job.backup
        };
        if !running
            && let Some(last) = history.first_mut()
            && last["state"] == "running"
        {
            last["state"] = json!("interrupted");
        }
        let additions = inventory::additions(s)?
            .into_iter()
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        return Ok(json!({"drives":options,"history":history,"additions":additions}));
    }
    ensure!(
        action == "backupReview" || action == "backupStart" && !s.preview,
        "Preview only allows a read-only backup review."
    );
    let _gate = s.gate.lock().unwrap();
    let spec: Selection = serde_json::from_value(v["selection"].clone())?;
    let vol = destination(s, &spec)?;
    let (entries, reader) = selected(s, &spec)?;
    let mut plan = review(s, spec, vol, entries, reader)?;
    if action == "backupReview" {
        let token = hex::encode(rand::random::<[u8; 24]>());
        *s.backup_review.lock().unwrap() = Some(Review {
            token: token.clone(),
            hash: plan.view["token"].clone(),
            created: std::time::Instant::now(),
        });
        plan.view["token"] = json!(token);
        return Ok(plan.view);
    }
    let permit = s
        .backup_review
        .lock()
        .unwrap()
        .take()
        .context("Review the backup destination first.")?;
    ensure!(
        v["approved"] == true
            && v["token"] == permit.token
            && permit.created.elapsed() < std::time::Duration::from_secs(300),
        "Confirm a fresh backup review first."
    );
    start(s, plan, &permit.hash, connected)?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
pub(crate) async fn complete_fixture(s: &Shared) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let vol = Volume {
        base: tmp.path().to_path_buf(),
        serial: 23,
        label: "Temporary".into(),
        format: "NTFS".into(),
    };
    let indices = s
        .catalog
        .files()
        .enumerate()
        .filter(|(_, f)| f.path.starts_with("Library/fixture"))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(indices.len(), 2);
    let spec = Selection {
        drive: "Z".into(),
        indices,
        additions: vec![],
        incremental: true,
        reader: false,
    };
    let plan_for = || -> Result<Plan> {
        let (entries, reader) = selected(s, &spec)?;
        review(s, spec.clone(), vol.clone(), entries, reader)
    };
    let a = plan_for()?;
    let target = a.root.clone();
    ensure!(!target.exists());
    let before = s.db.last()?;
    let rejected = plan_for()?;
    assert!(start(s, rejected, &json!("stale"), |_, _| Ok(())).is_err());
    ensure!(!target.exists());
    for pass in 0..2 {
        let plan = plan_for()?;
        if pass == 1 {
            assert_eq!(plan.view["needed"], 0);
            assert_eq!(plan.view["skipped"], plan.view["total"]);
        }
        let token = plan.view["token"].clone();
        start(s, plan, &token, |_, _| Ok(()))?;
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            while s.job.lock().unwrap().active {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await?;
        let log = records(s)?;
        assert_eq!(log[0]["state"], "complete", "{}", log[0]["message"]);
        assert_eq!(s.db.last()?, before);
        Catalog::ensure_root(&target)?;
        for i in 0..2 {
            let path = format!("Library/fixture{i}.bin");
            assert_eq!(fs::read(target.join(&path))?, fs::read(s.root.join(&path))?);
        }
    }
    restore::files::restore_original_fixture(s, &vol)?;
    assert_eq!(s.db.last()?, before);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_additions_backup_is_incremental_and_drive_specific() -> Result<()> {
        let (dir, s, it, key) = crate::locations::backup_fixture()?;
        let other = dir.path().join("second");
        let dest = dir.path().join("backup");
        fs::create_dir(&dest)?;
        let vol = Volume {
            base: dest,
            serial: 23,
            label: "Test".into(),
            format: "NTFS".into(),
        };
        let spec = Selection {
            drive: "Z".into(),
            indices: vec![],
            additions: vec![it.id.clone()],
            reader: false,
            incremental: true,
        };
        let build = |spec: &Selection, vol: Volume| -> Result<Plan> {
            let (entries, reader) = selected(&s, spec)?;
            review(&s, spec.clone(), vol, entries, reader)
        };
        let make = || build(&spec, vol.clone());
        let before = s.db.last()?;
        let info = || -> Result<Value> { Ok(inventory::additions(&s)?[0].1.clone()) };
        assert_eq!(info()?["state"], "verified");
        let old = make()?;
        assert_eq!(old.view["content"], 2);
        let mut dup = spec.clone();
        dup.additions.push(it.id.clone());
        assert!(selected(&s, &dup).is_err());
        dup.additions = vec!["../other".into()];
        assert!(selected(&s, &dup).is_err());
        let mut same = vol.clone();
        same.serial = crate::locations::volume(&s.root)?.parse()?;
        assert!(build(&spec, same).is_err());
        s.db.put(
            "download-layout",
            &json!({"order":[],"hidden":[],"later":[],"revision":0,"paused":[it.id]}).to_string(),
        )?;
        assert_eq!(info()?["state"], "held");
        assert!(make().is_err());
        s.db.put(
            "download-layout",
            &serde_json::to_string(&crate::downloads::Layout::default())?,
        )?;
        crate::locations::backup_second(&s, &it, &key)?;
        assert_eq!(info()?["location"], json!(other));
        assert_ne!(old.view["token"], make()?.view["token"]);
        let first = it.files[0].paths(&s.root)?.0;
        fs::remove_file(first)?;
        let plan = make()?;
        assert!(!plan.root.exists());
        run(&s, &plan, |_, _| Ok(()))?;
        for f in &it.files {
            assert_eq!(
                fs::read(other.join(&f.path))?,
                fs::read(plan.root.join(&f.path))?
            );
        }
        let m = fs::read_dir(plan.root.join("Kit/Sets"))?
            .next()
            .unwrap()?
            .path();
        let data = fs::read_to_string(m)?;
        assert!(!data.contains("settings") && !data.contains("second"));
        assert_eq!(
            serde_json::from_str::<Value>(&data)?["additions"][0],
            json!(&it)
        );
        let next = make()?;
        assert_eq!(next.view["knownContent"], 2);
        assert_eq!(next.view["total"], next.view["skipped"]);
        assert_eq!(next.view["needed"], 0);
        let mut different = vol.clone();
        different.serial += 1;
        assert_eq!(build(&spec, different)?.view["knownContent"], 0);
        let full = Selection {
            incremental: false,
            ..spec.clone()
        };
        assert_eq!(build(&full, vol.clone())?.view["skipped"], 0);
        let shard = plan.root.join(&it.files[1].path);
        let prev = shard.with_extension("previous");
        fs::rename(&shard, &prev)?;
        fs::write(&shard, [8; 128])?;
        assert_eq!(make()?.view["knownContent"], 1);
        assert!(run(&s, &next, |_, _| Ok(())).is_err());
        assert!(run(&s, &make()?, |_, _| Ok(())).is_err());
        assert_eq!(fs::read(&shard)?, vec![8; 128]);
        assert_eq!(s.db.last()?, before);
        let file = it.files[1].paths(&other)?.0;
        fs::remove_file(file)?;
        assert_eq!(info()?["state"], "partial");
        assert!(make().is_err());
        fs::rename(&other, dir.path().join("unplugged"))?;
        assert_eq!(info()?["state"], "disconnected");
        assert!(make().is_err());
        Ok(())
    }
    #[test]
    fn review_and_paths() -> Result<()> {
        for bad in ["h", "Z:", r"T:\folder", "//remote", "../", ""] {
            assert!(chosen(bad).is_err());
        }
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join(DEST);
        fs::create_dir(&root)?;
        fs::write(root.join("keep"), b"untouched")?;
        assert!(check_folder(&root).is_err());
        assert_eq!(fs::read(root.join("keep"))?, b"untouched");
        // A drive with a backup from before the new name keeps using it.
        let drive = tempfile::tempdir()?;
        let volume = Volume {
            base: drive.path().into(),
            serial: 1,
            label: String::new(),
            format: "NTFS".into(),
        };
        assert!(volume.root().ends_with(DEST));
        fs::create_dir(drive.path().join(OLD_DEST))?;
        assert!(volume.root().ends_with(OLD_DEST));
        fs::create_dir(drive.path().join(DEST))?;
        assert!(volume.root().ends_with(DEST));
        for name in ["offlinevault-backup", "offnetvault-backup/models"] {
            assert!(inside_backup(&Path::new("d:/").join(name)));
        }
        assert!(!inside_backup(Path::new("d:/offnetvault-backup 2")));
        Ok(())
    }
    #[test]
    fn pause_resume_and_recheck() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let item = metadata_file("Library/part.bin".into(), vec![13; 5_005_111]);
        let (final_path, staging) = paths(&item.asset, root)?;
        assert!(
            copy_one(root, &item, |stage, n| {
                ensure!(stage != "Copying to backup" || n == 0, "Pause");
                Ok(())
            })
            .is_err()
        );
        assert!(!final_path.exists());
        assert_eq!(
            classify(root, &item.asset)?,
            ("resume", item.asset.size - 4_194_304)
        );
        let mut prefix = false;
        copy_one(root, &item, |phase, _| {
            prefix |= phase == "Checking saved copy";
            Ok(())
        })?;
        assert!(prefix && !staging.exists());
        assert_eq!(classify(root, &item.asset)?, ("recheck", 0));
        fs::write(&final_path, vec![42; item.asset.size as usize])?;
        assert!(copy_one(root, &item, |_, _| Ok(())).is_err());
        assert_eq!(fs::read(&final_path)?[0], 42);
        Ok(())
    }
    #[test]
    fn publication_is_additive() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let item = metadata_file("book".into(), b"expected".to_vec());
        let (dest, tmp) = paths(&item.asset, root)?;
        fs::write(&tmp, b"bad")?;
        assert!(copy_one(root, &item, |_, _| Ok(())).is_err());
        assert!(!dest.exists());
        assert_eq!(fs::read(&tmp)?, b"bad");
        fs::write(&dest, b"keep")?;
        assert!(publish(&tmp, &dest).is_err());
        assert_eq!(fs::read(dest)?, b"keep");
        assert_eq!(fs::read(tmp)?, b"bad");
        Ok(())
    }
    #[cfg(has_zim)]
    #[test]
    fn portable_runtime_is_complete() -> Result<()> {
        let mut kit = Vec::new();
        let folder = reader_files(
            &mut kit,
            &std::env::current_exe()?,
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("local/libzim"),
        )?;
        let tmp = tempfile::tempdir()?;
        for item in &kit {
            copy_one(tmp.path(), item, |_, _| Ok(()))?;
        }
        let dir = tmp.path().join(folder);
        assert!(dir.join(PROGRAM).is_file());
        let kind = if cfg!(windows) { "cmd" } else { "sh" };
        let start = dir.join("Read offline").with_extension(kind);
        let launch = fs::read_to_string(&start)?;
        assert!(launch.contains("--preview") && !launch.contains("--open"));
        let volatile = fs::read_to_string(dir.join("Open temporary").with_extension(kind))?;
        assert!(volatile.contains("--preview --temporary") && !volatile.contains("--open"));
        assert!(fs::read_to_string(dir.join("SHA256SUMS.txt"))?.contains(PROGRAM));
        assert_eq!(
            kit.iter()
                .filter(|x| x.asset.path.ends_with(".dll"))
                .count(),
            if cfg!(windows) { 6 } else { 0 }
        );
        assert!(!dir.join("State").exists());
        #[cfg(not(windows))]
        for (name, mode) in [
            (PROGRAM, 0o755),
            ("Read offline.sh", 0o755),
            ("COPYING", 0o644),
        ] {
            use std::os::unix::fs::PermissionsExt;
            let found = dir.join(name).metadata()?.permissions().mode() & 0o777;
            // The mode of a new plain file depends on the settings of the user.
            assert_eq!(found & 0o111, mode & 0o111, "{name}");
        }
        Ok(())
    }
}

// Exercise the actual release executable in the layout produced by a portable copy.
#[cfg(all(test, has_zim))]
#[tokio::test]
#[ignore = "requires a current local release build"]
async fn portable_startup() -> Result<()> {
    use std::time::Duration;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join(DEST);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release");
    let mut entries = vec![metadata_file(
        "Kit/catalog.json".into(),
        include_bytes!("../assets/catalog.json").to_vec(),
    )];
    let built = dir
        .join("offnet-vault")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let folder = reader_files(&mut entries, &built, &dir)?;
    for entry in &entries {
        copy_one(&root, entry, |_, _| Ok(()))?;
    }
    let relocated = tmp.path().join("Travel kit – test 2");
    fs::rename(&root, &relocated)?;
    let root = relocated;
    let app = root.join(folder);
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let origin = format!("http://127.0.0.1:{port}");
    let mut cmd = tokio::process::Command::new(app.join(PROGRAM));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd.as_std_mut(), 0x08000000);
    let mut child = cmd
        .current_dir(tmp.path())
        .arg("--root")
        .arg(app.join(".."))
        .args(["--port", &port.to_string(), "--preview", "--temporary"])
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(child.stdout.take().context("Test output")?).lines();
    let password = tokio::time::timeout(Duration::from_secs(15), async {
        while let Some(line) = lines.next_line().await? {
            if let Some(code) = line.strip_prefix("Browser password: ") {
                return Ok::<_, anyhow::Error>(code.to_owned());
            }
        }
        anyhow::bail!("No test session")
    })
    .await??;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()?;
    let mut status = Value::Null;
    for _ in 0..80 {
        if let Some(code) = child.try_wait()? {
            anyhow::bail!("Reader exited during startup {code}");
        }
        if let Ok(r) = client
            .get(format!("{origin}/api/status"))
            .basic_auth("vault", Some(&password))
            .send()
            .await
        {
            status = r.error_for_status()?.json().await?;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let reported = Path::new(
        status["root"]
            .as_str()
            .context("Reader startup timed out")?,
    );
    ensure!(reported.canonicalize()? == root.canonicalize()?);
    ensure!(status["mode"] == "offline" && status["preview"] == true && status["reader"] == true);
    ensure!(status["summary"]["missing"] == 325 && !app.join("State").exists());
    let data: Value = client
        .get(format!("{origin}/api/catalog"))
        .basic_auth("vault", Some(&password))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    ensure!(data["version"] == env!("CARGO_PKG_VERSION"));
    ensure!(status["temporary"] == true && !app.join("PreviewState").exists());
    let report: Value = client
        .post(format!("{origin}/api/action"))
        .basic_auth("vault", Some(&password))
        .header("Origin", origin.as_str())
        .header("X-Vault", data["key"].as_str().unwrap())
        .json(&json!({"action":"readerCheck"}))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let files = report["files"]
        .as_array()
        .context("Component status missing")?;
    ensure!(
        files.len() == if cfg!(windows) { 7 } else { 1 }
            && files.iter().all(|f| f["status"] == "match"),
        "Unexpected reader report {report}"
    );
    ensure!(report["sample"]["status"] == "no reference book");
    client
        .post(format!("{origin}/api/action"))
        .basic_auth("vault", Some(&password))
        .header("Origin", origin.as_str())
        .header("X-Vault", data["key"].as_str().unwrap())
        .json(&json!({"action":"quit"}))
        .send()
        .await?
        .error_for_status()?;
    ensure!(
        tokio::time::timeout(Duration::from_secs(8), child.wait())
            .await??
            .success()
    );
    ensure!(!app.join("PreviewState").exists() && !app.join("State").exists());
    println!("Relocated portable reader passed all component checks without adjacent state.");
    Ok(())
}
