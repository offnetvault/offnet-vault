//! On-demand, offline checks only. Never accept a client-provided filesystem path.
use crate::{
    catalog::{Asset, Catalog},
    engine,
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

mod authenticode;
use authenticode::{Signing, windows_check};

// Check only our executable and its adjacent launcher. These are independent
// of the download verifier, the library and the app's local checksum manifest.
fn app_identity(result: std::result::Result<Signing, u32>) -> Value {
    match result {
        Err(0x800b0100) => json!({"status":"no-signature"}),
        Err(0x800b0003) => json!({"status":"unsupported"}),
        Err(code) => json!({"status":"failed","code":format!("0x{code:08X}")}),
        Ok(signer) => json!({
            "status":"unconfirmed",
            "name": signer.name.chars().filter(|c| {
                !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            }).collect::<String>(),
            "fingerprint":signer.fingerprint,
            "timeOk":signer.time_ok,
        }),
    }
}

pub(crate) fn app_check(path: &Path) -> Result<Value> {
    let file = engine::open(path, false)?;
    ensure!(file.metadata()?.len() <= 128 * 1024 * 1024);
    Ok(app_identity(windows_check(&file, path)))
}

#[test]
fn application_signatures_never_infer_an_expected_publisher() {
    assert_eq!(app_identity(Err(0x800b0100))["status"], "no-signature");
    assert_eq!(app_identity(Err(0x800b0003))["status"], "unsupported");
    assert_eq!(app_identity(Err(0x800b0109))["status"], "failed");
    let identity = app_identity(Ok(Signing {
        name: "Example\u{202e}\nTest".into(),
        fingerprint: "a".repeat(64),
        time_ok: true,
    }));
    assert_eq!(identity["name"], "ExampleTest");
    assert_eq!(identity["status"], "unconfirmed");
}

pub fn supported(f: &Asset) -> bool {
    cfg!(all(windows, target_env = "msvc"))
        && f.method == "sha256"
        && f.size <= 512 * 1024 * 1024
        && f.filename().to_ascii_lowercase().ends_with(".exe")
}

fn verdict(signer: &Signing, pin: &str, day: Option<u64>, today: u64) -> &'static str {
    if !signer.time_ok {
        return "certificate-time";
    }
    if pin.is_empty() {
        return "unconfirmed";
    }
    if !signer.fingerprint.eq_ignore_ascii_case(pin) {
        return "wrong-signer";
    }
    if !day.is_some_and(|d| d <= today && today - d <= 30) {
        return "stale";
    }
    "matched"
}

fn verify(f: &Asset, path: &Path, pin: &str, day: Option<u64>) -> Result<Value> {
    ensure!(
        supported(f),
        "Unsupported format. Select a Windows EXE up to 512 MiB with a SHA-256 pin."
    );
    ensure!(
        pin.is_empty() || (pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit())),
        "Enter a SHA-256 certificate fingerprint or leave it empty."
    );
    let mut file = engine::open(path, false)?;
    if !engine::checksum(&mut file, f, |_| Ok(()))? {
        return Ok(json!({"status":"wrong-file","digest":false}));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut result = match windows_check(&file, path) {
        Err(code) => {
            json!({"status":match code{0x800b0100=>"no-signature",0x800b0003=>"unsupported",_=>"failed"},
            "code":format!("0x{code:08X}")})
        }
        Ok(identity) => json!({"status":verdict(&identity,pin,day,now/86400),"name":identity.name,
            "fingerprint":identity.fingerprint}),
    };
    result["at"] = json!(now);
    result["digest"] = Value::Bool(true);
    Ok(result)
}

pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    let _reserved = crate::diagnostics::reserve(s)?;
    Catalog::ensure_root(&s.root)?;
    let id = input["id"].as_str().context("Select an item")?;
    let index = input["index"].as_u64().context("Select a file")?;
    let extra = s.supplemental(&[id.into()])?;
    let item = s
        .catalog
        .item(id)
        .or_else(|_| extra.iter().find(|x| x.id == id).context("Unknown item"))?;
    let f = item
        .files
        .get(usize::try_from(index)?)
        .context("Unknown file")?;
    ensure!(
        input["source"] == f.url && input["digest"] == f.digest && input["path"] == f.path,
        "The selected source, release or file changed. Open File evidence again."
    );
    let (dest, part) = f.paths(&crate::locations::root(s, id)?)?;
    ensure!(
        dest.is_file() && !part.try_exists()?,
        "Select a complete local file."
    );
    let pin = input["pin"].as_str().unwrap_or_default().trim();
    let mut result = verify(f, &dest, pin, input["day"].as_u64())?;
    result["source"] = json!(f.url);
    result["asset"] = json!(f.digest);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    #[ignore = "Optional cache-only check of a preinstalled Windows binary. No execution."]
    fn installed_windows_signature() -> Result<()> {
        use sha2::{Digest, Sha256};
        let path = std::path::PathBuf::from(
            std::env::var_os("VAULT_TEST_SIGNED_EXE")
                .context("Specify an installed EXE with an embedded signature")?,
        );
        let bytes = std::fs::read(&path)?;
        let asset = Asset {
            path: format!("software/{}", path.file_name().unwrap().to_string_lossy()),
            url: "https://example.invalid/local-test".into(),
            size: bytes.len() as u64,
            method: "sha256".into(),
            digest: hex::encode(Sha256::digest(bytes)),
        };
        let result = verify(&asset, &path, "", None)?;
        assert!(
            matches!(
                result["status"].as_str(),
                Some("unconfirmed" | "certificate-time")
            ),
            "{:?}",
            result["code"]
        );
        assert_eq!(result["fingerprint"].as_str().unwrap().len(), 64);
        assert!(!result["name"].as_str().unwrap().is_empty());
        println!(
            "Cache-only signed file / missing independent pin: {}",
            result["status"]
        );
        Ok(())
    }
    #[test]
    fn needs_recent_independent_identity() {
        let mut signed = Signing {
            name: "Example".into(),
            fingerprint: "c".repeat(64),
            time_ok: true,
        };
        for (day, expected) in [
            (None, "stale"),
            (Some(1), "stale"),
            (Some(42), "stale"),
            (Some(40), "matched"),
        ] {
            assert_eq!(verdict(&signed, &"C".repeat(64), day, 41), expected);
        }
        assert_eq!(verdict(&signed, "", None, 41), "unconfirmed");
        assert_eq!(
            verdict(&signed, &"a".repeat(64), Some(40), 41),
            "wrong-signer"
        );
        signed.time_ok = false;
        assert_eq!(
            verdict(&signed, &signed.fingerprint, Some(40), 41),
            "certificate-time"
        );
    }

    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn native_check_local_bytes_only() -> Result<()> {
        use sha2::{Digest, Sha256};
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("dummy.exe");
        let bytes = b"no executable content";
        std::fs::write(&path, bytes)?;
        let mut asset = Asset {
            path: "software/dummy.exe".into(),
            url: "https://github.com/example/tool/releases/download/v1/dummy.exe".into(),
            size: bytes.len() as u64,
            method: "sha256".into(),
            digest: "1".repeat(64),
        };
        assert_eq!(verify(&asset, &path, "", None)?["status"], "wrong-file");
        asset.digest = hex::encode(Sha256::digest(bytes));
        let result = verify(&asset, &path, "", None)?;
        assert!(matches!(
            result["status"].as_str(),
            Some("no-signature" | "failed" | "unsupported")
        ));
        asset.path = "software/dummy.zip".into();
        assert!(verify(&asset, &path, "", None).is_err());
        Ok(())
    }
}
