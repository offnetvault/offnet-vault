//! Additive relocation of a single complete addition, including all its shards.
//! Only our recorded scratch file may be appended. A completed source is never
//! renamed, opened for writing or removed. Switching and marks commit together.
use super::*;
use crate::{
    backup,
    catalog::Asset,
    discover, downloads, engine,
    runtime::{Job, Progress},
};

const JOURNAL: &str = "storage-copies-v1";

#[derive(Clone, Serialize, Deserialize)]
struct Part {
    identity: String,
    temp: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Copy {
    id: String,
    key: String,
    folder: String,
    manifest: String,
    retained: bool,
    parts: Vec<Option<Part>>,
}
#[derive(Default, Serialize, Deserialize)]
struct Journal(Vec<Copy>);
impl Journal {
    fn read(s: &Shared) -> Result<Self> {
        Ok(s.db
            .get(JOURNAL)?
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }
    fn get(&self, id: &str, key: &str) -> Option<&Copy> {
        self.0.iter().find(|x| x.id == id && x.key == key)
    }
    fn remove(&mut self, id: &str, key: &str) {
        self.0.retain(|x| x.id != id || x.key != key);
    }
    fn save(&mut self, s: &Shared, entry: &Copy) -> Result<()> {
        self.remove(&entry.id, &entry.key);
        self.0.push(entry.clone());
        s.db.put(JOURNAL, &serde_json::to_string(self)?)
    }
}
pub(crate) fn finish_recovery(tx: &rusqlite::Transaction<'_>, id: &str, key: &str) -> Result<()> {
    use rusqlite::OptionalExtension;
    let raw: Option<String> = tx
        .query_row("SELECT v FROM kv WHERE k=?1", [JOURNAL], |r| r.get(0))
        .optional()?;
    if let Some(raw) = raw {
        let mut history: Journal = serde_json::from_str(&raw)?;
        if history.get(id, key).is_some() {
            history.remove(id, key);
            tx.execute(
                "UPDATE kv SET v=?1 WHERE k=?2",
                [&serde_json::to_string(&history)?, JOURNAL],
            )?;
        }
    }
    Ok(())
}
fn eligible(
    s: &Shared,
    it: &Item,
    layout: &downloads::Layout,
    status: &str,
    check: &Value,
) -> Result<()> {
    ensure!(
        status == "verified",
        "Verify the entire addition before copying."
    );
    ensure!(
        !layout.held(&it.id) && !layout.paused.contains(&it.id),
        "Restore this item to the active library first."
    );
    ensure!(
        check["level"] != "warning",
        "Resolve the warning for this file first."
    );
    ensure!(
        !s.preview && !s.temporary,
        "Open the regular Vault to copy files."
    );
    Ok(())
}
pub(super) fn recorded(s: &Shared, key: &str) -> Result<usize> {
    Ok(Journal::read(s)?.0.iter().filter(|x| x.key == key).count())
}
pub(super) fn info(s: &Shared, reg: &Registry) -> Result<Value> {
    let mut value = reg.info(s)?;
    let history = Journal::read(s)?;
    let mut items = vec![];
    let layout = downloads::Layout::read(s)?;
    let marks = s.db.marks()?;
    let checks = crate::addition_checks::Inspections::read(s)?;
    for it in discover::queue(s)? {
        // A single unreadable addition must not hide the drive controls.
        let status = discover::extra_status(s, &it, &marks)
            .map(|v| v.0)
            .unwrap_or("unreadable");
        let check = checks
            .check(s, &it, status)
            .unwrap_or_else(|_| json!({"level":"warning"}));
        let records: Vec<_> = history
            .0
            .iter()
            .filter(|x| x.id == it.id && (x.key == PRIMARY || reg.places.contains_key(&x.key)))
            .map(|x| json!({"key":x.key,"retained":x.retained}))
            .collect();
        let eligible = eligible(s, &it, &layout, status, &check).is_ok();
        if eligible || !records.is_empty() {
            items.push(json!({"id":it.id,"name":it.name,"role":it.role,"bytes":it.bytes,"files":it.files.len(),
                "from":reg.key(&it.id),"copies":records,"eligible":eligible,"status":status}));
        }
    }
    value["copyItems"] = json!(items);
    Ok(value)
}
fn manifest(it: &Item) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(&it.files)?)
        .to_hex()
        .to_string())
}
pub(crate) fn file_meta(f: &File) -> Result<Value> {
    let m = f.metadata()?;
    let stamp = catalog::stamp(&m);
    ensure!(m.is_file() && stamp > 0, "Cannot identify this file.");
    Ok(json!({"identity":identity(f)?,"stamp":stamp,"size":m.len()}))
}
fn complete_path(a: &Asset, root: &Path) -> Result<PathBuf> {
    let (dest, partial) = a.paths(root)?;
    ensure!(
        !partial.try_exists()?,
        "There is a download partial here. Choose a different destination."
    );
    Ok(dest)
}
pub(crate) fn temp_path(dest: &Path, tag: &str) -> Result<PathBuf> {
    ensure!(
        tag.len() == 32 && tag.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid copy record."
    );
    let path = dest.with_file_name(format!(".vault-{tag}.vaultcopy"));
    catalog::plain(&path)?;
    Ok(path)
}
fn destination(dest: &Path, part: Option<&Part>, size: u64, fresh: bool) -> Result<Value> {
    if dest.try_exists()? {
        let part = part
            .context("A file already exists at the destination. Vault will leave it untouched.")?;
        let state = file_meta(&engine::open(dest, false)?)?;
        ensure!(
            state["identity"] == part.identity && state["size"] == size,
            "The existing copy changed. Choose a different folder."
        );
        return Ok(json!({"action":"check","saved":size,"meta":state}));
    }
    if let Some(part) = part
        && let Some(tag) = &part.temp
    {
        let path = temp_path(dest, tag)?;
        if path.try_exists()? && !fresh {
            let state = file_meta(&engine::open(&path, false)?)?;
            ensure!(
                state["identity"] == part.identity && state["size"].as_u64().unwrap() <= size,
                "The unfinished copy changed. Review a fresh copy instead."
            );
            return Ok(json!({"action":"resume","saved":state["size"],"meta":state,"tag":tag}));
        }
    }
    Ok(json!({"action":"copy","saved":0}))
}
pub(super) fn plan(s: &Shared, reg: &Registry, input: &Value) -> Result<Value> {
    let id = input["id"].as_str().context("Select one addition.")?;
    let key = input["key"].as_str().context("Select a destination.")?;
    let fresh = input["fresh"] == true;
    let it = discover::queue(s)?
        .into_iter()
        .find(|x| x.id == id)
        .context("Only saved additions can be copied.")?;
    let from = reg.key(id);
    ensure!(from != key, "Choose another folder.");
    let layout = downloads::Layout::read(s)?;
    let status = discover::extra_status(s, &it, &s.db.marks()?)?.0;
    let check = crate::addition_checks::Inspections::read(s)?.check(s, &it, status)?;
    eligible(s, &it, &layout, status, &check)?;
    let source = reg.resolve(s, from)?;
    let target = reg.resolve(s, key)?;
    let src_dir = identity(&directory(&source)?)?;
    let dst_dir = identity(&directory(&target)?)?;
    ensure!(
        dst_dir != src_dir,
        "Both locations refer to the same folder."
    );
    let history = Journal::read(s)?;
    let previous = history.get(id, key);
    let hash = manifest(&it)?;
    if let Some(old) = previous {
        ensure!(
            old.manifest == hash && old.folder == dst_dir && old.parts.len() == it.files.len(),
            "Saved copy does not match this folder or version."
        );
    }
    let mut files = vec![];
    let mut needed = 0u64;
    for (i, a) in it.files.iter().enumerate() {
        let path = complete_path(a, &source)?;
        let src = file_meta(&engine::open(&path, false)?)?;
        ensure!(src["size"] == a.size, "The source size changed.");
        let dest = complete_path(a, &target)?;
        let state = destination(
            &dest,
            previous.and_then(|v| v.parts[i].as_ref()),
            a.size,
            fresh,
        )?;
        needed = needed
            .checked_add(a.size - state["saved"].as_u64().unwrap())
            .context("Size overflow.")?;
        files.push(json!({"file":a.filename(),"sha256":a.digest,"bytes":a.size,"source":src,"target":state}));
    }
    let mut space = Space::default();
    space.add(&target, needed)?;
    Ok(
        json!({"op":"copy","id":id,"key":key,"from":from,"source":source,"path":target,
        "sourceDir":src_dir,"targetDir":dst_dir,"manifest":hash,"bytes":it.bytes,"name":it.name,
        "role":it.role,"files":files,"needed":needed,"enough":space.enough(),"fresh":fresh,
        "sameVolume":volume(&source)?==volume(&target)?,"queueRevision":layout.revision,
        "retained":previous.is_some_and(|v|v.retained)}),
    )
}

// Keep the read handle through publication on Windows. Denying writers
// protects the verified bytes. Only the name may change during the rename.
pub(crate) fn read_stage(path: &Path) -> Result<File> {
    catalog::plain(path)?;
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1 | 4);
    }
    let file = opts.open(path)?;
    #[cfg(not(windows))]
    engine::hold(&file, false)?;
    Ok(file)
}

struct Transfer<'a> {
    s: &'a Shared,
    view: &'a Value,
    source: PathBuf,
    target: PathBuf,
    reg: Registry,
    item: Item,
    history: Journal,
    record: Copy,
}
impl Transfer<'_> {
    fn connected(&self) -> Result<()> {
        let s = self.s;
        ensure!(!s.pause.load(SeqCst), "Copy paused.");
        catalog::Catalog::ensure_root(&s.root)?;
        for (key, path, expected) in [
            (
                self.reg.key(&self.item.id),
                &self.source,
                &self.view["sourceDir"],
            ),
            (&self.record.key, &self.target, &self.view["targetDir"]),
        ] {
            ensure!(
                self.reg.resolve(s, key)? == *path && expected == &identity(&directory(path)?)?,
                "Folder changed. Check Storage."
            );
        }
        Ok(())
    }
    fn one(&mut self, i: usize, a: &Asset, source: &mut File) -> Result<File> {
        self.connected()?;
        let mut report = Progress::new(self.s, &self.item.id, a, i + 1, self.item.files.len());
        let target = &self.view["files"][i]["target"];
        let dest = complete_path(a, &self.target)?;
        let parent = dest.parent().context("Missing copy folder.")?;
        if target["action"] == "check" {
            let mut f = engine::open(&dest, false)?;
            ensure!(file_meta(&f)? == target["meta"], "The saved copy changed.");
            ensure!(
                engine::checksum(&mut f, a, |n| report.update("Checking saved file", n))?,
                "The existing copy failed its checksum. The original location is unchanged."
            );
            return Ok(f);
        }
        fs::create_dir_all(parent)?;
        self.connected()?;
        ensure!(
            !complete_path(a, &self.target)?.try_exists()?,
            "Destination changed after review."
        );
        let prefix = target["saved"].as_u64().context("Missing saved size.")?;
        let (temp, mut out) = if target["action"] == "resume" {
            let path = temp_path(&dest, target["tag"].as_str().unwrap())?;
            let f = engine::open_existing_writer(&path)?;
            ensure!(
                file_meta(&f)? == target["meta"],
                "Saved bytes changed. Review again."
            );
            (path, f)
        } else {
            let tag = hex::encode(rand::random::<[u8; 16]>());
            let path = temp_path(&dest, &tag)?;
            let mut opts = OpenOptions::new();
            opts.create_new(true).read(true).write(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1);
            }
            let f = opts.open(&path)?;
            #[cfg(not(windows))]
            engine::hold(&f, true)?;
            self.record.parts[i] = Some(Part {
                identity: identity(&f)?,
                temp: Some(tag),
            });
            self.history.save(self.s, &self.record)?;
            (path, f)
        };
        let mut boundary = prefix;
        backup::append_checked(
            source,
            &mut out,
            parent,
            prefix,
            a.size,
            SPARE,
            |phase, n| {
                if n >= boundary {
                    self.connected()?;
                    boundary = n.saturating_add(128 * 1024 * 1024)
                }
                report.update(phase, n)
            },
        )?;
        let id = identity(&out)?;
        drop(out);
        self.connected()?;
        let mut saved = read_stage(&temp)?;
        ensure!(identity(&saved)? == id, "The temporary copy changed.");
        ensure!(
            engine::checksum(&mut saved, a, |n| report.update("Verifying copy", n))?,
            "Copy checksum failed. Kept the source and the temporary copy."
        );
        report.update("Saving verified copy", a.size)?;
        self.connected()?;
        ensure!(
            identity(&saved)? == identity(&read_stage(&temp)?)?
                && !complete_path(a, &self.target)?.try_exists()?,
            "Destination changed before saving."
        );
        backup::publish(&temp, &dest)?;
        let f = engine::open(&dest, false)?;
        ensure!(
            file_meta(&f)? == file_meta(&saved)?,
            "The verified file changed before switching."
        );
        Ok(f)
    }
}

fn run(s: &Shared, view: &Value, mut after_file: impl FnMut(usize) -> Result<()>) -> Result<()> {
    catalog::Catalog::ensure_root(&s.root)?;
    catalog::plain(&s.root.join("Kit"))?;
    let _lock = engine::open(&s.root.join("Kit/.transfer.lock"), true)?;
    let reg = Registry::read(s)?;
    let id = view["id"].as_str().context("Missing item.")?;
    let key = view["key"].as_str().context("Missing target.")?;
    let from = reg.key(id).to_owned();
    let source = reg.resolve(s, &from)?;
    let target = reg.resolve(s, key)?;
    let _src = directory(&source)?;
    let _dst = directory(&target)?;
    let _markers = [from.as_str(), key]
        .into_iter()
        .filter(|k| *k != PRIMARY)
        .map(|k| reg.place(k)?.check(k))
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        &plan(s, &reg, view)? == view && view["enough"] == true,
        "Storage changed after review. Check the locations again."
    );
    let item = discover::queue(s)?
        .into_iter()
        .find(|x| x.id == id)
        .context("Missing addition.")?;
    let history = Journal::read(s)?;
    let mut record = history.get(id, key).cloned().unwrap_or(Copy {
        id: id.into(),
        key: key.into(),
        folder: identity(&_dst)?,
        manifest: manifest(&item)?,
        retained: false,
        parts: vec![None; item.files.len()],
    });
    record.retained = false;
    let mut old = Copy {
        id: id.into(),
        key: from.clone(),
        folder: identity(&_src)?,
        manifest: manifest(&item)?,
        retained: true,
        parts: vec![],
    };
    let mut transfer = Transfer {
        s,
        view,
        source,
        target,
        reg,
        item: item.clone(),
        history,
        record,
    };
    let mut guards = vec![];
    for (i, a) in item.files.iter().enumerate() {
        let mut src = engine::open(&complete_path(a, &transfer.source)?, false)?;
        ensure!(
            file_meta(&src)? == view["files"][i]["source"],
            "Source changed since review."
        );
        old.parts.push(Some(Part {
            identity: identity(&src)?,
            temp: None,
        }));
        let dst = transfer.one(i, a, &mut src)?;
        guards.push((src, dst));
        after_file(i)?;
    }
    // No network approvals or jobs can interleave with the assignment switch.
    // Reload registrations here to preserve additions queued during a long copy.
    let _gate = s.gate.lock().unwrap();
    transfer.connected()?;
    let mut current = Registry::read(s)?;
    ensure!(
        current.key(id) == from && current.revision == transfer.reg.revision,
        "The selected location changed."
    );
    let layout = downloads::Layout::read(s)?;
    let status = discover::extra_status(s, &item, &s.db.marks()?)?.0;
    let check = crate::addition_checks::Inspections::read(s)?.check(s, &item, status)?;
    eligible(s, &item, &layout, status, &check)?;
    let mut verified = vec![];
    for (i, (a, (src, dst))) in item.files.iter().zip(&guards).enumerate() {
        let original = engine::open(&complete_path(a, &transfer.source)?, false)?;
        let new = engine::open(&complete_path(a, &transfer.target)?, false)?;
        ensure!(
            file_meta(src)? == view["files"][i]["source"]
                && identity(&original)? == identity(src)?
                && identity(&new)? == identity(dst)?
                && new.metadata()?.len() == a.size,
            "Files changed. The previous location was kept."
        );
        let ts = catalog::stamp(&dst.metadata()?);
        ensure!(ts > 0, "Cannot read the new file timestamp.");
        verified.push((a, ts, identity(dst)?));
    }
    current.items.insert(id.into(), key.into());
    current.revision = current
        .revision
        .checked_add(1)
        .context("Invalid revision.")?;
    let history = &mut transfer.history;
    history.remove(id, key);
    history.remove(id, &from);
    history.0.push(old);
    transfer.connected()?;
    s.db.search_db(|db| {
        let tx = db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO kv VALUES(?1,?2)",
            [KEY, &serde_json::to_string(&current)?],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO kv VALUES(?1,?2)",
            [JOURNAL, &serde_json::to_string(&transfer.history)?],
        )?;
        for (asset, time, identity) in verified {
            tx.execute(
                "INSERT OR REPLACE INTO marks(path,stamp,ok) VALUES(?,?,1)",
                rusqlite::params![asset.path, time],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO check_cache VALUES(?,?,?,?)",
                rusqlite::params![asset.path, asset.digest, time, identity],
            )?;
            tx.execute("DELETE FROM receipt WHERE path=?", [&asset.path])?;
        }
        tx.commit()?;
        Ok(())
    })?;
    *s.approval.lock().unwrap() = None;
    *s.security_permit.lock().unwrap() = None;
    *s.location_review.lock().unwrap() = None;
    Ok(())
}

pub(super) fn start(s: &Shared, view: Value) -> Result<Value> {
    ensure!(
        view["enough"] == true,
        "Leave at least 5 GB free on the destination drive."
    );
    ensure!(
        s.launcher.snapshot()["active"] != true,
        "Stop the active model before copying."
    );
    let (_, summary, _) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
    ensure!(!summary.blocked, "Another writer is using the archive.");
    let id = view["id"].as_str().context("Missing item.")?.to_owned();
    *s.approval.lock().unwrap() = None;
    s.pause.store(false, SeqCst);
    *s.job.lock().unwrap() = Job {
        active: true,
        verify: true,
        local_copy: true,
        copy_id: hex::encode(rand::random::<[u8; 12]>()),
        ids: vec![id],
        phase: "Preparing copy".into(),
        ..Default::default()
    };
    let worker = s.clone();
    let started=std::thread::Builder::new().name("vault-copy".into()).spawn(move||{
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||run(&worker,&view,|_|Ok(()))))
            .unwrap_or_else(|_|Err(anyhow::anyhow!("Local copy worker stopped.")));
        let _gate=worker.gate.lock().unwrap();
        let (error,message)=match result{
            Ok(())=>(false,format!("Verified and switched to {}. The previous copy is still available.",view["path"].as_str().unwrap_or_default())),
            Err(_) if worker.pause.load(SeqCst)=>(false,"Copy paused. Review it in Storage to resume. The previous location is unchanged.".into()),
            Err(e)=>(true,format!("Copy stopped. The previous location is unchanged. {e:#}").chars().take(600).collect())
        };
        worker.db.event(&message);
        let mut job=worker.job.lock().unwrap();
        job.error=error;
        job.message=message;
        job.active=false;
    });
    if let Err(e) = started {
        *s.job.lock().unwrap() = Job::default();
        return Err(e.into());
    }
    Ok(json!({"started":true}))
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{catalog::Catalog, store::Store};
    use sha2::{Digest, Sha256};

    pub(crate) fn reopen(dir: &Path) -> Result<Shared> {
        let catalog = Catalog::open()?;
        let db = Store::open(&dir.join("settings/vault.sqlite"), &catalog)?;
        crate::transfer_test::fixture(dir.join("archive"), catalog, db, 1)
    }
    pub(crate) fn setup() -> Result<(tempfile::TempDir, Shared, Item, String)> {
        let dir = tempfile::tempdir()?;
        let folder = dir.path();
        fs::create_dir_all(folder.join("archive/Kit"))?;
        fs::write(
            folder.join("archive/Kit/catalog.json"),
            include_bytes!("../../assets/catalog.json"),
        )?;
        fs::create_dir(folder.join("settings"))?;
        let s = reopen(folder)?;
        let files: Vec<_> = (1..=2)
            .map(|i| {
                let name = format!("fixture-{i:05}-of-00002.gguf");
                let data = vec![i; if i == 1 { 5_000_021 } else { 128 }];
                Asset {
                    url: format!(
                        "https://huggingface.co/demo/copy/resolve/{}/{name}",
                        "b".repeat(40)
                    ),
                    size: data.len() as u64,
                    digest: hex::encode(Sha256::digest(data)),
                    method: "sha256".into(),
                    path: name,
                }
            })
            .collect();
        let hash = blake3::hash(format!("complete-set/{}", files[0].url).as_bytes());
        let id = format!("extra-{}", &hash.to_hex()[..24]);
        let mut item = Item {
            id: id.clone(),
            role: "Models".into(),
            group: "extras".into(),
            package: id.clone(),
            kind: "extra".into(),
            name: "Test split".into(),
            link: "https://huggingface.co/demo/copy".into(),
            note: "".into(),
            bytes: files.iter().map(|a| a.size).sum(),
            files,
        };
        for (i, a) in item.files.iter_mut().enumerate() {
            a.path = format!("Additions/Models/{id}/{}", a.path);
            let p = a.paths(&s.root)?.0;
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(&p, vec![(i + 1) as u8; a.size as usize])?;
            s.db.mark(&a.path, catalog::stamp(&p.metadata()?), true)?;
        }
        s.db.put("extras", &serde_json::to_string(&[&item])?)?;
        let data = edit(&s, json!({"op":"register","path":folder.join("second")}))?;
        let key = data["places"][1]["key"].as_str().unwrap().to_owned();
        assert_eq!(data["copyItems"][0]["eligible"], true);
        Ok((dir, s, item, key))
    }
    pub(crate) fn backup_second(s: &Shared, it: &Item, key: &str) -> Result<()> {
        edit(s, json!({"op":"copy","id":it.id,"key":key}))?;
        idle(s)
    }
    fn preview(s: &Shared, it: &Item, key: &str) -> Result<Value> {
        plan(s, &Registry::read(s)?, &json!({"key":key,"id":it.id}))
    }
    fn idle(s: &Shared) -> Result<()> {
        let start = Instant::now();
        while s.job.lock().unwrap().active {
            ensure!(
                start.elapsed() < Duration::from_secs(15),
                "Unexpected timeout."
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let j = s.job.lock().unwrap();
        ensure!(!j.error, "{}", j.message);
        Ok(())
    }
    #[test]
    fn saved_prefix_is_checked_before_appending_and_restarts_without_a_network_job() -> Result<()> {
        let (dir, s, it, key) = setup()?;
        let dst = dir.path().join("second");
        let dest = complete_path(&it.files[0], &dst)?;
        fs::create_dir_all(dest.parent().unwrap())?;
        let tag = "c".repeat(32);
        let temp = temp_path(&dest, &tag)?;
        let prefix = 2_000_071;
        fs::write(&temp, vec![1; prefix])?;
        let part = Part {
            identity: identity(&engine::open(&temp, false)?)?,
            temp: Some(tag),
        };
        let pending = Copy {
            id: it.id.clone(),
            key: key.clone(),
            manifest: manifest(&it)?,
            folder: identity(&directory(&dst)?)?,
            retained: false,
            parts: vec![Some(part), None],
        };
        Journal::default().save(&s, &pending)?;
        drop(s);
        let s = reopen(dir.path())?;
        let view = preview(&s, &it, &key)?;
        assert_eq!(view["files"][0]["target"]["action"], "resume");
        assert_eq!(view["needed"], it.bytes - prefix as u64);
        assert!(!s.job.lock().unwrap().active);
        assert!(
            command(
                &s,
                &json!({"op":"copy","id":it.id,"key":key,"action":"saveLocation","approved":true})
            )
            .is_err()
        );
        assert_eq!(temp.metadata()?.len(), prefix as u64);
        let capture = s.db.last()?;
        run(&s, &view, |_| Ok(()))?;
        assert_eq!(s.db.last()?, capture);
        assert_eq!(root(&s, &it.id)?, dst);
        assert_eq!(fs::read(dest)?, vec![1; it.files[0].size as usize]);
        assert!(!temp.exists());
        Ok(())
    }
    #[test]
    fn paused_or_held_and_unverified_items_cannot_switch() -> Result<()> {
        let (_dir, s, it, key) = setup()?;
        for k in ["later", "paused", "hidden"] {
            let mut layout = json!({"order":[],"later":[],"paused":[],"hidden":[],"revision":1});
            layout[k] = json!([it.id]);
            s.db.put("download-layout", &serde_json::to_string(&layout)?)?;
            assert!(preview(&s, &it, &key).is_err());
        }
        s.db.put(
            "download-layout",
            r#"{"order":[],"later":[],"paused":[],"hidden":[],"revision":2}"#,
        )?;
        assert!(preview(&s, &it, &key).is_ok());
        s.db.mark(&it.files[0].path, 1, true)?;
        assert!(preview(&s, &it, &key).is_err());
        assert!(
            command(
                &s,
                &json!({"op":"copy","id":"wiki","key":key,"action":"reviewLocation"})
            )
            .is_err()
        );
        assert_eq!(root(&s, &it.id)?, s.root);
        Ok(())
    }
    #[test]
    fn github_release_stays_data_and_other_items_stay_put() -> Result<()> {
        let (dir, s, model, key) = setup()?;
        let link = "https://github.com/fixture/sample";
        let url = format!("{link}/releases/download/v1.0/notes.txt");
        let hash = blake3::hash(url.as_bytes());
        let id = format!("extra-{}", &hash.to_hex()[..24]);
        let data = b"offline release notes";
        let file = Asset {
            path: format!("Additions/GitHub/{id}/notes.txt"),
            size: data.len() as u64,
            digest: hex::encode(Sha256::digest(data)),
            method: "sha256".into(),
            url,
        };
        let gh = Item {
            id: id.clone(),
            package: id.clone(),
            group: "extras".into(),
            role: "GitHub".into(),
            name: "fixture/sample / notes.txt".into(),
            kind: "extra".into(),
            link: link.into(),
            note: String::new(),
            bytes: file.size,
            files: vec![file.clone()],
        };
        let src = file.paths(&s.root)?.0;
        fs::create_dir_all(src.parent().unwrap())?;
        fs::write(&src, data)?;
        s.db.mark(&file.path, catalog::stamp(&src.metadata()?), true)?;
        s.db.put("extras", &serde_json::to_string(&[&model, &gh])?)?;
        let layout = downloads::Layout::read(&s)?;
        let dest = dir.path().join("second");
        let approval = command(
            &s,
            &json!({"action":"reviewLocation","op":"copy","id":id,"key":key}),
        )?;
        let marker = dest.join(MARKER);
        let saved = fs::read(&marker)?;
        fs::write(&marker, b"wrong")?;
        assert!(command(&s,&json!({"action":"saveLocation","op":"copy","id":id,"key":key,"token":approval["token"],"approved":true})).is_err());
        assert!(!file.paths(&dest)?.0.exists());
        fs::write(marker, saved)?;
        edit(&s, json!({"op":"copy","id":id,"key":key}))?;
        idle(&s)?;
        assert_eq!(root(&s, &model.id)?, s.root);
        assert_eq!(root(&s, &id)?, dest);
        assert_eq!(downloads::Layout::read(&s)?.revision, layout.revision);
        assert_eq!(fs::read(src)?, data);
        assert_eq!(fs::read(file.paths(&dest)?.0)?, data);
        assert_eq!(discover::cached(&s)?["status"][&id], "verified");
        Ok(())
    }
    #[test]
    fn restart_after_one_shard_and_switch_back() -> Result<()> {
        let (dir, s, it, key) = setup()?;
        let old = s.db.last()?;
        let view = preview(&s, &it, &key)?;
        assert_eq!(view["needed"], it.bytes);
        assert!(
            run(&s, &view, |i| {
                assert_eq!(i, 0);
                bail!("simulated interruption")
            })
            .unwrap_err()
            .to_string()
            .contains("simulated")
        );
        assert_eq!(root(&s, &it.id)?, s.root);
        drop(s);
        let s = reopen(dir.path())?;
        let second = dir.path().join("second");
        let next = preview(&s, &it, &key)?;
        assert_eq!(next["needed"], 128);
        assert_eq!(next["files"][0]["target"]["action"], "check");
        assert!(run(&s, &view, |_| Ok(())).is_err());
        let request = json!({"op":"copy","id":it.id,"key":key});
        assert_eq!(edit(&s, request.clone())?["started"], true);
        idle(&s)?;
        assert_eq!(root(&s, &it.id)?, second);
        assert_eq!(discover::cached(&s)?["status"][&it.id], "verified");
        assert!(edit(&s, request).is_err());
        let back = preview(&s, &it, PRIMARY)?;
        assert_eq!(back["needed"], 0);
        assert_eq!(back["retained"], true);
        edit(&s, json!({"op":"copy","key":PRIMARY,"id":it.id}))?;
        idle(&s)?;
        assert_eq!(root(&s, &it.id)?, s.root);
        assert_eq!(s.db.last()?, old);
        for a in &it.files {
            assert_eq!(
                fs::read(a.paths(&s.root)?.0)?,
                fs::read(a.paths(&second)?.0)?
            );
        }
        Ok(())
    }
    #[test]
    fn conflict_bad_digest_and_stale_review_keep_original() -> Result<()> {
        let (dir, s, it, key) = setup()?;
        let view = preview(&s, &it, &key)?;
        let target = it.files[0].paths(&dir.path().join("second"))?.0;
        fs::create_dir_all(target.parent().unwrap())?;
        fs::write(&target, b"unrelated")?;
        assert!(preview(&s, &it, &key).is_err());
        assert!(run(&s, &view, |_| Ok(())).is_err());
        assert_eq!(fs::read(&target)?, b"unrelated");
        fs::rename(&target, target.with_extension("other"))?;
        let src = it.files[1].paths(&s.root)?.0;
        fs::write(&src, vec![9; 128])?;
        // Even an incorrect cached mark cannot substitute for a destination read.
        s.db.mark(&it.files[1].path, catalog::stamp(&src.metadata()?), true)?;
        let e = run(&s, &preview(&s, &it, &key)?, |_| Ok(())).unwrap_err();
        assert!(e.to_string().contains("checksum"), "{e:#}");
        assert_eq!(root(&s, &it.id)?, s.root);
        assert!(!it.files[1].paths(&dir.path().join("second"))?.0.exists());
        fs::write(&src, vec![2; 128])?;
        s.db.mark(&it.files[1].path, catalog::stamp(&src.metadata()?), true)?;
        let e = run(&s, &preview(&s, &it, &key)?, |_| Ok(())).unwrap_err();
        assert!(e.to_string().contains("prefix"));
        let fresh = plan(
            &s,
            &Registry::read(&s)?,
            &json!({"key":key,"id":it.id,"fresh":true}),
        )?;
        assert_eq!(fresh["needed"], 128);
        run(&s, &fresh, |_| Ok(()))?;
        assert_eq!(root(&s, &it.id)?, dir.path().join("second"));
        Ok(())
    }
    #[test]
    fn commit_failure_and_pause_preserve_marks_and_source() -> Result<()> {
        let (_dir, s, it, key) = setup()?;
        let before = s.db.marks()?;
        let view = preview(&s, &it, &key)?;
        assert!(
            run(&s, &view, |i| {
                if i == 1 {
                    s.pause.store(true, SeqCst)
                }
                Ok(())
            })
            .is_err()
        );
        s.pause.store(false, SeqCst);
        let check = preview(&s, &it, &key)?;
        assert_eq!(check["needed"], 0);
        s.db.search_db(|db|{db.execute_batch("CREATE TEMP TRIGGER copy_failure BEFORE INSERT ON marks BEGIN SELECT RAISE(ABORT,'fixture failure'); END;")?;Ok(())})?;
        assert!(
            run(&s, &check, |_| Ok(()))
                .unwrap_err()
                .to_string()
                .contains("fixture failure")
        );
        assert_eq!(s.db.marks()?, before);
        assert_eq!(root(&s, &it.id)?, s.root);
        s.db.search_db(|db| {
            db.execute_batch("DROP TRIGGER copy_failure;")?;
            Ok(())
        })?;
        let req = json!({"action":"reviewLocation","op":"copy","id":it.id,"key":key});
        let approval = command(&s, &req)?;
        let mut submit = req.clone();
        submit["action"] = json!("saveLocation");
        submit["approved"] = json!(true);
        submit["token"] = approval["token"].clone();
        submit["fresh"] = json!(true);
        assert!(command(&s, &submit).is_err());
        submit["fresh"] = json!(false);
        assert!(command(&s, &submit).is_err());
        assert_eq!(root(&s, &it.id)?, s.root);
        run(&s, &check, |_| Ok(()))?;
        assert_eq!(discover::cached(&s)?["status"][&it.id], "verified");
        Ok(())
    }
}
