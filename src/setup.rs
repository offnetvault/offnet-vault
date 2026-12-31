//! The welcome page and library share one loopback origin. The setup routes
//! disappear as soon as the user opens a Vault. No in-process Vault switching.
use crate::{
    catalog::{self, Catalog},
    locations::{directory, identity, path_check},
    runtime::Shared,
};
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    middleware,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Instant,
};
use tokio::sync::Notify;
use tower::ServiceExt;

mod recent;
use recent::Record;

pub struct Session {
    pub state: PathBuf,
    pub origin: String,
    pub active: OnceLock<(Shared, Router)>,
    pub closing: Mutex<bool>,
    pub exit: Arc<Notify>,
    library_lock: OnceLock<fs::File>,
    pending: Mutex<Option<Review>>,
}
struct Review {
    token: String,
    created: Instant,
    action: Reviewed,
}
enum Reviewed {
    Folder(Choice, Value),
    Forget(recent::Stamp),
}
#[derive(Deserialize, Clone, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    path: PathBuf,
    op: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recent {
    path: PathBuf,
    id: String,
    automatic: bool,
}
fn key() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

impl Session {
    pub fn new(state: PathBuf, origin: String) -> Self {
        Self {
            state,
            origin,
            active: OnceLock::new(),
            closing: Default::default(),
            exit: Default::default(),
            library_lock: Default::default(),
            pending: Default::default(),
        }
    }
    pub fn activate(&self, s: Shared) -> Router {
        let app = crate::router(s.clone());
        assert!(self.active.set((s.clone(), app.clone())).is_ok());
        if !s.preview {
            tokio::spawn(crate::planner::run(s));
        }
        app
    }
    fn available(&self, entry: &Recent) -> bool {
        self.inspect(&Choice {
            path: entry.path.clone(),
            op: "open".into(),
        })
        .is_ok_and(|v| v["id"] == entry.id)
            && self.known(&entry.id)
    }
    // This copy of the app already has settings for the Vault.
    fn known(&self, id: &str) -> bool {
        self.state
            .join("Vaults")
            .join(id)
            .join("vault.sqlite")
            .is_file()
    }
    fn config(&self, token: &str, standalone: bool) -> Value {
        let record = Record::read(&self.state, false).ok();
        let unavailable = match &record {
            Some(r) => !self.available(&r.entry),
            None => self
                .state
                .join("last-vault.json")
                .try_exists()
                .unwrap_or(true),
        };
        json!({"key":token,"version":env!("CARGO_PKG_VERSION"),"desktop":crate::window_host::connected(),
            "canForget":record.as_ref().is_some_and(Record::writable),
            "last":record.map(|r|r.entry.path), "unavailable":unavailable,
            "standalone":standalone,"drives":crate::backup::drives()})
    }
    pub fn preview_path(&self) -> Result<(PathBuf, PathBuf)> {
        let last = Record::read(&self.state, false)
            .context("Open a Vault in the regular app before using Preview.")?
            .entry;
        let snapshot = self.inspect(&Choice {
            path: last.path.clone(),
            op: "open".into(),
        })?;
        ensure!(
            snapshot["id"] == last.id,
            "Reconnect the drive or open the Vault again in the regular app."
        );
        Ok((last.path, PathBuf::from("Vaults").join(last.id)))
    }
    fn inspect(&self, choice: &Choice) -> Result<Value> {
        let path = &choice.path;
        ensure!(
            matches!(choice.op.as_str(), "create" | "restore" | "open"),
            "Choose Create, Open or Restore."
        );
        ensure!(
            path.to_string_lossy().encode_utf16().count() <= 180,
            "Use a Vault folder path of 180 characters or fewer. Choose a folder closer to the drive root."
        );
        path_check(path)?;
        let parent = path
            .parent()
            .context("Choose a folder below the drive root.")?;
        let hold =
            directory(parent).context("Choose an existing parent folder on a connected drive.")?;
        let exists = path.try_exists()?;
        let resolved = if exists {
            path.canonicalize()?
        } else {
            parent
                .canonicalize()?
                .join(path.file_name().context("Choose a folder.")?)
        };
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        let target = lower(&resolved);
        ensure!(
            !crate::backup::inside_backup(&target),
            "Choose a destination outside the backup folder."
        );
        let exe = std::env::current_exe()?;
        let app = exe.parent().unwrap();
        for protected in [app, &self.state] {
            let p = lower(&protected.canonicalize()?);
            ensure!(
                !target.starts_with(&p) && !p.starts_with(&target),
                "Choose a folder separate from the app and its settings."
            );
        }
        for ancestor in parent.ancestors() {
            catalog::plain(&ancestor.join("Kit"))?;
            ensure!(
                !ancestor.join("Kit/catalog.json").try_exists()?
                    && !ancestor.join(".offline-vault-location").try_exists()?,
                "Choose a folder outside other Vaults and download locations."
            );
        }
        let folder = if exists {
            Some(identity(
                &directory(path).context("Choose a folder, not a file.")?,
            )?)
        } else {
            None
        };
        let vault = exists && crate::drive::matches(path);
        let id = if choice.op == "open" || choice.op == "create" && vault {
            ensure!(
                vault,
                "Select the Vault folder containing a matching {}. Check that the drive is connected.",
                Path::new("Kit").join("catalog.json").display()
            );
            let index = fs::File::open(path.join("Kit/catalog.json"))?;
            let data = format!("{}/{}", folder.as_ref().unwrap(), identity(&index)?);
            Some(blake3::hash(data.as_bytes()).to_hex().to_string())
        } else {
            ensure!(
                !vault,
                "This folder already is a Vault. Nothing has to be deleted. Go back and choose Open a Vault. You can restore missing files there, under Backup & recovery."
            );
            ensure!(
                !exists || fs::read_dir(path)?.next().is_none(),
                "There are already files in this folder. Keep them and choose a different name for your new Vault."
            );
            None
        };
        Ok(json!({"choice":choice,"parent":identity(&hold)?,"folder":folder,"id":id}))
    }
    fn check_settings(&self) -> Result<()> {
        let last = self.state.join("last-vault.json");
        catalog::plain(&last)?;
        if last.try_exists()? {
            let info = last.metadata()?;
            ensure!(
                info.is_file() && !info.permissions().readonly(),
                "The recent Vault record is not writable."
            );
        }
        let profiles = self.state.join("Vaults");
        catalog::plain(&profiles)?;
        if !profiles.try_exists()? {
            fs::create_dir(&profiles)?;
        }
        let _hold = directory(&profiles)?;
        crate::store::probe_profile(&profiles)
    }
    fn attach(&self, path: &Path, id: &str, manual: bool, automatic: bool) -> Result<Shared> {
        // A second extracted copy has its own profile lock. Also lock the
        // new Vault itself. Never add a marker to an older archive.
        let marker = path.join(catalog::WORKSPACE_LOCK);
        catalog::plain(&marker)?;
        let lock = if marker.try_exists()? {
            let f = fs::File::open(&marker)?;
            fs2::FileExt::try_lock_exclusive(&f)
                .context("This library is already open in another copy of OffNet Vault.")?;
            Some(f)
        } else {
            None
        };
        let profiles = self.state.join("Vaults");
        let profile = profiles.join(id);
        for p in [&profiles, &profile] {
            catalog::plain(p)?;
            if !p.try_exists()? {
                fs::create_dir(p)?;
            }
        }
        let _profile = directory(&profile)?;
        let file = profile.join("vault.sqlite");
        catalog::plain(&file)?;
        ensure!(
            manual || file.is_file(),
            "Open this Vault again to set up its local profile."
        );
        let s = crate::load_vault(
            path.to_owned(),
            &profile,
            &self.origin,
            false,
            false,
            true,
            manual,
            self.exit.clone(),
        )?;
        if manual {
            s.db.put("workspace-id", id)?;
            let recent = Recent {
                path: path.to_owned(),
                id: id.into(),
                automatic,
            };
            let mut tmp = tempfile::NamedTempFile::new_in(&self.state)?;
            tmp.write_all(&serde_json::to_vec(&recent)?)?;
            tmp.as_file().sync_all()?;
            tmp.persist(self.state.join("last-vault.json"))?;
        }
        if let Some(f) = lock {
            ensure!(self.library_lock.set(f).is_ok(), "A Vault is already open.");
        }
        Ok(s)
    }
    fn command(&self, input: Value) -> Result<Value> {
        let mut closing = self.closing.lock().unwrap();
        ensure!(
            !*closing && self.active.get().is_none(),
            "Setup has finished."
        );
        match input["action"].as_str() {
            Some("quit") => {
                // Serialize with activation. Desktop setup uses the window pipe.
                ensure!(
                    !crate::window_host::connected() && input == json!({"action":"quit"}),
                    "Close setup from the Vault window."
                );
                *closing = true;
                self.exit.notify_one();
                Ok(json!({"ok":true}))
            }
            Some("browse") => folders(input["path"].as_str().context("Choose a drive.")?),
            Some(action @ ("review" | "reviewForget")) => {
                let mut pending = self.pending.lock().unwrap();
                *pending = None;
                let token = key();
                let (action, summary) = if action == "reviewForget" {
                    ensure!(
                        input == json!({"action":"reviewForget"}),
                        "Review the saved location again."
                    );
                    let record = Record::read(&self.state, false).map_err(|_| {
                        anyhow::anyhow!(
                            "Cannot read the saved location. Reopen setup and try again."
                        )
                    })?;
                    ensure!(record.writable(), "The saved location is read-only.");
                    let summary = json!({"token":token,"path":record.entry.path,"automatic":record.entry.automatic});
                    (Reviewed::Forget(record.stamp), summary)
                } else {
                    let mut choice: Choice = serde_json::from_value(input["choice"].clone())?;
                    let mut snapshot = self.inspect(&choice)?;
                    // Nothing has to be created in a folder that already is a
                    // Vault. Offer to open it, with the checks of Open a Vault.
                    if choice.op == "create" && snapshot["id"].is_string() {
                        choice.op = "open".into();
                        snapshot = self.inspect(&choice)?;
                    }
                    let known = snapshot["id"].as_str().is_some_and(|id| self.known(id));
                    let free = fs2::available_space(choice.path.parent().unwrap()).ok();
                    let summary = json!({"token":token,"path":choice.path,"op":choice.op,"free":free,"existing":snapshot["folder"].is_string(),"known":known});
                    (Reviewed::Folder(choice, snapshot), summary)
                };
                *pending = Some(Review {
                    token,
                    action,
                    created: Instant::now(),
                });
                Ok(summary)
            }
            Some("cancel") => {
                let mut pending = self.pending.lock().unwrap();
                if pending.as_ref().is_some_and(|r| input["token"] == r.token) {
                    *pending = None;
                }
                Ok(json!({}))
            }
            Some(action @ ("confirm" | "confirmForget")) => {
                let review = self
                    .pending
                    .lock()
                    .unwrap()
                    .take()
                    .context("Review your choice again.")?;
                ensure!(
                    input["approved"] == true
                        && input["token"] == review.token
                        && review.created.elapsed().as_secs() < 300,
                    "Review your choice again."
                );
                let (choice, reviewed) = match review.action {
                    Reviewed::Forget(stamp) => {
                        ensure!(
                            input
                                == json!({"action":"confirmForget","token":review.token,"approved":true}),
                            "Review the saved location again."
                        );
                        Record::forget(&self.state, stamp).map_err(|_| anyhow::anyhow!("The saved location changed or could not be removed. Check write access and review it again."))?;
                        return Ok(json!({"forgotten":true}));
                    }
                    Reviewed::Folder(choice, snapshot) => {
                        ensure!(action == "confirm", "Review your folder again.");
                        (choice, snapshot)
                    }
                };
                let path = &choice.path;
                path_check(path)?;
                let _parent = directory(path.parent().unwrap())?;
                ensure!(
                    self.inspect(&choice)? == reviewed,
                    "The folder changed. Review it again."
                );
                // Review is read-only. After consent, check the app's private
                // storage before creating a destination or publishing a catalog.
                if self.check_settings().is_err() {
                    anyhow::bail!(
                        "Vault could not save settings {}. Your selected library folder was left unchanged. Review the folder again to retry.",
                        if cfg!(windows) {
                            "beside the app. Check free space and write access in the app folder"
                                .into()
                        } else {
                            format!(
                                "in {}. Check free space and write access there",
                                self.state.display()
                            )
                        }
                    );
                }
                if reviewed["folder"].is_null() {
                    fs::create_dir(path)
                        .context("Could not create the folder. Choose a writable location.")?;
                }
                path_check(path)?;
                let root = directory(path)?;
                if let Some(old) = reviewed["folder"].as_str() {
                    ensure!(identity(&root)? == old, "The folder changed.");
                }
                if choice.op != "open" {
                    ensure!(
                        fs::read_dir(path)?.next().is_none(),
                        "Choose an empty folder."
                    );
                    Catalog::initialize(path)
                        .context("Could not save the catalog. Check the folder permissions.")?;
                }
                let snapshot = self.inspect(&Choice {
                    path: path.clone(),
                    op: "open".into(),
                })?;
                let id = snapshot["id"].as_str().context("Check the catalog.")?;
                ensure!(
                    choice.op != "open" || snapshot == reviewed,
                    "The Vault changed. Review it again."
                );
                let opened = self.attach(path, id, true, input["automatic"] == true);
                let s = if choice.op == "open" {
                    opened?
                } else {
                    opened.context("The catalog was saved. Keep the folder and choose Open a Vault to try again.")?
                };
                let _ = self.activate(s);
                Ok(json!({"restore":choice.op=="restore"}))
            }
            _ => anyhow::bail!("Unknown setup action"),
        }
    }
}

fn folders(raw: &str) -> Result<Value> {
    let path = Path::new(raw);
    #[cfg(windows)]
    if !crate::backup::drives()
        .iter()
        .any(|d| raw == format!("{d}:\\"))
    {
        path_check(path)?;
    }
    #[cfg(not(windows))]
    if raw != "/" {
        path_check(path)?;
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(path)?.take(2048).flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with(['.', '$'])
            || !entry.file_type().is_ok_and(|t| t.is_dir())
            || catalog::plain(&entry.path()).is_err()
        {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if !entry.metadata().is_ok_and(|m| m.file_attributes() & 6 == 0) {
                continue;
            }
        }
        names.push(name);
    }
    names.sort_by_key(|n| n.to_lowercase());
    Ok(json!({"folders":names,"parent":path.parent()}))
}

async fn command(State(session): State<Arc<Session>>, Json(input): Json<Value>) -> crate::Reply {
    crate::result(
        tokio::task::spawn_blocking(move || session.command(input))
            .await
            .unwrap_or_else(|e| Err(e.into())),
    )
}

pub fn welcome(session: Arc<Session>, force: bool) -> Result<Router> {
    use crate::content;
    if !force
        && let Ok(record) = Record::read(&session.state, false)
        && record.entry.automatic
        && session.available(&record.entry)
    {
        let entry = record.entry;
        let s = session.attach(&entry.path, &entry.id, false, true)?;
        return Ok(session.activate(s));
    }
    let token = key();
    let standalone = !session.state.join("vault.sqlite").try_exists()?;
    let setup_key = token.clone();
    let setup = Router::new()
        .route(
            "/",
            get(|| async {
                content(
                    include_str!("../frontend/welcome.html"),
                    "text/html; charset=utf-8",
                )
            }),
        )
        .route(
            "/welcome.css",
            get(|| async { content(include_str!("../frontend/welcome.css"), "text/css") }),
        )
        .route(
            "/welcome.js",
            get(|| async { content(include_str!("../frontend/welcome.js"), "text/javascript") }),
        )
        .route(
            "/session.js",
            get(|| async { content(include_str!("../frontend/session.js"), "text/javascript") }),
        )
        .route(
            "/session.css",
            get(|| async { content(include_str!("../frontend/session.css"), "text/css") }),
        )
        .route(
            "/mark.svg",
            get(|| async { content(include_str!("../frontend/mark.svg"), "image/svg+xml") }),
        )
        .route(
            "/api/setup",
            get(move |State(session): State<Arc<Session>>| async move {
                // Re-read after a forget or reload, never serve a cached private path.
                tokio::task::spawn_blocking(move || {
                    let _guard = session.closing.lock().unwrap();
                    Json(session.config(&setup_key, standalone))
                })
                .await
                .unwrap()
            })
            .post(command),
        )
        .layer(DefaultBodyLimit::max(4096))
        .layer(middleware::from_fn_with_state(
            (session.origin.clone(), token),
            crate::guard,
        ))
        .with_state(session.clone());
    // Keep WebView navigation restricted to the original origin, including
    // the first page reload. The application has a new POST token.
    Ok(Router::new().fallback(move |req: Request| {
        let routes = session.active.get().map_or(&setup, |(_, app)| app).clone();
        async move { routes.oneshot(req).await.unwrap() }
    }))
}
