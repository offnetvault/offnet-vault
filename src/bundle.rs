//! Reader for the exact, hash-pinned b13368 packages. No general archive
//! input or extraction paths are accepted. Only the server and its libraries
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

pub const SERVER: &str = if cfg!(windows) {
    "llama-server.exe"
} else {
    "llama-server"
};
// Never use a folder from the package. The first letter keeps out hidden files.
fn plain_name(name: &str) -> bool {
    name.len() < 128
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
// Write a new file, then hold the bytes that were really saved.
fn place(out: &Path, name: &str, bytes: &[u8]) -> Result<File> {
    let path = out.join(name);
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(not(windows))]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o700);
    options.open(&path)?.write_all(bytes)?;
    let mut fp = engine::open(&path, false)?;
    let mut check = Vec::new();
    (&mut fp)
        .take(bytes.len() as u64 + 1)
        .read_to_end(&mut check)?;
    ensure!(check == bytes, "Runtime changed after writing.");
    Ok(fp)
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
            plain_name(name) && found.insert(name.to_ascii_lowercase()),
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
        locks.push(place(out, name, &bytes)?);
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
// The Linux packages. The server looks for its libraries beside itself, so
// everything goes into one folder. Libraries have short names that point to
// the full one.
#[cfg(not(windows))]
fn unpack_tar(data: &[u8], out: &Path) -> Result<Vec<File>> {
    const LIMIT: usize = 400 * 1024 * 1024;
    let mut body = data;
    let head = take(&mut body, 10)?;
    ensure!(
        head.starts_with(&[0x1f, 0x8b, 8]) && head[3] & !8 == 0,
        "Unsupported runtime package."
    );
    if head[3] & 8 != 0 {
        let name = body.iter().position(|&b| b == 0);
        take(&mut body, name.context("Truncated runtime")? + 1)?;
    }
    let (body, end) = body.split_last_chunk::<8>().context("Truncated runtime")?;
    let size = u32::from_le_bytes([end[4], end[5], end[6], end[7]]) as usize;
    ensure!(size <= LIMIT, "Unsupported runtime package.");
    let tar = miniz_oxide::inflate::decompress_to_vec_with_limit(body, size)
        .map_err(|_| anyhow::anyhow!("Cannot unpack local runtime file"))?;
    ensure!(tar.len() == size, "Truncated runtime");
    let library = |n: &str| n.starts_with("lib") && (n.ends_with(".so") || n.contains(".so."));
    let mut input = tar.as_slice();
    let mut found = HashSet::new();
    let mut links = Vec::new();
    let mut locks = Vec::new();
    while input.first().is_some_and(|&b| b != 0) {
        let head = take(&mut input, 512)?;
        let text = |from: usize, len: usize| {
            let field = &head[from..from + len];
            std::str::from_utf8(field.split(|&b| b == 0).next().unwrap_or_default())
        };
        let size = usize::from_str_radix(text(124, 12)?.trim(), 8)?;
        let bytes = take(&mut input, size)?;
        take(&mut input, size.next_multiple_of(512) - size)?;
        let name = text(0, 100)?.rsplit('/').next().unwrap_or_default();
        if name != SERVER && !library(name) && !name.starts_with("LICENSE") {
            continue;
        }
        ensure!(
            plain_name(name) && found.insert(name.to_owned()) && found.len() <= 128,
            "Unexpected runtime filename"
        );
        match head[156] {
            b'0' | 0 => locks.push(place(out, name, bytes)?),
            b'2' => links.push((name.to_owned(), text(157, 100)?.to_owned())),
            _ => anyhow::bail!("Unsupported runtime package."),
        }
    }
    ensure!(found.contains(SERVER), "Incomplete runtime package");
    for (name, target) in links {
        ensure!(
            name != target && library(&name) && library(&target) && found.contains(&target),
            "Unexpected runtime filename"
        );
        std::os::unix::fs::symlink(target, out.join(name))?;
    }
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
    #[cfg(not(windows))]
    if zip.path.ends_with(".tar.gz") {
        return unpack_tar(&data, out);
    }
    unpack(&data, out)
}
#[cfg(all(test, not(windows)))]
mod tar_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn package(rows: &[(&str, u8, &str, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, kind, target, body) in rows {
            let mut head = [0u8; 512];
            head[..name.len()].copy_from_slice(name.as_bytes());
            let size = format!("{:011o}", body.len());
            head[124..135].copy_from_slice(size.as_bytes());
            head[156] = *kind;
            head[157..157 + target.len()].copy_from_slice(target.as_bytes());
            tar.extend_from_slice(&head);
            tar.extend_from_slice(body);
            tar.resize(tar.len().next_multiple_of(512), 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut out = vec![0x1f, 0x8b, 8, 8, 0, 0, 0, 0, 0, 3];
        out.extend_from_slice(b"runtime.tar\0");
        out.extend(miniz_oxide::deflate::compress_to_vec(&tar, 6));
        out.extend([0; 4]);
        out.extend((tar.len() as u32).to_le_bytes());
        out
    }
    const HOST: (&str, u8, &str, &[u8]) = ("llama/llama-server", b'0', "", b"server");

    #[test]
    fn keeps_the_server_and_its_libraries_together() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = package(&[
            ("llama/", b'5', "", b""),
            HOST,
            ("llama/llama-cli", b'0', "", b"not needed"),
            ("llama/libllama.so", b'2', "libllama.so.0", b""),
            ("llama/libllama.so.0", b'2', "libllama.so.0.1", b""),
            ("llama/libllama.so.0.1", b'0', "", &[7; 1000]),
            ("llama/LICENSE", b'0', "", b"terms"),
        ]);
        let locks = unpack_tar(&data, dir.path())?;
        assert_eq!(locks.len(), 3);
        assert_eq!(std::fs::read(dir.path().join("libllama.so"))?, [7; 1000]);
        assert!(!dir.path().join("llama-cli").exists());
        let mode = dir.path().join(SERVER).metadata()?.permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        Ok(())
    }
    #[test]
    fn refuses_odd_members() -> Result<()> {
        for bad in [
            ("libx.so", b'2', "/etc/passwd", &b""[..]),
            ("libx.so", b'2', "../libx.so", b""),
            ("libx.so", b'2', "libx.so", b""),
            ("libx.so", b'2', "libother.so", b""),
            ("libx.so", b'1', "llama-server", b""),
            ("lib x.so", b'0', "", b"x"),
            ("other/llama-server", b'0', "", b"twice"),
        ] {
            let dir = tempfile::tempdir()?;
            assert!(
                unpack_tar(&package(&[HOST, bad]), dir.path()).is_err(),
                "{bad:?}"
            );
        }
        let dir = tempfile::tempdir()?;
        assert!(unpack_tar(&package(&[]), dir.path()).is_err());
        let good = package(&[HOST]);
        for cut in [5, 30, good.len() - 9, good.len() - 1] {
            assert!(unpack_tar(&good[..cut], dir.path()).is_err());
        }
        assert_eq!(dir.path().read_dir()?.count(), 0);
        Ok(())
    }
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
