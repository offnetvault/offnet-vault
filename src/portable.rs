//! Read-only local readiness. Report fixed components only. A local manifest
//! can detect a changed executable, but cannot establish publisher identity.
use crate::{
    catalog::{self, Catalog},
    engine,
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

// The names in a downloaded copy. The app window starts the program beside it.
pub(crate) const PROGRAM: &str = if cfg!(windows) {
    "OffNetVault.exe"
} else {
    "OffNetVault"
};
const LAUNCHER: &str = if cfg!(windows) {
    "OffNet Vault.exe"
} else {
    "offnet-vault"
};

fn hash(path: &Path) -> Result<String> {
    let file = engine::open(path, false)?;
    let size = file.metadata()?.len();
    ensure!(size <= 128 * 1024 * 1024, "Component too large");
    let mut sha = Sha256::new();
    ensure!(std::io::copy(&mut file.take(size + 1), &mut sha)? == size);
    Ok(hex::encode(sha.finalize()))
}

fn recorded(dir: &Path) -> Result<Option<String>> {
    let path = dir.join("SHA256SUMS.txt");
    if !path.try_exists()? {
        return Ok(None);
    }
    let mut data = String::new();
    engine::open(&path, false)?
        .take(8193)
        .read_to_string(&mut data)?;
    ensure!(data.len() <= 8192);
    let mut hashes = data
        .lines()
        .filter_map(|s| s.trim().split_once(' '))
        .filter(|(_, name)| name.trim().eq_ignore_ascii_case(PROGRAM));
    let (h, _) = hashes.next().context("No recorded digest")?;
    ensure!(h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) && hashes.next().is_none());
    Ok(Some(h.to_ascii_lowercase()))
}

fn components(exe: &Path) -> Result<Vec<Value>> {
    let dir = exe.parent().context("Unknown program directory")?;
    let mut files = Vec::new();
    let actual = hash(exe)?;
    let status = match recorded(dir) {
        Ok(Some(h)) if h == actual => "match",
        Ok(Some(_)) => "changed",
        Ok(None) => "unrecorded",
        Err(_) => "invalid record",
    };
    files.push(json!({"name":"Vault executable","status":status,"digest":actual}));
    // On Linux the reader is part of the program.
    let parts = if cfg!(windows) {
        include_str!("../native/runtime.sha256")
    } else {
        ""
    };
    for row in parts.lines() {
        let (expected, name) = row.split_once(' ').context("Invalid dependency list")?;
        let digest = hash(&dir.join(name)).ok();
        let status = match &digest {
            Some(d) if d.eq_ignore_ascii_case(expected) => "match",
            Some(_) => "changed",
            None => "unavailable",
        };
        files.push(json!({"name":name,"status":status,"digest":digest}));
    }
    Ok(files)
}

fn example(s: &Shared) -> Result<Value> {
    for id in ["devdocs-6", "devdocs-7"] {
        let book = s.catalog.item(id)?;
        let f = &book.files[0];
        let (path, part) = f.paths(&s.root)?;
        if !path.try_exists()? {
            continue;
        }
        if part.try_exists()?
            || f.size > 8 * 1024 * 1024
            || !engine::checksum(&mut engine::open(&path, false)?, f, |_| Ok(()))?
        {
            return Ok(json!({"name":book.name,"status":"incomplete or changed"}));
        }
        let result = crate::research::search(s, &json!({"id":id,"question":"tuple","deep":true}))?;
        let item = &result["sources"][0];
        ensure!(
            item["excerpt"]
                .as_str()
                .is_some_and(|s| s.to_lowercase().contains("tuple"))
        );
        return Ok(
            json!({"name":book.name,"status":"opened","id":id,"title":item["title"],"path":item["path"]}),
        );
    }
    Ok(json!({"status":"no reference book"}))
}

fn launcher_path(exe: &Path) -> Result<Option<std::path::PathBuf>> {
    let Some(dir) = exe.parent() else {
        return Ok(None);
    };
    if exe.file_name() != Some(PROGRAM.as_ref()) || !dir.ends_with("App") {
        return Ok(None);
    }
    let base = dir.parent().context("Unknown installation layout")?;
    let mut places = vec![base.join(LAUNCHER)];
    if base.ends_with("Project") {
        let original = base.parent().context("Unknown project layout")?;
        // An updated copy can keep the launcher name its shortcut points to.
        places.extend([LAUNCHER, "Offline Vault.exe"].map(|name| original.join(name)));
    }
    for path in places {
        if path.try_exists()? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn signatures(exe: &Path) -> Value {
    let check = |path: &Path| {
        crate::signer::app_check(path).unwrap_or_else(|_| json!({"status":"unavailable"}))
    };
    let launcher = match launcher_path(exe) {
        Ok(Some(p)) => check(&p),
        Ok(None) => json!({"status":"missing"}),
        Err(_) => json!({"status":"unavailable"}),
    };
    json!({"version":env!("CARGO_PKG_VERSION"), "service":check(exe),"launcher":launcher})
}

#[test]
fn fixed_launcher_locations() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let kept = tmp.path().join("Offline Vault.exe");
    let original = tmp.path().join(LAUNCHER);
    let direct = tmp.path().join("Project").join(LAUNCHER);
    let service = tmp.path().join("Project/App").join(PROGRAM);
    std::fs::create_dir_all(service.parent().unwrap())?;
    assert!(launcher_path(&service)?.is_none());
    std::fs::write(&kept, b"sample")?;
    assert_eq!(launcher_path(&service)?, Some(kept));
    std::fs::write(&original, b"sample")?;
    assert_eq!(launcher_path(&service)?, Some(original));
    std::fs::write(&direct, b"sample")?;
    assert_eq!(launcher_path(&service)?, Some(direct));
    assert!(launcher_path(&tmp.path().join("release/test.exe"))?.is_none());
    Ok(())
}

static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());

// The standalone program check has no user-controlled paths, archive reads,
// sample books, or outbound requests. Share the reader check's concurrency limit.
pub fn app_files(s: &Shared, check_signatures: bool) -> Result<Value> {
    let _slot = SLOT
        .try_lock()
        .map_err(|_| anyhow::anyhow!("A component check is already running."))?;
    ensure!(
        !s.job.lock().unwrap().active && !s.diagnosing.load(std::sync::atomic::Ordering::SeqCst),
        "Wait for the current drive task to finish."
    );
    let exe = std::env::current_exe()?;
    if check_signatures {
        return Ok(signatures(&exe));
    }
    let files = components(&exe)?;
    Ok(json!({"version":env!("CARGO_PKG_VERSION"), "files":files}))
}

pub fn check(s: &Shared) -> Result<Value> {
    let _slot = SLOT
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Reader check already in progress."))?;
    ensure!(
        !s.job.lock().unwrap().active,
        "Wait for the drive task to finish."
    );
    Catalog::ensure_root(&s.root)?;
    let files = components(&std::env::current_exe()?)?;
    let dependencies = files.iter().skip(1).all(|f| f["status"] == "match");
    let sample = if cfg!(has_zim) && dependencies {
        example(s).unwrap_or_else(|_| json!({"status":"could not read"}))
    } else {
        json!({"status":"reader unavailable"})
    };
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"catalog":catalog::ID,"arch":std::env::consts::ARCH,
         "temporary":s.temporary,"preview":s.preview,"files":files,"sample":sample}),
    )
}

#[test]
fn local_record_is_bounded_and_unambiguous() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let exe = tmp.path().join(PROGRAM);
    let record = tmp.path().join("SHA256SUMS.txt");
    std::fs::write(&exe, b"fixture")?;
    let original = hash(&exe)?;
    assert_eq!(components(&exe)?[0]["status"], "unrecorded");
    let row = format!("{original} {PROGRAM}\n");
    std::fs::write(&record, &row)?;
    assert_eq!(components(&exe)?[0]["status"], "match");
    std::fs::write(&exe, b"altered")?;
    assert_eq!(components(&exe)?[0]["status"], "changed");
    std::fs::write(&record, row.repeat(2))?;
    assert_eq!(components(&exe)?[0]["status"], "invalid record");
    std::fs::write(&record, row.repeat(140))?;
    assert!(recorded(tmp.path()).is_err());
    if cfg!(windows) {
        assert_eq!(components(&exe)?[1]["status"], "unavailable");
    } else {
        assert_eq!(components(&exe)?.len(), 1);
    }
    Ok(())
}
