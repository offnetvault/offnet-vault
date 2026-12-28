#[test]
#[ignore = "requires existing Wikipedia and Python documentation on the attached vault"]
fn open_wikipedia() -> anyhow::Result<()> {
    let cat = crate::catalog::Catalog::open()?;
    let x = cat.item("wiki")?;
    let root = std::path::Path::new("X:/OfflineVault");
    let start = std::time::Instant::now();
    let d = crate::reader::article(root, x, "")?;
    println!(
        "Landing in {:?}, redirect to {}",
        start.elapsed(),
        d.redirect
    );
    assert!(!d.redirect.is_empty() || !d.data.is_empty());
    let results = crate::reader::search(root, x, "Solar System", false)?;
    println!("Query in {:?}", start.elapsed());
    assert!(!results["results"].as_array().unwrap().is_empty());
    Ok(())
}

// Optional check on an idle archive. Each 64 MiB window is read once.
// Alternate the order to spread out disk startup and read-ahead effects.
// This is a prefix measurement, never an archive verification mark.
#[test]
#[ignore = "read-only 512 MiB sample from the existing Gutenberg book on T:"]
fn gutenberg_prefix() -> anyhow::Result<()> {
    use crate::{
        catalog::{Catalog, PIECE},
        engine, net, pipeline,
    };
    use anyhow::{Context, ensure};
    use sha2::{Digest, Sha256};
    use std::{
        io::Read,
        path::Path,
        time::{Duration, Instant},
    };

    let root = Path::new("X:/OfflineVault");
    Catalog::ensure_root(root)?;
    let cat = Catalog::open()?;
    let (_, sum, _) = crate::catalog::inspect(&cat, root, &Default::default());
    ensure!(!sum.blocked, "Archive in use, skip measurement");
    let f = &cat.item("books")?.files[0];
    let (path, part) = f.paths(root)?;
    let m = cat
        .pieces
        .get(f.filename())
        .context("No block table for Gutenberg")?;
    let mut fp = engine::open(&path, false)?;
    const WINDOW: u64 = 16 * PIECE;
    const BATCH: usize = 4 * PIECE as usize;
    ensure!(!part.try_exists()? && f.size >= 8 * WINDOW && fp.metadata()?.len() == f.size);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let mut sha = Sha256::new();
    let mut elapsed = [Duration::ZERO; 2];
    for (i, overlap) in [false, true, true, false, true, false, false, true]
        .into_iter()
        .enumerate()
    {
        let mut check = |local: u64, bytes: &[u8]| {
            let offset = i as u64 * WINDOW + local;
            pool.install(|| rayon::join(|| net::blocks(m, offset, bytes), || sha.update(bytes)))
                .0
        };
        let now = Instant::now();
        if overlap {
            pipeline::read(&mut fp, WINDOW, BATCH, check)?;
        } else {
            let mut buf = vec![0; BATCH];
            for j in (0..WINDOW).step_by(BATCH) {
                fp.read_exact(&mut buf)?;
                check(j, &buf)?;
            }
        }
        elapsed[usize::from(overlap)] += now.elapsed();
    }
    std::hint::black_box(sha.finalize());
    let [serial, overlap] = elapsed.map(|d| 4.0 * WINDOW as f64 / d.as_secs_f64() / 1e6);
    println!(
        "Gutenberg first 128 blocks matched. Single buffer {serial:.1} MB/s, overlapped {overlap:.1} MB/s. Short, different windows may be cached."
    );
    Ok(())
}
