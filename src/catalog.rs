use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

const MANIFEST: &[u8] = include_bytes!("../assets/catalog.json");
pub const ID: &str = "f17933998c9ad1471975271097f19a85a22224161a8c35b98055d309e200b640";
pub const SIZE: u64 = 1_360_806_523_973;
pub const WORKSPACE_LOCK: &str = "Kit/independent.lock";
pub const PIECE: u64 = 4 * 1024 * 1024;
pub static PIECES: &[u8] = include_bytes!("../assets/kiwix-pieces.bin");
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Asset {
    pub path: String,
    pub size: u64,
    pub url: String,
    pub method: String,
    pub digest: String,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Item {
    pub id: String,
    #[serde(default)]
    pub package: String,
    pub group: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    pub name: String,
    pub role: String,
    pub link: String,
    pub note: String,
    pub bytes: u64,
    pub files: Vec<Asset>,
}
#[derive(Deserialize)]
pub struct Pieces {
    #[cfg(test)]
    #[serde(skip)]
    pub fixture: Option<Vec<u8>>,
    pub sha256: String,
    pub offset: usize,
    pub length: usize,
    pub mirrors: Vec<String>,
}
pub struct Catalog {
    pub items: Vec<Item>,
    pub groups: Value,
    pub presets: Value,
    pub pieces: HashMap<String, Pieces>,
}
impl Catalog {
    pub fn open() -> Result<Self> {
        #[derive(Deserialize)]
        struct Original {
            items: Vec<Item>,
            groups: Value,
        }
        let metalink = include_bytes!("../assets/kiwix-mirrors.json");
        ensure!(
            hex::encode(Sha256::digest(MANIFEST)) == ID
                && hex::encode(Sha256::digest(PIECES))
                    == "8faad30de55983953bd603a80dfca9b6cec61d067675a3499b95421ebe24a672"
                && hex::encode(Sha256::digest(metalink))
                    == "ff6c9c9918454e90d44a89528f2d7c5f26e0c33d683f8a8cfbd30d71838be4c1",
            "Embedded archive index is damaged"
        );
        let orig: Original = serde_json::from_slice(MANIFEST)?;
        let info: Value = serde_json::from_str(include_str!("../assets/display.json"))?;
        let pieces: HashMap<String, Pieces> = serde_json::from_slice(metalink)?;
        let mut items = vec![];
        let mut seen = HashSet::new();
        let mut total = 0;
        ensure!(orig.items.len() == 71);
        for mut it in orig.items {
            it.package = it.id.clone();
            for f in &it.files {
                validate(&f.path)?;
                ensure!(seen.insert(f.path.to_lowercase()), "Duplicate asset");
                total += f.size;
            }
            if it.files[0].path.ends_with(".zim") {
                for (i, f) in it.files.iter().enumerate() {
                    let m = pieces.get(f.filename()).context("Missing Kiwix index")?;
                    ensure!(
                        f.digest == m.sha256
                            && m.offset + m.length <= PIECES.len()
                            && m.length as u64 == f.size.div_ceil(PIECE) * 20
                    );
                    let mut x = it.clone();
                    if it.files.len() > 1 {
                        x.id = format!("{}-{i}", it.id);
                    }
                    let d = &info["readers"][&x.id];
                    x.name = d["name"].as_str().context("Missing reader")?.into();
                    x.role = d["role"].as_str().unwrap().into();
                    x.note = d["note"].as_str().unwrap().into();
                    x.link = d["link"].as_str().unwrap().into();
                    x.kind = "read".into();
                    x.bytes = f.size;
                    x.files = vec![f.clone()];
                    items.push(x);
                }
            } else {
                it.kind = if it.group == "originals" {
                    "weights"
                } else if it.files[0].path.starts_with("Software/") && it.id != "kokoro" {
                    "software"
                } else {
                    "ai"
                }
                .into();
                items.push(it);
            }
        }
        ensure!(total == SIZE && seen.len() == 325 && items.len() == 91 && pieces.len() == 30);
        Ok(Self {
            items,
            groups: orig.groups,
            presets: info["presets"].clone(),
            pieces,
        })
    }
    pub fn item(&self, id: &str) -> Result<&Item> {
        self.items
            .iter()
            .find(|x| x.id == id)
            .context("Unknown library item")
    }
    pub fn files(&self) -> impl Iterator<Item = &Asset> {
        self.items.iter().flat_map(|x| &x.files)
    }
    pub fn initialize(root: &Path) -> Result<()> {
        use std::io::Write;
        ensure!(
            hex::encode(Sha256::digest(MANIFEST)) == ID,
            "Embedded catalog is damaged"
        );
        let kit = root.join("Kit");
        fs::create_dir(&kit)?;
        plain(&kit)?;
        let _kit = crate::locations::directory(&kit)?;
        // Publish the exact built-in index last. Never truncate an existing catalog.
        let mut temp = tempfile::NamedTempFile::new_in(&kit)?;
        temp.write_all(MANIFEST)?;
        temp.as_file().sync_all()?;
        fs::File::create_new(root.join(WORKSPACE_LOCK))?.sync_all()?;
        temp.persist_noclobber(kit.join("catalog.json"))?;
        Self::ensure_root(root)
    }
    pub fn ensure_root(root: &Path) -> Result<()> {
        let p = root.join("Kit/catalog.json");
        ensure!(
            p.metadata()?.len() == MANIFEST.len() as u64
                && hex::encode(Sha256::digest(fs::read(p)?)) == ID,
            "Expected the original OffNet Vault drive. Check --root."
        );
        Ok(())
    }
}
pub fn validate(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && !s.contains([':', '\\', '\0'])
            && s.split('/')
                .all(|a| !a.is_empty() && a != "." && a != ".." && !a.ends_with([' ', '.']))
            && Path::new(s)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "Unsafe path"
    );
    Ok(())
}
pub fn plain(p: &Path) -> Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) => {
            ensure!(!m.file_type().is_symlink(), "Link rejected {}", p.display());
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(m.file_attributes() & 0x400 == 0, "Reparse point rejected");
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
impl Asset {
    pub fn filename(&self) -> &str {
        self.path.rsplit('/').next().unwrap()
    }
    pub fn paths(&self, root: &Path) -> Result<(PathBuf, PathBuf)> {
        validate(&self.path)?;
        let mut dest = root.to_owned();
        for part in self.path.split('/') {
            dest.push(part);
            plain(&dest)?;
        }
        let part = dest.with_file_name(format!("{}.{}.part", self.filename(), &self.digest[..12]));
        plain(&part)?;
        Ok((dest, part))
    }
}
pub fn stamp(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|x| x.as_nanos() as u64)
        .unwrap_or(0)
}
pub(crate) fn probe_reader(p: &Path) -> std::io::Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        // Detect a writer without blocking the completed partial's rename.
        o.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    o.open(p)
}
pub fn busy(p: &Path) -> bool {
    if !p.exists() {
        return false;
    }
    match probe_reader(p) {
        Ok(f) => {
            #[cfg(not(windows))]
            {
                fs2::FileExt::try_lock_shared(&f)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
            }
            #[cfg(windows)]
            {
                drop(f);
                false
            }
        }
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}
// Counts are based on files, including files inside incomplete titles. Optional
// files that have never had a good verification record are not personal losses.
#[derive(Default, Serialize)]
pub struct SavedFiles {
    pub bytes: u64,
    pub verified: u64,
    pub unchecked: u64,
    pub partial: u64,
    pub conflicts: u64,
    pub missing: u64,
    pub offline: u64,
}
impl SavedFiles {
    pub fn record(&mut self, state: &str, bytes: u64, previous: bool) {
        match state {
            "present" | "verified" => {
                self.bytes += bytes;
                if state == "verified" {
                    self.verified += 1;
                } else {
                    self.unchecked += 1;
                }
            }
            "partial" => self.partial += 1,
            "conflict" => self.conflicts += 1,
            "missing" if previous => self.missing += 1,
            _ => {}
        }
    }
}

#[derive(Default, Serialize)]
pub struct Totals {
    pub library: SavedFiles,
    pub present: u64,
    pub partial: u64,
    pub missing: u64,
    pub conflict: u64,
    pub verified: u64,
    pub saved: u64,
    pub blocked: bool,
}
pub type Marks = HashMap<String, (u64, bool)>;
pub fn inspect(cat: &Catalog, root: &Path, marks: &Marks) -> (Value, Totals, Vec<Value>) {
    let mut stats = json!({});
    let mut rows = Vec::new();
    let mut sum = Totals {
        blocked: busy(&root.join("Kit/.transfer.lock")),
        ..Totals::default()
    };
    for it in &cat.items {
        let (mut n, mut done, mut good, mut update, mut writing, mut conflict, mut partial) =
            (0, 0, 0, 0, false, false, false);
        for f in &it.files {
            let mut bytes = 0;
            let mut state = "missing";
            match f.paths(root) {
                Ok((d, t)) => {
                    if d.exists() {
                        state = "conflict";
                        if let Ok(m) = d.metadata() {
                            let ts = stamp(&m);
                            update = update.max(ts / 1_000_000_000);
                            bytes = m.len();
                            if m.is_file() && bytes == f.size && !t.exists() {
                                state = "present";
                                if let Some(&(s, ok)) =
                                    marks.get(&f.path).filter(|(s, _)| *s == ts && ts > 0)
                                {
                                    let _ = s;
                                    state = if ok { "verified" } else { "conflict" };
                                }
                            }
                        }
                    } else if t.exists() {
                        let active = busy(&t);
                        writing |= active;
                        sum.blocked |= active;
                        if let Ok(m) = fs::File::open(&t).and_then(|h| h.metadata()) {
                            bytes = m.len();
                            state = if bytes <= f.size && m.is_file() {
                                "partial"
                            } else {
                                "conflict"
                            };
                        } else {
                            state = "conflict"
                        }
                    }
                }
                Err(_) => state = "conflict",
            }
            match state {
                "verified" | "present" => {
                    done += 1;
                    sum.present += 1;
                    if state == "verified" {
                        good += 1;
                        sum.verified += 1;
                    }
                }
                "partial" => {
                    sum.partial += 1;
                    partial = true
                }
                "conflict" => {
                    conflict = true;
                    sum.conflict += 1;
                    bytes = 0
                }
                _ => sum.missing += 1,
            }
            n += bytes;
            sum.saved += bytes;
            let previous =
                state == "missing" && marks.get(&f.path).is_some_and(|&(ts, ok)| ok && ts > 0);
            sum.library.record(state, bytes, previous);
            let mut row =
                json!({"id":it.id,"path":f.path,"size":f.size,"saved":bytes,"state":state});
            if previous {
                row["previouslyVerified"] = json!(true);
            }
            rows.push(row);
        }
        let state = if conflict {
            "conflict"
        } else if done == it.files.len() {
            "ready"
        } else if partial || done > 0 {
            "partial"
        } else {
            "missing"
        };
        stats[&it.id] = json!({"state":state,"done":done,"verified":good==it.files.len(),"update":update,"n":n,"busy":writing,"speed":0});
    }
    (stats, sum, rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baseline() {
        let c = Catalog::open().unwrap();
        assert_eq!(c.files().count(), 325);
        assert_eq!(c.item("books").unwrap().files[0].size, 221251590584);
        assert_eq!(
            c.files().nth(64).unwrap().filename(),
            "gutenberg_en_all_2025-11.zim"
        );
    }
    #[test]
    fn barriers() {
        for s in [
            "../x",
            "d:/x",
            "/dev/null",
            "a//z",
            "f\\x",
            "dir/.",
            "dir/.. ",
            "a:alt",
        ] {
            assert!(validate(s).is_err())
        }
    }
    #[test]
    fn saved_health_excludes_optional_files() -> Result<()> {
        let catalog = Catalog::open()?;
        let dir = tempfile::tempdir()?;
        let files: Vec<_> = catalog.files().take(4).collect();
        let mut marks = Marks::new();
        for (file, record) in files
            .iter()
            .zip([(1, true), (2, false), (0, true), (3, true)])
        {
            marks.insert(file.path.clone(), record);
        }
        let (_, part) = files[3].paths(dir.path())?;
        fs::create_dir_all(part.parent().unwrap())?;
        fs::write(part, [])?;
        let (_, summary, rows) = inspect(&catalog, dir.path(), &marks);
        assert_eq!(summary.missing, 324);
        assert_eq!(summary.library.missing, 1);
        assert_eq!(summary.library.partial, 1);
        assert_eq!(summary.library.bytes, 0);
        assert_eq!(rows[0]["previouslyVerified"], true);
        assert!(
            rows[1..]
                .iter()
                .all(|f| f.get("previouslyVerified").is_none())
        );
        Ok(())
    }
    #[test]
    fn reconciliation() -> Result<()> {
        let c = Catalog::open()?;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let f = c.files().next().unwrap();
        let (d, p) = f.paths(root)?;
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(&p, b"keep")?;
        let s = inspect(&c, root, &Marks::new()).1;
        assert_eq!((s.saved, s.missing, s.partial), (4, 324, 1));
        fs::write(&d, b"conflict")?;
        assert_eq!(inspect(&c, root, &Marks::new()).1.conflict, 1);
        assert_eq!(fs::read(p)?, b"keep");
        Ok(())
    }
}
