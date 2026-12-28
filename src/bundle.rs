//! Reader for the two exact, hash-pinned b13368 ZIPs. No general archive
//! input or extraction paths are accepted. Only the server and its DLLs
//! are staged in a new private working folder for one launch.
use crate::{catalog::Asset, engine};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashSet,
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub fn locked(root: &Path, asset: &Asset) -> Result<(PathBuf, File)> {
    let (path, partial) = asset.paths(root)?;
    ensure!(
        asset.method == "sha256" && !partial.try_exists()?,
        "Expected one finished SHA-256 file."
    );
    let file = engine::open(&path, false)?;
    ensure!(
        file.metadata()?.len() == asset.size,
        "Missing or incomplete local file."
    );
    Ok((path, file))
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (head, tail) = input.split_at_checked(n).context("Truncated runtime")?;
    *input = tail;
    Ok(head)
}
fn unpack(mut data: &[u8], out: &Path) -> Result<Vec<File>> {
    let mut found = HashSet::new();
    let mut total = 0usize;
    let mut locks = Vec::new();
    while data.starts_with(b"PK\x03\x04") {
        let h = take(&mut data, 30)?;
        let short = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as usize;
        let long = |i| short(i) + (short(i + 2) << 16);
        ensure!(
            short(6) == 0 && short(8) == 8,
            "Unsupported runtime ZIP format."
        );
        let name = std::str::from_utf8(take(&mut data, short(26))?)?;
        ensure!(
            name.len() < 128
                && name
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                && found.insert(name.to_ascii_lowercase()),
            "Unexpected runtime filename"
        );
        take(&mut data, short(28))?;
        let body = take(&mut data, long(18))?;
        if name != "llama-server.exe" && !name.ends_with(".dll") && !name.starts_with("LICENSE-") {
            continue;
        }
        let expected = long(22);
        total += expected;
        ensure!(total <= 100 * 1024 * 1024 && expected <= 24 * 1024 * 1024 && found.len() <= 128);
        let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(body, expected)
            .map_err(|_| anyhow::anyhow!("Cannot unpack local runtime file"))?;
        ensure!(bytes.len() == expected);
        let path = out.join(name);
        let mut fp = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        fp.write_all(&bytes)?;
        drop(fp);
        let mut fp = engine::open(&path, false)?;
        let mut check = Vec::new();
        (&mut fp)
            .take(expected as u64 + 1)
            .read_to_end(&mut check)?;
        ensure!(check == bytes, "Runtime changed after writing.");
        locks.push(fp);
    }
    ensure!(
        data.starts_with(b"PK\x01\x02")
            && [
                "llama-server.exe",
                "llama-server-impl.dll",
                "llama.dll",
                "ggml.dll"
            ]
            .iter()
            .all(|x| found.contains(*x)),
        "Incomplete runtime ZIP"
    );
    Ok(locks)
}
pub fn stage(root: &Path, zip: &Asset, out: &Path) -> Result<Vec<File>> {
    use sha2::{Digest, Sha256};
    let (_, fp) = locked(root, zip)?;
    ensure!(zip.size <= 40 * 1024 * 1024);
    let mut data = Vec::new();
    fp.take(zip.size + 1).read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 == zip.size && hex::encode(Sha256::digest(&data)) == zip.digest,
        "Runtime archive does not match its catalog SHA-256."
    );
    unpack(&data, out)
}
#[test]
fn reject_unexpected_member() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for name in ["../outside.dll", "a\\b.dll", "x:y.dll", "file.dll", ""] {
        let mut data = vec![0; 30];
        data[..4].copy_from_slice(b"PK\x03\x04");
        data[8] = 8;
        data[26] = name.len() as u8;
        data.extend_from_slice(name.as_bytes());
        assert!(unpack(&data, dir.path()).is_err());
    }
    assert_eq!(dir.path().read_dir()?.count(), 0);
    Ok(())
}
#[test]
#[ignore = "Read the pinned CPU and Vulkan ZIPs into temporary folders without executing them"]
fn local_runtime_zips() -> Result<()> {
    let cat = crate::catalog::Catalog::open()?;
    for zip in &cat.item("llama-win")?.files {
        let dir = tempfile::tempdir()?;
        let _locks = stage(Path::new("X:/OfflineVault"), zip, dir.path())?;
        assert!(dir.path().join("llama-server.exe").is_file());
        assert!(!dir.path().join("llama-cli.exe").exists());
    }
    Ok(())
}
