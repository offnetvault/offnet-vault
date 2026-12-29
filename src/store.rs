use super::catalog::{Catalog, ID, Marks};
#[cfg(windows)]
use anyhow::Context;
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{path::Path, sync::Mutex};
// The default Windows VFS leaves little space for SQLite journal suffixes.
// Use the bundled long-path VFS with locking and an extended absolute filename
// for deep profiles. Keep the same database, journal policy and profile IDs.
fn connect(path: &Path) -> Result<Connection> {
    #[cfg(windows)]
    {
        let full = std::path::absolute(path)?;
        if full.as_os_str().len() >= 240 {
            let parent = full.parent().context("Missing settings folder")?;
            let file = full.file_name().context("Missing settings filename")?;
            let extended = parent.canonicalize()?.join(file);
            return Ok(Connection::open_with_flags_and_vfs(
                extended,
                rusqlite::OpenFlags::default(),
                "win32-longpath",
            )?);
        }
    }
    Ok(Connection::open(path)?)
}

// Probe at the same depth as the real 64-character Vault ID, including
// a journal write. Only the temporary database is touched.
pub(crate) fn probe_profile(profiles: &Path) -> Result<()> {
    let scratch = tempfile::Builder::new()
        .prefix("check-")
        .rand_bytes(58)
        .tempdir_in(profiles)?;
    {
        let db = connect(&scratch.path().join("vault.sqlite"))?;
        db.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL;
             CREATE TABLE probe(value INTEGER);
             INSERT INTO probe VALUES(1);",
        )?;
    }
    scratch.close()?;
    Ok(())
}

pub struct Store(Mutex<Connection>);
impl Store {
    pub fn local_path(&self) -> Option<String> {
        let path = self.0.lock().unwrap().path()?.to_owned();
        #[cfg(windows)]
        if let Some(drive) = path.strip_prefix(r"\\?\")
            && drive.as_bytes().get(1) == Some(&b':')
        {
            return Some(drive.to_owned());
        }
        Some(path)
    }
    pub fn open(path: &Path, c: &Catalog) -> Result<Self> {
        let mut db = connect(path)?;
        db.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;
    CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY,v TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS cover_choice(target TEXT PRIMARY KEY,choice TEXT NOT NULL,x INTEGER NOT NULL,y INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS cover_image(hash TEXT PRIMARY KEY,mime TEXT NOT NULL,data BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS original(pos INTEGER PRIMARY KEY,path TEXT UNIQUE, item TEXT,size INTEGER,method TEXT,digest TEXT);
    CREATE TABLE IF NOT EXISTS marks(path TEXT PRIMARY KEY,stamp INTEGER,ok INTEGER,ts INTEGER DEFAULT(unixepoch()));
    CREATE TABLE IF NOT EXISTS verify_progress(path TEXT PRIMARY KEY,digest TEXT,stamp INTEGER,identity TEXT);
    CREATE TABLE IF NOT EXISTS scan_cursor(path TEXT PRIMARY KEY,tag TEXT NOT NULL,pos INTEGER NOT NULL,state BLOB NOT NULL,checksum TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS check_cache(path TEXT PRIMARY KEY,digest TEXT,stamp INTEGER,identity TEXT);
    CREATE TABLE IF NOT EXISTS check_log(seq INTEGER PRIMARY KEY,path TEXT,ts INTEGER,ok INTEGER);
    CREATE TRIGGER IF NOT EXISTS checked_file AFTER INSERT ON marks BEGIN
        DELETE FROM scan_cursor WHERE path=NEW.path;
        DELETE FROM check_cache WHERE path=NEW.path;
        DELETE FROM verify_progress WHERE path=NEW.path;
        INSERT INTO check_log(path,ts,ok) VALUES(NEW.path,NEW.ts,NEW.ok);
        DELETE FROM check_log WHERE seq <= (SELECT MAX(seq)-2000 FROM check_log);
    END;
    CREATE TRIGGER IF NOT EXISTS remember_file AFTER INSERT ON verify_progress BEGIN
        INSERT OR REPLACE INTO check_cache VALUES(NEW.path,NEW.digest,NEW.stamp,NEW.identity);
    END;
    CREATE TABLE IF NOT EXISTS verify_expected(path TEXT PRIMARY KEY,size INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS receipt(path TEXT PRIMARY KEY,digest TEXT,bytes INTEGER,stamp INTEGER);
    CREATE TABLE IF NOT EXISTS search_book(id TEXT PRIMARY KEY,signature TEXT NOT NULL,pos INTEGER NOT NULL,total INTEGER NOT NULL,skipped INTEGER NOT NULL,passages INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS search_passage(id TEXT NOT NULL,path TEXT NOT NULL,part INTEGER NOT NULL,title TEXT NOT NULL,checksum TEXT NOT NULL,vector BLOB NOT NULL,PRIMARY KEY(id,path,part)) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS events(seq INTEGER PRIMARY KEY, ts INTEGER DEFAULT(unixepoch()), msg TEXT);
    CREATE TABLE IF NOT EXISTS rate_history(seq INTEGER PRIMARY KEY,at INTEGER DEFAULT(unixepoch()),bytes INTEGER,millis INTEGER);
    CREATE TABLE IF NOT EXISTS queue_files(seq INTEGER NOT NULL,pos INTEGER NOT NULL,item TEXT NOT NULL,path TEXT NOT NULL,size INTEGER NOT NULL,state TEXT NOT NULL,note TEXT NOT NULL DEFAULT '',retries INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(seq,path));
    CREATE TABLE IF NOT EXISTS transfers(seq INTEGER PRIMARY KEY,created INTEGER DEFAULT(unixepoch()),kind TEXT,ids TEXT,state TEXT);")?;
        let tx = db.transaction()?;
        // Seed from an earlier build's verified files without changing their check dates.
        tx.execute(
            "INSERT OR IGNORE INTO check_cache SELECT * FROM verify_progress",
            [],
        )?;
        let count: i64 = tx.query_row("SELECT count(*) FROM original", [], |r| r.get(0))?;
        if count == 0 {
            let mut i = 0;
            for it in &c.items {
                for f in &it.files {
                    i += 1;
                    tx.execute(
                        "INSERT INTO original VALUES(?1,?2,?3,?4,?5,?6)",
                        params![i, f.path, it.id, f.size, f.method, f.digest],
                    )?;
                }
            }
            tx.execute("INSERT INTO kv VALUES('catalog',?1)", [ID])?;
        } else {
            ensure!(
                count == 325
                    && tx.query_row("SELECT v FROM kv WHERE k='catalog'", [], |r| r
                        .get::<_, String>(0))?
                        == ID,
                "Catalog database mismatch"
            );
            for (n, f) in c.files().enumerate() {
                ensure!(tx.query_row("SELECT count(*) FROM original WHERE pos=? AND path=? AND size=? AND method=? AND digest=?",params![n+1,f.path,f.size,f.method,f.digest],|r| r.get::<_,i64>(0))?==1,"Original target changed");
            }
        }
        tx.commit()?;
        Ok(Self(Mutex::new(db)))
    }
    pub(crate) fn search_db<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> Result<T>,
    ) -> Result<T> {
        work(&mut self.0.lock().unwrap())
    }
    pub fn get(&self, k: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row("SELECT v FROM kv WHERE k=?", [k], |r| r.get(0))
            .optional()?)
    }
    /// A failed import must not leave a half-updated queue or lose another tab's favorites.
    pub fn merge_prefs(&self, catalog: &Catalog, input: &Value) -> Result<Value> {
        self.merge_settings(catalog, input, false)
    }
    pub fn merge_portable(&self, catalog: &Catalog, input: &Value) -> Result<Value> {
        self.merge_settings(catalog, input, true)
    }
    fn merge_settings(&self, catalog: &Catalog, input: &Value, portable: bool) -> Result<Value> {
        use std::collections::HashSet;
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        let mut output = json!({});
        let fields = input
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("Invalid import"))?;
        ensure!(
            !fields.is_empty()
                && fields.keys().all(|k| matches!(
                    k.as_str(),
                    "saved" | "articles" | "light" | "view"
                ) || if portable {
                    k == "additionStars"
                } else {
                    k == "pick"
                }),
            "Unknown import fields"
        );
        for field in ["saved", "pick", "articles", "additionStars"] {
            if (portable || field == "additionStars") && !fields.contains_key(field) {
                continue;
            }
            let mut attached = HashSet::new();
            if field == "additionStars" {
                let raw: Option<String> = tx
                    .query_row("SELECT v FROM kv WHERE k='extras'", [], |r| r.get(0))
                    .optional()?;
                for it in serde_json::from_str::<Vec<crate::catalog::Item>>(
                    raw.as_deref().unwrap_or("[]"),
                )? {
                    crate::releases::check_item(&it)?;
                    attached.insert(it.id);
                }
            }
            let key = format!("ui-{field}");
            let old: Option<String> = tx
                .query_row("SELECT v FROM kv WHERE k=?", [&key], |r| r.get(0))
                .optional()?;
            let old: Vec<Value> = serde_json::from_str(old.as_deref().unwrap_or("[]"))?;
            let added = input[field]
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("Expected a list for {field}"))?;
            let mut merged = vec![];
            let mut seen = HashSet::new();
            for (i, entry) in old.iter().chain(added).enumerate() {
                let token = if field == "articles" {
                    let id = entry["id"].as_str().unwrap_or_default();
                    let path = entry["path"].as_str().unwrap_or_default();
                    ensure!(
                        catalog.item(id)?.kind == "read"
                            && entry.as_object().is_some_and(|m| m.len() == 3)
                            && entry["title"]
                                .as_str()
                                .is_some_and(|s| s.chars().count() <= 4096)
                            && !path.is_empty()
                            && path.len() <= 16384
                            && !path.starts_with('/')
                            && !path.contains('\\')
                            && !path.chars().any(char::is_control)
                            && !path.split('/').any(|p| matches!(p, "." | "..")),
                        "Invalid saved article"
                    );
                    format!("{id}/{path}")
                } else if field == "additionStars" {
                    let id = entry.as_str().unwrap_or_default();
                    ensure!(
                        id.len() == 30
                            && id.starts_with("extra-")
                            && id[6..].bytes().all(|b| b.is_ascii_hexdigit())
                            && (i < old.len() || attached.contains(id)),
                        "Restore this addition before importing its favorite."
                    );
                    id.to_owned()
                } else {
                    catalog.item(entry.as_str().unwrap_or_default())?.id.clone()
                };
                if seen.insert(token) {
                    merged.push(entry);
                }
            }
            let raw = serde_json::to_string(&merged)?;
            ensure!(
                raw.len()
                    < if field == "additionStars" {
                        120_000
                    } else {
                        1_048_576
                    },
                "Imported settings exceed the storage limit"
            );
            tx.execute("INSERT OR REPLACE INTO kv VALUES(?,?)", [&key, &raw])?;
            output[field] = json!(merged);
        }
        // Optional display preferences are the only replacements. An old
        // queue can contribute draft items but never change job history.
        for field in ["light", "view"] {
            if let Some(value) = fields.get(field) {
                ensure!(
                    match field {
                        "light" => value.is_boolean(),
                        _ => matches!(value.as_str(), Some("grid" | "list" | "compact")),
                    },
                    "Invalid appearance setting"
                );
                tx.execute(
                    "INSERT OR REPLACE INTO kv VALUES(?,?)",
                    [format!("ui-{field}"), value.to_string()],
                )?;
                output[field] = value.clone();
            }
        }
        tx.commit()?;
        Ok(output)
    }
    pub fn ever_fetched(&self, id: &str) -> Result<bool> {
        Ok(self.0.lock().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM transfers, json_each(transfers.ids) AS e WHERE kind='fetch' AND e.value=?1)",[id],|r|r.get(0))?)
    }
    pub fn save_additions(&self, items: &str, locations: &str) -> Result<()> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute("INSERT OR REPLACE INTO kv VALUES('extras',?1)", [items])?;
        tx.execute(
            "INSERT OR REPLACE INTO kv VALUES(?1,?2)",
            [crate::locations::KEY, locations],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn put(&self, k: &str, v: &str) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .execute("INSERT OR REPLACE INTO kv VALUES(?,?)", [k, v])?;
        Ok(())
    }
    pub fn event(&self, message: &str) {
        if let Ok(db) = self.0.lock() {
            let _ = db.execute("INSERT INTO events(msg) VALUES(?)", [message]);
        }
    }
    pub fn events(&self) -> Result<Vec<Value>> {
        let db = self.0.lock().unwrap();
        let mut q = db.prepare("SELECT ts,msg FROM events ORDER BY seq DESC LIMIT 60")?;
        Ok(q.query_map([], |r| {
            Ok(json!({"ts":r.get::<_,i64>(0)?,"msg":r.get::<_,String>(1)?}))
        })?
        .collect::<Result<_, _>>()?)
    }
    pub fn mark(&self, path: &str, stamp: u64, ok: bool) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO marks(path,stamp,ok) VALUES(?,?,?)",
            params![path, stamp, ok],
        )?;
        Ok(())
    }
    // For files the owner deleted on purpose.
    pub fn forget_files(&self, paths: &[&str]) -> Result<()> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        for path in paths {
            for table in [
                "marks",
                "verify_progress",
                "scan_cursor",
                "check_cache",
                "verify_expected",
                "receipt",
            ] {
                tx.execute(&format!("DELETE FROM {table} WHERE path=?"), [path])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn marks(&self) -> Result<Marks> {
        let db = self.0.lock().unwrap();
        let mut q = db.prepare("SELECT path,stamp,ok FROM marks")?;
        Ok(
            q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<Result<_, _>>()?,
        )
    }
    pub fn checkpoint(&self, path: &str, digest: &str, n: u64, t: u64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO receipt VALUES(?,?,?,?)",
            params![path, digest, n, t],
        )?;
        Ok(())
    }
    pub fn previously_checked(&self, path: &str, digest: &str, t: u64) -> Result<u64> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT bytes FROM receipt WHERE path=? AND digest=? AND stamp=? AND stamp>0",
                params![path, digest, t],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }
    pub fn has_verification(&self, path: &str, digest: &str, time: u64, key: &str) -> Result<bool> {
        Ok(self.0.lock().unwrap().query_row(
       "SELECT EXISTS(SELECT 1 FROM verify_progress v JOIN marks m ON m.path=v.path AND m.stamp=v.stamp AND m.ok=1 WHERE v.path=? AND v.digest=? AND v.stamp=? AND v.identity=?)",
       params![path,digest,time,key],|r|r.get(0))?)
    }
    pub fn cached_check(&self, path: &str, digest: &str, time: u64, key: &str) -> Result<bool> {
        self.search_db(|db| Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM check_cache v JOIN marks m ON m.path=v.path AND m.stamp=v.stamp AND m.ok=1 WHERE v.path=? AND v.digest=? AND v.stamp=? AND v.identity=?)",
            params![path,digest,time,key],|r|r.get(0))?))
    }
    pub fn checks(&self) -> Result<Value> {
        self.search_db(|db|{
            let mut dates = serde_json::Map::new();
            let mut stmt=db.prepare("SELECT path,ts,ok FROM marks")?;
            let mut rows=stmt.query([])?;
            while let Some(r)=rows.next()? {
                dates.insert(r.get::<_,String>(0)?,json!({"at":r.get::<_,i64>(1)?,"ok":r.get::<_,bool>(2)?}));
            }
            let mut stmt=db.prepare("SELECT path,ts,ok FROM check_log ORDER BY seq DESC LIMIT 25")?;
            let recent=stmt.query_map([],|r|Ok(json!({"path":r.get::<_,String>(0)?,"at":r.get::<_,i64>(1)?,"ok":r.get::<_,bool>(2)?})))?.collect::<Result<Vec<_>,_>>()?;
            Ok(json!({"dates":dates,"recent":recent}))
        })
    }
    pub fn remember_verification(
        &self,
        path: &str,
        digest: &str,
        time: u64,
        key: &str,
    ) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO verify_progress VALUES(?,?,?,?)",
            params![path, digest, time, key],
        )?;
        Ok(())
    }
    pub fn begin(&self, kind: &str, ids: &[String], recover: bool) -> Result<i64> {
        self.begin_download(kind, ids, recover, None)
    }
    pub fn begin_download(
        &self,
        kind: &str,
        ids: &[String],
        recover: bool,
        scope: Option<&str>,
    ) -> Result<i64> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        // A fresh approved fetch releases its exact paused selection atomically.
        // Recovery must still skip items the owner paused before a crash.
        if kind == "fetch" && !recover && ids.iter().any(|id| id.starts_with("extra-")) {
            Self::pause_selection(&tx, ids, false)?;
        }
        let smart = kind == "changes";
        let kind = if smart { "verify" } else { kind };
        let resume = recover
            && kind == "verify"
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM transfers
              WHERE seq=(SELECT max(seq) FROM transfers)
              AND state IN ('running','paused') AND kind='verify' AND ids=?)",
                [serde_json::to_string(ids)?],
                |r| r.get::<_, bool>(0),
            )?;
        if !resume {
            tx.execute(
                "INSERT OR REPLACE INTO kv(k,v) VALUES('scan_mode',?)",
                [if smart { "changes" } else { "full" }],
            )?;
            tx.execute("DELETE FROM scan_cursor", [])?;
            tx.execute("DELETE FROM verify_progress", [])?;
            tx.execute("DELETE FROM verify_expected", [])?;
        } else {
            // Include jobs started by builds that predate verify_expected.
            tx.execute(
                "INSERT OR IGNORE INTO verify_expected(path,size)
                SELECT path,size FROM queue_files WHERE seq=(SELECT max(seq) FROM transfers)
                AND state!='absent'",
                [],
            )?;
        }
        tx.execute(
            "UPDATE queue_files SET state='interrupted' WHERE state='working'",
            [],
        )?;
        tx.execute(
            "UPDATE transfers SET state='interrupted' WHERE state='running'",
            [],
        )?;
        tx.execute(
            "INSERT INTO transfers(kind,ids,state) VALUES(?,?,'running')",
            params![kind, serde_json::to_string(ids)?],
        )?;
        let seq = tx.last_insert_rowid();
        if let Some(hash) = scope {
            tx.execute(
                "INSERT OR REPLACE INTO kv(k,v) VALUES('batch-scope',?)",
                [json!({"seq":seq,"hash":hash}).to_string()],
            )?;
        }
        tx.execute("DELETE FROM queue_files WHERE seq NOT IN (SELECT seq FROM transfers ORDER BY seq DESC LIMIT 50)",[])?;
        tx.commit()?;
        Ok(seq)
    }
    fn pause_selection(tx: &rusqlite::Transaction<'_>, ids: &[String], pause: bool) -> Result<()> {
        let raw: Option<String> = tx
            .query_row("SELECT v FROM kv WHERE k='download-layout'", [], |r| {
                r.get(0)
            })
            .optional()?;
        let mut layout: crate::downloads::Layout = raw
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default();
        let before = layout.paused.clone();
        if pause {
            for id in ids {
                if id.starts_with("extra-") && !layout.held(id) && !layout.paused.contains(id) {
                    layout.paused.push(id.clone());
                }
            }
        } else {
            layout.paused.retain(|id| !ids.contains(id));
        }
        if before != layout.paused {
            layout.revision += 1;
            tx.execute(
                "INSERT OR REPLACE INTO kv(k,v) VALUES('download-layout',?)",
                [serde_json::to_string(&layout)?],
            )?;
        }
        Ok(())
    }
    pub fn end(&self, seq: i64, status: &str) -> Result<()> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute(
            "UPDATE queue_files SET state=? WHERE seq=? AND state='working'",
            params![
                if status == "paused" {
                    "paused"
                } else {
                    "stopped"
                },
                seq
            ],
        )?;
        if status == "paused" {
            let ids: Option<String> = tx
                .query_row(
                    "SELECT ids FROM transfers WHERE seq=? AND kind='fetch'",
                    [seq],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(raw) = ids {
                let mut ids: Vec<String> = serde_json::from_str(&raw)?;
                // Preserve approved order even when paused before planning the files.
                let mut files = tx.prepare("SELECT item,state FROM queue_files WHERE seq=?")?;
                let mut seen = std::collections::HashSet::new();
                let mut unfinished = std::collections::HashSet::new();
                let mut rows = files.query([seq])?;
                while let Some(row) = rows.next()? {
                    let id: String = row.get(0)?;
                    seen.insert(id.clone());
                    if matches!(row.get::<_, String>(1)?.as_str(), "queued" | "paused") {
                        unfinished.insert(id);
                    }
                }
                ids.retain(|id| !seen.contains(id) || unfinished.contains(id));
                if !ids.is_empty() {
                    Self::pause_selection(&tx, &ids, true)?;
                }
            }
        }
        tx.execute(
            "UPDATE transfers SET state=? WHERE seq=?",
            params![status, seq],
        )?;
        tx.commit()?;
        Ok(())
    }
    // The file report keeps a record, but nothing offers to resume this item or
    // starts it again after a crash. A job that still runs keeps its selection.
    pub fn cancel_download(&self, id: &str, running: bool) -> Result<()> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute(
            "UPDATE queue_files SET state='cancelled',note='Download cancelled.'
            WHERE item=?1 AND state NOT IN ('verified','existing') AND seq=
            (SELECT max(seq) FROM queue_files JOIN transfers USING(seq)
            WHERE item=?1 AND kind IN ('fetch','schedule'))",
            [id],
        )?;
        let last: Option<(i64, String)> = tx
            .query_row(
                "SELECT seq,ids FROM transfers WHERE seq=(SELECT max(seq) FROM transfers)
                AND kind IN ('fetch','schedule') AND state!='complete' AND NOT ?1",
                [running],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((seq, raw)) = last {
            let mut ids: Vec<String> = serde_json::from_str(&raw)?;
            let before = ids.len();
            ids.retain(|k| k != id);
            if ids.is_empty() {
                tx.execute("UPDATE transfers SET state='cancelled' WHERE seq=?", [seq])?;
            } else if ids.len() < before {
                // The others may all be finished already.
                tx.execute(
                    "UPDATE transfers SET ids=?2,state=CASE
                    WHEN EXISTS(SELECT 1 FROM queue_files WHERE seq=?1)
                    AND NOT EXISTS(SELECT 1 FROM queue_files WHERE seq=?1
                    AND state NOT IN ('verified','existing','cancelled')) THEN 'complete'
                    WHEN state='running' THEN 'interrupted' ELSE state END WHERE seq=?1",
                    params![seq, serde_json::to_string(&ids)?],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn plan_files(
        &self,
        seq: i64,
        rows: &[(&str, &crate::catalog::Asset, &str)],
        verify: bool,
    ) -> Result<usize> {
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO queue_files(seq,pos,item,path,size,state) VALUES(?,?,?,?,?,?)",
            )?;
            for (i, (item, file, state)) in rows.iter().enumerate() {
                insert.execute(params![seq, i, item, file.path, file.size, state])?;
            }
        }
        let mut lost = 0;
        if verify {
            tx.execute(
                "INSERT OR IGNORE INTO verify_expected(path,size)
                SELECT path,size FROM queue_files WHERE seq=? AND state='queued'",
                [seq],
            )?;
            lost = tx.execute(
                "UPDATE queue_files SET state='stopped',
                note='Present in the previous scan, now unavailable. Check the drive and file path.'
                WHERE seq=? AND state='absent' AND path IN (SELECT path FROM verify_expected)",
                [seq],
            )?;
        }
        tx.commit()?;
        Ok(lost)
    }
    pub fn file_state(&self, seq: i64, path: &str, state: &str, note: &str) -> Result<()> {
        if seq == 0 {
            return Ok(());
        }
        let note = note.chars().take(350).collect::<String>();
        let n = self.0.lock().unwrap().execute(
            // A file cancelled meanwhile stays that way in this report.
            "UPDATE queue_files SET state=CASE state WHEN 'cancelled' THEN state ELSE ?1 END,
            note=CASE state WHEN 'cancelled' THEN note ELSE ?2 END WHERE seq=?3 AND path=?4",
            params![state, note, seq, path],
        )?;
        ensure!(n == 1, "File missing from job report");
        Ok(())
    }
    pub fn retry(&self, seq: i64, path: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE queue_files SET retries=retries+1 WHERE seq=? AND path=?",
            params![seq, path],
        )?;
        Ok(())
    }
    pub fn report(&self, seq: i64) -> Result<Value> {
        let db = self.0.lock().unwrap();
        let (kind, state, created) = db.query_row(
            "SELECT kind,state,created FROM transfers WHERE seq=?",
            [seq],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )?;
        let mut q = db.prepare(
            "SELECT item,path,size,state,note,retries FROM queue_files WHERE seq=? ORDER BY pos",
        )?;
        let files:Vec<Value>=q.query_map([seq],|r|Ok(json!({
            "id":r.get::<_,String>(0)?,"path":r.get::<_,String>(1)?,"size":r.get::<_,u64>(2)?,
            "state":r.get::<_,String>(3)?,"note":r.get::<_,String>(4)?,"retries":r.get::<_,u64>(5)?
        })))?.collect::<Result<_,_>>()?;
        Ok(json!({"seq":seq,"kind":kind,"state":state,"created":created,"files":files}))
    }
    pub fn record_transfer(&self, bytes: u64, millis: u64) -> Result<()> {
        if bytes < 1_048_576 || millis < 1_000 {
            return Ok(());
        }
        let mut db = self.0.lock().unwrap();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO rate_history(bytes,millis) VALUES(?,?)",
            params![bytes, millis],
        )?;
        tx.execute("DELETE FROM rate_history WHERE seq NOT IN (SELECT seq FROM rate_history ORDER BY seq DESC LIMIT 12)",[])?;
        tx.commit()?;
        Ok(())
    }
    pub fn rate_history(&self) -> Result<Value> {
        let db = self.0.lock().unwrap();
        let (files,bytes,millis,at):(u64,u64,u64,u64)=db.query_row(
            "SELECT count(*),coalesce(sum(bytes),0),coalesce(sum(millis),0),coalesce(max(at),0) FROM rate_history WHERE at BETWEEN unixepoch()-2592000 AND unixepoch()",[],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
        )?;
        Ok(
            json!({"files":files,"bytes":bytes,"rate":(bytes as f64*1000.0/(millis.max(1) as f64)) as u64,"at":at}),
        )
    }
    pub fn local_clock(&self) -> Result<(String, u16)> {
        let db = self.0.lock().unwrap();
        Ok(db.query_row("SELECT date('now','localtime'), 60*strftime('%H','now','localtime')+strftime('%M','now','localtime')",[],|r|Ok((r.get(0)?,r.get(1)?)))?)
    }
    pub fn history(&self) -> Result<Vec<Value>> {
        let db = self.0.lock().unwrap();
        let mut q = db.prepare(
            "SELECT seq,created,kind,ids,state FROM transfers ORDER BY seq DESC LIMIT 50",
        )?;
        let rows = q.query_map([], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut jobs = vec![];
        for row in rows {
            let (seq, created, kind, ids, state) = row?;
            jobs.push(json!({"seq":seq,"created":created,"kind":kind,"ids":serde_json::from_str::<Vec<String>>(&ids)?,"state":state}));
        }
        Ok(jobs)
    }
    pub fn last(&self) -> Result<Value> {
        let db = self.0.lock().unwrap();
        let v = db
            .query_row(
                "SELECT kind,ids,state,created,seq FROM transfers ORDER BY seq DESC LIMIT 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()?;
        match v {
            Some((kind, ids, state, created, seq)) => {
                let mut last = json!({"seq":seq,"kind":kind,"ids":serde_json::from_str::<Vec<String>>(&ids)?,"state":state,"created":created});
                if kind == "verify" {
                    last["smart"] = json!(db.query_row(
                        "SELECT EXISTS(SELECT 1 FROM kv WHERE k='scan_mode' AND v='changes')",
                        [],
                        |r| r.get::<_, bool>(0)
                    )?);
                }
                if kind == "verify" && state == "paused" {
                    last["resumeBytes"] = json!(db.query_row(
                        "SELECT COALESCE(SUM(pos),0) FROM scan_cursor",
                        [],
                        |r| r.get::<_, u64>(0)
                    )?);
                    // Potential savings only. The file handle is checked again on resume.
                    last["scan"] = db.query_row(
                        "SELECT COUNT(*), COALESCE(SUM(e.size),0)
                        FROM verify_expected e JOIN verify_progress v ON e.path=v.path
                        JOIN marks m ON m.path=v.path AND m.stamp=v.stamp AND m.ok=1",
                        [],
                        |r| Ok(json!({"files":r.get::<_,u64>(0)?,"bytes":r.get::<_,u64>(1)?})),
                    )?;
                }
                Ok(last)
            }
            None => Ok(Value::Null),
        }
    }
}
#[test]
fn durable_recovery() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let c = Catalog::open()?;
    let db = Store::open(&path, &c)?;
    db.put("mode", "offline")?;
    db.begin("fetch", &["books".into(), "wiki".into()], false)?;
    db.checkpoint("books", "123", 3, 8)?;
    drop(db);
    let db = Store::open(&path, &c)?;
    assert_eq!(db.last()?["ids"], json!(["books", "wiki"]));
    assert_eq!(db.get("mode")?.unwrap(), "offline");
    assert_eq!(db.previously_checked("books", "123", 8)?, 3);
    assert_eq!(db.previously_checked("books", "123", 9)?, 0);
    assert_eq!(db.previously_checked("books", "456", 8)?, 0);
    Ok(())
}
#[test]
fn recovered_checks_are_scoped_to_the_interrupted_selection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("state.sqlite");
    let c = Catalog::open()?;
    let db = Store::open(&path, &c)?;
    let ids = ["books".to_owned(), "wiki".to_owned()];
    db.begin("verify", &ids, false)?;
    db.mark("file", 123, true)?;
    db.remember_verification("file", "digest", 123, "drive-file")?;
    drop(db);
    let db = Store::open(&path, &c)?;
    db.begin("verify", &ids, true)?;
    assert!(db.has_verification("file", "digest", 123, "drive-file")?);
    assert!(!db.has_verification("file", "other", 123, "drive-file")?);
    assert!(!db.has_verification("file", "digest", 124, "drive-file")?);
    assert!(!db.has_verification("file", "digest", 123, "different")?);
    db.begin("verify", &[ids[1].clone(), ids[0].clone()], true)?;
    assert!(!db.has_verification("file", "digest", 123, "drive-file")?);
    Ok(())
}
#[test]
fn bounded_rate_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("db");
    let c = Catalog::open()?;
    let db = Store::open(&path, &c)?;
    db.record_transfer(100, 2000)?;
    db.record_transfer(2_000_000, 20)?;
    assert_eq!(db.rate_history()?["files"], 0);
    db.record_transfer(9_000_000, 2000)?;
    for _ in 0..6 {
        db.record_transfer(3_000_000, 1000)?;
        db.record_transfer(9_000_000, 2000)?;
    }
    drop(db);
    let db = Store::open(&path, &c)?;
    assert_eq!(db.rate_history()?["files"], 12);
    assert_eq!(db.rate_history()?["rate"], 4_000_000);
    db.0.lock()
        .unwrap()
        .execute("UPDATE rate_history SET at=unixepoch()-2678400", [])?;
    assert_eq!(db.rate_history()?["rate"], 0);
    Ok(())
}
