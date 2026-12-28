//! Verify independent files concurrently. Each reader stays sequential inside
//! its own file. The HDD profile starts one reader, even on large machines.
use crate::{
    catalog::{Asset, stamp},
    engine,
    runtime::{ReadProgress, Shared},
};
use anyhow::{Result, ensure};
use std::{
    fs::File,
    sync::{
        Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst},
    },
    time::Instant,
};

#[cfg(windows)]
pub(crate) fn file_id(f: &File) -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || (info.nFileIndexHigh == 0 && info.nFileIndexLow == 0)
    {
        return None;
    }
    Some(format!(
        "{}-{}-{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}
#[cfg(unix)]
pub(crate) fn file_id(f: &File) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let m = f.metadata().ok()?;
    Some(format!("{}-{}", m.dev(), m.ino()))
}
#[cfg(not(any(unix, windows)))]
pub(crate) fn file_id(_: &File) -> Option<String> {
    None
}

pub fn run(s: &Shared, files: &[(&String, &Asset)]) -> Result<usize> {
    let (seq, smart) = {
        let j = s.job.lock().unwrap();
        (j.seq, j.smart)
    };
    let count = s.tuning().readers.min(files.len());
    let next = AtomicUsize::new(0);
    let bytes = AtomicU64::new(0);
    let failed = Mutex::new(Vec::new());
    let start = Instant::now();
    {
        let mut j = s.job.lock().unwrap();
        j.phase = "Verifying".into();
        j.limit = files.iter().map(|(_, f)| f.size).sum();
        j.count = files.len();
        j.readers = vec![ReadProgress::default(); count];
    }
    let check = |slot: usize| -> Result<()> {
        while let Some(&(id, f)) = files.get(next.fetch_add(1, SeqCst)) {
            ensure!(!s.pause.load(SeqCst), "Paused");
            s.db.file_state(seq, &f.path, "working", "")?;
            let mut fp = engine::open(&f.paths(&crate::locations::root(s, id)?)?.0, false)?;
            let meta = fp.metadata()?;
            let time = stamp(&meta);
            let identity = file_id(&fp);
            let can_reuse = time > 0 && meta.len() == f.size && identity.is_some();
            let key = identity.as_deref().unwrap_or("");
            let completed = can_reuse && s.db.has_verification(&f.path, &f.digest, time, key)?;
            if completed
                || (smart && can_reuse && s.db.cached_check(&f.path, &f.digest, time, key)?)
            {
                if !completed {
                    s.db.remember_verification(&f.path, &f.digest, time, key)?;
                }
                s.db.file_state(seq, &f.path, "verified", if completed {"Previously checked in this scan. File identity, size and modification time match."} else {"Unchanged since a previous successful check. Contents were not reread."})?;
                let mut j = s.job.lock().unwrap();
                j.reused += 1;
                j.saved_reads += f.size;
                j.index += 1;
                j.checked += f.size;
                continue;
            }
            {
                let mut j = s.job.lock().unwrap();
                j.file = f.path.clone();
                j.current = id.clone();
                j.readers[slot] = ReadProgress {
                    file: f.path.clone(),
                    done: 0,
                    size: f.size,
                    ..Default::default()
                };
            }
            let mut previous = 0;
            let file_start = Instant::now();
            let mut progress = |n: u64, offset: u64| {
                let mut j = s.job.lock().unwrap();
                if previous == 0 {
                    j.saved_reads += offset;
                    j.checked += offset;
                    previous = offset;
                }
                let delta = n - previous;
                previous = n;
                j.checked += delta;
                let reader = &mut j.readers[slot];
                reader.done = n;
                reader.offset = offset;
                let seconds = file_start.elapsed().as_secs_f64();
                if seconds >= 0.25 {
                    reader.rate = ((n - offset) as f64 / seconds) as u64;
                }
                let read = bytes.fetch_add(delta, SeqCst) + delta;
                let elapsed = start.elapsed().as_secs_f64();
                if elapsed >= 0.25 {
                    j.speed = (read as f64 / elapsed) as u64;
                }
            };
            let ok = if can_reuse && f.method == "sha256" && f.size >= crate::scan::PERIOD {
                crate::scan::Cursor::new(&s.db, f, time, key).read(&mut fp, &s.pause, progress)?
            } else {
                engine::checksum(&mut fp, f, |n| {
                    ensure!(!s.pause.load(SeqCst), "Paused");
                    progress(n, 0);
                    Ok(())
                })?
            };
            ensure!(
                stamp(&fp.metadata()?) == time,
                "File changed during verification"
            );
            s.db.mark(&f.path, time, ok)?;
            if ok {
                s.db.file_state(seq, &f.path, "verified", "")?;
            } else {
                s.db.file_state(
                    seq,
                    &f.path,
                    "damaged",
                    "Size or checksum mismatch. Review Archive health.",
                )?;
            }
            if ok && can_reuse {
                s.db.remember_verification(&f.path, &f.digest, time, key)?;
            } else if !ok {
                failed.lock().unwrap().push(f.path.clone());
                s.db.event(&format!("Checksum failed for {}", f.path));
            }
            let mut j = s.job.lock().unwrap();
            j.index += 1;
            j.readers[slot] = ReadProgress::default();
        }
        Ok(())
    };
    std::thread::scope(|scope| -> Result<()> {
        let handles: Vec<_> = (0..count)
            .map(|slot| scope.spawn(move || check(slot)))
            .collect();
        for h in handles {
            h.join()
                .map_err(|_| anyhow::anyhow!("Verification worker stopped"))??;
        }
        Ok(())
    })?;
    let errors = failed.into_inner().unwrap();
    ensure!(
        errors.is_empty(),
        "{} checksum failures. Inspect Archive health. First failure in {}",
        errors.len(),
        errors[0]
    );
    Ok(files.len())
}
