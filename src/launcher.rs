//! One manually reviewed, in-memory llama.cpp session. No launch command,
//! filesystem path, port, model URL or extra argument comes from the client.
use crate::{
    bundle,
    catalog::{Asset, Catalog},
    engine,
    runtime::Shared,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
mod key_pipe;
#[cfg(not(windows))]
mod private_child;

#[derive(Clone)]
pub struct Target {
    pub port: u16,
    pub key: String,
    pub alias: String,
}
struct Plan {
    id: String,
    backend: String,
    token: String,
    created: Instant,
}
#[derive(Default)]
struct State {
    review: Option<Plan>,
    view: Value,
    target: Option<Target>,
    stop: bool,
    closed: bool,
}
#[derive(Default)]
pub struct Launcher(Mutex<State>);

impl Launcher {
    pub fn snapshot(&self) -> Value {
        self.0.lock().unwrap().view.clone()
    }
    pub fn close(&self) {
        let mut st = self.0.lock().unwrap();
        st.closed = true;
        st.stop = true;
        st.review = None;
    }
    pub fn target(&self, alias: &str) -> Result<Target> {
        self.for_role(alias, false)
    }
    pub fn embeddings(&self, alias: &str) -> Result<Target> {
        self.for_role(alias, true)
    }
    fn for_role(&self, alias: &str, embed: bool) -> Result<Target> {
        let st = self.0.lock().unwrap();
        ensure!(
            (st.view["id"] == "embed") == embed,
            "This model cannot perform the selected task."
        );
        ensure!(
            !st.stop && st.view["phase"] == "ready",
            "No Vault model is running."
        );
        st.target
            .as_ref()
            .filter(|t| t.alias == alias)
            .cloned()
            .context("Model session changed. Review your request again.")
    }
    fn progress(&self, phase: &str, n: u64) -> Result<()> {
        let mut st = self.0.lock().unwrap();
        ensure!(!st.stop, "Launch cancelled.");
        st.view["phase"] = json!(phase);
        st.view["checked"] = json!(n);
        Ok(())
    }
}
pub const MODELS: &[&str] = &[
    "tiny", "q4b", "q9b", "q38", "gem26", "oss20", "coder", "q8b", "llama3b",
];
fn assets<'a>(catalog: &'a Catalog, p: &Plan) -> Result<(&'a Asset, &'a Asset)> {
    ensure!(
        p.id == "embed" || MODELS.contains(&p.id.as_str()),
        "Choose a supported text model from the original collection."
    );
    let mut weights = catalog
        .item(&p.id)?
        .files
        .iter()
        .filter(|f| f.path.ends_with(".gguf") && !crate::releases::projection(&f.path));
    let model = weights.next().context("Missing model")?;
    ensure!(weights.next().is_none() && model.method == "sha256");
    ensure!(
        matches!(p.backend.as_str(), "cpu" | "vulkan"),
        "Unknown runtime."
    );
    let (item, leaf) = match (cfg!(windows), p.backend.as_str()) {
        (true, name) => ("llama-win", format!("win-{name}-x64.zip")),
        (false, "cpu") => ("ubuntu", "ubuntu-x64.tar.gz".into()),
        (false, name) => ("ubuntu", format!("ubuntu-{name}-x64.tar.gz")),
    };
    let leaf = format!("llama-b13368-bin-{leaf}");
    let zip = catalog
        .item(item)?
        .files
        .iter()
        .find(|f| f.filename() == leaf)
        .context("Missing runtime")?;
    Ok((model, zip))
}
fn plan(s: &Shared, v: &Value) -> Result<Plan> {
    let p = Plan {
        id: v["id"].as_str().unwrap_or_default().into(),
        backend: v["backend"].as_str().unwrap_or_default().into(),
        token: hex::encode(rand::random::<[u8; 16]>()),
        created: Instant::now(),
    };
    let (model, zip) = assets(&s.catalog, &p)?;
    Catalog::ensure_root(&s.root)?;
    for f in [model, zip] {
        bundle::locked(&s.root, f)
            .context("Both the model and runtime must be complete on this drive.")?;
    }
    Ok(p)
}
pub fn command(s: &Shared, v: &Value) -> Result<Value> {
    let _gate = s.gate.lock().unwrap();
    let mut st = s.launcher.0.lock().unwrap();
    ensure!(!st.closed, "Vault is shutting down.");
    if v["action"] == "stopModel" {
        ensure!(
            !s.preview && st.view["active"] == true && v["session"] == st.view["session"],
            "The active session has changed."
        );
        st.stop = true;
        st.view["phase"] = json!("stopping");
        return Ok(st.view.clone());
    }
    ensure!(
        st.view["active"] != true,
        "Stop the current Vault model first."
    );
    if v["action"] == "reviewModel" {
        let p = plan(s, v)?;
        let (model, zip) = assets(&s.catalog, &p)?;
        let result = json!({"id":p.id,"name":s.catalog.item(&p.id)?.name,"backend":p.backend,"model":model,"runtime":zip,"token":if s.preview{None}else{Some(&p.token)}});
        if !s.preview {
            st.review = Some(p);
        }
        return Ok(result);
    }
    ensure!(
        v["action"] == "startModel" && v["consent"] == true && !s.preview,
        "Start only after reviewing the model and executable in the regular app."
    );
    ensure!(
        cfg!(target_arch = "x86_64"),
        "The catalog runtime requires an x64 PC."
    );
    ensure!(
        !s.job.lock().unwrap().active && !s.diagnosing.load(std::sync::atomic::Ordering::SeqCst),
        "Wait for the current drive task to finish."
    );
    let p = st.review.as_ref().context("Review a model first.")?;
    ensure!(
        v["token"] == p.token
            && v["id"] == p.id
            && v["backend"] == p.backend
            && p.created.elapsed() < Duration::from_secs(300),
        "Review expired or selection changed. Review the model again."
    );
    let (model, _) = assets(&s.catalog, p)?;
    let size = model.size;
    let p = st.review.take().unwrap();
    let session = format!("vault-{}", hex::encode(rand::random::<[u8; 12]>()));
    st.stop = false;
    st.view = json!({"session":session,"id":p.id,"backend":p.backend,"name":s.catalog.item(&p.id)?.name,
        "phase":"runtime","active":true,"size":size,"checked":0});
    let shared = s.clone();
    let handle = tokio::runtime::Handle::current();
    thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(&shared, &p, &session, &handle)
        }))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("Model worker stopped unexpectedly.")));
        let mut st = shared.launcher.0.lock().unwrap();
        st.target = None;
        let problem = r
            .err()
            .filter(|_| !st.stop)
            .map(|e| e.to_string().chars().take(280).collect::<String>());
        st.view = json!({"active":false,"phase":if problem.is_some(){"error"}else{"idle"},"message":problem});
    });
    Ok(st.view.clone())
}

// Keep an OS handle to this exact child. No process-name or PID lookup.
struct OwnedServer {
    child: Child,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}
impl Drop for OwnedServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        #[cfg(windows)]
        drop(self.job.take());
        let _ = self.child.wait();
    }
}
impl OwnedServer {
    #[cfg(windows)]
    fn attach(&mut self) -> Result<()> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: create and own one anonymous job. The information buffer
        // lives through the call and both handles remain alive while assigned.
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            ensure!(!raw.is_null(), "Could not create Windows process group.");
            let job = OwnedHandle::from_raw_handle(raw);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            ensure!(
                SetInformationJobObject(
                    raw,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    std::mem::size_of_val(&info) as u32
                ) != 0
                    && AssignProcessToJobObject(raw, self.child.as_raw_handle()) != 0,
                "Windows could not bind the model lifetime to Vault. Launch cancelled."
            );
            self.job = Some(job);
        }
        Ok(())
    }
}

fn run(s: &Shared, p: &Plan, session: &str, h: &tokio::runtime::Handle) -> Result<()> {
    let (model, zip) = assets(&s.catalog, p)?;
    crate::security::allow_use(s, model)?;
    crate::security::allow_use(s, zip)?;
    Catalog::ensure_root(&s.root)?;
    let (_, totals, _) = crate::catalog::inspect(&s.catalog, &s.root, &Default::default());
    ensure!(!totals.blocked, "Another writer is using the archive.");
    let dir = tempfile::Builder::new().prefix("vault-llama-").tempdir()?;
    let _locks = bundle::stage(&s.root, zip, dir.path())?;
    let (path, mut fp) = bundle::locked(&s.root, model)?;
    ensure!(
        engine::checksum(&mut fp, model, |n| s.launcher.progress("checking", n))?,
        "Model SHA-256 mismatch. Nothing started."
    );
    s.launcher.progress("loading", model.size)?;
    // Never fall back to a key on the disk.
    #[cfg(windows)]
    let pipe =
        key_pipe::KeyPipe::new().context("Could not prepare the private model connection.")?;
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))?
        .local_addr()?
        .port();
    let target = Target {
        port,
        key: hex::encode(rand::random::<[u8; 32]>()),
        alias: session.to_owned(),
    };
    let exe = dir.path().join(bundle::SERVER);
    let mut cmd = Command::new(exe);
    cmd.current_dir(dir.path()).env_clear();
    let keep: &[&str] = if cfg!(windows) {
        &[
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "USERPROFILE",
            "APPDATA",
            "ProgramData",
            "NUMBER_OF_PROCESSORS",
            "PROCESSOR_ARCHITECTURE",
        ]
    } else {
        &[
            "HOME",
            "LANG",
            "TMPDIR",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ]
    };
    for key in keep {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    if let Some(root) = std::env::var_os("SystemRoot") {
        cmd.env("PATH", std::path::PathBuf::from(root).join("System32"));
    }
    #[cfg(not(windows))]
    cmd.env("PATH", "/usr/bin:/bin")
        .env("LD_LIBRARY_PATH", dir.path());
    cmd.args([
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--offline",
        "--no-webui",
        "--no-mmproj-auto",
        "--parallel",
        "1",
        "--ctx-size",
        "8192",
        "--alias",
        session,
    ]);
    #[cfg(windows)]
    cmd.arg("--api-key-file")
        .arg(pipe.name())
        .stdin(Stdio::null());
    #[cfg(not(windows))]
    private_child::prepare(&mut cmd, &target.key)
        .context("Could not prepare the private model connection.")?;
    cmd.arg("--model")
        .arg(&path)
        .stderr(Stdio::null())
        .stdout(if p.backend == "vulkan" {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    if p.id == "embed" {
        cmd.args([
            "--embedding",
            "--pooling",
            "last",
            "--ubatch-size",
            "2048",
            "--batch-size",
            "8192",
        ]);
    }
    if p.backend == "cpu" {
        cmd.args(["--gpu-layers", "0"]);
    } else {
        // The pinned runtime emits layer and buffer details at level 4.
        cmd.args(["--log-jsonl", "--verbosity", "4"]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let start = Instant::now();
    let mut server = {
        let state = s.launcher.0.lock().unwrap();
        ensure!(!state.stop, "Launch cancelled.");
        OwnedServer {
            child: cmd
                .spawn()
                .context("Could not start the verified runtime.")?,
            #[cfg(windows)]
            job: None,
        }
    };
    #[cfg(windows)]
    server.attach()?;
    let startup = server
        .child
        .stdout
        .take()
        .map(crate::placement::Startup::watch)
        .transpose()?;
    #[cfg(windows)]
    pipe.deliver(&mut server.child, &target.key, || {
        s.launcher.0.lock().unwrap().stop
    })
    .context("The model could not receive its private session key. Launch cancelled.")?;
    loop {
        if s.launcher.0.lock().unwrap().stop {
            return Ok(());
        }
        if let Some(code) = server.child.try_wait()? {
            bail!("Model server exited ({code}). Check available memory or try CPU mode.")
        }
        ensure!(
            start.elapsed() < Duration::from_secs(240),
            "Model startup timed out."
        );
        if h.block_on(crate::answer::managed_ready(&target)) {
            let mut st = s.launcher.0.lock().unwrap();
            if st.stop {
                return Ok(());
            }
            st.target = Some(target);
            st.view["phase"] = json!("ready");
            st.view["loadMs"] = json!(start.elapsed().as_millis());
            if let Some(r) = &startup {
                st.view["placement"] = r.finish();
            }
            break;
        }
        thread::sleep(Duration::from_millis(350));
    }
    while !s.launcher.0.lock().unwrap().stop {
        ensure!(
            server.child.try_wait()?.is_none(),
            "Vault model server closed."
        );
        thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

#[test]
fn pinned_model_and_runtime_selection() -> Result<()> {
    let c = Catalog::open()?;
    let mut p = Plan {
        id: "tiny".into(),
        backend: "cpu".into(),
        token: String::new(),
        created: Instant::now(),
    };
    let (weights, cpu) = assets(&c, &p)?;
    assert_eq!(weights.size, 811843840);
    assert!(cpu.path.ends_with(if cfg!(windows) {
        "-win-cpu-x64.zip"
    } else {
        "-ubuntu-x64.tar.gz"
    }));
    p.backend = "vulkan".into();
    assert!(assets(&c, &p)?.1.path.ends_with(if cfg!(windows) {
        "-win-vulkan-x64.zip"
    } else {
        "-ubuntu-vulkan-x64.tar.gz"
    }));
    p.backend = "custom".into();
    assert!(assets(&c, &p).is_err());
    p.backend = "cpu".into();
    p.id = "embed".into();
    assert_eq!(assets(&c, &p)?.0.size, 639150592);
    assert!(!MODELS.contains(&"embed"));
    for id in ["wiki", "ocr", "../tiny", "extra-test"] {
        p.id = id.into();
        assert!(assets(&c, &p).is_err());
    }
    Ok(())
}
