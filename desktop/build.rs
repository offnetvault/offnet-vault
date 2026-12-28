use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf, process::Command};

// Draw the three orange layers of the Vault mark at native icon sizes.
fn icon() -> Vec<u8> {
    let sizes = [16u32, 32, 48, 64, 128];
    let mut data = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let mut layer = Vec::new();
        for field in [40, n, 2 * n, 0x00200001, 0, 4 * n * n, 0, 0, 0, 0u32] {
            layer.extend(field.to_le_bytes())
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut mark = 0;
                let mut solid = 0;
                for sub in 0..16 {
                    let dx = ((x * 4 + sub % 4) as f64 + 0.5) * 10.0 / n as f64 - 20.0;
                    let dy = ((y * 4 + sub / 4) as f64 + 0.5) * 10.0 / n as f64;
                    let h = dx.abs() * 0.53;
                    let on = h + (dy - 11.).abs() <= 10.
                        || [20., 29.].iter().any(|c| {
                            h <= 10. && dy >= c - 10. + h && dy >= c + 4.5 - h && dy <= c + 10. - h
                        });
                    if on {
                        mark += 1
                    }
                    if on
                        || (dx.abs() - 13.).max(0.).powi(2)
                            + ((dy - 20.).abs() - 13.).max(0.).powi(2)
                            <= 42.
                    {
                        solid += 1
                    }
                }
                for (base, accent) in [(31, 80), (26, 139), (23, 255)] {
                    layer.push((base + (accent - base) * mark / solid.max(1)) as u8);
                }
                layer.push((solid * 255 / 16) as u8)
            }
        }
        layer.resize(layer.len() + (n.div_ceil(32) * 4 * n) as usize, 0);
        data.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        data.extend((layer.len() as u32).to_le_bytes());
        data.extend(((6 + 16 * sizes.len() + images.len()) as u32).to_le_bytes());
        images.extend(layer);
    }
    data.extend(images);
    data
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let engine = "../target/release/offline-vault.exe";
    println!("cargo:rerun-if-changed={engine}");
    let bytes = fs::read(engine).expect("Build the release service before the desktop app");
    println!(
        "cargo:rustc-env=VAULT_SERVICE_SHA={:X}",
        Sha256::digest(bytes)
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let bin = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = fs::read_dir(bin)
        .expect("Windows 10 or 11 SDK")
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("x64 Resource Compiler");
    fs::write(out.join("vault.ico"), icon()).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    // Build metadata belongs in the display strings, never the numeric resource.
    let numeric = format!(
        "{},{},{}",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let resource = format!(
        "1 ICON \"vault.ico\"\n1 VERSIONINFO\nFILEVERSION {numeric},0\nPRODUCTVERSION {numeric},0\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN\nVALUE \"FileDescription\", \"Offline Vault\"\nVALUE \"ProductName\", \"Offline Vault\"\nVALUE \"FileVersion\", \"{version}\"\nVALUE \"ProductVersion\", \"{version}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x0409, 1200\nEND\nEND\n"
    );
    let resource = if cfg!(feature = "private-setup") {
        fs::write(out.join("setup.manifest"), include_bytes!("setup.manifest")).unwrap();
        println!("cargo:rerun-if-changed=setup.manifest");
        println!("cargo:rustc-link-arg-bin=vault-setup=/MANIFEST:NO");
        format!(
            "1 24 \"setup.manifest\"\n{}",
            resource.replace("Offline Vault", "Offline Vault Setup")
        )
    } else {
        resource
    };
    fs::write(out.join("vault.rc"), resource).unwrap();
    assert!(
        Command::new(rc)
            .current_dir(&out)
            .args(["/nologo", "vault.rc"])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", out.join("vault.res").display());
}
