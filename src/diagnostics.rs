//! Bounded, user-initiated local measurements. No downloads, benchmark files,
//! external tools, settings changes or verification marks.
use crate::{
    catalog::{self, Catalog, PIECE},
    engine,
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use rayon::prelude::*;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    hint::black_box,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::{Duration, Instant},
};

const SAMPLE: u64 = 8 * PIECE;
pub(crate) struct Reservation<'a>(&'a AtomicBool);
impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}
fn speed(bytes: u64, elapsed: Duration) -> u64 {
    (bytes as f64 / elapsed.as_secs_f64().max(0.000001)) as u64
}
fn median(mut run: impl FnMut()) -> u64 {
    let mut values = [0; 3];
    for v in &mut values {
        let now = Instant::now();
        run();
        *v = speed(SAMPLE, now.elapsed());
    }
    values.sort_unstable();
    values[1]
}

// One block-aligned read at a time. No raw volume handle and no cache flush.
// A larger sample is only available through the explicit comparison choice.
const COMPARISON: u64 = 64 * PIECE;
const REFERENCE: &str = "Library/gutenberg_en_all_2025-11.zim";

#[derive(Clone, Copy)]
pub enum DriveTest {
    Off,
    Quick,
    Compare,
}
impl DriveTest {
    pub fn parse(input: &Value) -> Result<Self> {
        let read = input["readDrive"].as_bool().context("Select test scope")?;
        let compare = input
            .get("compareDrive")
            .map(|v| v.as_bool().context("Select comparison mode"))
            .transpose()?
            .unwrap_or(false);
        ensure!(!compare || read, "Drive comparison requires a drive sample");
        Ok(if compare {
            Self::Compare
        } else if read {
            Self::Quick
        } else {
            Self::Off
        })
    }
}

fn open_direct(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_NO_BUFFERING, FILE_SHARE_READ};
        options
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_NO_BUFFERING);
    }
    #[cfg(not(windows))]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_DIRECT);
    let file = options.open(path)?;
    #[cfg(not(windows))]
    if !crate::mounts::reads_directly(&file) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    Ok(file)
}
fn sample_reads(path: &std::path::Path, length: u64, compare: bool) -> Result<Value> {
    use std::io::Read;
    let bytes = if compare { COMPARISON } else { SAMPLE };
    ensure!(length >= bytes, "File too small for this sample");
    const ALIGN: usize = 65536;
    let mut storage = vec![0; PIECE as usize + ALIGN];
    let offset = storage.as_ptr().align_offset(ALIGN);
    ensure!(offset < ALIGN, "Drive buffer alignment unavailable");
    let buf = &mut storage[offset..offset + PIECE as usize];
    let mut rates = Vec::new();
    for _ in 0..if compare { 3 } else { 1 } {
        // The normal read guard holds this file against replacement for all passes.
        let mut fp = open_direct(path)
            .context("This location does not support a direct read. No drive speed recorded.")?;
        let meta = fp.metadata()?;
        ensure!(meta.is_file() && meta.len() == length, "Sample changed");
        let start = Instant::now();
        for _ in 0..bytes / PIECE {
            // A short direct read cannot safely be retried at an unaligned address.
            ensure!(
                fp.read(buf)
                    .context("Could not bypass the file cache. No drive speed recorded.")?
                    == buf.len(),
                "Incomplete drive sample"
            );
            black_box(&buf);
        }
        rates.push(speed(bytes, start.elapsed()));
    }
    let mut sorted = rates.clone();
    sorted.sort_unstable();
    Ok(json!({"rate":sorted[sorted.len()/2],"passes":rates,"bytes":bytes,"direct":true}))
}

fn sample_drive(s: &Shared, compare: bool) -> Result<Value> {
    Catalog::ensure_root(&s.root)?;
    let (_, summary, rows) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
    ensure!(
        !summary.blocked,
        "Another program is using the archive. Wait for it to finish."
    );
    let bytes = if compare { COMPARISON } else { SAMPLE };
    let Some((asset, _)) = s
        .catalog
        .files()
        .zip(rows)
        .filter(|(f, row)| {
            f.size >= bytes && (row["state"] == "present" || row["state"] == "verified")
        })
        .min_by_key(|(f, _)| compare && f.path != REFERENCE)
    else {
        return Ok(Value::Null);
    };
    let (path, partial) = asset.paths(&s.root)?;
    let guard = engine::open(&path, false)?;
    ensure!(
        guard.metadata()?.len() == asset.size && !partial.try_exists()?,
        "The sample changed during review."
    );
    let mut result = sample_reads(&path, asset.size, compare)?;
    ensure!(
        guard.metadata()?.len() == asset.size && !partial.try_exists()?,
        "The sample changed during the test."
    );
    result["file"] = json!(asset.filename());
    Ok(result)
}
pub(crate) fn reserve(s: &Shared) -> Result<Reservation<'_>> {
    let _guard = s.gate.lock().unwrap();
    ensure!(
        !s.job.lock().unwrap().active && s.plan.lock().unwrap().is_none(),
        "Wait for an idle vault without a schedule."
    );
    ensure!(
        !s.diagnosing.swap(true, SeqCst),
        "A local test is already running."
    );
    Ok(Reservation(&s.diagnosing))
}
pub fn run(s: &Shared, scope: DriveTest) -> Result<Value> {
    let _reservation = reserve(s)?;
    let profile = s.tuning();
    let pool = s.pool();
    let data: Vec<u8> = (0..SAMPLE).map(|i| (i ^ (i >> 19)) as u8).collect();
    let hash = || {
        black_box(Sha256::digest(&data));
    };
    let block = |bytes: &[u8]| {
        black_box(Sha1::digest(bytes));
    };
    let single = || data.chunks(PIECE as usize).for_each(block);
    let parallel = || pool.install(|| data.par_chunks(PIECE as usize).for_each(block));
    hash();
    single();
    parallel();
    let full = median(hash);
    let one = median(single);
    let many = median(parallel);
    let compare = matches!(scope, DriveTest::Compare);
    let requested = !matches!(scope, DriveTest::Off);
    let read = if requested {
        sample_drive(s, compare)?
    } else {
        Value::Null
    };
    Ok(
        json!({"profile":profile,"bytes":SAMPLE,"full":full,"one":one,"parallel":many,"read":read,"requested":requested,"comparison":compare}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_requires_explicit_opt_in() {
        for v in [
            json!({}),
            json!({"readDrive":false,"compareDrive":true}),
            json!({"readDrive":true,"compareDrive":1}),
        ] {
            assert!(DriveTest::parse(&v).is_err());
        }
        assert!(matches!(
            DriveTest::parse(&json!({"readDrive":false})),
            Ok(DriveTest::Off)
        ));
        assert!(matches!(
            DriveTest::parse(&json!({"readDrive":true})),
            Ok(DriveTest::Quick)
        ));
        assert!(matches!(
            DriveTest::parse(&json!({"readDrive":true,"compareDrive":true})),
            Ok(DriveTest::Compare)
        ));
    }
    #[test]
    fn direct_read_refuses_short_or_missing_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sample.bin");
        assert!(sample_reads(&path, SAMPLE, false).is_err());
        assert!(!path.exists());
        std::fs::write(&path, b"small")?;
        assert!(sample_reads(&path, SAMPLE, false).is_err());
        assert!(sample_reads(&path, 5, true).is_err());
        assert_eq!(std::fs::read(&path)?, b"small");
        Ok(())
    }
}
