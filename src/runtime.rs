use crate::{
    catalog::{self, Asset, Catalog},
    engine,
    store::Store,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Serialize, Default)]
pub struct Job {
    pub seq: i64,
    pub scoped: bool,
    pub deferred: Vec<String>,
    pub active: bool,
    pub ids: Vec<String>,
    pub message: String,
    pub phase: String,
    pub current: String,
    pub index: usize,
    pub count: usize,
    pub file: String,
    pub limit: u64,
    pub checked: u64,
    pub hashed: u64,
    pub hash_rate: u64,
    pub retry_at: u64,
    pub retry_number: u32,
    pub resumed: u64,
    pub flushed: u64,
    pub lanes: usize,
    pub reused: usize,
    pub smart: bool,
    pub saved_reads: u64,
    pub readers: Vec<ReadProgress>,
    pub error: bool,
    pub verify: bool,
    pub backup: bool,
    pub recovery: bool,
    pub restore_set: bool,
    pub local_copy: bool,
    pub copy_id: String,
    pub server: String,
    pub speed: u64,
}
#[derive(Clone, Serialize, Default)]
pub struct ReadProgress {
    pub file: String,
    pub done: u64,
    pub size: u64,
    pub rate: u64,
    pub offset: u64,
}
pub struct Vault {
    pub approval: Mutex<Option<crate::trust::Review>>,
    pub location_review: Mutex<Option<crate::locations::Review>>,
    pub restore_review: Mutex<Option<crate::backup::Review>>,
    pub backup_review: Mutex<Option<crate::backup::Review>>,
    pub github_permit: Mutex<Option<crate::github::plans::checks::Permit>>,
    pub lookup_permit: Mutex<Option<crate::finder::Permit>>,
    pub security_permit: Mutex<Option<crate::security::Permit>>,
    #[cfg(test)]
    pub fixture_port: Option<u16>,
    pub root: PathBuf,
    pub launcher: crate::launcher::Launcher,
    pub plan: Mutex<Option<crate::planner::Plan>>,
    pub meter: Mutex<crate::planner::Meter>,
    pub scheduled: AtomicBool,
    pub catalog: Catalog,
    pub db: Store,
    pub job: Mutex<Job>,
    pub online: AtomicU64,
    pub cap: AtomicU64,
    pub pause: AtomicBool,
    pub token: String,
    pub origin: String,
    pub exit: std::sync::Arc<tokio::sync::Notify>,
    pub preview: bool,
    pub temporary: bool,
    pub diagnosing: AtomicBool,
    pub throttle: Mutex<Instant>,
    pub gate: Mutex<()>,
    pub client: reqwest::Client,
    pub performance: Mutex<crate::performance::Performance>,
    pub epochs: AtomicU64,
    pub legacy: Mutex<(u64, Instant, u64)>,
}
pub type Shared = Arc<Vault>;
pub fn mode_name(n: u64) -> &'static str {
    match n {
        1 => "restricted",
        2 => "online",
        _ => "offline",
    }
}
pub fn mode_id(s: &str) -> u64 {
    match s {
        "online" => 2,
        "restricted" => 1,
        _ => 0,
    }
}
impl Vault {
    // The poll path is deliberately independent of the archive volume.
    // Only full status, audits and transfer preflight establish inventory.
    pub fn progress(&self) -> Result<Value> {
        let job = self.job.lock().unwrap().clone();
        let tuning = self.tuning();
        let cap = self.cap.load(SeqCst);
        Ok(json!({"job":job,"launcher":self.launcher.snapshot(),
            "mode":mode_name(self.online.load(SeqCst)),"cap":cap,
            "diagnosing":self.diagnosing.load(SeqCst),"planner":self.plan_view()?,
            "performance":tuning,"workers":tuning.checks,"lanes":tuning.lanes(cap)}))
    }
    pub fn status(&self) -> Result<Value> {
        Catalog::ensure_root(&self.root)?;
        let (mut stats, sum, rows) = catalog::inspect(&self.catalog, &self.root, &self.db.marks()?);
        let job = self.job.lock().unwrap().clone();
        let tuning = self.tuning();
        let active_saved = if job.active && !job.verify && job.phase == "Downloading" {
            rows.iter()
                .find(|r| {
                    r["id"] == job.current && r["path"] == job.file && r["state"] == "partial"
                })
                .and_then(|r| r["saved"].as_u64())
        } else {
            None
        };
        if job.active && !job.current.is_empty() {
            stats[&job.current]["speed"] = json!(job.speed);
        } else if sum.blocked {
            for (_, s) in stats
                .as_object_mut()
                .unwrap()
                .iter_mut()
                .filter(|(_, s)| s["busy"] == true)
            {
                let n = s["n"].as_u64().unwrap_or(0);
                let mut sample = self.legacy.lock().unwrap();
                let delta = sample.1.elapsed().as_secs_f64();
                if sample.0 == 0 || delta > 4.0 {
                    *sample = (
                        n,
                        Instant::now(),
                        if sample.0 > 0 {
                            (n.saturating_sub(sample.0) as f64 / delta) as u64
                        } else {
                            0
                        },
                    );
                }
                s["speed"] = json!(sample.2)
            }
        }
        Ok(
            json!({"stats":stats,"activeSaved":active_saved,"job":job,"launcher":self.launcher.snapshot(),"free":fs2::available_space(&self.root)?,"total":fs2::total_space(&self.root)?,
        "root":self.root,"reader":cfg!(has_zim),"summary":sum,"size":catalog::SIZE,"last":self.db.last()?,
        "mode":mode_name(self.online.load(SeqCst)),"cap":self.cap.load(SeqCst),"preview":self.preview,"temporary":self.temporary,"diagnosing":self.diagnosing.load(SeqCst),
        "observed":self.db.rate_history()?,"planner":self.plan_view()?,"workers":tuning.checks,"performance":tuning,"lanes":tuning.lanes(self.cap.load(SeqCst))}),
        )
    }
    pub fn settings(&self, mode: &str, limit: u64) -> Result<()> {
        let _g = self.gate.lock().unwrap();
        let id = mode_id(mode);
        ensure!(mode == mode_name(id) && limit <= 1_000_000_000);
        ensure!(!self.preview || id == 0, "Read-only preview is offline");
        if id != self.online.load(SeqCst) {
            self.epochs.fetch_add(1, SeqCst);
            if !self.job.lock().unwrap().verify {
                self.pause.store(true, SeqCst)
            }
        }
        if id == 0 {
            self.online.store(0, SeqCst);
            self.suspend_plan()?;
        } else if self.scheduled.load(SeqCst) && id != self.online.load(SeqCst) {
            self.suspend_plan()?;
        }
        self.db.put("mode", mode)?;
        self.db.put("cap", &limit.to_string())?;
        self.online.store(id, SeqCst);
        self.cap.store(limit, SeqCst);
        self.db
            .event(&format!("Network mode {mode}, cap {limit} bytes/s"));
        Ok(())
    }
    pub fn supplemental(self: &Arc<Self>, ids: &[String]) -> Result<Vec<catalog::Item>> {
        let mut other = crate::discover::queue(self)?;
        for id in ids {
            if let Some(raw) = id.strip_prefix("restore:") {
                let idx: usize = raw.parse()?;
                let (it, src) = self
                    .catalog
                    .items
                    .iter()
                    .flat_map(|it| it.files.iter().map(move |f| (it, f)))
                    .nth(idx)
                    .ok_or_else(|| anyhow::anyhow!("Unknown file"))?;
                ensure!(raw == idx.to_string(), "Invalid repair ID");
                let (original, partial) = src.paths(&self.root)?;
                let asset = crate::recovery::repair_asset(src);
                let (copy, _) = asset.paths(&self.root)?;
                ensure!(
                    original.try_exists()? || partial.try_exists()? || copy.is_file(),
                    "Use normal downloads for missing files"
                );
                let mut item = it.clone();
                item.id = id.clone();
                item.group = "recovery".into();
                item.bytes = src.size;
                item.files = vec![asset];
                other.push(item);
            }
        }
        Ok(other)
    }
    pub fn start(self: &Arc<Self>, ids: Vec<String>, verify: bool) -> Result<()> {
        let _g = self.gate.lock().unwrap();
        ensure!(
            verify || self.plan.lock().unwrap().is_none(),
            "Cancel the download schedule before starting a separate queue."
        );
        self.start_locked(ids, verify, false, false)
    }
    pub fn recover_interrupted(self: &Arc<Self>) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        let last = self.db.last()?;
        if self.preview || last["state"] != "running" {
            return Ok(());
        }
        let ids = serde_json::from_value(last["ids"].clone())?;
        match last["kind"].as_str() {
            Some("verify") => self.start_locked(ids, true, false, true),
            Some("fetch") => {
                ensure!(
                    self.plan.lock().unwrap().is_none(),
                    "A download schedule is active."
                );
                let grant: Value = serde_json::from_str(
                    &self.db.get("batch-scope")?.unwrap_or_else(|| "null".into()),
                )?;
                if grant["seq"] == last["seq"] {
                    return self.approved_batch_locked(
                        ids,
                        Some(
                            grant["hash"]
                                .as_str()
                                .context("Invalid recovery permission")?,
                        ),
                    );
                }
                self.start_locked(ids, false, false, false)
            }
            Some("schedule") => Ok(()), // The scheduler owns restart and window checks.
            _ => anyhow::bail!("Unknown job type. Review the queue manually."),
        }
    }
    pub fn resume_scan(self: &Arc<Self>, seq: i64, ids: Vec<String>) -> Result<()> {
        // Check the exact reviewed job while holding the same gate as starts,
        // schedule changes and pause. A stale tab cannot resume a different job.
        let _guard = self.gate.lock().unwrap();
        let last = self.db.last()?;
        ensure!(
            last["kind"] == "verify"
                && last["state"] == "paused"
                && last["seq"] == seq
                && last["ids"] == json!(ids),
            "The paused scan has changed. Review the latest job again."
        );
        self.start_locked(ids, true, false, true)
    }
    pub(crate) fn start_locked(
        self: &Arc<Self>,
        ids: Vec<String>,
        verify: bool,
        scheduled: bool,
        recovering: bool,
    ) -> Result<()> {
        let smart = verify && recovering && self.db.last()?["smart"] == true;
        self.launch_locked(ids, verify, scheduled, recovering, smart, None)
    }
    pub fn check_changes(self: &Arc<Self>, ids: Vec<String>) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        self.launch_locked(ids, true, false, false, true, None)
    }
    pub(crate) fn approved_batch_locked(
        self: &Arc<Self>,
        ids: Vec<String>,
        recovered: Option<&str>,
    ) -> Result<()> {
        let extra = crate::discover::queue(self)?;
        let scope = crate::locations::Registry::read(self)?
            .scope(&ids, crate::downloads::scope(&ids, &extra)?)?;
        ensure!(
            recovered.is_none_or(|h| h == scope),
            "The saved files changed. Review the batch again."
        );
        self.launch_locked(ids, false, false, recovered.is_some(), false, Some(scope))
    }
    fn launch_locked(
        self: &Arc<Self>,
        ids: Vec<String>,
        verify: bool,
        scheduled: bool,
        recovering: bool,
        smart: bool,
        scope: Option<String>,
    ) -> Result<()> {
        ensure!(
            !self.preview,
            "Read-only preview. Use the main application after the old transfer ends."
        );
        ensure!(
            !self.job.lock().unwrap().active,
            "Another job is already active"
        );
        ensure!(
            !self.diagnosing.load(SeqCst),
            "Wait for the local speed test to finish."
        );
        ensure!(
            verify || self.online.load(SeqCst) > 0,
            "Switch to restricted or online mode before downloading."
        );
        Catalog::ensure_root(&self.root)?;
        let mut seen = HashSet::new();
        ensure!(!ids.is_empty());
        let extra = self.supplemental(&ids)?;
        let layout = crate::downloads::Layout::read(self)?;
        let mut deferred = vec![];
        let lookup = |id: &str| {
            self.catalog.item(id).or_else(|_| {
                extra
                    .iter()
                    .find(|x| x.id == id)
                    .ok_or_else(|| anyhow::anyhow!("Unknown asset"))
            })
        };
        for id in &ids {
            lookup(id)?;
            ensure!(seen.insert(id), "Duplicate queue entry");
        }
        let (stats, sum, _) = catalog::inspect(&self.catalog, &self.root, &self.db.marks()?);
        ensure!(
            !sum.blocked,
            "Another downloader is using this archive. Wait for it to finish."
        );
        if !verify {
            ensure!(
                !self.at_limit()?,
                "Daily response limit reached. Wait for local midnight or change Network settings."
            );
            let inspections = ids
                .iter()
                .any(|id| id.starts_with("extra-"))
                .then(|| crate::addition_checks::Inspections::read(self))
                .transpose()?;
            let mut space = crate::locations::Space::default();
            for id in &ids {
                ensure!(
                    stats[id]["state"] != "conflict",
                    "Inspect the file conflict in {id} before downloading."
                );
                let it = lookup(id)?;
                if it.group == "extras" {
                    ensure!(
                        self.online.load(SeqCst) == 2 || scope.is_some(),
                        "Review these additions and authorize the selected files."
                    );
                }
                if it.group == "extras"
                    && (layout.held(id) || (recovering && layout.paused.contains(id)))
                {
                    ensure!(
                        recovering,
                        "A selected item was set aside. Restore it to the queue first."
                    );
                    deferred.push(id.clone());
                    continue;
                }
                let already = if it.group == "extras" {
                    crate::locations::root(self, id)?;
                    let (state, bytes) =
                        crate::discover::extra_status(self, it, &self.db.marks()?)?;
                    ensure!(
                        state != "conflict",
                        "An existing addition is damaged or conflicted. Existing files were kept."
                    );
                    ensure!(
                        state != "legacy split part",
                        "Open the model repository and choose the complete split set."
                    );
                    // Also enforce source holds on crash recovery, which has no new UI approval.
                    ensure!(
                        inspections
                            .as_ref()
                            .context("Missing source checks")?
                            .check(self, it, state)?["level"]
                            != "warning",
                        "Source conflict. Review the saved addition before resuming."
                    );
                    bytes
                } else if it.group == "recovery" {
                    let (d, t) = it.files[0].paths(&self.root)?;
                    std::fs::metadata(if d.exists() { d } else { t })
                        .map(|m| m.len())
                        .unwrap_or(0)
                } else {
                    for f in &it.files {
                        if !f.paths(&self.root)?.0.try_exists()? {
                            ensure!(
                                !crate::provenance::asset_hold(&self.db, f)?,
                                "A saved publisher or release conflict blocks {id}. Review its source."
                            );
                            ensure!(
                                !crate::recovery::has_stage(self, f)?,
                                "A local restore is incomplete. Open Recovery before downloading {}",
                                f.path
                            );
                        }
                    }
                    stats[id]["n"].as_u64().unwrap_or(0)
                };
                space.add(
                    &crate::locations::root(self, id)?,
                    it.bytes.saturating_sub(already),
                )?;
            }
            ensure!(
                space.enough(),
                "Keep at least 5 GB free on each selected drive."
            );
        }
        self.pause.store(false, SeqCst);
        let kind = if smart {
            "changes"
        } else if verify {
            "verify"
        } else if scheduled {
            "schedule"
        } else {
            "fetch"
        };
        let seq = if let Some(hash) = scope.as_deref() {
            self.db.begin_download(kind, &ids, recovering, Some(hash))?
        } else {
            self.db.begin(kind, &ids, recovering)?
        };
        let scoped = scope.is_some();
        self.scheduled.store(scheduled, SeqCst);
        self.db
            .event(&format!("Started {kind} for {} selections", ids.len()));
        *self.job.lock().unwrap() = Job {
            active: true,
            scoped,
            deferred,
            phase: "Preparing".into(),
            seq,
            verify,
            smart,
            ids: ids.clone(),
            ..Default::default()
        };
        let s = self.clone();
        let handle = tokio::runtime::Handle::current();
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                engine::run(&s, ids, verify, &handle)
            }))
            .unwrap_or_else(|_| {
                Err(anyhow::anyhow!(
                    "Worker stopped unexpectedly. Files preserved."
                ))
            });
            // Cancelled ones are gone. Only paused and later ones still wait.
            let layout = crate::downloads::Layout::read(&s).unwrap_or_default();
            let waiting = |id: &&String| !layout.hidden.contains(id);
            let held = s
                .job
                .lock()
                .unwrap()
                .deferred
                .iter()
                .filter(waiting)
                .count();
            let (status, msg) = match result {
                Ok(n) if held>0 => ("paused", format!("{n} files verified. {held} set aside. See Paused or Later in Downloads.")),
                Ok(n) => (
                    "complete",
                    if verify {
                        let reused = s.job.lock().unwrap().reused;
                        if reused > 0 {
                            format!(
                                "{n} files passed. Reused {reused} earlier checks without rereading those files."
                            )
                        } else {
                            format!("{n} files passed full verification.")
                        }
                    } else {
                        format!("{n} new files verified. Existing files were kept.")
                    },
                ),
                Err(_) if verify && s.pause.load(SeqCst) => (
                    "paused",
                    "Scan paused. Review the last scan to resume completed checks and eligible large files.".into(),
                ),
                Err(_) if !verify && s.at_limit().unwrap_or(false) => (
                    "paused","Daily response limit reached. Saved data and the queue are preserved.".into()
                ),
                Err(_) if s.pause.load(SeqCst) => (
                    "paused",
                    "Paused. Saved data and the queue are preserved.".to_owned(),
                ),
                Err(e) => ("error", format!("{e:#}").chars().take(400).collect()),
            };
            let _guard = s.gate.lock().unwrap();
            let planner_ok = s.finish_schedule(status).is_ok();
            let mut persisted = s.db.end(seq, status).is_ok() && planner_ok;
            // A deliberate switch to Offline always wins.
            if scoped && s.online.load(SeqCst) == 2 {
                s.epochs.fetch_add(1, SeqCst);
                s.online.store(1, SeqCst);
                persisted &= s.db.put("mode", "restricted").is_ok();
            }
            s.db.event(&msg);
            let mut j = s.job.lock().unwrap();
            j.message = if persisted {
                msg
            } else {
                "Could not store final queue state. Inspect this drive.".into()
            };
            j.active = false;
            j.error = status == "error" || !persisted;
            j.current.clear();
            j.phase.clear();
            j.server.clear();
            drop(j);
            if status != "paused" || !persisted {
                crate::window_host::finished(&s, seq, verify, status == "error" || !persisted);
            }
        });
        Ok(())
    }
}
pub struct Progress<'a> {
    pub app: &'a Shared,
    pub asset: &'a Asset,
    pub item_id: String,
    start: Instant,
    offset: u64,
    stage: String,
}
impl<'a> Progress<'a> {
    pub fn new(app: &'a Shared, id: &str, f: &'a Asset, i: usize, count: usize) -> Self {
        let mut j = app.job.lock().unwrap();
        j.index = i;
        j.phase = "Preparing".into();
        j.count = count;
        j.file = f.path.clone();
        j.current = id.into();
        j.server.clear();
        j.limit = f.size;
        j.speed = 0;
        j.checked = 0;
        j.hashed = 0;
        j.hash_rate = 0;
        j.resumed = 0;
        j.retry_at = 0;
        j.retry_number = 0;
        j.flushed = 0;
        j.lanes = 0;
        Self {
            app,
            asset: f,
            item_id: id.into(),
            start: Instant::now(),
            offset: 0,
            stage: String::new(),
        }
    }
    pub fn update(&mut self, stage: &str, n: u64) -> Result<()> {
        ensure!(!self.app.pause.load(SeqCst), "Paused");
        if matches!(stage, "Retrying" | "Switching mirrors") {
            let seq = self.app.job.lock().unwrap().seq;
            self.app.db.retry(seq, &self.asset.path)?;
        }
        let mut j = self.app.job.lock().unwrap();
        crate::downloads::check_item(&j)?;
        if self.stage != stage {
            self.stage = stage.into();
            self.offset = n;
            self.start = Instant::now();
            j.phase = stage.into();
            if stage != "Retrying" {
                j.retry_at = 0;
                j.retry_number = 0;
            }
            j.speed = 0;
        }
        let elapsed = self.start.elapsed();
        if elapsed > Duration::from_millis(250) {
            j.speed = (n.saturating_sub(self.offset) as f64 / elapsed.as_secs_f64()) as u64;
        }
        if elapsed > Duration::from_secs(16) {
            self.offset = n;
            self.start = Instant::now()
        }
        j.checked = n;
        if stage == "Verifying" {
            j.hashed = n;
            j.hash_rate = j.speed;
        }
        Ok(())
    }
}
