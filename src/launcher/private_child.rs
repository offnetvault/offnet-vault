//! Linux. The key waits in a pipe that becomes the standard input of the server.
//! It never has a name, a place on the disk or a spot in the list of arguments.
use rustix::process::{Signal, getppid, set_parent_process_death_signal};
use std::{
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
};

/// Call this from the thread that stays with the server until it stops.
pub(super) fn prepare(cmd: &mut Command, key: &str) -> io::Result<()> {
    let (read, mut write) = io::pipe()?;
    // One line fits into the pipe. The server reads it to the end.
    writeln!(write, "{key}")?;
    cmd.arg("--api-key-file").arg("/proc/self/fd/0").stdin(read);
    let vault = rustix::process::getpid();
    // SAFETY: two system calls in the new process, before the server starts.
    // If Vault stops for any reason, the system stops the server too.
    unsafe {
        cmd.pre_exec(move || {
            set_parent_process_death_signal(Some(Signal::KILL))?;
            if getppid() != Some(vault) {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            Ok(())
        });
    }
    Ok(())
}

#[test]
fn key_arrives_once_without_showing_in_arguments() -> io::Result<()> {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "cat \"$1\" && echo end && cat", "test"]);
    let key = "ab".repeat(32);
    prepare(&mut cmd, &key)?;
    // The script gets the option as its first word and the path as the second.
    cmd.get_args()
        .for_each(|a| assert!(!a.to_string_lossy().contains(&key)));
    let mut plain = Command::new("/bin/sh");
    plain.args(["-c", "cat \"$2\" && echo end && cat", "test"]);
    prepare(&mut plain, &key)?;
    let out = plain.output()?;
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("{key}\nend\n")
    );
    Ok(())
}
#[test]
fn server_stops_with_its_owner() -> io::Result<()> {
    use std::os::unix::process::ExitStatusExt;
    let mut child = std::thread::spawn(|| {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("60");
        let vault = rustix::process::getpid();
        // SAFETY: as above.
        unsafe {
            cmd.pre_exec(move || {
                set_parent_process_death_signal(Some(Signal::KILL))?;
                (getppid() == Some(vault))
                    .then_some(())
                    .ok_or(io::ErrorKind::BrokenPipe.into())
            });
        }
        cmd.spawn()
    })
    .join()
    .unwrap()?;
    assert_eq!(child.wait()?.signal(), Some(9));
    Ok(())
}
