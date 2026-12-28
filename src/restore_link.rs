//! A new profile needs the owner's independently saved file list. An offline
//! assignment instead requires an exact match with the existing local release.
//! Neither decision queues a download or carries forward a publisher approval.
use super::*;
use crate::{addition_checks::Inspections, discover, downloads};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice {
    pub(super) destination: String,
    pub(super) reference: Option<Reference>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reference {
    pub(super) catalog: String,
    pub(super) id: String,
    pub(super) files: Vec<Value>,
}

pub(super) struct Link {
    pub(super) item: Item,
    pub(super) choice: Choice,
    pub(super) evidence: Value,
}
pub(super) struct Change {
    pub(super) registry: locations::Registry,
    pub(super) evidence: Value,
    additions: Option<String>,
    item: String,
    destination: String,
}
impl Change {
    pub(super) fn write(&self, tx: &rusqlite::Transaction<'_>) -> Result<()> {
        if let Some(items) = &self.additions {
            tx.execute("INSERT OR REPLACE INTO kv VALUES('extras',?1)", [items])?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO kv VALUES(?1,?2)",
            [locations::KEY, &serde_json::to_string(&self.registry)?],
        )?;
        locations::finish_recovery(tx, &self.item, &self.destination)
    }
}

pub(super) fn review(s: &Shared, it: &Item, choice: &Choice) -> Result<Change> {
    let mut known = discover::queue(s)?;
    let local = known.iter().find(|x| x.id == it.id);
    let layout = downloads::Layout::read(s)?;
    ensure!(
        !layout.held(&it.id) && !layout.paused.contains(&it.id),
        "This item is paused or set aside. Check Downloads first."
    );
    let mut checks = Inspections::read(s)?;
    let previous = if let Some(old) = local {
        ensure!(
            choice.reference.is_none()
                && old.link == it.link
                && old.role == it.role
                && serde_json::to_value(&old.files)? == serde_json::to_value(&it.files)?,
            "This release differs from the one already saved."
        );
        ensure!(
            checks.locations.for_item(s, &it.id).is_err(),
            "Your assigned folder is connected again. Compare the backup again."
        );
        Some(checks.locations.assigned(s, &it.id)?)
    } else {
        let proof = choice
            .reference
            .as_ref()
            .context("Choose the file list saved separately on your original PC.")?;
        ensure!(
            proof.catalog == catalog::ID
                && proof.id == it.id
                && Value::Array(proof.files.clone()) == serde_json::to_value(&it.files)?,
            "The saved file list does not match every source, file and checksum. No files changed."
        );
        None
    };
    let path = checks
        .locations
        .recover_to(s, &it.id, &choice.destination, previous.is_none())?;
    let details = checks.check(s, it, "queued")?;
    ensure!(
        details["level"] != "warning",
        "A file or source warning needs review first."
    );
    let additions = if previous.is_none() {
        // The list contains presentation fields. Never import those strings.
        let mut safe = it.clone();
        let repo = it.link.splitn(4, '/').nth(3).context("Missing source.")?;
        safe.name = format!("{repo} / {}", it.files[0].filename());
        safe.note =
            "Restored from a local backup. File list matched. Review the publisher before use."
                .into();
        known.push(safe);
        Some(serde_json::to_string(&known)?)
    } else {
        None
    };
    let evidence = json!({"new":previous.is_none(),"previous":previous,"destination":path,
        "repository":it.link,"role":it.role,"files":it.files,"check":details,
        "revision":checks.locations.recovery_revision(),"layout":layout.revision});
    Ok(Change {
        registry: checks.locations,
        evidence,
        additions,
        item: it.id.clone(),
        destination: choice.destination.clone(),
    })
}

// Recheck after hashing and before publishing. Keep unrelated additions created
// during a long copy. The caller holds the Vault gate through the DB transaction.
pub(super) fn recheck(s: &Shared, link: &Link) -> Result<Change> {
    let change = review(s, &link.item, &link.choice)?;
    ensure!(
        change.evidence == link.evidence,
        "Location or source information changed. Review again."
    );
    Ok(change)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{fixture, save};
    use super::*;
    fn choice(id: String, it: &Item, key: &str, new: bool) -> Selection {
        Selection {
            drive: "Z".into(),
            serial: 71,
            id,
            groups: vec![0],
            fresh: false,
            link: Some(Choice {
                destination: key.to_owned(),
                reference: new.then(|| Reference {
                    catalog: catalog::ID.into(),
                    id: it.id.clone(),
                    files: json!(it.files).as_array().unwrap().clone(),
                }),
            }),
        }
    }

    #[test]
    fn new_profile_requires_exact_independent_reference_and_explicit_destination() -> Result<()> {
        let (_d, s, mut it, v, key) = fixture()?;
        it.name = "Do not trust the backup title".into();
        it.note = "Fake approval".into();
        s.db.put("extras", &json!([it]).to_string())?;
        let id = save(&s, &it, &v)?;
        let (other, other_app, _, _, new_key) = fixture()?;
        other_app.db.put("extras", "[]")?;
        let clean = other.path().join("clean");
        fs::create_dir_all(&clean)?;
        let app = crate::transfer_test::fixture(
            other_app.root.clone(),
            Catalog::open()?,
            crate::store::Store::open(&clean.join("vault.sqlite"), &Catalog::open()?)?,
            1,
        )?;
        assert!(discover::queue(&app)?.is_empty());
        let mut spec = choice(id.clone(), &it, "archive", true);
        assert!(plan(&app, &choice(id.clone(), &it, "archive", false), &v).is_err());
        assert!(plan(&app, &choice(id.clone(), &it, &key, true), &v).is_err());
        assert!(plan(&app, &choice(id.clone(), &it, &new_key, true), &v).is_err());
        for field in ["url", "digest", "size", "path", "method"] {
            let mut altered = spec.clone();
            altered
                .link
                .as_mut()
                .unwrap()
                .reference
                .as_mut()
                .unwrap()
                .files[1][field] = json!("mismatch");
            assert!(plan(&app, &altered, &v).is_err());
        }
        let before = app.db.last()?;
        let p = plan(&app, &spec, &v)?;
        assert_eq!(p.view["link"]["new"], true);
        assert_eq!(p.view["count"], 0);
        assert!(discover::queue(&app)?.is_empty());
        drop(p);
        for f in &it.files {
            fs::remove_file(f.paths(&app.root)?.0)?;
        }
        let p = plan(&app, &spec, &v)?;
        let pending = p.signature.clone();
        let token = issue(&app, p)["token"].as_str().unwrap().to_string();
        authorize(&app, &plan(&app, &spec, &v)?, &token, true)?;
        assert_eq!(run_files(&app, &spec, &v, &pending, |_| Ok(()))?, 2);
        let q = discover::queue(&app)?;
        assert_eq!(q.len(), 1);
        let bookmarks = json!({"additionStars":[it.id,it.id]});
        assert_eq!(
            app.db.merge_portable(&app.catalog, &bookmarks)?["additionStars"],
            json!([it.id])
        );
        assert_eq!(
            app.db.merge_portable(&app.catalog, &bookmarks)?["additionStars"],
            json!([it.id])
        );
        assert_ne!(q[0].name, it.name);
        assert_ne!(q[0].note, it.note);
        assert_eq!(
            discover::extra_status(&app, &it, &app.db.marks()?)?.0,
            "verified"
        );
        assert_eq!(app.db.last()?, before);
        assert_eq!(preview(&app, &v, &id)?["groups"][0]["state"], "present");
        spec.link = None;
        assert!(plan(&app, &spec, &v).is_err());
        Ok(())
    }
    #[test]
    fn new_addition_stays_out_of_library_on_pause_corruption_or_path_conflict() -> Result<()> {
        let (dir, s, it, v, key) = fixture()?;
        let spec = choice(save(&s, &it, &v)?, &it, &key, true);
        s.db.put("extras", "[]")?;
        let second = dir.path().join("second");
        let (dest, partial) = it.files[1].paths(&second)?;
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(&partial, b"keep download")?;
        assert!(plan(&s, &spec, &v).is_err());
        assert_eq!(fs::read(&partial)?, b"keep download");
        fs::remove_file(&partial)?;
        let sig = plan(&s, &spec, &v)?.signature;
        assert!(run_files(&s, &spec, &v, &sig, |_| anyhow::bail!("interrupted")).is_err());
        assert!(discover::queue(&s)?.is_empty());
        assert!(!it.files[0].paths(&second)?.0.exists());
        let bad = it.files[1].paths(&v.base.join(DEST))?.0;
        fs::write(&bad, [4u8; 128])?;
        let p = plan(&s, &spec, &v)?;
        assert_eq!(p.view["saved"], it.files[0].size);
        assert!(run_files(&s, &spec, &v, &p.signature, |_| Ok(())).is_err());
        assert!(discover::queue(&s)?.is_empty());
        assert!(!dest.exists());
        fs::write(&bad, [2u8; 128])?;
        let p = plan(&s, &spec, &v)?;
        assert_eq!(run_files(&s, &spec, &v, &p.signature, |_| Ok(()))?, 2);
        assert_eq!(locations::root(&s, &it.id)?, second);
        Ok(())
    }
    #[test]
    fn disconnected_location_can_relink_a_retained_copy_after_full_verification() -> Result<()> {
        let (dir, s, it, v, key) = fixture()?;
        let id = save(&s, &it, &v)?;
        locations::backup_second(&s, &it, &key)?;
        let connected = dir.path().join("second");
        let offline = dir.path().join("offline");
        let spec = choice(id.clone(), &it, "archive", false);
        assert!(plan(&s, &spec, &v).is_err());
        fs::rename(&connected, &offline)?;
        assert!(plan(&s, &choice(id, &it, "archive", true), &v).is_err());
        let q = s.db.get("extras")?;
        let prior = s.db.get(locations::KEY)?;
        let p = plan(&s, &spec, &v)?;
        assert_eq!(p.view["count"], 0);
        assert_eq!(p.view["link"]["previous"], json!(connected));
        assert!(
            run_files(&s, &spec, &v, &p.signature, |i| {
                if i == 1 {
                    fs::rename(&offline, &connected)?;
                }
                Ok(())
            })
            .is_err()
        );
        assert_eq!(s.db.get(locations::KEY)?, prior);
        fs::rename(&connected, &offline)?;
        let target = it.files[1].paths(&s.root)?.0;
        fs::write(&target, [5u8; 128])?;
        let sig = plan(&s, &spec, &v)?.signature;
        assert!(run_files(&s, &spec, &v, &sig, |_| Ok(())).is_err());
        assert_eq!(s.db.get(locations::KEY)?, prior);
        fs::write(&target, [2u8; 128])?;
        let sig = plan(&s, &spec, &v)?.signature;
        assert_eq!(run_files(&s, &spec, &v, &sig, |_| Ok(()))?, 0);
        assert_eq!(locations::root(&s, &it.id)?, s.root);
        assert_eq!(q, s.db.get("extras")?);
        assert!(it.files[1].paths(&offline)?.0.is_file());
        Ok(())
    }
    #[test]
    fn storage_and_consent_cannot_be_swapped_between_reviews() -> Result<()> {
        let (_dir, s, it, v, key) = fixture()?;
        let id = save(&s, &it, &v)?;
        s.db.put("extras", "[]")?;
        let spec = choice(id.clone(), &it, &key, true);
        let token = issue(&s, plan(&s, &spec, &v)?)["token"]
            .as_str()
            .unwrap()
            .to_string();
        let changed = plan(&s, &choice(id, &it, "archive", true), &v)?;
        assert!(authorize(&s, &changed, &token, true).is_err());
        let changed = plan(&s, &spec, &v)?;
        assert!(authorize(&s, &changed, &token, true).is_err());
        let hidden = json!({"order":[],"later":[it.id],"paused":[],"hidden":[],"revision":1});
        s.db.put("download-layout", &hidden.to_string())?;
        assert!(plan(&s, &spec, &v).is_err());
        assert!(discover::queue(&s)?.is_empty());
        Ok(())
    }
}
