//! Read-only restore planning. Accept a drive letter and a set digest, never
//! caller-provided paths. A manifest authenticates neither its author nor its data.
use super::*;
use crate::{
    catalog::{Item, Marks},
    locations, releases,
};
use std::collections::{BTreeMap, HashSet};

#[path = "restore_files.rs"]
pub(crate) mod files;

const MAX_SET: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_LIST: usize = 256;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Original {
    index: usize,
    path: String,
    bytes: u64,
    method: String,
    digest: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    catalog: String,
    reader: String,
    files: Vec<Original>,
    #[serde(default)]
    additions: Vec<Item>,
}
fn valid_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Manifest {
    fn parse(cat: &Catalog, bytes: &[u8], id: &str) -> Result<Self> {
        ensure!(
            valid_id(id) && bytes.len() as u64 <= MAX_SET && digest(bytes) == id,
            "The backup list changed."
        );
        let set: Self = serde_json::from_slice(bytes)?;
        ensure!(set.catalog == catalog::ID, "Unknown catalog version.");
        ensure!(
            set.reader.is_empty()
                || (set.reader.starts_with("Reader-") && crate::discover::valid(&set.reader))
        );
        let originals: Vec<_> = cat.files().collect();
        ensure!(!set.files.is_empty() || !set.additions.is_empty());
        ensure!(
            set.files.len() <= originals.len()
                && set.files.windows(2).all(|w| w[0].index < w[1].index)
        );
        for file in &set.files {
            let a = originals
                .get(file.index)
                .context("Unknown original file.")?;
            ensure!(
                file.path == a.path
                    && file.bytes == a.size
                    && file.digest == a.digest
                    && file.method == a.method,
                "Catalog file mismatch."
            );
        }
        ensure!(set.count() <= MAX_FILES, "Too many backup files.");
        let mut ids = HashSet::new();
        let mut paths = HashSet::new();
        for it in &set.additions {
            releases::check_item(it)?;
            ensure!(
                !releases::old_part(it) && ids.insert(&it.id),
                "Incomplete or repeated addition."
            );
            ensure!(
                it.kind == "extra" && it.package == it.id,
                "Unexpected addition type."
            );
            for f in &it.files {
                catalog::validate(&f.path)?;
                ensure!(paths.insert(f.path.to_ascii_lowercase()) && f.url.len() <= 4096);
                if it.role == "GitHub" {
                    let tag = f.url.rsplit('/').nth(1).context("Missing tag.")?;
                    let tag = percent_encoding::percent_decode_str(tag).decode_utf8()?;
                    ensure!(
                        releases::tag(&tag)
                            && !tag.contains(['?', '#', '\\'])
                            && !f.url.contains(['?', '#', '\\'])
                    );
                }
            }
        }
        Ok(set)
    }
    fn count(&self) -> usize {
        self.files.len()
            + self
                .additions
                .iter()
                .map(|it| it.files.len())
                .sum::<usize>()
    }
    fn size(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum::<u64>()
            + self.additions.iter().map(|it| it.bytes).sum::<u64>()
    }
}

// Hold these directory handles while inspecting a removable backup. Bound
// reads even if a list is replaced during inspection.
struct Source {
    root: PathBuf,
    sets: PathBuf,
    _guards: Vec<fs::File>,
}
fn read_small(file: &mut fs::File, max: u64) -> Result<Vec<u8>> {
    let len = file.metadata()?.len();
    ensure!(len > 0 && len <= max, "Invalid list length.");
    let mut buf = Vec::with_capacity(len as usize);
    file.take(len + 1).read_to_end(&mut buf)?;
    ensure!(
        buf.len() as u64 == len,
        "Backup list changed during review."
    );
    Ok(buf)
}
impl Source {
    fn open(vol: &Volume) -> Result<Option<Self>> {
        let root = vol.base.join(DEST);
        let kit = root.join("Kit");
        let sets = kit.join("Sets");
        let mut guards = vec![];
        for dir in [&root, &kit, &sets] {
            plain(dir)?;
            if !dir.try_exists()? {
                return Ok(None);
            }
            guards.push(locations::directory(dir)?);
        }
        let mut cat =
            engine::open(&kit.join("catalog.json"), false).context("Missing backup catalog.")?;
        let bytes = read_small(
            &mut cat,
            include_bytes!("../assets/catalog.json").len() as u64,
        )?;
        ensure!(
            digest(&bytes) == catalog::ID,
            "The catalog on this drive does not match your Vault."
        );
        guards.push(cat);
        Ok(Some(Self {
            root,
            sets,
            _guards: guards,
        }))
    }
    fn load(&self, cat: &Catalog, id: &str, budget: &mut u64) -> Result<(Manifest, u64)> {
        ensure!(valid_id(id), "Choose a backup from the list.");
        let mut file = engine::open(&self.sets.join(format!("{id}.json")), false)?;
        let modified = catalog::stamp(&file.metadata()?) / 1_000_000_000;
        let bytes = read_small(&mut file, MAX_SET.min(*budget))?;
        *budget -= bytes.len() as u64;
        Ok((Manifest::parse(cat, &bytes, id)?, modified))
    }
}
fn list(cat: &Catalog, v: &Volume) -> Result<Value> {
    let mut sets = vec![];
    let mut skipped = 0;
    let mut limited = false;
    let mut budget = 64 * 1024 * 1024;
    if let Some(source) = Source::open(v)? {
        for (i, entry) in fs::read_dir(&source.sets)?.enumerate() {
            if i >= MAX_LIST || budget == 0 {
                limited = true;
                break;
            }
            let name = entry?.file_name();
            let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
                skipped += 1;
                continue;
            };
            match source.load(cat,id,&mut budget){
                Ok((set,time))=>sets.push(json!({"id":id,"time":time,"files":set.count(),"originals":set.files.len(),"additions":set.additions.len(),"bytes":set.size()})),
                Err(_)=>skipped+=1
            }
        }
    }
    sets.sort_by_key(|x| std::cmp::Reverse(x["time"].as_u64()));
    Ok(
        json!({"path":v.base.join(DEST),"serial":v.serial,"label":v.label,"sets":sets,"skipped":skipped,"limited":limited}),
    )
}

fn status(root: &Path, f: &Asset, marks: Option<&Marks>) -> Result<&'static str> {
    plain(root)?;
    let (dest, part) = f.paths(root)?;
    let tmp = dest.with_file_name(format!("{}.vaultcopy", f.filename()));
    plain(&tmp)?;
    let (full, download, copy) = (dest.try_exists()?, part.try_exists()?, tmp.try_exists()?);
    if [full, download, copy].into_iter().filter(|v| *v).count() > 1 {
        return Ok("conflict");
    }
    if !full {
        if !download && !copy {
            return Ok("missing");
        }
        let m = fs::metadata(if download { part } else { tmp })?;
        return Ok(if m.is_file() && m.len() <= f.size {
            "partial"
        } else {
            "conflict"
        });
    }
    let m = dest.metadata()?;
    if !m.is_file() || m.len() != f.size {
        return Ok("conflict");
    }
    let stamp = catalog::stamp(&m);
    if let Some(&(at, good)) = marks.and_then(|m| m.get(&f.path))
        && stamp != 0
        && stamp == at
    {
        return Ok(if good { "checked" } else { "conflict" });
    }
    Ok("present")
}

struct Compare<'a> {
    source: &'a Source,
    serial: u32,
    s: &'a Shared,
    marks: Marks,
    space: BTreeMap<String, (u64, Option<u64>, Vec<PathBuf>)>,
}
impl Compare<'_> {
    fn group(
        &mut self,
        files: &[Asset],
        name: &str,
        kind: &str,
        target: Option<&Path>,
        reason: Option<&str>,
    ) -> Result<Value> {
        let mut rows = vec![];
        let mut missing = 0;
        let mut bytes = 0;
        let mut partial = false;
        let mut conflict = false;
        let mut incomplete = false;
        let mut unchecked = false;
        let volume = target.and_then(|p| locations::volume(p).ok());
        let mut reason = reason;
        if volume.is_none() && reason.is_none() {
            reason = Some("disconnected")
        }
        if volume.as_deref() == Some(&self.serial.to_string()) {
            reason = Some("sameDrive")
        }
        for f in files {
            let from = status(&self.source.root, f, None).unwrap_or("blocked");
            let at = if from == "present" {
                inventory::prior(self.s, self.serial, &self.source.root, f)
                    .ok()
                    .flatten()
            } else {
                None
            };
            let to = target.map_or("unknown", |p| {
                status(p, f, Some(&self.marks)).unwrap_or("blocked")
            });
            partial |= to == "partial";
            conflict |= matches!(to, "conflict" | "blocked");
            incomplete |= from != "present";
            unchecked |= to == "present";
            if to == "missing" {
                missing += 1;
                bytes += f.size
            }
            rows.push(json!({"path":f.path,"bytes":f.size,"from":from,"to":to,"checked":at,"method":f.method,"digest":f.digest}));
        }
        // Split additions are atomic. Never count a shard as independently recoverable.
        let state = if let Some(r) = reason {
            r
        } else if conflict {
            "conflict"
        } else if partial {
            "partial"
        } else if incomplete {
            "incomplete"
        } else if missing > 0 {
            "candidate"
        } else if unchecked {
            "recheck"
        } else {
            "present"
        };
        let needed = if state == "candidate" { bytes } else { 0 };
        if needed > 0
            && let (Some(vol), Some(p)) = (volume, target)
        {
            let entry = self
                .space
                .entry(vol)
                .or_insert_with(|| (0, fs2::available_space(p).ok(), vec![]));
            entry.0 += needed;
            if !entry.2.iter().any(|path| path == p) {
                entry.2.push(p.to_owned())
            }
        }
        Ok(
            json!({"name":name,"kind":kind,"target":target,"state":state,"missing":missing,"needed":needed,"incomplete":incomplete,"files":rows}),
        )
    }
}
fn preview(s: &Shared, v: &Volume, id: &str) -> Result<Value> {
    let source = Source::open(v)?.context("Reconnect the backup drive and search again.")?;
    let (set, time) = source
        .load(&s.catalog, id, &mut { MAX_SET })
        .context("The selected backup list is missing or invalid. Search again.")?;
    let mut cmp = Compare {
        source: &source,
        s,
        serial: v.serial,
        marks: s.db.marks()?,
        space: BTreeMap::new(),
    };
    let mut groups = vec![];
    let originals: Vec<_> = s.catalog.files().collect();
    for entry in &set.files {
        let f = originals[entry.index];
        groups.push(cmp.group(
            std::slice::from_ref(f),
            f.filename(),
            "Original",
            Some(&s.root),
            None,
        )?);
    }
    if !set.additions.is_empty() {
        let known = crate::discover::queue(s)?;
        let layout = crate::downloads::Layout::read(s)?;
        let checks = crate::addition_checks::Inspections::read(s)?;
        for it in &set.additions {
            // Never take a destination or a display name from a portable list.
            let local = known.iter().find(|x| x.id == it.id);
            let (target, reason) = if let Some(x) = local {
                if x.link != it.link
                    || x.role != it.role
                    || serde_json::to_value(&x.files)? != serde_json::to_value(&it.files)?
                {
                    (None, Some("changed"))
                } else if let Ok(p) = checks.locations.for_item(s, &x.id) {
                    let status = crate::discover::extra_status(s, x, &cmp.marks)
                        .map(|v| v.0)
                        .unwrap_or("conflict");
                    let check = checks.check(s, x, status)?;
                    let reason = if status == "conflict" {
                        Some("conflict")
                    } else if check["level"] == "warning" {
                        Some("blocked")
                    } else if layout.held(&x.id) || layout.paused.contains(&x.id) {
                        Some("held")
                    } else {
                        None
                    };
                    (Some(p), reason)
                } else {
                    (None, Some("disconnected"))
                }
            } else {
                (None, Some("unknown"))
            };
            let mut row = cmp.group(
                &it.files,
                it.files[0].filename(),
                &it.role,
                target.as_deref(),
                reason,
            )?;
            row["repository"] = json!(it.link);
            row["additionId"] = json!(it.id);
            groups.push(row);
        }
    }
    let reserve = 5_000_000_000u64;
    let space = cmp
        .space
        .values()
        .map(|(needed, free, folders)| {
            json!({"folders":folders,"needed":needed,"free":free,"reserve":reserve,
        "enough":free.is_some_and(|bytes|bytes>=needed+reserve)})
        })
        .collect::<Vec<_>>();
    let needed = cmp.space.values().map(|v| v.0).sum::<u64>();
    Ok(
        json!({"path":source.root,"id":id,"time":time,"files":set.count(),"bytes":set.size(),"needed":needed,"groups":groups,"space":space}),
    )
}

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Request {
    #[serde(rename = "restoreDrives")]
    Drives {},
    #[serde(rename = "restoreSets")]
    Sets { drive: String },
    #[serde(rename = "restorePreview")]
    Preview {
        drive: String,
        serial: u32,
        id: String,
    },
}
pub(crate) fn command(s: &Shared, input: &Value) -> Result<Value> {
    let req: Request = serde_json::from_value(input.clone())?;
    let main = source_drive(s)?;
    let drive = match &req {
        Request::Drives {} => {
            return Ok(
                json!({"drives":drives().into_iter().filter(|&d|d!=main).collect::<Vec<_>>()}),
            );
        }
        Request::Sets { drive } | Request::Preview { drive, .. } => letter(drive)?,
    };
    ensure!(drive != main, "Choose a separate backup drive.");
    let v = volume(drive)?;
    ensure!(
        v.serial != 0 && volume(main)?.serial != v.serial,
        "Choose a separate identifiable backup volume."
    );
    Catalog::ensure_root(&s.root)?;
    let out = if let Request::Preview { serial, id, .. } = req {
        ensure!(v.serial == serial, "The drive changed. Search again.");
        preview(s, &v, &id)?
    } else {
        list(&s.catalog, &v)?
    };
    ensure!(
        volume(drive)?.serial == v.serial,
        "The drive changed. Search again."
    );
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fixture() -> Result<(tempfile::TempDir, Shared, Item, Volume, String)> {
        let (dir, s, it, key) = locations::backup_fixture()?;
        let base = dir.path().join("backup");
        fs::create_dir(&base)?;
        let vol = Volume {
            base,
            serial: 71,
            label: "Test".into(),
            format: "NTFS".into(),
        };
        Ok((dir, s, it, vol, key))
    }
    pub(super) fn save(s: &Shared, it: &Item, vol: &Volume) -> Result<String> {
        let spec = Selection {
            drive: "Z".into(),
            indices: vec![],
            additions: vec![it.id.clone()],
            reader: false,
            incremental: false,
        };
        let (entries, reader) = selected(s, &spec)?;
        let plan = review(s, spec, vol.clone(), entries, reader)?;
        run(s, &plan, |_, _| Ok(()))?;
        let index = list(&s.catalog, vol)?;
        assert_eq!(index["sets"][0]["files"], 2);
        Ok(index["sets"][0]["id"].as_str().unwrap().to_owned())
    }
    fn write_list(vol: &Volume, value: &Value) -> Result<String> {
        let data = serde_json::to_vec_pretty(value)?;
        let id = digest(&data);
        fs::write(
            vol.base.join(DEST).join(format!("Kit/Sets/{id}.json")),
            data,
        )?;
        Ok(id)
    }
    #[test]
    fn originals_only_and_mixed_lists_match_the_catalog() -> Result<()> {
        let (_dir, s, it, vol, _) = fixture()?;
        let id = save(&s, &it, &vol)?;
        let f = s.catalog.files().next().unwrap();
        let file =
            json!({"index":0,"path":f.path,"method":f.method,"digest":f.digest,"bytes":f.size});
        let mut old =
            json!({"catalog":catalog::ID,"reader":"Reader-0.22.0-abcdef123456","files":[file]});
        let older = write_list(&vol, &old)?;
        let before = s.db.get("extras")?;
        let view = preview(&s, &vol, &older)?;
        assert_eq!(view["groups"][0]["state"], "incomplete");
        let copy = f.paths(&vol.base.join(DEST))?.0;
        fs::create_dir_all(copy.parent().unwrap())?;
        fs::File::create(&copy)?.set_len(f.size)?;
        let checked = preview(&s, &vol, &older)?;
        assert_eq!(checked["needed"], f.size);
        assert_eq!(checked["groups"][0]["state"], "candidate");
        assert!(checked["groups"][0]["files"][0]["checked"].is_null());
        old["additions"] = json!([it]);
        let both = write_list(&vol, &old)?;
        let report = preview(&s, &vol, &both)?;
        assert_eq!(report["files"], 3);
        assert_eq!(report["groups"][1]["state"], "present");
        assert_eq!(list(&s.catalog, &vol)?["sets"].as_array().unwrap().len(), 3);
        assert_eq!(before, s.db.get("extras")?);
        assert!(!s.root.join(&f.path).exists());
        assert_ne!(id, both);
        Ok(())
    }
    #[test]
    fn preview_preserves_partial_and_requires_every_shard() -> Result<()> {
        let (_dir, s, it, vol, _) = fixture()?;
        assert_eq!(list(&s.catalog, &vol)?["sets"], json!([]));
        assert!(!vol.base.join(DEST).exists());
        let id = save(&s, &it, &vol)?;
        let last = s.db.last()?;
        let before = s.db.get("extras")?;
        let view = || preview(&s, &vol, &id);
        let (p, part) = it.files[1].paths(&s.root)?;
        fs::rename(&p, &part)?;
        assert_eq!(view()?["groups"][0]["state"], "partial");
        assert_eq!(part.metadata()?.len(), 128);
        fs::remove_file(&part)?;
        let report = view()?;
        assert_eq!(report["needed"], 128);
        assert_eq!(report["groups"][0]["state"], "candidate");
        assert_eq!(report["space"][0]["needed"], 128);
        assert!(report["groups"][0]["files"][0]["checked"].is_number());
        fs::write(&p, b"keep")?;
        assert_eq!(view()?["groups"][0]["state"], "conflict");
        assert_eq!(fs::read(&p)?, b"keep");
        fs::remove_file(&p)?;
        let shard = it.files[0].paths(&vol.base.join(DEST))?.0;
        fs::remove_file(&shard)?;
        assert_eq!(view()?["groups"][0]["state"], "incomplete");
        assert_eq!(view()?["needed"], 0);
        assert_eq!(last, s.db.last()?);
        assert_eq!(before, s.db.get("extras")?);
        assert!(!s.job.lock().unwrap().active);
        assert!(!p.exists());
        Ok(())
    }
    #[test]
    fn unrecognized_and_disconnected_additions_never_fall_back() -> Result<()> {
        let (dir, s, it, vol, key) = fixture()?;
        let id = save(&s, &it, &vol)?;
        let state = || -> Result<Value> { Ok(preview(&s, &vol, &id)?["groups"][0].clone()) };
        locations::backup_second(&s, &it, &key)?;
        assert_eq!(state()?["target"], json!(dir.path().join("second")));
        fs::rename(dir.path().join("second"), dir.path().join("offline"))?;
        assert_eq!(state()?["state"], "disconnected");
        assert_eq!(state()?["target"], Value::Null);
        let mut changed = it.clone();
        changed.files[1].digest = "f".repeat(64);
        s.db.put("extras", &json!([changed]).to_string())?;
        assert_eq!(state()?["state"], "changed");
        s.db.put("extras", "[]")?;
        assert_eq!(state()?["state"], "unknown");
        assert_eq!(s.db.get("extras")?.unwrap(), "[]");
        Ok(())
    }
    #[test]
    fn untrusted_sets_are_revalidated_and_isolated() -> Result<()> {
        let (_dir, s, it, vol, _) = fixture()?;
        let valid = save(&s, &it, &vol)?;
        let value = json!({"catalog":catalog::ID,"reader":"","files":[],"additions":[it]});
        for (ptr, bad) in [
            ("/catalog", json!("other")),
            ("/reader", json!("../outside")),
            ("/additions/0/files/0/path", json!("../outside.gguf")),
            ("/additions/0/files/1/url", json!("file:///outside")),
            ("/additions/0/files/0/digest", json!("bad")),
            ("/additions/0/files", json!([it.files[0]])),
            ("/additions", json!([it, it])),
            (
                "/files",
                json!([{"index":0,"path":"other","bytes":5,"method":"sha256","digest":"0"}]),
            ),
        ] {
            let mut altered = value.clone();
            *altered.pointer_mut(ptr).unwrap() = bad;
            let id = write_list(&vol, &altered)?;
            assert!(preview(&s, &vol, &id).is_err());
        }
        let result = list(&s.catalog, &vol)?;
        assert_eq!(result["skipped"], 8);
        assert_eq!(result["sets"].as_array().unwrap().len(), 1);
        assert!(preview(&s, &vol, "../outside").is_err());
        fs::write(
            vol.base.join(DEST).join(format!("Kit/Sets/{valid}.json")),
            b"{}",
        )?;
        assert!(preview(&s, &vol, &valid).is_err());
        fs::write(vol.base.join(DEST).join("Kit/catalog.json"), b"{}")?;
        assert!(list(&s.catalog, &vol).is_err());
        Ok(())
    }
}
