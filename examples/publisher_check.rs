//! Offline developer check. Reads only the three staged programs and their
//! runtime manifest. No signing, downloads, program execution or trust changes.
#[path = "../src/signer/authenticode.rs"]
mod authenticode;
use anyhow::{Context, Result, bail, ensure};
use authenticode::{Signing, windows_check};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::Read,
    path::Path,
};

const KIT: &str = concat!("Offline-Vault-", env!("CARGO_PKG_VERSION"), "-Windows-x64");

#[derive(Default)]
struct Options {
    candidate: bool,
    cert: Option<String>,
}

fn options(args: impl IntoIterator<Item = String>) -> Result<Options> {
    let mut opts = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--candidate" if !opts.candidate => opts.candidate = true,
            "--certificate-sha256" if opts.cert.is_none() => {
                let value = args.next().context("Missing certificate SHA-256")?;
                ensure!(
                    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
                    "Expected 64 hex digits for the independently verified certificate SHA-256"
                );
                opts.cert = Some(value);
            }
            _ => bail!("Expected [--candidate] [--certificate-sha256 HEX]"),
        }
    }
    Ok(opts)
}

// Hold each input open without write/delete sharing while inspecting the set.
struct Input {
    file: File,
    bytes: Vec<u8>,
}

fn read_input(root: &Path, relative: &str, limit: u64) -> Result<Input> {
    let mut path = root.to_path_buf();
    for part in Path::new(relative) {
        path.push(part);
        let meta = fs::symlink_metadata(&path)?;
        ensure!(!meta.is_symlink(), "Unexpected link in staged path");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Unexpected reparse point in staged path"
            );
        }
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1).custom_flags(0x00200000);
    }
    let mut file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && (1..=limit).contains(&meta.len()),
        "Invalid input size or type"
    );
    let mut bytes = Vec::new();
    (&mut file).take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == meta.len(),
        "Input changed while reading"
    );
    Ok(Input { file, bytes })
}

fn digest(bytes: &[u8]) -> String {
    format!("{:X}", Sha256::digest(bytes))
}

// A consistency check on our build format. This does not replace signature,
// release digest or complete private kit verification.
fn linked(service: &[u8], launcher: &[u8], setup: &[u8], manifest: &str) -> Result<()> {
    let sha = digest(service);
    let mut rows = manifest.lines().filter(|line| {
        line.split_whitespace()
            .last()
            .is_some_and(|s| s.eq_ignore_ascii_case("OfflineVault.exe"))
    });
    ensure!(
        rows.next() == Some(format!("{sha} OfflineVault.exe").as_str()) && rows.next().is_none(),
        "Service manifest entry missing, duplicated or stale"
    );
    ensure!(
        launcher.windows(sha.len()).any(|w| w == sha.as_bytes()),
        "Rebuild launcher after finalizing the service"
    );
    for (name, data) in [("service", service), ("launcher", launcher)] {
        ensure!(
            !data.is_empty()
                && setup
                    .windows(data.len())
                    .filter(|w| *w == data)
                    .take(2)
                    .count()
                    == 1,
            "Setup must contain exactly one copy of the final {name}"
        );
    }
    Ok(())
}

fn publisher(check: Result<Signing, u32>, expected: Option<&str>) -> Result<()> {
    let identity = match check {
        Err(0x800b0100) => bail!("unsigned"),
        Err(0x800b0003) => bail!("unsupported file or provider"),
        Err(code) => bail!("offline Windows trust check failed (0x{code:08X})"),
        Ok(id) => id,
    };
    ensure!(
        identity.time_ok,
        "certificate outside current validity period"
    );
    ensure!(!identity.name.trim().is_empty(), "missing signer name");
    let expected = expected.context("no independently confirmed certificate SHA-256")?;
    ensure!(
        identity.fingerprint.eq_ignore_ascii_case(expected),
        "unexpected signing certificate"
    );
    Ok(())
}

fn main() -> Result<()> {
    let opts = options(env::args().skip(1))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = if opts.candidate {
        "local/publisher-candidate"
    } else {
        "dist"
    };
    let kit = format!("{dir}/{KIT}");
    let mut inputs = Vec::new();
    let mut matched = true;
    println!(
        "Offline publisher review. No timestamp, online revocation or SmartScreen assessment."
    );
    if opts.cert.is_none() {
        println!("No publisher certificate pin supplied. Reporting only.");
    }
    for (role, relative) in [
        ("Service", format!("{kit}/App/OfflineVault.exe")),
        ("Launcher", format!("{kit}/Offline Vault.exe")),
        ("Setup", format!("{kit}-Setup.exe")),
    ] {
        let input = read_input(root, &relative, 96 * 1024 * 1024)
            .with_context(|| format!("Read {role}"))?;
        let status = windows_check(&input.file, &root.join(&relative));
        print!("{role} SHA-256 {}  ", digest(&input.bytes));
        match publisher(status, opts.cert.as_deref()) {
            Ok(()) => println!("certificate matches"),
            Err(err) => {
                matched = false;
                println!("BLOCKED ({err})");
            }
        }
        inputs.push(input);
    }
    let manifest = read_input(root, &format!("{kit}/App/SHA256SUMS.txt"), 8192)?;
    linked(
        &inputs[0].bytes,
        &inputs[1].bytes,
        &inputs[2].bytes,
        std::str::from_utf8(&manifest.bytes)?,
    )?;
    println!("Service manifest entry, launcher digest and both embedded programs agree.");
    ensure!(
        matched,
        "Publisher verification incomplete. Do not distribute or retry blocked Setup."
    );
    println!(
        "All three certificate checks passed. Separate timestamp, package and release review still required."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fixed_locations_and_complete_certificate_pins() {
        let parse = |items: &[&str]| options(items.iter().map(|s| s.to_string()));
        let pin = "Ac".repeat(32);
        let good = parse(&["--candidate", "--certificate-sha256", &pin]).unwrap();
        assert!(good.candidate);
        assert_eq!(good.cert.as_ref(), Some(&pin));
        assert!(!parse(&[]).unwrap().candidate);
        for args in [
            vec!["--candidate", "--candidate"],
            vec!["--certificate-sha256"],
            vec!["--certificate-sha256", "XYZ"],
            vec!["--certificate-sha256", &"gg".repeat(32)],
            vec!["--certificate-sha256", &pin, "--certificate-sha256", &pin],
            vec!["--candidate", "other-folder"],
        ] {
            assert!(parse(&args).is_err());
        }
    }

    #[test]
    fn only_current_matching_confirmed_identity_passes() {
        let pin = "AB".repeat(32);
        let signed = || Signing {
            name: "Fixture".into(),
            fingerprint: pin.to_lowercase(),
            time_ok: true,
        };
        let expected = Some(pin.as_str());
        assert!(publisher(Ok(signed()), expected).is_ok());
        assert!(publisher(Ok(signed()), None).is_err());
        assert!(publisher(Ok(signed()), Some(&"00".repeat(32))).is_err());
        assert!(
            publisher(
                Ok(Signing {
                    time_ok: false,
                    ..signed()
                }),
                expected
            )
            .is_err()
        );
        assert!(
            publisher(
                Ok(Signing {
                    name: String::new(),
                    ..signed()
                }),
                expected
            )
            .is_err()
        );
        for code in [0x800b0100, 0x800b0003, 0x800b0109] {
            assert!(publisher(Err(code), expected).is_err());
        }
    }

    #[test]
    fn changed_service_requires_new_launcher_manifest_and_setup() {
        let old = b"before";
        let new = b"after";
        let launcher = format!("window-{}", digest(new));
        let old_launcher = format!("window-{}", digest(old));
        let row = format!("{} OfflineVault.exe\r\n", digest(new));
        let setup = format!("setup-after-{launcher}");
        let check = |l: &str, s: &str, m: &str| linked(new, l.as_bytes(), s.as_bytes(), m);
        assert!(check(&launcher, &setup, &row).is_ok());
        assert!(check(&launcher, &setup, "").is_err());
        assert!(check(&launcher, &setup, &row.repeat(2)).is_err());
        assert!(check(&launcher, &setup, &row.replace(&digest(new), &digest(old))).is_err());
        assert!(check(&old_launcher, &format!("setup-after-{old_launcher}"), &row).is_err());
        assert!(check(&launcher, &format!("setup-before-{launcher}"), &row).is_err());
        assert!(check(&launcher, &format!("setup-after-{old_launcher}"), &row).is_err());
        assert!(check(&launcher, &format!("{setup}-after"), &row).is_err());
        assert!(check(&launcher, &format!("{setup}-{launcher}"), &row).is_err());
    }

    #[test]
    fn files_must_be_present_and_bounded() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        assert!(read_input(path, "test.exe", 2).is_err());
        fs::write(path.join("test.exe"), b"")?;
        assert!(read_input(path, "test.exe", 2).is_err());
        fs::write(path.join("test.exe"), b"abc")?;
        assert!(read_input(path, "test.exe", 2).is_err());
        let input = read_input(path, "test.exe", 3)?;
        assert_eq!(input.bytes, b"abc");
        #[cfg(windows)]
        assert!(
            File::options()
                .write(true)
                .open(path.join("test.exe"))
                .is_err()
        );
        Ok(())
    }
}
