//! Additional download roots. The original catalog always stays on its own
//! archive. A missing registered folder must never fall back to that archive.
use crate::{
    catalog::{self, Item},
    runtime::Shared,
    verification,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::Ordering::SeqCst;
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

mod copies;
#[cfg(test)]
pub(crate) use copies::tests::{backup_second, reopen as reopen_fixture, setup as backup_fixture};
pub(crate) use copies::{file_meta, finish_recovery, read_stage, temp_path};
pub const KEY: &str = "storage-locations-v1";
const MARKER: &str = ".offline-vault-location";
const PRIMARY: &str = "archive";
pub(crate) const SPARE: u64 = 5_000_000_000;

#[derive(Clone, Serialize, Deserialize)]
struct Location {
    path: PathBuf,
    folder: String,
    marker: String,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Registry {
    revision: u64,
    places: BTreeMap<String, Location>,
    defaults: BTreeMap<String, String>,
    items: BTreeMap<String, String>,
}
pub struct Review {
    token: String,
    hash: blake3::Hash,
    created: Instant,
}

pub(crate) fn directory(path: &Path) -> Result<File> {
    let mut o = OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
        o.custom_flags(FILE_FLAG_BACKUP_SEMANTICS).share_mode(3);
    }
    let handle = o.open(path)?;
    ensure!(handle.metadata()?.is_dir(), "Choose a folder.");
    Ok(handle)
}
pub(crate) fn identity(f: &File) -> Result<String> {
    verification::file_id(f).context(if cfg!(windows) {
        "This drive does not provide a stable file identity."
    } else {
        "This drive does not provide a stable file identity. Use one with exFAT, NTFS or ext4."
    })
}
pub(crate) fn volume(path: &Path) -> Result<String> {
    let id = identity(&directory(path)?)?;
    let serial = id.split('-').next().unwrap_or_default();
    ensure!(
        !serial.is_empty() && serial != "0",
        "Cannot identify this drive."
    );
    Ok(serial.to_owned())
}
// Validate the spelling separately so setup can forget a disconnected drive.
pub(crate) fn local_path_syntax(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && path.parent().is_some(),
        "Select a dedicated folder below the drive root."
    );
    #[cfg(windows)]
    {
        let text = path.to_str().context("Use a local drive path.")?;
        let b = text.as_bytes();
        ensure!(
            b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\',
            "Choose a connected local drive."
        );
        ensure!(
            !text[3..].contains(['/', ':', '*', '?', '<', '>', '"', '|'])
                && text[3..].split('\\').all(|p| !p.is_empty()
                    && !p.ends_with(['.', ' '])
                    && !p.chars().any(char::is_control)),
            "Use plain folder names without dot segments."
        );
    }
    // The spelling must not hide anything, such as a second slash or a dot.
    #[cfg(not(windows))]
    ensure!(
        path.to_str()
            .is_some_and(|text| !text.chars().any(char::is_control))
            && path.components().collect::<PathBuf>().as_os_str() == path.as_os_str(),
        "Use plain folder names without dot segments."
    );
    ensure!(
        path.components().all(|c| !matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )),
        "Invalid folder."
    );
    Ok(())
}
pub(crate) fn path_check(path: &Path) -> Result<()> {
    local_path_syntax(path)?;
    #[cfg(windows)]
    ensure!(
        crate::backup::drives().iter().any(|d| path
            .as_os_str()
            .as_encoded_bytes()
            .get(..1)
            .is_some_and(|c| c.eq_ignore_ascii_case(d.as_bytes()))),
        "Choose a connected local drive."
    );
    #[cfg(not(windows))]
    ensure!(
        crate::mounts::local(path),
        "Choose a drive of this PC. Network folders are not supported."
    );
    for p in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        catalog::plain(p)?;
    }
    Ok(())
}
fn protected(s: &Shared, path: &Path, reg: &Registry, skip: &str) -> Result<()> {
    path_check(path)?;
    let parent = path.parent().unwrap().canonicalize()?;
    let resolved = if path.try_exists()? {
        path.canonicalize()?
    } else {
        parent.join(path.file_name().context("Choose a folder.")?)
    };
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let target = lower(&resolved);
    let mut prevent = vec![s.root.canonicalize()?];
    if let Some(exe) = std::env::current_exe()?.parent() {
        prevent.push(exe.canonicalize()?)
    }
    if let Some(file) = s.db.local_path()
        && let Some(db) = Path::new(&file).parent()
    {
        prevent.push(db.canonicalize()?)
    }
    ensure!(
        !crate::backup::inside_backup(&target),
        "Keep backups and download locations separate."
    );
    for p in prevent {
        let p = lower(&p);
        ensure!(
            !target.starts_with(&p) && !p.starts_with(&target),
            "Choose a folder outside the archive, application and settings."
        );
    }
    let raw = lower(path);
    for (key, loc) in &reg.places {
        if key == skip {
            continue;
        }
        if let Ok(other) = loc.path.canonicalize() {
            let other = lower(&other);
            ensure!(
                !target.starts_with(&other) && !other.starts_with(&target),
                "Choose a separate storage location."
            );
        }
        let other = lower(&loc.path);
        ensure!(
            !raw.starts_with(&other) && !other.starts_with(&raw),
            "Choose a separate folder."
        );
    }
    Ok(())
}
impl Location {
    fn check(&self, id: &str) -> Result<(File, File)> {
        path_check(&self.path)?;
        let dir = directory(&self.path)?;
        ensure!(
            identity(&dir)? == self.folder,
            "The drive or folder changed."
        );
        let file = crate::engine::open(&self.path.join(MARKER), false)?;
        ensure!(
            identity(&file)? == self.marker && file.metadata()?.len() == id.len() as u64,
            "Location marker changed."
        );
        let mut marker = String::new();
        (&file).take(80).read_to_string(&mut marker)?;
        ensure!(marker == id, "Location marker does not match.");
        Ok((dir, file))
    }
}
impl Registry {
    pub fn read(s: &Shared) -> Result<Self> {
        Ok(s.db
            .get(KEY)?
            .map(|v| serde_json::from_str(&v))
            .transpose()?
            .unwrap_or_default())
    }
    // Prepare a private copy of the assignment. Callers only persist this
    // registry with final, verified file records under the job gate.
    pub(crate) fn recover_to(
        &mut self,
        s: &Shared,
        id: &str,
        key: &str,
        new: bool,
    ) -> Result<PathBuf> {
        ensure!(
            !new || !self.items.contains_key(id),
            "Unexpected old assignment. Review storage first."
        );
        let path = self.resolve(s, key)?;
        self.items.insert(id.into(), key.into());
        self.revision = self
            .revision
            .checked_add(1)
            .context("Invalid assignment revision.")?;
        Ok(path)
    }
    pub(crate) fn recovery_revision(&self) -> u64 {
        self.revision
    }
    fn key(&self, id: &str) -> &str {
        self.items.get(id).map(String::as_str).unwrap_or(PRIMARY)
    }
    fn place(&self, key: &str) -> Result<&Location> {
        self.places.get(key).context("Unknown storage location.")
    }
    fn resolve(&self, s: &Shared, key: &str) -> Result<PathBuf> {
        if key == PRIMARY {
            return Ok(s.root.clone());
        }
        let p = self.place(key)?;
        p.check(key).with_context(|| {
            format!(
                "Reconnect {} in Storage. No alternate drive will be used.",
                p.path.display()
            )
        })?;
        Ok(p.path.clone())
    }
    pub fn for_item(&self, s: &Shared, id: &str) -> Result<PathBuf> {
        if !id.starts_with("extra-") {
            return Ok(s.root.clone());
        }
        self.resolve(s, self.key(id))
    }
    pub fn assigned(&self, s: &Shared, id: &str) -> Result<PathBuf> {
        let key = self.key(id);
        if key == PRIMARY {
            return Ok(s.root.clone());
        }
        Ok(self.place(key)?.path.clone())
    }
    pub fn default_root(&self, s: &Shared, role: &str) -> Result<PathBuf> {
        self.resolve(
            s,
            self.defaults
                .get(role)
                .map(String::as_str)
                .unwrap_or(PRIMARY),
        )
    }
    pub fn add_item(&mut self, s: &Shared, item: &Item) -> Result<()> {
        if let Some(key) = self
            .defaults
            .get(&item.role)
            .filter(|x| x.as_str() != PRIMARY)
        {
            self.resolve(s, key)?;
            self.items.insert(item.id.clone(), key.clone());
        }
        Ok(())
    }
    pub fn scope(&self, ids: &[String], digest: String) -> Result<String> {
        let mut roots = Vec::new();
        for id in ids {
            let k = self.key(id);
            if k != PRIMARY {
                let v = self.place(k)?;
                roots.push((id, k, &v.folder, &v.marker));
            }
        }
        if roots.is_empty() {
            return Ok(digest);
        }
        Ok(blake3::hash(&serde_json::to_vec(&(digest, roots))?)
            .to_hex()
            .to_string())
    }
    pub fn locks(&self, ids: &[String]) -> Result<Vec<(File, File)>> {
        let keys: HashSet<_> = ids
            .iter()
            .filter(|id| id.starts_with("extra-"))
            .map(|id| self.key(id))
            .collect();
        keys.into_iter()
            .filter(|&k| k != PRIMARY)
            .map(|k| self.place(k)?.check(k))
            .collect()
    }
    fn info(&self, s: &Shared) -> Result<Value> {
        let mut rows = vec![];
        for key in std::iter::once(PRIMARY).chain(self.places.keys().map(String::as_str)) {
            let path = if key == PRIMARY {
                &s.root
            } else {
                &self.place(key)?.path
            };
            let connected = self.resolve(s, key).is_ok();
            let free = if connected {
                fs2::available_space(path).ok()
            } else {
                None
            };
            rows.push(json!({"key":key,"path":path,"connected":connected,"free":free,
              "volume":if connected{volume(path).ok()}else{None},"assigned":self.items.values().filter(|x|x.as_str()==key).count()}));
        }
        Ok(
            json!({"places":rows,"revision":self.revision,"defaults":self.defaults,
            "drives":crate::backup::drives(),"spare":SPARE,"readOnly":s.temporary||s.preview}),
        )
    }
}
pub fn root(s: &Shared, id: &str) -> Result<PathBuf> {
    if !id.starts_with("extra-") {
        return Ok(s.root.clone());
    }
    Registry::read(s)?.for_item(s, id)
}
#[derive(Default)]
pub struct Space(BTreeMap<String, (u64, u64)>);
impl Space {
    fn record(&mut self, volume: String, free: u64, n: u64) -> Result<()> {
        let v = self.0.entry(volume).or_insert((free, 0));
        v.0 = v.0.min(free);
        v.1 = v.1.checked_add(n).context("Storage total overflow.")?;
        Ok(())
    }
    pub fn add(&mut self, root: &Path, n: u64) -> Result<()> {
        self.record(volume(root)?, fs2::available_space(root)?, n)
    }
    pub fn enough(&self) -> bool {
        self.0
            .values()
            .all(|&(free, n)| n.checked_add(SPARE).is_some_and(|needed| needed <= free))
    }
}
fn adjustable(s: &Shared, it: &Item, from: &Path) -> Result<bool> {
    if s.db.ever_fetched(&it.id)? {
        return Ok(false);
    }
    for f in &it.files {
        let (d, p) = f.paths(from)?;
        if d.try_exists()? || p.try_exists()? {
            return Ok(false);
        }
    }
    Ok(true)
}
pub fn review(s: &Shared, reg: &Registry, items: &[&Item], files: &[Value]) -> Result<Value> {
    let mut data = reg.info(s)?;
    let mut totals = BTreeMap::<String, u64>::new();
    let mut roles = BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    let mut movable = Vec::new();
    for it in items {
        let path = reg.for_item(s, &it.id)?;
        roles
            .entry(reg.key(&it.id).to_string())
            .or_default()
            .insert(it.role.clone());
        if adjustable(s, it, &path)? {
            movable.push(&it.id)
        }
        let total = totals.entry(reg.key(&it.id).to_string()).or_default();
        for f in files.iter().filter(|v| v["item"] == it.id) {
            *total = total
                .checked_add(
                    f["asset"]["size"]
                        .as_u64()
                        .context("Missing size")?
                        .saturating_sub(f["saved"].as_u64().unwrap_or(0)),
                )
                .context("Size overflow")?;
        }
    }
    let mut space = Space::default();
    for (key, &n) in &totals {
        space.add(&reg.resolve(s, key)?, n)?
    }
    data["enough"] = json!(space.enough());
    data["needed"] = json!(totals);
    data["roles"] = json!(roles);
    data["movable"] = json!(movable);
    Ok(data)
}
fn clean_target(it: &Item, path: &Path) -> Result<()> {
    for f in &it.files {
        let (d, p) = f.paths(path)?;
        ensure!(
            !d.try_exists()? && !p.try_exists()?,
            "A file or partial already exists at the destination."
        );
    }
    Ok(())
}
fn change(
    s: &Shared,
    reg: &mut Registry,
    input: &Value,
    expected: Option<&Value>,
) -> Result<Value> {
    let key = input["key"].as_str().unwrap_or(PRIMARY);
    let op = input["op"].as_str().context("Choose an action.")?;
    match op {
        "register" | "reconnect" => {
            let path = PathBuf::from(input["path"].as_str().context("Choose a local folder.")?);
            ensure!(
                path.to_string_lossy().len() <= 200,
                "Choose a shorter folder name."
            );
            protected(s, &path, reg, if op == "register" { "" } else { key })?;
            if op == "reconnect" {
                let mut place = reg.place(key)?.clone();
                place.path = path.clone();
                let _guard = place.check(key)?;
                reg.places.insert(key.into(), place);
                return Ok(json!({"op":op,"path":path,"key":key}));
            }
            ensure!(
                reg.places.len() < 24,
                "Up to 24 extra locations are supported."
            );
            let exists = path.try_exists()?;
            let parent = path.parent().unwrap();
            let _hold = directory(parent)?;
            let folder = if exists {
                ensure!(
                    fs::read_dir(&path)?.next().is_none(),
                    "Choose an empty folder. Existing files will stay in place."
                );
                Some(identity(&directory(&path)?)?)
            } else {
                None
            };
            let view = json!({"op":op,"path":path,"parent":identity(&_hold)?,"folder":folder,"volume":volume(parent)?});
            if let Some(expected) = expected {
                ensure!(
                    expected == &view,
                    "The selected folder changed. Review it again."
                );
                if !exists {
                    fs::create_dir(&path)?
                }
                path_check(&path)?;
                let dir = directory(&path)?;
                let folder_id = identity(&dir)?;
                ensure!(
                    folder.is_none_or(|id| id == folder_id)
                        && fs::read_dir(&path)?.next().is_none(),
                    "This folder changed."
                );
                ensure!(
                    reg.places.values().all(|v| v.folder != folder_id),
                    "Folder already added."
                );
                let token = hex::encode(rand::random::<[u8; 24]>());
                let mut f = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(path.join(MARKER))?;
                f.write_all(token.as_bytes())?;
                f.sync_all()?;
                let marker = identity(&f)?;
                drop(f);
                let loc = Location {
                    path,
                    folder: folder_id,
                    marker,
                };
                loc.check(&token)?;
                reg.places.insert(token, loc);
            }
            Ok(view)
        }
        "default" => {
            let role = input["role"].as_str().context("Choose Models or GitHub.")?;
            ensure!(
                matches!(role, "Models" | "GitHub"),
                "Unknown file category."
            );
            let path = reg.resolve(s, key)?;
            reg.defaults.insert(role.into(), key.into());
            Ok(json!({"op":op,"path":path,"key":key,"role":role}))
        }
        "forget" => {
            let path = reg.place(key)?.path.clone();
            ensure!(
                !reg.items
                    .values()
                    .chain(reg.defaults.values())
                    .any(|k| k == key),
                "This location has assignments or is a default."
            );
            reg.places.remove(key);
            Ok(json!({"op":op,"path":path,"key":key,"recorded":copies::recorded(s,key)?}))
        }
        "assign" => {
            let ids: Vec<String> = serde_json::from_value(input["ids"].clone())?;
            let q = crate::discover::queue(s)?;
            let selected: HashSet<_> = ids.iter().collect();
            ensure!(
                !ids.is_empty() && ids.len() == selected.len() && ids.len() <= q.len(),
                "Choose new additions."
            );
            let path = reg.resolve(s, key)?;
            let mut bytes = 0u64;
            let mut files = vec![];
            for id in &ids {
                let it = q
                    .iter()
                    .find(|x| x.id == *id)
                    .context("Unknown addition.")?;
                ensure!(
                    adjustable(s, it, &reg.for_item(s, id)?)?,
                    "A started item must stay with its original files."
                );
                clean_target(it, &path)?;
                bytes = bytes.checked_add(it.bytes).context("Size overflow")?;
                files.push((&it.name, &it.files));
                reg.items.insert(id.clone(), key.into());
            }
            let mut capacity = Space::default();
            capacity.add(&path, bytes)?;
            ensure!(capacity.enough(), "Keep 5 GB free on this drive.");
            Ok(json!({"op":op,"path":path,"key":key,"ids":ids,"bytes":bytes,"files":files}))
        }
        _ => bail!("Invalid storage action."),
    }
}
pub fn command(s: &Shared, input: &Value) -> Result<Value> {
    let _gate = s.gate.lock().unwrap();
    catalog::Catalog::ensure_root(&s.root)?;
    let reg = Registry::read(s)?;
    if input["action"] == "locations" {
        return copies::info(s, &reg);
    }
    ensure!(
        !s.preview && !s.temporary,
        "Use the regular application to edit storage."
    );
    ensure!(
        !s.job.lock().unwrap().active
            && !s.diagnosing.load(SeqCst)
            && s.plan.lock().unwrap().is_none(),
        "Wait for an idle vault with no active schedule."
    );
    let mut next = reg.clone();
    let mut view = if input["op"] == "copy" {
        copies::plan(s, &reg, input)?
    } else {
        change(s, &mut next, input, None)?
    };
    let rawview = view.clone();
    view["revision"] = json!(reg.revision);
    let hash = blake3::hash(&serde_json::to_vec(&view)?);
    if input["action"] == "reviewLocation" {
        let token = hex::encode(rand::random::<[u8; 24]>());
        *s.location_review.lock().unwrap() = Some(Review {
            token: token.clone(),
            hash,
            created: Instant::now(),
        });
        view["token"] = json!(token);
        return Ok(view);
    }
    ensure!(
        input["action"] == "saveLocation" && input["approved"] == true,
        "Review this change first."
    );
    let review = s
        .location_review
        .lock()
        .unwrap()
        .take()
        .context("Review the location again.")?;
    ensure!(
        review.token == input["token"]
            && review.hash == hash
            && review.created.elapsed() < Duration::from_secs(300),
        "The location changed. Review it again."
    );
    if input["op"] == "copy" {
        return copies::start(s, rawview);
    }
    if input["op"] == "register" {
        let mut final_view = change(s, &mut next, input, Some(&rawview))?;
        final_view["revision"] = json!(reg.revision);
        ensure!(
            final_view == view,
            "Storage changed while adding this folder."
        );
    }
    next.revision = reg.revision.checked_add(1).context("Invalid revision")?;
    s.db.put(KEY, &serde_json::to_string(&next)?)?;
    *s.approval.lock().unwrap() = None;
    copies::info(s, &next)
}
#[cfg(test)]
pub(crate) fn edit(s: &Shared, mut req: Value) -> Result<Value> {
    req["action"] = json!("reviewLocation");
    let v = command(s, &req)?;
    req["action"] = json!("saveLocation");
    req["approved"] = json!(true);
    req["token"] = v["token"].clone();
    command(s, &req)
}
#[test]
fn combine_folders_on_same_volume() -> Result<()> {
    let mut space = Space::default();
    space.record("disk1".into(), SPARE + 35, 19)?;
    space.record("disk2".into(), SPARE + 20, 20)?;
    assert!(space.enough());
    space.record("disk1".into(), SPARE + 36, 17)?;
    assert!(!space.enough());
    Ok(())
}
