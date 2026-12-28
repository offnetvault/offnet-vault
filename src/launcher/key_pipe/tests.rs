use super::{Duration, KeyPipe, Result};
use crate::launcher::OwnedServer;
use std::{
    fs::{self, File},
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn reader(dir: &Path) -> Result<PathBuf> {
    let mut compiler = cc::windows_registry::find("x86_64-pc-windows-msvc", "cl.exe")
        .expect("Install the Windows build tools for the native reader fixture");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/key_reader.cpp");
    let result = compiler
        .current_dir(dir)
        .args(["/nologo", "/std:c++17", "/EHsc", "/MD", "/Fereader.exe"])
        .arg(source)
        .output()?;
    assert!(result.status.success(), "fixture build: {result:?}");
    Ok(dir.join("reader.exe"))
}

fn start(exe: &Path, pipe: Option<&KeyPipe>) -> Result<OwnedServer> {
    let mut cmd = Command::new(exe);
    match pipe {
        Some(p) => cmd.args(["--api-key-file", p.name()]),
        None => cmd.arg("--wait"),
    };
    let child = cmd
        .creation_flags(0x08000000)
        .current_dir(exe.parent().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut server = OwnedServer { child, job: None };
    server.attach()?;
    Ok(server)
}

#[test]
fn session_reader_and_failed_starts() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let exe = reader(dir)?;
    // A stale, unrelated file with the former name must never be touched.
    let other = dir.join("session.key");
    fs::write(&other, b"leave this alone")?;
    let key = "a".repeat(64);
    for _ in 0..3 {
        let pipe = KeyPipe::new()?;
        let name = pipe.name().to_owned();
        let mut server = start(&exe, Some(&pipe))?;
        pipe.deliver(&mut server.child, &key, || false)?;
        let start = std::time::Instant::now();
        while server.child.try_wait()?.is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "reader did not receive EOF"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = server.child.wait()?;
        assert!(status.success(), "{status}");
        assert!(File::open(name).is_err());
    }
    let pipe = KeyPipe::new()?;
    let name = pipe.name().to_owned();
    assert!(start(&dir.join("missing.exe"), Some(&pipe)).is_err());
    drop(pipe);
    assert!(File::open(name).is_err());
    let mut server = start(&exe, None)?;
    let pipe = KeyPipe::new()?;
    let name = pipe.name().to_owned();
    assert!(pipe.deliver(&mut server.child, &key, || true).is_err());
    assert!(File::open(name).is_err());
    let pipe = KeyPipe::new()?;
    assert!(
        pipe.send(
            &mut server.child,
            &key,
            || false,
            Duration::from_millis(100)
        )
        .is_err()
    );
    server.child.kill()?;
    server.child.wait()?;
    let pipe = KeyPipe::new()?;
    assert!(pipe.deliver(&mut server.child, &key, || false).is_err());
    assert_eq!(fs::read(other)?, b"leave this alone");
    Ok(())
}

#[test]
fn wrong_reader_receives_nothing() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let exe = reader(temp.path())?;
    let mut server = start(&exe, None)?;
    let pipe = KeyPipe::new()?;
    let name = pipe.name().to_owned();
    let mut other = File::open(&name)?;
    assert!(
        pipe.deliver(&mut server.child, &"a".repeat(64), || false)
            .is_err()
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = other.read_to_end(&mut bytes);
        drop(other);
        let _ = tx.send(bytes.len());
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(4))?, 0);
    assert!(File::open(name).is_err());
    Ok(())
}

// Run only our own test executable. Two generations share stdout so the
// supervising test can observe both processes exit after killing the worker.
#[test]
fn forced_worker_exit_releases_pipe_and_child() -> Result<()> {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::mpsc::{self, RecvTimeoutError};
    const ROLE: &str = "OV_TEST_PIPE_ROLE";
    let spawn = |role: &str| -> Result<Command> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args([
            "--exact",
            "launcher::key_pipe::tests::forced_worker_exit_releases_pipe_and_child",
            "--nocapture",
        ])
        .creation_flags(0x08000000)
        .env(ROLE, role)
        .stdin(Stdio::null());
        Ok(cmd)
    };
    match std::env::var(ROLE).as_deref() {
        Ok("stand-in") => {
            println!("STAND_IN_ALIVE");
            std::io::stdout().flush()?;
            std::thread::sleep(Duration::from_secs(15));
            return Ok(());
        }
        Ok("worker") => {
            let pipe = KeyPipe::new()?;
            let mut server = OwnedServer {
                child: spawn("stand-in")?.spawn()?,
                job: None,
            };
            server.attach()?;
            println!("PIPE_READY {}", pipe.name());
            std::io::stdout().flush()?;
            std::thread::sleep(Duration::from_secs(15));
            return Ok(());
        }
        _ => {}
    }
    let dir = tempfile::tempdir()?;
    let mut worker = OwnedServer {
        child: spawn("worker")?
            .current_dir(dir.path())
            .stdout(Stdio::piped())
            .spawn()?,
        job: None,
    };
    let out = worker.child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut name = None;
    let mut alive = false;
    while name.is_none() || !alive {
        let line = rx.recv_timeout(Duration::from_secs(5))?;
        alive |= line.contains("STAND_IN_ALIVE");
        if let Some((_, pipe)) = line.split_once("PIPE_READY ") {
            name = Some(pipe.to_owned());
        }
    }
    worker.child.kill()?;
    worker.child.wait()?;
    // The waiting stand-in would keep stdout open for 15 seconds without
    // Windows job cleanup. Require prompt EOF even though Rust Drop never ran.
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(4)),
        Err(RecvTimeoutError::Disconnected)
    );
    assert!(File::open(name.unwrap()).is_err());
    assert_eq!(dir.path().read_dir()?.count(), 0);
    Ok(())
}
