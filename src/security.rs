//! Explicit, one-file checks. Resolve every path from the catalog. A checksum,
//! a recognized header and a scanner response are three separate observations.
use crate::{
    catalog::{self, Asset, Catalog},
    diagnostics, discover, engine,
    runtime::Shared,
    verification,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RECORD_KEY: &str = "file-inspections-v1";
const HEADER_LIMIT: u64 = 4096;
pub struct Permit {
    token: String,
    binding: blake3::Hash,
    born: Instant,
}

#[derive(Default, Serialize, Deserialize, Clone)]
struct Record {
    identity: String,
    format: String,
    checked: u64,
    defender: String,
    scanned: u64,
    hold: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Records(BTreeMap<String, Record>);

fn program(x: &str) -> bool {
    matches!(
        x,
        "exe"
            | "msi"
            | "msix"
            | "dll"
            | "scr"
            | "com"
            | "cmd"
            | "bat"
            | "ps1"
            | "js"
            | "vbs"
            | "hta"
            | "lnk"
            | "url"
            | "pif"
            | "cpl"
            | "jar"
            | "sh"
            | "py"
    )
}
fn document(x: &str) -> bool {
    matches!(
        x,
        "gguf"
            | "safetensors"
            | "pdf"
            | "epub"
            | "zim"
            | "txt"
            | "jpg"
            | "jpeg"
            | "png"
            | "gif"
            | "doc"
            | "docx"
            | "mp3"
            | "mp4"
            | "zip"
            | "7z"
    )
}
pub fn filename_risk(name: &str) -> bool {
    if name.chars().any(|c| {
        c.is_control()
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'|'\u{feff}')
    }) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    let Some((stem, last)) = lower.rsplit_once('.') else {
        return false;
    };
    let Some((_, prev)) = stem.rsplit_once('.') else {
        return false;
    };
    program(prev.trim()) && document(last) || document(prev.trim()) && program(last)
}
fn header(name: &str, b: &[u8]) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    let signature = match ext {
        "gguf" => {
            if !b.starts_with(b"GGUF") || b.len() < 8 {
                return "mismatch";
            }
            let v = u32::from_le_bytes(b[4..8].try_into().unwrap());
            if !(1..=3).contains(&v) {
                return "unknown";
            }
            if b.len() < 24 {
                return "mismatch";
            }
            true
        }
        "zip" | "epub" | "whl" | "jar" | "apk" | "msix" => {
            b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06")
        }
        "gz" | "tgz" => b.starts_with(b"\x1f\x8b\x08"),
        "bz2" => b.starts_with(b"BZh"),
        "xz" => b.starts_with(b"\xfd7zXZ\0"),
        "zst" => b.starts_with(b"\x28\xb5\x2f\xfd"),
        "7z" => b.starts_with(b"7z\xbc\xaf\x27\x1c"),
        "pdf" => b.starts_with(b"%PDF-"),
        "zim" => b.starts_with(b"ZIM\x04"),
        "png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "msi" => b.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"),
        "dll" | "exe" => b.starts_with(b"MZ"),
        "safetensors" => {
            if b.len() < 10 {
                return "mismatch";
            }
            let n = u64::from_le_bytes(b[..8].try_into().unwrap());
            n >= 2 && b[8] == b'{'
        }
        _ if !program(ext)
            && (b.starts_with(b"MZ") || b.starts_with(b"\x7fELF") || b.starts_with(b"#!")) =>
        {
            false
        }
        _ => return "unknown",
    };
    if signature { "match" } else { "mismatch" }
}

fn file_key(file: &File, asset: &Asset) -> Result<String> {
    let m = file.metadata()?;
    let stamp = catalog::stamp(&m);
    ensure!(
        m.is_file() && m.len() == asset.size && stamp != 0,
        "File is missing, incomplete or unreadable."
    );
    let id = verification::file_id(file).context("Cannot confirm file identity on this drive.")?;
    Ok(blake3::hash(&serde_json::to_vec(&(asset, stamp, id))?)
        .to_hex()
        .to_string())
}
fn locked(root: &Path, asset: &Asset) -> Result<(PathBuf, File, String)> {
    catalog::plain(root)?;
    let (dest, part) = asset.paths(root)?;
    ensure!(
        !part.try_exists()? && dest.is_file(),
        "Choose a complete local file without a partial."
    );
    let file = engine::open(&dest, false)?;
    let key = file_key(&file, asset)?;
    Ok((dest, file, key))
}
impl Records {
    pub fn read(s: &Shared) -> Result<Self> {
        Ok(s.db
            .get(RECORD_KEY)?
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }
    pub fn view(&self, root: &Path, a: &Asset) -> Value {
        let Some(r) = self.0.get(&a.path) else {
            return Value::Null;
        };
        if !matches!(locked(root,a),Ok((_,_,identity)) if identity==r.identity) {
            return json!({"stale":true});
        }
        json!({"format":r.format,"checked":r.checked,"defender":r.defender,"scanned":r.scanned,
            "scanHold":r.hold,"hold":r.hold||r.format=="mismatch"})
    }
}
pub fn allow_use(s: &Shared, asset: &Asset) -> Result<()> {
    let report = Records::read(s)?.view(&s.root, asset);
    ensure!(
        report["hold"] != true && report["stale"] != true,
        "File security needs review. Open File security before starting this model or runtime."
    );
    Ok(())
}

#[cfg(windows)]
fn scanner() -> Option<PathBuf> {
    // Never search PATH, working folders or the archive for an executable.
    let path = PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe");
    if !path.is_file() || path.ancestors().any(|p| catalog::plain(p).is_err()) {
        return None;
    }
    Some(path)
}
#[cfg(not(windows))]
fn scanner() -> Option<PathBuf> {
    None
}

pub fn available() -> bool {
    scanner().is_some()
}

#[cfg(any(windows, test))]
fn defender_result(code: Option<i32>, out: &str) -> &'static str {
    let text = out.to_ascii_lowercase();
    // Zero alone can also indicate remediation. Never infer safety from it.
    if code == Some(2)
        || text.lines().any(|l| {
            l.trim_start().starts_with("threat:") || l.trim_start().starts_with("threat :")
        })
    {
        "attention"
    } else if code == Some(0)
        && text.trim().lines().last().is_some_and(|l| {
            l.trim_end().ends_with(" found no threats.")
                || l.trim_end().ends_with(" found no threats")
        })
        && ![
            "error",
            "fail",
            "skip",
            "exclud",
            "could not",
            "cancel",
            "remediat",
            "warning",
        ]
        .iter()
        .any(|x| text.contains(x))
    {
        "no-alert"
    } else {
        "inconclusive"
    }
}
#[cfg(all(windows, not(test)))]
fn scan_file(s: &Shared, epoch: u64, dest: &Path) -> Result<&'static str> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let exe = scanner().context("Windows Defender is unavailable. No scan was started.")?;
    ensure!(
        dest.is_absolute()
            && matches!(dest.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
            && !dest.to_string_lossy().contains(['*', '?']),
        "Select one file on a local Windows drive."
    );
    let child = {
        let _g = s.gate.lock().unwrap();
        ensure!(
            s.online.load(SeqCst) == 2 && s.epochs.load(SeqCst) == epoch,
            "Network mode changed. Review again."
        );
        Command::new(&exe)
            .args(["-Scan", "-ScanType", "3", "-File"])
            .arg(dest)
            .arg("-DisableRemediation")
            .current_dir(exe.parent().unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(0x08000000)
            .spawn()
            .context("Could not start the Windows Defender scanner.")?
    };
    let output = child
        .wait_with_output()
        .context("Defender did not return a result.")?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(defender_result(output.status.code(), &text))
}
#[cfg(any(not(windows), test))]
fn scan_file(_s: &Shared, _epoch: u64, _dest: &Path) -> Result<&'static str> {
    anyhow::bail!("Defender is unavailable here.")
}
pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    inspect(s, input, scan_file)
}

fn inspect(
    s: &Shared,
    input: &Value,
    run: impl FnOnce(&Shared, u64, &Path) -> Result<&'static str>,
) -> Result<Value> {
    ensure!(
        !s.preview && !s.temporary,
        "Use the regular application for file checks."
    );
    let _idle = diagnostics::reserve(s)?;
    let (_, totals, _) = catalog::inspect(&s.catalog, &s.root, &Default::default());
    ensure!(!totals.blocked, "Another writer is using the archive.");
    ensure!(
        s.launcher.snapshot()["active"] != true,
        "Stop the active model before checking a file."
    );
    Catalog::ensure_root(&s.root)?;
    let id = input["id"].as_str().context("Choose an item.")?;
    let index = usize::try_from(input["index"].as_u64().context("Choose a file.")?)?;
    let extras = discover::queue(s)?;
    let item = s
        .catalog
        .item(id)
        .or_else(|_| extras.iter().find(|a| a.id == id).context("Unknown item."))?;
    let a = item.files.get(index).context("Choose an existing file.")?;
    ensure!(
        input["path"] == a.path && input["digest"] == a.digest && input["source"] == a.url,
        "Selection changed. Reopen File security."
    );
    let root = crate::locations::root(s, id)?;
    let (dest, mut file, identity) = locked(&root, a)?;
    let action = input["action"].as_str().context("Missing action")?;
    let epoch = s.epochs.load(SeqCst);
    let binding = blake3::hash(&serde_json::to_vec(&(
        "defender", id, index, &identity, &dest, epoch,
    ))?);
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    };
    let mut records = Records::read(s)?;
    let r = records.0.entry(a.path.clone()).or_default();
    if r.identity != identity {
        *r = Record {
            identity: identity.clone(),
            ..Default::default()
        };
    }
    if action == "checkHeader" {
        let mut buf = Vec::new();
        (&mut file).take(HEADER_LIMIT).read_to_end(&mut buf)?;
        ensure!(
            buf.len() as u64 == a.size.min(HEADER_LIMIT),
            "Header read was incomplete."
        );
        r.format = header(a.filename(), &buf).into();
        r.checked = now();
    } else {
        ensure!(
            s.online.load(SeqCst) == 2,
            "Defender may contact Microsoft. Review this scan in Online mode."
        );
        if action == "reviewDefender" {
            ensure!(
                available() || cfg!(test),
                "Windows Defender command unavailable on this computer."
            );
            let token = hex::encode(rand::random::<[u8; 32]>());
            *s.security_permit.lock().unwrap() = Some(Permit {
                born: Instant::now(),
                binding,
                token: token.clone(),
            });
            return Ok(json!({"token":token,"file":a.filename(),"destination":dest,"size":a.size}));
        }
        ensure!(
            action == "runDefender" && input["approved"] == true,
            "Review and approve the individual scan first."
        );
        let ticket = s
            .security_permit
            .lock()
            .unwrap()
            .take()
            .context("Open a fresh scan review.")?;
        ensure!(
            Some(ticket.token.as_str()) == input["token"].as_str()
                && ticket.born.elapsed() < Duration::from_secs(300)
                && ticket.binding == binding,
            "Scan review expired or the file changed. Review again."
        );
        let outcome = run(s, epoch, &dest)?;
        r.defender = outcome.into();
        r.scanned = now();
        if outcome == "attention" {
            r.hold = true;
        }
        if outcome == "no-alert" {
            r.hold = false;
        }
    }
    ensure!(
        file_key(&file, a)? == identity
            && locked(&crate::locations::root(s, id)?, a)?.2 == identity,
        "File changed during inspection. Result discarded."
    );
    s.db.put(RECORD_KEY, &serde_json::to_string(&records)?)?;
    s.db.event(&format!(
        "{} check recorded for {}",
        if action == "checkHeader" {
            "File type"
        } else {
            "Defender"
        },
        a.path
    ));
    Ok(records.view(&root, a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn headers_names_and_output() {
        assert!(filename_risk("notes.PDF.ExE"));
        assert!(filename_risk("file.exe.gguf"));
        assert!(filename_risk("hello\u{202e}fdp.zip"));
        assert!(!filename_risk("noca_0.0.2_linux_amd64.tar.gz"));
        assert!(!filename_risk("model-3.5.Q4_K_M.gguf"));
        assert_eq!(header("bad.gguf", b"MZ"), "mismatch");
        assert_eq!(header("short.gguf", b"GGUF\x03\0\0\0"), "mismatch");
        assert_eq!(header("future.gguf", b"GGUF\x05\0\0\0"), "unknown");
        assert_eq!(header("file.zip", b"PK\x03\x04"), "match");
        assert_eq!(header("data.txt", b"Example"), "unknown");
        assert_eq!(header("data.txt", b"MZ"), "mismatch");
        assert_eq!(defender_result(Some(2), ""), "attention");
        assert_eq!(defender_result(Some(0), "Scan finished"), "inconclusive");
        assert_eq!(
            defender_result(Some(0), "Scan finished. Test found no threats.\n"),
            "no-alert"
        );
        assert_eq!(
            defender_result(Some(0), "Excluded file found no threats."),
            "inconclusive"
        );
        assert_eq!(
            defender_result(Some(0), "Threat: demo\nScanner found no threats."),
            "attention"
        );
        assert_eq!(
            defender_result(Some(1), "Scan found no threats."),
            "inconclusive"
        );
    }
    #[test]
    fn isolated_checks_and_one_use_confirmation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().to_owned();
        fs::create_dir(root.join("Kit"))?;
        fs::create_dir(root.join("Library"))?;
        fs::write(
            root.join("Kit/catalog.json"),
            include_bytes!("../assets/catalog.json"),
        )?;
        let mut cat = Catalog::open()?;
        let id = "rg";
        let a = &mut cat.items.iter_mut().find(|it| it.id == id).unwrap().files[0];
        a.path = "Library/demo.gguf".into();
        a.size = 32;
        let f = a.clone();
        let (dest, part) = f.paths(&root)?;
        let mut bytes = [0u8; 32];
        bytes[..5].copy_from_slice(b"GGUF\x03");
        fs::write(&dest, bytes)?;
        let db = crate::store::Store::open(&root.join("test.sqlite"), &cat)?;
        let app = crate::transfer_test::fixture(root, cat, db, 1)?;
        app.settings("offline", 0)?;
        let mut req = json!({"action":"checkHeader","id":id,"index":0,"path":f.path,"source":f.url,"digest":f.digest});
        assert_eq!(command(&app, &req)?["format"], "match");
        app.job.lock().unwrap().active = true;
        assert!(command(&app, &req).is_err());
        app.job.lock().unwrap().active = false;
        let mut tampered = req.clone();
        tampered["path"] = json!("../data");
        assert!(command(&app, &tampered).is_err());
        let mut review = req.clone();
        review["action"] = json!("reviewDefender");
        assert!(command(&app, &review).is_err());
        app.settings("online", 0)?;
        req["action"] = json!("runDefender");
        req["token"] = command(&app, &review)?["token"].clone();
        assert!(inspect(&app, &req, |_, _, _| panic!()).is_err());
        req["approved"] = json!(true);
        app.security_permit.lock().unwrap().as_mut().unwrap().born -= Duration::from_secs(301);
        assert!(inspect(&app, &req, |_, _, _| panic!()).is_err());
        req["token"] = command(&app, &review)?["token"].clone();
        app.settings("offline", 0)?;
        app.settings("online", 0)?;
        assert!(inspect(&app, &req, |_, _, _| panic!()).is_err());
        req["token"] = command(&app, &review)?["token"].clone();
        assert_eq!(
            inspect(&app, &req, |_, _, p| {
                assert_eq!(p, dest);
                Ok("attention")
            })?["hold"],
            true
        );
        assert!(inspect(&app, &req, |_, _, _| panic!()).is_err());
        assert!(allow_use(&app, &f).is_err());
        req["token"] = command(&app, &review)?["token"].clone();
        assert_eq!(
            inspect(&app, &req, |_, _, _| Ok("inconclusive"))?["hold"],
            true
        );
        req["token"] = command(&app, &review)?["token"].clone();
        assert_eq!(
            inspect(&app, &req, |_, _, _| Ok("no-alert"))?["hold"],
            false
        );
        allow_use(&app, &f)?;
        req["token"] = command(&app, &review)?["token"].clone();
        fs::rename(&dest, dest.with_extension("previous"))?;
        fs::write(&dest, [0; 32])?;
        assert_eq!(Records::read(&app)?.view(&app.root, &f)["stale"], true);
        assert!(inspect(&app, &req, |_, _, _| panic!()).is_err());
        req["action"] = json!("checkHeader");
        let wrong = command(&app, &req)?;
        assert_eq!(wrong["format"], "mismatch");
        assert_eq!(wrong["defender"], "");
        assert!(allow_use(&app, &f).is_err());
        fs::write(part, b"partial")?;
        assert!(command(&app, &req).is_err());
        Ok(())
    }
}
