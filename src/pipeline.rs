//! Overlap a single sequential read with the previous buffer's checksum.
//! Keep at most two batches per file. Short inputs avoid a thread handoff.
use anyhow::{Result, ensure};
use std::{io::Read, sync::mpsc::sync_channel, thread};

pub fn read(
    input: &mut (impl Read + Send),
    size: u64,
    batch: usize,
    mut check: impl FnMut(u64, &[u8]) -> Result<()>,
) -> Result<()> {
    ensure!(batch > 0);
    if size == 0 {
        return Ok(());
    }
    if size <= batch as u64 {
        let mut bytes = vec![0; size as usize];
        input.read_exact(&mut bytes)?;
        return check(0, &bytes);
    }
    thread::scope(|scope| {
        let (recycle, free) = sync_channel(2);
        let (ready, received) = sync_channel(1);
        // No more allocations once the first two batches are in flight.
        for _ in 0..2 {
            recycle.send(vec![0u8; batch]).unwrap();
        }
        let reader = scope.spawn(move || -> Result<()> {
            let mut left = size;
            while left > 0 {
                let Ok(mut buf) = free.recv() else { break };
                let n = left.min(batch as u64) as usize;
                input.read_exact(&mut buf[..n])?;
                if ready.send((buf, n)).is_err() {
                    break;
                }
                left -= n as u64;
            }
            Ok(())
        });
        let mut pos = 0;
        // Both channel endpoints are local to this scope. Dropping them on
        // cancellation unblocks either a waiting reader or a pending send.
        for (buf, n) in received {
            check(pos, &buf[..n])?;
            pos += n as u64;
            let _ = recycle.send(buf);
        }
        reader
            .join()
            .map_err(|_| anyhow::anyhow!("Sequential reader stopped"))??;
        ensure!(pos == size, "Incomplete sequential read");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, sync::mpsc::channel, time::Duration};

    #[test]
    fn ordered_tail_and_short_input() -> Result<()> {
        for size in [0usize, 1, 8, 9, 16, 41] {
            let data: Vec<u8> = (0..size as u8).collect();
            let mut seen = Vec::new();
            let mut fp = Cursor::new(&data);
            read(&mut fp, size as u64, 8, |pos, b| {
                assert_eq!(pos as usize, seen.len());
                seen.extend_from_slice(b);
                Ok(())
            })?;
            assert_eq!(seen, data);
            assert!(read(&mut fp, 17, 8, |_, _| Ok(())).is_err());
        }
        Ok(())
    }

    #[test]
    fn overlaps_without_unbounded_reads_and_cancels() {
        struct Probe(std::sync::mpsc::Sender<()>, usize);
        impl Read for Probe {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.1 += 1;
                self.0.send(()).unwrap();
                Ok(b.len())
            }
        }
        let (tx, rx) = channel();
        let mut input = Probe(tx, 0);
        let err = read(&mut input, 1024, 8, |pos, _| {
            assert_eq!(pos, 0);
            // Second read must proceed while the first check is still running.
            for _ in 0..2 {
                rx.recv_timeout(Duration::from_secs(3))?;
            }
            anyhow::bail!("User paused")
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "User paused");
        assert_eq!(input.1, 2);
    }
}
