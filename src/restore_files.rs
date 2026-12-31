//! Additive offline restore of catalog files and locally pinned additions.
//! A comparison cannot start a job. A one-use permit binds the source, local
//! identities and full selection. Only a validated set index crosses the API.
use super::*;
use crate::locations::{directory, file_meta, identity, read_stage, temp_path};
use std::{
    fs::{File, OpenOptions},
    time::{Duration, Instant},
};

#[path = "restore_link.rs"]
mod link;

const SPARE: u64 = 5_000_000_000;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    drive: String,
    serial: u32,
    id: String,
    groups: Vec<usize>,
    #[serde(default)]
    link: Option<link::Choice>,
    fresh: bool,
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Request {
    #[serde(rename = "planRestore")]
    Plan { selection: Selection },
    #[serde(rename = "applyRestore")]
    Apply {
        selection: Selection,
        token: String,
        approved: bool,
    },
}
#[derive(Deserialize, Serialize)]
struct Saved {
    tag: String,
    identity: String,
}

struct Part {
    asset: Asset,
    record: String,
    meta: Value,
}
struct Group {
    root: PathBuf,
    folder: String,
    parts: Vec<Part>,
    addition: Option<String>,
    link: Option<link::Link>,
}
struct Plan {
    source: Source,
    registry: locations::Registry,
    source_id: String,
    signature: Value,
    groups: Vec<Group>,
    view: Value,
}
fn source(s: &Shared, spec: &Selection) -> Result<Volume> {
    let drive = chosen(&spec.drive)?;
    let main = source_drive(s)?;
    ensure!(drive != main, "Choose a separate backup drive.");
    let v = volume(&drive)?;
    ensure!(
        v.serial == spec.serial && v.serial != 0 && volume(&main)?.serial != v.serial,
        "The backup drive changed. Compare files again."
    );
    Ok(v)
}
fn journal_key(folder: &str, f: &Asset) -> String {
    format!(
        "restore-v1-{}",
        digest(format!("{folder}/{}/{}", f.digest, f.path).as_bytes())
    )
}
fn saved(s: &Shared, root: &Path, f: &Asset, record: &str, fresh: bool) -> Result<Value> {
    if fresh {
        return Ok(Value::Null);
    }
    let Some(data) = s.db.get(record)? else {
        return Ok(Value::Null);
    };
    let old: Saved = serde_json::from_str(&data)?;
    let path = temp_path(&f.paths(root)?.0, &old.tag)?;
    if !path.try_exists()? {
        return Ok(Value::Null);
    }
    let info = file_meta(&engine::open(&path, false)?)?;
    ensure!(
        info["identity"] == old.identity && info["size"].as_u64().is_some_and(|n| n <= f.size),
        "The unfinished restore changed. Choose a fresh copy to keep it separate."
    );
    Ok(json!({"tag":old.tag,"meta":info}))
}
fn plan(s: &Shared, spec: &Selection, v: &Volume) -> Result<Plan> {
    ensure!(
        !spec.groups.is_empty()
            && spec.groups.len() <= MAX_FILES
            && spec.groups.windows(2).all(|w| w[0] < w[1]),
        "Select distinct entries in order."
    );
    Catalog::ensure_root(&s.root)?;
    let source = Source::open(v)?.context("Reconnect the backup and compare again.")?;
    let source_id = identity(&directory(&source.root)?)?;
    let (set, _) = source.load(&s.catalog, &spec.id, &mut { MAX_SET })?;
    let report = preview(s, v, &spec.id)?;
    let originals = s.catalog.files().collect::<Vec<_>>();
    let mut groups = vec![];
    let mut entries = vec![];
    let mut space = locations::Space::default();
    let mut needed = 0u64;
    let mut reusable = 0u64;
    let mut bytes = 0u64;
    let mut count = 0;
    let mut locations = Vec::new();
    let mut reg = locations::Registry::read(s)?;
    let mut evidence = Value::Null;
    for &index in &spec.groups {
        let mut row = report["groups"]
            .get(index)
            .context("Unknown entry.")?
            .clone();
        let mut link = None;
        if let Some(choice) = &spec.link {
            ensure!(
                spec.groups.len() == 1
                    && matches!(row["state"].as_str(), Some("unknown" | "disconnected"))
                    && index >= set.files.len(),
                "Review one new or disconnected addition at a time."
            );
            let it = set
                .additions
                .get(index - set.files.len())
                .context("Unknown addition.")?;
            let change = link::review(s, it, choice)?;
            reg = change.registry;
            let root = reg.for_item(s, &it.id)?;
            let mut cmp = Compare {
                source: &source,
                serial: v.serial,
                s,
                marks: Default::default(),
                space: Default::default(),
            };
            row = cmp.group(
                &it.files,
                it.files[0].filename(),
                &it.role,
                Some(&root),
                None,
            )?;
            ensure!(
                matches!(row["state"].as_str(), Some("candidate" | "recheck")),
                "Check the backup and folder. Use a different drive with no conflicts or partial downloads."
            );
            evidence = change.evidence;
            link = Some(link::Link {
                item: it.clone(),
                choice: choice.clone(),
                evidence: evidence.clone(),
            });
        }
        ensure!(
            row["state"] == "candidate" || link.is_some(),
            "The selection is no longer eligible. Compare files again."
        );
        let (assets, root, addition) = if let Some(rec) = set.files.get(index) {
            (vec![originals[rec.index].clone()], s.root.clone(), None)
        } else {
            let it = set
                .additions
                .get(index - set.files.len())
                .context("Unknown backup item.")?;
            locations.push(it.id.clone());
            (
                it.files.clone(),
                reg.for_item(s, &it.id)?,
                Some(it.id.clone()),
            )
        };
        ensure!(
            json!(root) == row["target"] && locations::volume(&root)? != v.serial.to_string(),
            "The assigned drive changed."
        );
        let folder = identity(&directory(&root)?)?;
        let mut parts = Vec::new();
        for (i, f) in assets.into_iter().enumerate() {
            let name = &row["files"][i];
            ensure!(
                name["path"] == f.path && name["from"] == "present",
                "Backup is incomplete."
            );
            let src = engine::open(&f.paths(&source.root)?.0, false)?;
            let src_meta = file_meta(&src)?;
            ensure!(src_meta["size"] == f.size, "Backup length changed.");
            let record = journal_key(&folder, &f);
            let dest = f.paths(&root)?.0;
            let (existing, stage) = if name["to"] == "missing" {
                ensure!(!dest.try_exists()?, "A file appeared. Review again.");
                (Value::Null, saved(s, &root, &f, &record, spec.fresh)?)
            } else {
                ensure!(
                    name["to"] == "checked" || name["to"] == "present",
                    "Keep the existing partial or conflicting file."
                );
                (file_meta(&engine::open(&dest, false)?)?, Value::Null)
            };
            let prefix = stage["meta"]["size"].as_u64().unwrap_or(0);
            if existing.is_null() {
                space.add(&root, f.size - prefix)?;
                needed += f.size - prefix;
                reusable += prefix;
                count += 1;
            }
            bytes += f.size;
            let meta = json!({"path":f.path,"digest":f.digest,"method":f.method,"size":f.size,"to":dest,"folder":folder,"source":src_meta,
                "existing":existing,"stage":stage,"prefix":prefix});
            entries.push(meta.clone());
            parts.push(Part {
                asset: f,
                record,
                meta,
            });
        }
        groups.push(Group {
            root,
            folder,
            parts,
            addition,
            link,
        });
    }
    ensure!(
        count > 0 || spec.link.is_some(),
        "There are no missing files in this selection."
    );
    let signature = json!(reg.scope(
        &locations,
        digest(&serde_json::to_vec(&(
            spec, &source_id, &entries, &evidence
        ))?)
    )?);
    let view = json!({"source":source.root,"link":evidence,"files":entries,"count":count,"bytes":bytes,"needed":needed,"saved":reusable,
        "enough":space.enough(),"reserve":SPARE});
    Ok(Plan {
        registry: reg,
        source,
        source_id,
        signature,
        groups,
        view,
    })
}

// Lock all directories from the approved root to the file parent before
// touching a staging file. Never follow redirects or replace existing files.
fn parents(root: &Path, f: &Asset, create: bool) -> Result<Vec<File>> {
    let mut dir = root.to_path_buf();
    let mut locks = vec![directory(root)?];
    let (dirs, _) = f.path.rsplit_once('/').context("No parent folder.")?;
    for name in dirs.split('/') {
        dir.push(name);
        plain(&dir)?;
        if create && !dir.try_exists()? {
            fs::create_dir(&dir)?;
        }
        plain(&dir)?;
        locks.push(directory(&dir)?);
    }
    Ok(locks)
}
struct Prepared {
    _dirs: Vec<File>,
    stage: Option<PathBuf>,
    dest: PathBuf,
    handle: File,
}
fn new_stage(s: &Shared, p: &Part, dest: &Path) -> Result<(PathBuf, File)> {
    let tag = hex::encode(rand::random::<[u8; 16]>());
    let path = temp_path(dest, &tag)?;
    let mut opts = OpenOptions::new();
    opts.create_new(true).read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1);
    }
    let out = opts.open(&path)?;
    #[cfg(not(windows))]
    engine::hold(&out, true)?;
    let record = Saved {
        tag,
        identity: identity(&out)?,
    };
    s.db.put(&p.record, &serde_json::to_string(&record)?)?;
    Ok((path, out))
}
fn prepare(
    s: &Shared,
    source: &Source,
    group: &Group,
    p: &Part,
    i: usize,
    total: usize,
) -> Result<Prepared> {
    let f = &p.asset;
    let mut report = Progress::new(s, "", f, i, total);
    let mut dirs = parents(&source.root, f, false)?;
    ensure!(
        status(&source.root, f, None)? == "present",
        "Backup file no longer available."
    );
    let mut input = engine::open(&f.paths(&source.root)?.0, false)?;
    ensure!(
        file_meta(&input)? == p.meta["source"],
        "Backup changed after approval."
    );
    ensure!(
        engine::checksum(&mut input, f, |n| report.update("Checking backup", n))?,
        "Backup checksum failed. Try another backup."
    );
    input.rewind()?;
    let existing = p.meta["existing"].is_object();
    let target = if existing { "present" } else { "missing" };
    ensure!(
        status(&group.root, f, None)? == target,
        "The destination changed. Existing files were kept."
    );
    dirs.extend(parents(&group.root, f, true)?);
    let dest = f.paths(&group.root)?.0;
    if existing {
        let mut handle = engine::open(&dest, false)?;
        ensure!(
            file_meta(&handle)? == p.meta["existing"],
            "The existing part changed."
        );
        ensure!(
            engine::checksum(&mut handle, f, |n| report
                .update("Rechecking existing part", n))?,
            "Existing part failed verification. File preserved."
        );
        return Ok(Prepared {
            _dirs: dirs,
            stage: None,
            dest,
            handle,
        });
    }
    let stage = &p.meta["stage"];
    let (path, mut out) = if let Some(tag) = stage["tag"].as_str() {
        let path = temp_path(&dest, tag)?;
        let out = engine::open_existing_writer(&path)?;
        ensure!(
            file_meta(&out)? == stage["meta"],
            "Unfinished restore changed. Review again."
        );
        (path, out)
    } else {
        new_stage(s, p, &dest)?
    };
    let prefix = p.meta["prefix"]
        .as_u64()
        .context("Missing prefix length.")?;
    append_checked(
        &mut input,
        &mut out,
        dest.parent().unwrap(),
        prefix,
        f.size,
        SPARE,
        |phase, n| report.update(phase, n),
    )?;
    let key = identity(&out)?;
    drop(out);
    let mut handle = read_stage(&path)?;
    ensure!(
        identity(&handle)? == key,
        "Temporary file changed before verification."
    );
    ensure!(
        engine::checksum(&mut handle, f, |n| report
            .update("Checking restored file", n))?,
        "Restored checksum failed. Keep this file separate and review a fresh copy."
    );
    Ok(Prepared {
        _dirs: dirs,
        stage: Some(path),
        dest,
        handle,
    })
}

// Keep journal records through publication. A restarted job will recheck
// existing parts against the pinned release and compare every saved prefix.
fn commit(s: &Shared, group: &Group, prepared: &mut [Prepared]) -> Result<()> {
    let _gate = s.gate.lock().unwrap();
    ensure!(!s.pause.load(SeqCst), "Restore paused.");
    ensure!(
        identity(&directory(&group.root)?)? == group.folder,
        "Library folder changed."
    );
    let change = group
        .link
        .as_ref()
        .map(|l| link::recheck(s, l))
        .transpose()?;
    if let Some(id) = &group.addition
        && change.is_none()
    {
        let layout = crate::downloads::Layout::read(s)?;
        let it = crate::discover::queue(s)?
            .into_iter()
            .find(|x| x.id == *id)
            .context("Addition changed during restore.")?;
        ensure!(
            locations::root(s, id)? == group.root
                && !layout.held(id)
                && !layout.paused.contains(id)
                && it.files.len() == group.parts.len()
                && it
                    .files
                    .iter()
                    .zip(&group.parts)
                    .all(|(a, p)| a.path == p.asset.path
                        && a.digest == p.asset.digest
                        && a.size == p.asset.size
                        && a.url == p.asset.url),
            "The assigned addition changed. Review it again."
        );
        let status = crate::discover::extra_status(s, &it, &s.db.marks()?)?.0;
        ensure!(
            crate::addition_checks::Inspections::read(s)?.check(s, &it, status)?["level"]
                != "warning",
            "Review the saved security warning."
        );
    }
    for (p, f) in group.parts.iter().zip(prepared.iter()) {
        let expected = if f.stage.is_some() {
            "missing"
        } else {
            "present"
        };
        ensure!(
            status(&group.root, &p.asset, None)? == expected,
            "Destination changed. Files preserved."
        );
        if let Some(stage) = &f.stage {
            ensure!(
                identity(&read_stage(stage)?)? == identity(&f.handle)?,
                "Temporary file changed."
            );
        }
    }
    let mut records = vec![];
    for (p, f) in group.parts.iter().zip(prepared.iter_mut()) {
        if let Some(stage) = &f.stage {
            publish(stage, &f.dest)?;
        }
        let handle = engine::open(&f.dest, false)?;
        ensure!(
            file_meta(&handle)? == file_meta(&f.handle)?,
            "The verified file changed."
        );
        let time = catalog::stamp(&handle.metadata()?);
        records.push((
            &p.asset.path,
            &p.asset.digest,
            time,
            identity(&handle)?,
            &p.record,
        ));
        f.handle = handle;
    }
    s.db.search_db(|db| {
        let tx = db.transaction()?;
        if let Some(update) = &change {
            update.write(&tx)?;
        }
        for (path, digest, time, key, record) in records {
            tx.execute(
                "INSERT OR REPLACE INTO marks(path,stamp,ok) VALUES(?,?,1)",
                rusqlite::params![path, time],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO check_cache VALUES(?,?,?,?)",
                rusqlite::params![path, digest, time, key],
            )?;
            tx.execute("DELETE FROM receipt WHERE path=?", [path])?;
            tx.execute("DELETE FROM kv WHERE k=?", [record])?;
        }
        tx.commit()?;
        Ok(())
    })?;
    Ok(())
}
fn run_files(
    s: &Shared,
    spec: &Selection,
    v: &Volume,
    expected: &Value,
    mut after_part: impl FnMut(usize) -> Result<()>,
) -> Result<usize> {
    plain(&s.root.join("Kit"))?;
    let _lock = engine::open(&s.root.join("Kit/.transfer.lock"), true)?;
    let plan = plan(s, spec, v)?;
    ensure!(
        plan.signature == *expected && plan.view["enough"] == true,
        "Storage changed after review. Compare files again."
    );
    let ids = plan
        .groups
        .iter()
        .filter_map(|g| g.addition.clone())
        .collect::<Vec<_>>();
    let _markers = plan.registry.locks(&ids)?;
    let total = plan.view["files"].as_array().unwrap().len();
    let mut i = 0;
    let mut restored = 0;
    for group in &plan.groups {
        let folder = directory(&group.root)?;
        ensure!(
            identity(&folder)? == group.folder
                && identity(&directory(&plan.source.root)?)? == plan.source_id,
            "Drive changed. Review again."
        );
        let mut held = vec![];
        for part in &group.parts {
            ensure!(!s.pause.load(SeqCst), "Restore paused.");
            i += 1;
            held.push(
                prepare(s, &plan.source, group, part, i, total)
                    .with_context(|| part.asset.path.clone())?,
            );
            after_part(i)?;
        }
        commit(s, group, &mut held)?;
        restored += held.iter().filter(|f| f.stage.is_some()).count();
    }
    Ok(restored)
}
fn idle(s: &Shared) -> Result<()> {
    ensure!(
        !s.preview && !s.temporary,
        "Restoring requires the regular Vault."
    );
    ensure!(
        !s.job.lock().unwrap().active
            && !s.diagnosing.load(SeqCst)
            && s.plan.lock().unwrap().is_none()
            && s.launcher.snapshot()["active"] != true,
        "Wait for an idle Vault without a schedule or active model."
    );
    let (_, summary, _) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
    ensure!(!summary.blocked, "Another writer is using this archive.");
    Ok(())
}
fn issue(s: &Shared, mut plan: Plan) -> Value {
    let token = hex::encode(rand::random::<[u8; 24]>());
    *s.restore_review.lock().unwrap() = Some(crate::backup::Review {
        token: token.clone(),
        hash: plan.signature,
        created: Instant::now(),
    });
    plan.view["token"] = json!(token);
    plan.view
}
fn authorize(s: &Shared, plan: &Plan, token: &str, approved: bool) -> Result<()> {
    let permit = s
        .restore_review
        .lock()
        .unwrap()
        .take()
        .context("Review the restore first.")?;
    ensure!(
        approved
            && permit.token == token
            && permit.hash == plan.signature
            && permit.created.elapsed() < Duration::from_secs(300),
        "Approval expired or the files changed. Review the restore again."
    );
    ensure!(
        plan.view["enough"] == true,
        "Leave at least 5 GB free on each destination drive."
    );
    Ok(())
}
pub(crate) fn command(s: &Shared, value: &Value) -> Result<Value> {
    execute(s, value, source)
}
fn execute(
    s: &Shared,
    value: &Value,
    resolve: impl Fn(&Shared, &Selection) -> Result<Volume> + Send + 'static,
) -> Result<Value> {
    let request: Request = serde_json::from_value(value.clone())?;
    let _gate = s.gate.lock().unwrap();
    idle(s)?;
    let (spec, token, approved) = match request {
        Request::Plan { selection } => {
            let v = resolve(s, &selection)?;
            return Ok(issue(s, plan(s, &selection, &v)?));
        }
        Request::Apply {
            selection,
            token,
            approved,
        } => (selection, token, approved),
    };
    let current = plan(s, &spec, &resolve(s, &spec)?)?;
    authorize(s, &current, &token, approved)?;
    let expected = current.signature;
    *s.approval.lock().unwrap() = None;
    *s.location_review.lock().unwrap() = None;
    *s.backup_review.lock().unwrap() = None;
    *s.security_permit.lock().unwrap() = None;
    s.pause.store(false, SeqCst);
    *s.job.lock().unwrap() = Job {
        active: true,
        verify: true,
        recovery: true,
        restore_set: true,
        phase: "Preparing restore".into(),
        ..Default::default()
    };
    let worker = s.clone();
    let started=std::thread::Builder::new().name("vault-restore".into()).spawn(move||{
        let s=&worker;
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
            run_files(s,&spec,&resolve(s,&spec)?,&expected,|_|Ok(()))
        })).unwrap_or_else(|_|Err(anyhow::anyhow!("Restore worker stopped.")));
        let _gate=s.gate.lock().unwrap();
        let (error,message)=match result{
            Ok(_) if spec.link.is_some()=>(false,"Verified all files and added this item to your library. The backup and any earlier copies were kept.".to_owned()),
            Ok(n)=>(false,format!("Restored and verified {n} missing file{}. Backup kept.",if n==1{""}else{"s"})),
            Err(_) if s.pause.load(SeqCst)=>(false,"Restore paused. Compare the same backup and review the remaining files to resume.".to_string()),
            Err(e)=>(true,format!("Restore stopped. {e:#} Compare again to see what remains.").chars().take(550).collect()),
        };
        s.db.event(&message);
        *s.job.lock().unwrap()=Job{recovery:true,restore_set:true,error,message,..Default::default()};
    });
    if let Err(e) = started {
        *s.job.lock().unwrap() = Job::default();
        return Err(e.into());
    }
    Ok(json!({"started":true}))
}
#[cfg(test)]
pub(in crate::backup) fn restore_original_fixture(s: &Shared, v: &Volume) -> Result<()> {
    let lists = list(&s.catalog, v)?;
    let spec = Selection {
        drive: "Z".into(),
        serial: v.serial,
        id: lists["sets"][0]["id"].as_str().unwrap().to_string(),
        groups: vec![0, 1],
        link: None,
        fresh: false,
    };
    let files = s
        .catalog
        .files()
        .filter(|a| a.path.starts_with("Library/fixture"))
        .collect::<Vec<_>>();
    ensure!(files.len() == 2);
    for f in &files {
        fs::remove_file(f.paths(&s.root)?.0)?;
    }
    let p = plan(s, &spec, v)?;
    assert_eq!(run_files(s, &spec, v, &p.signature, |_| Ok(()))?, 2);
    for f in files {
        assert_eq!(
            fs::read(s.root.join(&f.path))?,
            fs::read(v.base.join(DEST).join(&f.path))?
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{fixture, save};
    use super::*;
    use crate::discover;
    fn selection(id: String) -> Selection {
        Selection {
            drive: "Z".into(),
            serial: 71,
            id,
            groups: vec![0],
            link: None,
            fresh: false,
        }
    }
    fn token(s: &Shared, spec: &Selection, v: &Volume) -> Result<String> {
        let result = issue(s, plan(s, spec, v)?);
        Ok(result["token"].as_str().unwrap().into())
    }
    #[test]
    fn worker_needs_live_consent_and_does_not_take_over_the_queue() -> Result<()> {
        let (_dir, s, it, v, _) = fixture()?;
        let spec = selection(save(&s, &it, &v)?);
        fs::remove_file(it.files[1].paths(&s.root)?.0)?;
        let dispatch = |input: Value| {
            let test = v.clone();
            execute(&s, &input, move |_, _| Ok(test.clone()))
        };
        let req = json!({"action":"planRestore","selection":spec});
        let mut apply =
            json!({"action":"applyRestore","selection":spec,"token":"no","approved":true});
        assert!(dispatch(apply.clone()).is_err());
        s.job.lock().unwrap().active = true;
        assert!(dispatch(req.clone()).is_err());
        s.job.lock().unwrap().active = false;
        let last = s.db.last()?;
        apply["token"] = dispatch(req.clone())?["token"].clone();
        assert_eq!(dispatch(apply.clone())?["started"], true);
        let started = Instant::now();
        while s.job.lock().unwrap().active {
            ensure!(started.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(20));
        }
        let job = s.job.lock().unwrap().clone();
        assert!(job.restore_set && !job.error, "{}", job.message);
        assert_eq!(s.db.last()?, last);
        assert_eq!(
            discover::extra_status(&s, &it, &s.db.marks()?)?.0,
            "verified"
        );
        assert!(dispatch(apply).is_err());
        Ok(())
    }
    #[test]
    fn restored_set_uses_the_assigned_folder_after_a_restart() -> Result<()> {
        let (dir, s, it, v, key) = fixture()?;
        let spec = selection(save(&s, &it, &v)?);
        locations::backup_second(&s, &it, &key)?;
        let target = dir.path().join("second");
        let last = s.db.last()?;
        let before = s.db.get("extras")?;
        for a in &it.files {
            fs::remove_file(a.paths(&target)?.0)?;
        }
        let approved = token(&s, &spec, &v)?;
        let p = plan(&s, &spec, &v)?;
        authorize(&s, &p, &approved, true)?;
        assert!(authorize(&s, &p, &approved, true).is_err());
        let result = run_files(&s, &spec, &v, &p.signature, |i| {
            assert_eq!(i, 1);
            s.pause.store(true, SeqCst);
            Ok(())
        });
        assert!(result.is_err());
        assert!(it.files.iter().all(|a| !target.join(&a.path).exists()));
        drop(p);
        drop(s);
        let s = locations::reopen_fixture(dir.path())?;
        let p = plan(&s, &spec, &v)?;
        assert_eq!(p.view["saved"], it.files[0].size);
        assert_eq!(p.view["needed"], it.files[1].size);
        let approved = token(&s, &spec, &v)?;
        authorize(&s, &p, &approved, true)?;
        assert_eq!(run_files(&s, &spec, &v, &p.signature, |_| Ok(()))?, 2);
        assert_eq!(
            discover::extra_status(&s, &it, &s.db.marks()?)?.0,
            "verified"
        );
        for a in &it.files {
            assert_eq!(
                fs::read(target.join(&a.path))?,
                fs::read(v.base.join(DEST).join(&a.path))?
            );
            assert_eq!(
                fs::read(target.join(&a.path))?,
                fs::read(s.root.join(&a.path))?
            );
        }
        assert!(plan(&s, &spec, &v).is_err());
        assert_eq!(last, s.db.last()?);
        assert_eq!(before, s.db.get("extras")?);
        Ok(())
    }
    #[test]
    fn corrupt_backup_or_conflicting_target_never_replaces_data() -> Result<()> {
        let (_dir, s, it, v, _) = fixture()?;
        let spec = selection(save(&s, &it, &v)?);
        let (first, part) = it.files[0].paths(&s.root)?;
        let second = it.files[1].paths(&s.root)?.0;
        let second_src = v.base.join(DEST).join(&it.files[1].path);
        fs::rename(&first, &part)?;
        fs::remove_file(&second)?;
        assert!(plan(&s, &spec, &v).is_err());
        fs::rename(&part, &first)?;
        fs::write(&second_src, [77; 128])?;
        let signature = plan(&s, &spec, &v)?.signature;
        assert!(run_files(&s, &spec, &v, &signature, |_| Ok(())).is_err());
        assert!(!second.exists());
        fs::write(&second_src, [2; 128])?;
        let p = plan(&s, &spec, &v)?;
        assert!(
            run_files(&s, &spec, &v, &p.signature, |n| {
                if n == 2 {
                    fs::write(&second, b"preserve")?;
                }
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(&second)?, b"preserve");
        assert_eq!(fs::read(&first)?, vec![1; it.files[0].size as usize]);
        Ok(())
    }
    #[test]
    fn stale_unconfirmed_and_paused_additions_cannot_start() -> Result<()> {
        let (_dir, s, it, v, _) = fixture()?;
        let spec = selection(save(&s, &it, &v)?);
        fs::remove_file(it.files[1].paths(&s.root)?.0)?;
        assert!(
            plan(
                &s,
                &Selection {
                    groups: vec![0, 0],
                    ..spec.clone()
                },
                &v
            )
            .is_err()
        );
        assert!(
            plan(
                &s,
                &Selection {
                    groups: vec![usize::MAX],
                    ..spec.clone()
                },
                &v
            )
            .is_err()
        );
        let p = plan(&s, &spec, &v)?;
        assert!(authorize(&s, &p, "no token", true).is_err());
        let approval = token(&s, &spec, &v)?;
        assert!(authorize(&s, &p, &approval, false).is_err());
        let approval = token(&s, &spec, &v)?;
        let changed = plan(
            &s,
            &Selection {
                fresh: true,
                ..spec.clone()
            },
            &v,
        )?;
        assert!(authorize(&s, &changed, &approval, true).is_err());
        let approval = token(&s, &spec, &v)?;
        let f = v.base.join(DEST).join(&it.files[1].path);
        fs::rename(&f, f.with_extension("old"))?;
        fs::write(&f, [2; 128])?;
        assert!(authorize(&s, &plan(&s, &spec, &v)?, &approval, true).is_err());
        s.db.put(
            "download-layout",
            &json!({"order":[],"hidden":[],"later":[],"revision":1,"paused":[it.id]}).to_string(),
        )?;
        assert!(plan(&s, &spec, &v).is_err());
        Ok(())
    }
    #[test]
    fn existing_parts_and_saved_bytes_require_full_checks() -> Result<()> {
        let (_dir, s, it, v, _) = fixture()?;
        let spec = selection(save(&s, &it, &v)?);
        let first = it.files[0].paths(&s.root)?.0;
        let second = it.files[1].paths(&s.root)?.0;
        fs::remove_file(&first)?;
        fs::write(&second, [3; 128])?;
        let signature = plan(&s, &spec, &v)?.signature;
        assert!(run_files(&s, &spec, &v, &signature, |_| Ok(())).is_err());
        assert!(!first.exists());
        let resume = plan(&s, &spec, &v)?;
        let stage = &resume.view["files"][0]["stage"];
        let temp = temp_path(&first, stage["tag"].as_str().unwrap())?;
        fs::write(&temp, b"wrong saved bytes")?;
        fs::write(&second, [2; 128])?;
        let sig = plan(&s, &spec, &v)?.signature;
        assert!(run_files(&s, &spec, &v, &sig, |_| Ok(())).is_err());
        assert_eq!(fs::read(&temp)?, b"wrong saved bytes");
        let fresh = Selection {
            fresh: true,
            ..spec
        };
        let p = plan(&s, &fresh, &v)?;
        assert_eq!(run_files(&s, &fresh, &v, &p.signature, |_| Ok(()))?, 1);
        assert_eq!(fs::read(&temp)?, b"wrong saved bytes");
        assert_eq!(
            discover::extra_status(&s, &it, &s.db.marks()?)?.0,
            "verified"
        );
        Ok(())
    }
}
