//! Only a continuation of the same scan may read a serialized SHA-256 state.
//! The regular download pipeline always checks the complete finished file.
use crate::{catalog::Asset, store::Store};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, params};
use sha2_resume::{Digest, Sha256, digest::common::hazmat::SerializableState};
use std::{
    fs::File,
    io::{Seek, SeekFrom},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};

pub const PERIOD: u64 = 256 * 1024 * 1024;
const BLOCK: usize = 4 * 1024 * 1024;
pub struct Cursor<'a> {
    db: &'a Store,
    file: &'a Asset,
    tag: String,
}
impl<'a> Cursor<'a> {
    pub fn new(db: &'a Store, file: &'a Asset, stamp: u64, identity: &str) -> Self {
        // The type/format label also invalidates old records on a serializer change.
        let tag = serde_json::json!([
            "sha2-0.11.3",
            file.method,
            file.path,
            file.digest,
            file.size,
            stamp,
            identity
        ])
        .to_string();
        Self { db, file, tag }
    }
    fn checksum(&self, pos: u64, state: &[u8]) -> String {
        let mut sum = blake3::Hasher::new();
        sum.update(self.tag.as_bytes())
            .update(&pos.to_le_bytes())
            .update(state);
        sum.finalize().to_hex().to_string()
    }
    fn save(&self, pos: u64, sha: &Sha256) -> Result<()> {
        let state = sha.serialize();
        let bytes: &[u8] = state.as_ref();
        let checksum = self.checksum(pos, bytes);
        self.db.search_db(|db| {
            db.execute(
                "INSERT OR REPLACE INTO scan_cursor(path,tag,pos,state,checksum) VALUES(?,?,?,?,?)",
                params![self.file.path, self.tag, pos, bytes, checksum],
            )?;
            Ok(())
        })
    }
    fn load(&self) -> Result<(u64, Sha256)> {
        let saved=self.db.search_db(|db|{
            Ok(db.query_row("SELECT pos,state,checksum FROM scan_cursor WHERE path=? AND tag=? AND pos>0 AND pos<? AND length(state)<512",
            params![self.file.path,self.tag,self.file.size],|r| Ok((r.get::<_,u64>(0)?,r.get::<_,Vec<u8>>(1)?,r.get::<_,String>(2)?))).optional()?)
        })?;
        if let Some((pos, bytes, checksum)) = saved
            && pos.is_multiple_of(BLOCK as u64)
            && checksum == self.checksum(pos, &bytes)
            && let Ok(state) = bytes.as_slice().try_into()
            && let Ok(sha) = Sha256::deserialize(state)
        {
            return Ok((pos, sha));
        }
        Ok((0, Sha256::new()))
    }
    pub fn read(
        &self,
        fp: &mut File,
        pause: &AtomicBool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<bool> {
        let (offset, mut sha) = self.load()?;
        fp.seek(SeekFrom::Start(offset))?;
        progress(offset, offset);
        ensure!(!pause.load(SeqCst), "Paused");
        crate::pipeline::read(fp, self.file.size - offset, BLOCK, |start, bytes| {
            sha.update(bytes);
            let pos = offset + start + bytes.len() as u64;
            progress(pos, offset);
            let paused = pause.load(SeqCst);
            if pos < self.file.size {
                if paused || pos.is_multiple_of(PERIOD) {
                    self.save(pos, &sha)?;
                }
                ensure!(!paused, "Paused");
            }
            Ok(())
        })?;
        Ok(hex::encode(sha.finalize()) == self.file.digest)
    }
}

#[test]
fn resume_after_restart_reject_damage_and_wrong_identity() -> Result<()> {
    use crate::catalog::Catalog;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("checks.sqlite");
    let source = dir.path().join("fixture");
    let data = vec![47u8; BLOCK * 2 + 13];
    std::fs::write(&source, &data)?;
    let mut fp = File::open(source)?;
    let c = Catalog::open()?;
    let mut f = c.files().next().unwrap().clone();
    f.size = data.len() as u64;
    f.method = "sha256".into();
    f.digest = hex::encode(Sha256::digest(&data));
    let ids = ["books".to_string()];
    let pause = AtomicBool::new(false);
    {
        let db = Store::open(&path, &c)?;
        let seq = db.begin("changes", &ids, false)?;
        let cursor = Cursor::new(&db, &f, 123, "device");
        assert!(
            cursor
                .read(&mut fp, &pause, |p, _| if p > 0 {
                    pause.store(true, SeqCst)
                })
                .is_err()
        );
        db.end(seq, "paused")?;
        assert_eq!(db.last()?["resumeBytes"], BLOCK);
    }
    let db = Store::open(&path, &c)?;
    db.begin("verify", &ids, true)?;
    assert_eq!(db.last()?["smart"], true);
    for (stamp, id) in [(124, "device"), (123, "other")] {
        assert_eq!(Cursor::new(&db, &f, stamp, id).load()?.0, 0);
    }
    let cursor = Cursor::new(&db, &f, 123, "device");
    pause.store(false, SeqCst);
    assert!(cursor.read(&mut fp, &pause, |_, o| assert_eq!(o, BLOCK as u64))?);
    db.search_db(|conn| {
        conn.execute("UPDATE scan_cursor SET state=x'00'", [])?;
        Ok(())
    })?;
    assert!(cursor.read(&mut fp, &pause, |_, o| assert_eq!(o, 0))?);
    cursor.save(BLOCK as u64, &Sha256::new())?;
    // Even a structurally valid state must yield the pinned digest.
    assert!(!cursor.read(&mut fp, &pause, |_, _| {})?);
    db.begin("verify", &ids, false)?;
    assert_eq!(cursor.load()?.0, 0);
    assert_eq!(db.last()?["smart"], false);
    Ok(())
}
