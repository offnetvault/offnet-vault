use crate::{
    catalog::{Asset, Catalog, PIECE, Pieces, plain, stamp},
    net,
    runtime::{Progress, Shared},
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{StreamExt, stream};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};
use tokio::{
    runtime::Handle,
    time::{sleep, timeout},
};

pub(crate) fn open(p: &Path, write: bool) -> Result<File> {
    open_checked(p, write, false)
}
pub(crate) fn open_existing_writer(p: &Path) -> Result<File> {
    open_checked(p, true, true)
}
// Windows refuses to open a file while someone else writes it. On Linux both
// sides have to ask: one writer alone, or any number of readers.
#[cfg(not(windows))]
pub(crate) fn hold(f: &File, alone: bool) -> std::io::Result<()> {
    use fs2::FileExt;
    // Another part of the app can look at the same file for a moment.
    for wait in [0, 10, 20, 40, 80, 150] {
        std::thread::sleep(Duration::from_millis(wait));
        let result = if alone {
            FileExt::try_lock_exclusive(f)
        } else {
            FileExt::try_lock_shared(f)
        };
        match result {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            // A few network folders have no locks. Reading works without one.
            Err(_) if !alone => return Ok(()),
            other => return other,
        }
    }
    Err(std::io::ErrorKind::WouldBlock.into())
}
fn open_checked(p: &Path, write: bool, existing: bool) -> Result<File> {
    plain(p)?;
    let mut o = OpenOptions::new();
    o.read(true).write(write).create(write && !existing);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(1);
    }
    let busy = || {
        format!(
            "Could not lock {}. Wait for any previous transfer.",
            p.display()
        )
    };
    let f = o.open(p).with_context(busy)?;
    #[cfg(not(windows))]
    hold(&f, write).with_context(busy)?;
    ensure!(f.metadata()?.is_file());
    if write {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
            };
            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            ensure!(
                unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } != 0
                    && info.nNumberOfLinks == 1,
                "Unexpected hard link"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(f.metadata()?.nlink() == 1, "Unexpected hard link");
        }
    }
    Ok(f)
}
pub(crate) fn checksum(
    fp: &mut File,
    f: &Asset,
    mut progress: impl FnMut(u64) -> Result<()>,
) -> Result<bool> {
    fp.rewind()?;
    if fp.metadata()?.len() != f.size {
        return Ok(false);
    }
    hash_stream(fp, f, &mut progress, None, None)
}
// Read sequentially while the other handle appends. EOF is temporary until
// the single writer signals completion or drops its channel on failure.
fn hash_stream(
    fp: &mut File,
    f: &Asset,
    mut progress: impl FnMut(u64) -> Result<()>,
    writer: Option<std::sync::mpsc::Receiver<()>>,
    prefix: Option<(&Shared, &Pieces, u64)>,
) -> Result<bool> {
    let mut sha = Sha256::new();
    let mut blob = Sha1::new();
    let git = f.method == "git-blob-sha1";
    ensure!(git || f.method == "sha256");
    if git {
        blob.update(format!("blob {}\0", f.size))
    }
    progress(0)?;
    let mut finished = writer.is_none();
    let mut n = if finished {
        f.size
    } else {
        fp.metadata()?.len()
    };
    // Only validate complete old Kiwix blocks here. A mirror supplies the
    // remainder of a short block and segment() validates the joined bytes.
    let aligned = prefix.map_or(0, |(_, _, len)| len / PIECE * PIECE);
    let batch = if aligned > 0 { 4 * PIECE } else { PIECE };
    ensure!(
        aligned <= n && n <= f.size,
        "Unexpected file length during verification"
    );
    let mut update = |bytes: &[u8]| {
        if git {
            blob.update(bytes)
        } else {
            sha.update(bytes)
        }
    };
    // Read ahead only through a length already visible on disk. Never treat
    // the moving end of a live partial as a fixed-length input.
    crate::pipeline::read(fp, n, batch as usize, |start, bytes| {
        if !finished {
            match writer.as_ref().unwrap().try_recv() {
                Ok(()) => finished = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => bail!("Writer stopped"),
                Err(_) => (),
            }
        }
        if start < aligned
            && let Some((app, pieces, _)) = prefix
        {
            let checked = bytes.len().min((aligned - start) as usize);
            app.pool()
                .install(|| {
                    rayon::join(
                        || net::blocks(pieces, start, &bytes[..checked]),
                        || update(bytes),
                    )
                })
                .0?;
        } else {
            update(bytes);
        }
        progress(start + bytes.len() as u64)
    })?;
    let mut buf = if n < f.size {
        vec![0u8; PIECE as usize]
    } else {
        Vec::new()
    };
    while !finished || n < f.size {
        if !finished {
            match writer.as_ref().unwrap().try_recv() {
                Ok(()) => finished = true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => bail!("Writer stopped"),
                Err(_) => (),
            }
        }
        let len = fp.read(&mut buf)?;
        if len == 0 {
            if finished {
                break;
            }
            match writer
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_millis(120))
            {
                Ok(()) => finished = true,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("Writer stopped"),
                Err(_) => (),
            }
            progress(n)?;
            continue;
        }
        update(&buf[..len]);
        n += len as u64;
        progress(n)?;
    }
    let digest = if git {
        hex::encode(blob.finalize())
    } else {
        hex::encode(sha.finalize())
    };
    Ok(n == f.size && digest == f.digest)
}
use crate::backup::publish;
// An inventory check, scanner or other reader can be in the way just as the
// writer closes. Never reopen the network stream to retry a local rename.
#[cfg(windows)]
fn publish_download(
    tmp: &Path,
    dest: &Path,
    asset: &Asset,
    delays: &[u64],
    mut update: impl FnMut(&str, u64) -> Result<()>,
) -> Result<()> {
    use crate::verification::file_id;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
    let sharing = |err: &std::io::Error| matches!(err.raw_os_error(), Some(32 | 33));
    let mut error = match publish(tmp, dest) {
        Ok(()) => return Ok(()),
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(sharing) => e,
        Err(e) => return Err(e),
    };
    // The original write handle was released. Recheck the bytes just once
    // under a guard that denies writers but permits a no-replace rename.
    let mut guard: Option<(File, String)> = None;
    for delay in delays {
        update("Waiting for file lock", asset.size)?;
        std::thread::sleep(Duration::from_millis(*delay));
        update("Waiting for file lock", asset.size)?;
        plain(tmp)?;
        plain(dest)?;
        ensure!(
            !dest.try_exists()?,
            "Another file appeared at {}. Both files were kept.",
            asset.path
        );
        if guard.is_none() {
            let mut file = match OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
                .open(tmp)
            {
                Ok(f) => f,
                Err(e) if sharing(&e) => {
                    error = e.into();
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let identity =
                file_id(&file).context("Cannot identify locked partial. File retained.")?;
            ensure!(
                checksum(&mut file, asset, |n| update("Verifying", n))?,
                "Partial changed during the lock. Preserved {}",
                asset.path
            );
            guard = Some((file, identity));
        }
        let (_, identity) = guard.as_ref().unwrap();
        update("Finishing file", asset.size)?;
        ensure!(
            file_id(&File::open(tmp)?).as_ref() == Some(identity),
            "Partial replaced during the lock. File retained."
        );
        match publish(tmp, dest) {
            Ok(()) => {
                ensure!(
                    file_id(&File::open(dest)?).as_ref() == Some(identity),
                    "File changed at the destination. Verify it again."
                );
                return Ok(());
            }
            Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(sharing) => error = e,
            Err(e) => return Err(e),
        }
    }
    Err(error).with_context(||format!("Windows still has {} open. Close the app using it, then review the queue. The partial is preserved.",asset.path))
}

pub fn run(s: &Shared, ids: Vec<String>, verify: bool, h: &Handle) -> Result<usize> {
    Catalog::ensure_root(&s.root)?;
    let lock = s.root.join("Kit/.transfer.lock");
    plain(&s.root.join("Kit"))?;
    let _guard = open(&lock, true)?;
    let extras = s.supplemental(&ids)?;
    let registry = crate::locations::Registry::read(s)?;
    let _roots = registry.locks(&ids)?;
    let mut pending = vec![];
    for f in s.catalog.files() {
        let (_, p) = f.paths(&s.root)?;
        if p.exists() {
            let _check = open(&p, false)?;
        }
    }
    let seq = s.job.lock().unwrap().seq;
    let mut rows = Vec::new();
    let independent = ids
        .iter()
        .all(|id| s.catalog.item(id).is_ok() || id.starts_with("extra-"));
    for id in &ids {
        let item = if let Some(extra) = extras.iter().find(|it| it.id == *id) {
            extra
        } else {
            s.catalog.item(id)?
        };
        for f in &item.files {
            let (d, t) = f.paths(&registry.for_item(s, id)?)?;
            let status = if verify {
                if d.try_exists()? {
                    ensure!(d.is_file(), "Expected a regular file at {}", f.path);
                    "queued"
                } else {
                    "absent"
                }
            } else if d.try_exists()? {
                ensure!(
                    d.metadata()?.len() == f.size && !t.exists(),
                    "File conflict in {}",
                    f.path
                );
                if item.group == "extras" || item.group == "recovery" {
                    "queued"
                } else {
                    "existing"
                }
            } else {
                "queued"
            };
            rows.push((id.as_str(), f, status));
            if status == "queued" {
                pending.push((id, f));
            }
        }
    }
    let lost = s.db.plan_files(seq, &rows, verify)?;
    if verify {
        let checked = crate::verification::run(s, &pending)?;
        ensure!(
            lost == 0,
            "{lost} previously present files disappeared. See File report."
        );
        return Ok(checked);
    }
    let mut unavailable = 0;
    let mut consecutive = 0;
    let mut completed = 0;
    let mut missing = std::collections::HashSet::new();
    for (i, (id, f)) in pending.iter().enumerate() {
        ensure!(!s.pause.load(SeqCst), "Paused");
        if missing.contains(id.as_str()) {
            s.db.file_state(
                seq,
                &f.path,
                "paused",
                "Another part of this addition was unavailable.",
            )?;
            continue;
        }
        if s.job.lock().unwrap().deferred.contains(id) {
            s.db.file_state(seq, &f.path, "paused", "Saved for later.")?;
            continue;
        }
        s.db.file_state(seq, &f.path, "working", "")?;
        match transfer_file(s, h, id, f, i + 1, pending.len()) {
            Ok(()) => {
                s.db.file_state(seq, &f.path, "verified", "")?;
                completed += 1;
                consecutive = 0;
            }
            Err(e) => {
                if s.pause.load(SeqCst) {
                    s.db.file_state(seq, &f.path, "paused", "Paused with saved bytes kept.")?;
                    return Err(e);
                }
                if e.is::<crate::downloads::Deferred>() {
                    s.db.file_state(
                        seq,
                        &f.path,
                        "paused",
                        "Saved for later. Partial bytes kept.",
                    )?;
                    continue;
                }
                let note = format!("{e:#}");
                // A timed-out file can be revisited without restarting the batch.
                let timed_out = net::network_timeout(&e);
                if independent && (net::isolated_source(&e) || timed_out) {
                    if id.starts_with("extra-") {
                        missing.insert(id.as_str());
                    }
                    if timed_out {
                        s.db.file_state(
                            seq,
                            &f.path,
                            "stopped",
                            &format!("Connection timed out. Saved bytes kept. {note}"),
                        )?;
                        s.db.event(&format!("Connection timed out for {}", f.path));
                    } else {
                        s.db.file_state(seq, &f.path, "unavailable", &note)?;
                        s.db.event(&format!("Source unavailable for {}", f.path));
                    }
                    unavailable += 1;
                    consecutive += 1;
                    ensure!(
                        consecutive < 3,
                        "Stopped after three consecutive source failures. Review the queue report."
                    );
                    continue;
                }
                s.db.file_state(seq, &f.path, "stopped", &note)?;
                return Err(e);
            }
        }
    }
    ensure!(
        unavailable == 0,
        "{} files verified. {unavailable} could not finish. See Needs attention in Downloads.",
        completed
    );
    Ok(completed)
}
fn transfer_file(
    s: &Shared,
    h: &Handle,
    id: &str,
    f: &Asset,
    index: usize,
    count: usize,
) -> Result<()> {
    let mut p = Progress::new(s, id, f, index, count);
    let root = crate::locations::root(s, id)?;
    let (d, t) = f.paths(&root)?;
    if d.exists() {
        let mut fp = open(&d, false)?;
        let ok = checksum(&mut fp, f, |n| p.update("Verifying", n))?;
        s.db.mark(&f.path, stamp(&fp.metadata()?), ok)?;
        if !ok {
            bail!("Checksum failed for {}", f.path);
        }
        return Ok(());
    }
    let confirm_location = || -> Result<()> {
        ensure!(
            f.paths(&crate::locations::root(s, id)?)? == (d.clone(), t.clone()),
            "Location changed."
        );
        Ok(())
    };
    confirm_location()?;
    fs::create_dir_all(d.parent().unwrap())?;
    confirm_location()?;
    ensure!(!d.exists(), "Destination already exists");
    let mut fp = open(&t, true)?;
    let n = fp.seek(SeekFrom::End(0))?;
    ensure!(n <= f.size, "Oversized partial left in place");
    ensure!(
        fs2::available_space(&root)? >= f.size - n + 5_000_000_000,
        "Low disk space"
    );
    {
        let mut j = s.job.lock().unwrap();
        j.resumed = n;
    }
    let mut elapsed = Duration::ZERO;
    let ok = if n < f.size {
        let mut reader = File::open(&t)?;
        std::thread::scope(|scope| -> Result<bool> {
            let (tx, rx) = std::sync::mpsc::channel();
            let (notify, failed) = tokio::sync::oneshot::channel();
            let verifier = scope.spawn(move || {
                let mut last = Instant::now();
                let mut previous = 0;
                let status = hash_stream(
                    &mut reader,
                    f,
                    |hashed| {
                        ensure!(!s.pause.load(SeqCst), "Paused");
                        let mut j = s.job.lock().unwrap();
                        crate::downloads::check_item(&j)?;
                        j.hashed = hashed;
                        if last.elapsed() >= Duration::from_millis(400) {
                            j.hash_rate =
                                ((hashed - previous) as f64 / last.elapsed().as_secs_f64()) as u64;
                            previous = hashed;
                            last = Instant::now();
                        }
                        if j.phase == "Verifying" {
                            j.speed = j.hash_rate;
                            j.checked = hashed;
                        }
                        Ok(())
                    },
                    Some(rx),
                    s.catalog.pieces.get(f.filename()).map(|m| (s, m, n)),
                );
                if status.is_err() {
                    let _ = notify.send(());
                }
                status
            });
            let epoch = s.epochs.load(SeqCst);
            let work = async {
                if let Some(m) = s.catalog.pieces.get(f.filename()) {
                    if id.starts_with("restore:") {
                        repair(&mut p, &mut fp, n, m).await
                    } else {
                        zim(&mut p, &mut fp, n, m).await
                    }
                } else {
                    direct(&mut p, &mut fp, n).await
                }
            };
            let started = Instant::now();
            let r = h.block_on(async {
                tokio::select! {
                    result=net::controlled(s,epoch,false,work)=>Some(result),
                    _=failed=>None,
                }
            });
            elapsed = started.elapsed();
            let end = fp.metadata()?.len();
            if end > n && end < f.size {
                receipt(&p, &fp, end)?;
            }
            fp.sync_all()?;
            let Some(result) = r else {
                drop(tx);
                return verifier
                    .join()
                    .map_err(|_| anyhow::anyhow!("Verification worker stopped"))?;
            };
            result.with_context(|| format!("Transfer stopped for {}", f.path))?;
            ensure!(fp.metadata()?.len() == f.size, "Unexpected saved length");
            {
                let mut j = s.job.lock().unwrap();
                j.checked = j.hashed;
                j.phase = "Verifying".into();
                j.speed = j.hash_rate;
                j.lanes = 0;
                j.server.clear();
            }
            let _ = tx.send(());
            verifier
                .join()
                .map_err(|_| anyhow::anyhow!("Verification worker stopped"))?
        })?
    } else {
        checksum(&mut fp, f, |n| p.update("Verifying", n))?
    };
    if !ok {
        if id.starts_with("extra-") {
            fp.sync_all()?;
            drop(fp);
            s.db.mark(&f.path, stamp(&t.metadata()?), false)?;
        }
        s.db.event(&format!("Unverified partial retained for {}", f.path));
        bail!("Final checksum mismatch. Preserved partial for {}", f.path);
    }
    fp.sync_all()?;
    drop(fp);
    ensure!(!s.pause.load(SeqCst), "Paused");
    confirm_location()?;
    #[cfg(windows)]
    publish_download(
        &t,
        &d,
        f,
        &[50, 100, 200, 400, 750, 1000, 1000, 1000, 1000, 1000],
        |stage, n| p.update(stage, n),
    )?;
    #[cfg(not(windows))]
    publish(&t, &d)?;
    s.db.mark(&f.path, stamp(&d.metadata()?), true)?;
    if s.catalog.item(id).is_ok()
        && s.db
            .record_transfer(f.size - n, elapsed.as_millis() as u64)
            .is_err()
    {
        s.db.event("Could not save the transfer rate. The file is verified.");
    }
    s.db.event(&format!("Verified {}", f.path));
    Ok(())
}
fn append(fp: &mut File, offset: &mut u64, buf: &[u8], total: u64) -> Result<()> {
    ensure!(
        fp.stream_position()? == *offset && *offset + buf.len() as u64 <= total,
        "Append position mismatch"
    );
    fp.write_all(buf)?;
    *offset += buf.len() as u64;
    Ok(())
}
fn host(u: &str) -> String {
    url::Url::parse(u)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}
fn receipt(p: &Progress, fp: &File, n: u64) -> Result<()> {
    fp.sync_data()?;
    let m = fp.metadata()?;
    ensure!(m.len() == n, "Checkpoint length changed");
    p.app
        .db
        .checkpoint(&p.asset.path, &p.asset.digest, n, stamp(&m))?;
    p.app.job.lock().unwrap().flushed = n;
    ensure!(
        fs2::available_space(&crate::locations::root(p.app, &p.item_id)?)? >= 5_000_000_000,
        "Low disk space"
    );
    Ok(())
}
// Keep a small rolling window. Futures are polled together, but only the
// contiguous prefix is ever written. Dropping this stream cancels in-flight work.
enum Window {
    Done,
    Retune,
    Slow,
    Retry(anyhow::Error),
}
async fn ranges(
    p: &mut Progress<'_>,
    fp: &mut File,
    n: &mut u64,
    url: &str,
    pieces: Option<&Pieces>,
) -> Result<Window> {
    let s = p.app;
    let f = p.asset;
    let cap = s.cap.load(SeqCst);
    let lanes = s.tuning().lanes(cap);
    let step = if (1..=6_000_000).contains(&cap) {
        PIECE
    } else {
        2 * PIECE
    };
    let begin = *n;
    let count = (f.size - begin).div_ceil(step);
    let mut start = Instant::now();
    let mut base = begin;
    let mut synced = begin;
    let fetch = |i: u64| async move {
        let a = begin + i * step;
        let b = (a + step).min(f.size);
        if let Some(m) = pieces {
            return net::segment(s, f, m, url, a, b, &[]).await;
        }
        let r = net::get(s, url, Some((a, b))).await?;
        net::check(&r, a, b, f.size)?;
        let data = net::bytes(s, r, (b - a) as usize).await?;
        ensure!(data.len() as u64 == b - a, "Short response");
        Ok(data)
    };
    // Poll any ready range, but commit only the next contiguous one. Two
    // extra slots hide a slow response without allowing unbounded read-ahead.
    // At most 6 parallel requests and 8 ranges of up to 8 MiB per window.
    let mut work = stream::FuturesUnordered::new();
    let mut waiting = std::collections::BTreeMap::new();
    let mut next = 0;
    let ahead = if lanes > 1 && cap == 0 { 2 } else { 0 };
    let window = lanes + ahead;
    let indexed = |i: u64| {
        let response = fetch(i);
        async move { (i, response.await) }
    };
    let mut sent = 0;
    let mut drain = None;
    p.update("Downloading", begin)?;
    while *n < f.size {
        // On a bandwidth change drain already requested data in order. The
        // shared byte budget takes effect immediately for incoming chunks.
        while drain.is_none()
            && sent < count
            && work.len() < lanes
            && work.len() + waiting.len() < window
        {
            work.push(indexed(sent));
            sent += 1;
        }
        if work.is_empty() {
            return drain.context("Range stream stopped");
        }
        s.job.lock().unwrap().lanes = work.len();
        let (index, result) = work.next().await.context("Missing range")?;
        ensure!(!s.pause.load(SeqCst), "Paused");
        if result.is_err() {
            // Commit valid earlier ranges before retrying a gap. Never
            // launch more speculative work once a response fails.
            drain = Some(Window::Retune);
        }
        waiting.insert(index, result);
        while let Some(result) = waiting.remove(&next) {
            let data = match result {
                Ok(data) => data,
                Err(e) => return Ok(Window::Retry(e)),
            };
            ensure!(!s.pause.load(SeqCst), "Paused");
            ensure!(*n == begin + next * step, "Range ordering changed");
            append(fp, n, &data, f.size)?;
            next += 1;
            p.update("Downloading", *n)?;
            if *n - synced >= 128 * 1024 * 1024 {
                receipt(p, fp, *n)?;
                synced = *n;
            }
        }
        if *n < f.size && s.cap.load(SeqCst) != cap {
            drain = Some(Window::Retune);
        }
        if drain.is_none()
            && *n < f.size
            && pieces.is_some_and(|m| m.mirrors.len() > 1)
            && cap == 0
            && *n - base >= 4 * PIECE
        {
            if (*n - base) as f64 / start.elapsed().as_secs_f64() < 800_000.0 {
                drain = Some(Window::Slow);
            }
            base = *n;
            start = Instant::now();
        }
    }
    Ok(Window::Done)
}
async fn direct(p: &mut Progress<'_>, fp: &mut File, mut n: u64) -> Result<()> {
    let s = p.app;
    let f = p.asset;
    let mut failures = 0;
    let mut sync = n;
    s.job.lock().unwrap().server = host(&f.url);
    // Establish byte-range support before issuing parallel requests. A host
    // returning the full file on a fresh start can use that same response.
    let mut full = None;
    s.job.lock().unwrap().lanes = 1;
    if f.size - n >= 4 * PIECE && s.tuning().lanes(s.cap.load(SeqCst)) > 1 {
        p.update("Checking range support", n)?;
        let end = n + PIECE;
        let probe = async {
            let r = net::get(s, &f.url, Some((n, end))).await?;
            if r.status().as_u16() == 200 && n == 0 {
                full = Some(r);
                return Ok::<_, anyhow::Error>(None);
            }
            net::check(&r, n, end, f.size)?;
            let bytes = net::bytes(s, r, PIECE as usize).await?;
            ensure!(bytes.len() as u64 == PIECE, "Incomplete first range");
            Ok(Some(bytes))
        }
        .await;
        let initial = match probe {
            Err(e) if net::terminal_response(&e) => return Err(e),
            other => other.unwrap_or(None),
        };
        if let Some(bytes) = initial {
            ensure!(!s.pause.load(SeqCst), "Paused");
            append(fp, &mut n, &bytes, f.size)?;
            while n < f.size && s.tuning().lanes(s.cap.load(SeqCst)) > 1 {
                match ranges(p, fp, &mut n, &f.url, None).await? {
                    Window::Done => return Ok(()),
                    Window::Retune => continue,
                    Window::Retry(e) if net::terminal_response(&e) => return Err(e),
                    Window::Slow | Window::Retry(_) => {
                        s.db.event(&format!(
                            "Resuming {} with one connection at byte {n}",
                            f.path
                        ));
                        break;
                    }
                }
            }
            sync = n;
        }
    }
    s.job.lock().unwrap().lanes = 1;
    p.update("Downloading", n)?;
    while n < f.size {
        let req = async {
            let mut r = if let Some(r) = full.take() {
                r
            } else {
                net::get(s, &f.url, if n == 0 { None } else { Some((n, f.size)) }).await?
            };
            net::check(&r, n, f.size, f.size)?;
            while let Some(chunk) = timeout(Duration::from_secs(40), r.chunk())
                .await?
                .map_err(|e| e.without_url())?
            {
                net::budget(s, chunk.len()).await?;
                append(fp, &mut n, &chunk, f.size)?;
                if n - sync >= 128 * 1024 * 1024 {
                    receipt(p, fp, n)?;
                    sync = n;
                    failures = 0
                }
                p.update("Downloading", n)?;
            }
            ensure!(n == f.size, "Incomplete response");
            Ok::<(), anyhow::Error>(())
        }
        .await;
        if let Err(e) = req {
            failures += 1;
            if net::terminal_response(&e)
                || failures > 5
                || fp.stream_position()? != n
                || e.downcast_ref::<std::io::Error>().is_some()
                || s.pause.load(SeqCst)
                || e.to_string().contains("Low disk")
            {
                return Err(e);
            }
            let wait = Duration::from_secs(1 << failures);
            #[cfg(test)]
            let wait = if s.fixture_port.is_some() && net::network_timeout(&e) {
                Duration::from_millis(30)
            } else {
                wait
            };
            p.update("Retrying", n)?;
            {
                let mut job = s.job.lock().unwrap();
                job.retry_number = failures;
                job.retry_at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis() as u64
                    + wait.as_millis() as u64;
            }
            sleep(wait).await;
            p.update("Connecting", n)?;
        }
    }
    Ok(())
}
// Repair into an independent file. Valid old Kiwix blocks are reused and
// only damaged or unavailable blocks are fetched from the pinned mirrors.
async fn repair(p: &mut Progress<'_>, fp: &mut File, mut n: u64, m: &Pieces) -> Result<()> {
    let mut original = p.asset.clone();
    original.path = original
        .path
        .strip_prefix("Repairs/")
        .context("Bad restore target")?
        .to_owned();
    let (d, t) = original.paths(&p.app.root)?;
    let mut old = open(if d.exists() { &d } else { &t }, false)?;
    ensure!(
        n.is_multiple_of(PIECE),
        "Interrupted inside a block. Keep this repair copy for inspection."
    );
    let mut mirror = 0;
    let mut remote = 0;
    while n < original.size {
        let end = (n + PIECE).min(original.size);
        let mut buf = vec![0u8; (end - n) as usize];
        old.seek(SeekFrom::Start(n))?;
        if old.read_exact(&mut buf).is_err() || net::blocks(m, n, &buf).is_err() {
            let mut found = None;
            for _ in 0..m.mirrors.len() {
                let url = &m.mirrors[mirror];
                match net::segment(p.app, &original, m, url, n, end, &[]).await {
                    Ok(block) => {
                        found = Some(block);
                        break;
                    }
                    Err(e) if net::source_code(&e) == Some(429) => return Err(e),
                    Err(_) => mirror = (mirror + 1) % m.mirrors.len(),
                }
            }
            buf = found.context("No mirror supplied the needed repair block")?;
            remote += 1;
        }
        append(fp, &mut n, &buf, original.size)?;
        if n.is_multiple_of(PIECE * 32) {
            receipt(p, fp, n)?;
        }
        p.update("Building repair copy", n)?;
        tokio::task::yield_now().await;
    }
    p.app.db.event(&format!(
        "Repair copy of {} used {remote} replacement blocks",
        original.path
    ));
    Ok(())
}
async fn zim(p: &mut Progress<'_>, fp: &mut File, mut n: u64, m: &Pieces) -> Result<()> {
    let f = p.asset;
    let s = p.app;
    let mut tail = vec![0u8; (n % PIECE) as usize];
    let old =
        s.db.previously_checked(&f.path, &f.digest, stamp(&fp.metadata()?))?;
    if n > 0 {
        s.db.event(&format!(
            "Resume {} at byte {n}. Last matching durable offset {old}. Final checksum required.",
            f.path
        ));
    }
    fp.seek(SeekFrom::Start(n - tail.len() as u64))?;
    fp.read_exact(&mut tail)?;
    let stop = f.size.min((n / PIECE + 1) * PIECE);
    let prefix = tail.as_slice();
    p.update("Testing mirrors", n)?;
    let cap = s.cap.load(SeqCst);
    let concurrency = if (1..=5_000_000).contains(&cap) {
        1
    } else {
        s.tuning().lanes(cap).min(4)
    };
    s.job.lock().unwrap().lanes = concurrency.min(m.mirrors.len());
    let winner = {
        let mut attempts = stream::iter(0..m.mirrors.len())
            .map(|i| async move {
                let request = net::segment(s, f, m, &m.mirrors[i], n, stop, prefix);
                let result = if concurrency == 1 {
                    request.await
                } else {
                    timeout(Duration::from_secs(14), request)
                        .await
                        .unwrap_or_else(|e| Err(e.into()))
                };
                result.map(|data| (i, data))
            })
            .buffer_unordered(concurrency);
        let mut winner = None;
        let mut unavailable = None;
        let mut only_source_errors = true;
        while let Some(result) = attempts.next().await {
            match result {
                Ok(hit) => {
                    winner = Some(hit);
                    break;
                }
                Err(e) if net::source_code(&e) == Some(429) => return Err(e),
                Err(e) if net::isolated_source(&e) => unavailable = Some(e),
                Err(_) => only_source_errors = false,
            }
        }
        if winner.is_none()
            && only_source_errors
            && let Some(e) = unavailable
        {
            return Err(e.context("No mirror could supply this file"));
        }
        winner
    };
    let (mut mirror, first) =
        winner.context("No mirror passed the first block check. The partial was left intact.")?;
    ensure!(!s.pause.load(SeqCst), "Paused");
    append(fp, &mut n, &first, f.size)?;
    let mut failed = 0;
    let mut all_http = true;
    while n < f.size {
        let url = &m.mirrors[mirror];
        s.job.lock().unwrap().server = host(url);
        let start = n;
        let outcome = ranges(p, fp, &mut n, url, Some(m)).await?;
        if n > start {
            failed = 0;
            all_http = true;
        }
        match outcome {
            Window::Done => break,
            Window::Retune => continue,
            Window::Slow if m.mirrors.len() == 1 => continue,
            Window::Slow => (),
            Window::Retry(e) => {
                if net::source_code(&e) == Some(429) {
                    return Err(e);
                }
                failed += 1;
                all_http &= net::isolated_source(&e);
                if failed > 8 {
                    ensure!(
                        all_http,
                        "Mirrors could not supply a valid range. Saved bytes preserved."
                    );
                    return Err(e);
                }
                p.update("Switching mirrors", n)?;
                sleep(Duration::from_secs(1 << failed.min(5))).await;
            }
        }
        mirror = (mirror + 1) % m.mirrors.len();
        s.db.event(&format!("Trying {}", host(&m.mirrors[mirror])));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Asset {
        let bytes = b"firstsecond";
        Asset {
            path: "Library/sample".into(),
            size: bytes.len() as u64,
            method: "sha256".into(),
            url: "".into(),
            digest: hex::encode(Sha256::digest(bytes)),
        }
    }

    #[cfg(windows)]
    #[test]
    fn publish_waits_for_reader_and_rechecks_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let asset = sample();
        let (dest, tmp) = asset.paths(dir.path())?;
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(&tmp, b"firstsecond")?;
        let mut hold = Some(open(&tmp, false)?);
        let mut attempts = 0;
        let mut hashes = 0;
        publish_download(&tmp, &dest, &asset, &[1, 1, 1], |stage, n| {
            if stage == "Verifying" && n == 0 {
                hashes += 1
            }
            if stage == "Finishing file" {
                attempts += 1;
                if attempts == 2 {
                    hold.take();
                }
            }
            Ok(())
        })?;
        assert_eq!((attempts, hashes), (2, 1));
        assert!(!tmp.exists());
        assert_eq!(fs::read(dest)?, b"firstsecond");
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn publish_stops_without_clobbering_or_losing_partials() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let asset = sample();
        let (dest, tmp) = asset.paths(dir.path())?;
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(&tmp, b"firstsecond")?;
        let reader = open(&tmp, false)?;
        let err = publish_download(&tmp, &dest, &asset, &[1, 1], |_, _| Ok(())).unwrap_err();
        assert!(err.to_string().contains("partial is preserved"));
        let paused =
            publish_download(&tmp, &dest, &asset, &[1], |_, _| bail!("Paused")).unwrap_err();
        assert_eq!(paused.to_string(), "Paused");
        drop(reader);
        assert!(!dest.exists());
        assert_eq!(fs::read(&tmp)?, b"firstsecond");
        fs::write(&tmp, b"firstSecond")?;
        let reader = open(&tmp, false)?;
        let err = publish_download(&tmp, &dest, &asset, &[1], |_, _| Ok(())).unwrap_err();
        assert!(err.to_string().contains("Partial changed"));
        drop(reader);
        assert!(!dest.exists());
        fs::write(&dest, b"existing")?;
        assert!(
            publish_download(&tmp, &dest, &asset, &[1], |_, _| panic!(
                "Must not retry other errors"
            ))
            .is_err()
        );
        assert_eq!(fs::read(&dest)?, b"existing");
        assert_eq!(fs::read(&tmp)?, b"firstSecond");
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn inventory_probe_allows_rename_but_detects_a_writer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let tmp = dir.path().join("test.part");
        let dest = dir.path().join("result");
        let writer = open(&tmp, true)?;
        assert!(crate::catalog::busy(&tmp));
        drop(writer);
        let _probe = crate::catalog::probe_reader(&tmp)?;
        publish(&tmp, &dest)?;
        assert!(dest.is_file());
        Ok(())
    }

    #[test]
    fn nonaligned_resume_and_publish() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let f = sample();
        let (d, t) = f.paths(tmp.path())?;
        fs::create_dir(d.parent().unwrap())?;
        fs::write(&t, "first")?;
        let mut handle = open(&t, true)?;
        assert!(open(&t, true).is_err());
        assert!(open(&t, false).is_err());
        let mut n = handle.seek(SeekFrom::End(0))?;
        assert_eq!(n, 5);
        append(&mut handle, &mut n, b"second", f.size)?;
        assert!(checksum(&mut handle, &f, |_| Ok(()))?);
        drop(handle);
        publish(&t, &d)?;
        fs::write(&t, "bad")?;
        assert!(publish(&t, &d).is_err());
        assert_eq!(fs::read(d)?, b"firstsecond");
        Ok(())
    }
    #[test]
    fn parallel_read_waits_for_append() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("hashing");
        let mut writer = open(&p, true)?;
        writer.write_all(b"first")?;
        let mut reader = File::open(&p)?;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut sent = false;
        assert!(hash_stream(
            &mut reader,
            &sample(),
            |n| {
                if n == 5 && !sent {
                    writer.write_all(b"second")?;
                    tx.send(())?;
                    sent = true
                }
                Ok(())
            },
            Some(rx),
            None
        )?);
        assert!(sent);
        Ok(())
    }
    #[test]
    fn reject_corrupt() -> Result<()> {
        let mut file = tempfile::tempfile()?;
        file.write_all(b"firstSecond")?;
        assert!(!checksum(&mut file, &sample(), |_| Ok(()))?);
        Ok(())
    }
}
