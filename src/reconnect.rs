//! Reopen only the ready browser service for this Windows logon and profile.
//! A public HTTP asset cannot identify a process. Never probe a busy port.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    mem::size_of,
    net::Ipv4Addr,
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    process,
    time::Duration,
};
use tokio::{io::AsyncReadExt, net::windows::named_pipe::ServerOptions, task::JoinHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE, WAIT_TIMEOUT},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    },
    Networking::WinSock::AF_INET,
    Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics},
    Storage::FileSystem::SECURITY_ANONYMOUS,
    System::{
        Pipes::GetNamedPipeServerProcessId,
        Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_NATIVE,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
            WaitForSingleObject,
        },
    },
};

pub(super) struct Profile(String);

pub(super) struct Registration(JoinHandle<()>);

impl Drop for Registration {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Profile {
    pub(super) fn new(
        state: &Path,
        root: Option<&str>,
        preview: bool,
        setup: bool,
    ) -> Result<Self> {
        // Preserve explicit root versus automatic selection. No drive lookups,
        // profile writes, secrets or readable paths in the pipe name.
        let mut hash = Sha256::new();
        hash.update(env!("CARGO_PKG_VERSION"));
        hash.update([preview as u8, setup as u8, root.is_some() as u8]);
        for path in [Some(state), root.map(Path::new)].into_iter().flatten() {
            for unit in std::path::absolute(path)?
                .as_os_str()
                .encode_wide()
                .chain([0])
            {
                hash.update(unit.to_le_bytes());
            }
        }
        Ok(Self(hex::encode(hash.finalize())))
    }

    fn name(&self, port: u16, pid: u32) -> String {
        format!(r"\\.\pipe\OfflineVault-Reopen-{pid}-{port}-{}", self.0)
    }

    pub(super) fn register(&self, port: u16) -> Result<Registration> {
        let mut pipe = ServerOptions::new()
            .first_pipe_instance(true)
            .max_instances(1)
            .reject_remote_clients(true)
            .create(self.name(port, process::id()))?;
        Ok(Registration(tokio::spawn(async move {
            while pipe.connect().await.is_ok() {
                // No messages or commands. Keep the client connected while
                // Windows reports the server PID, then recycle on EOF.
                let mut byte = [0];
                let _ = tokio::time::timeout(Duration::from_secs(2), pipe.read(&mut byte)).await;
                if pipe.disconnect().is_err() {
                    break;
                }
            }
        })))
    }

    // Hold the checked process handle through the handoff. Windows cannot
    // reserve the browser's future connection, so check ownership again last.
    pub(super) fn verify(&self, port: u16) -> Result<OwnedHandle> {
        let pid = listener_pid(port)?;
        // SAFETY: only request query and wait access to a non-inheritable process handle.
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        ensure!(!raw.is_null());
        // SAFETY: OpenProcess transferred ownership. The pseudo-handle is borrowed.
        let peer = unsafe { OwnedHandle::from_raw_handle(raw) };
        let here = unsafe { GetCurrentProcess() };
        ensure!(image(raw)? == image(here)? && logon(raw)? == logon(here)?);

        // Opening a pipe must never grant impersonation to a different server.
        let client = OpenOptions::new()
            .read(true)
            .security_qos_flags(SECURITY_ANONYMOUS)
            .open(self.name(port, pid))?;
        let mut server = 0;
        // SAFETY: live pipe and writable output. Only the kernel supplies this PID.
        ensure!(unsafe { GetNamedPipeServerProcessId(client.as_raw_handle(), &mut server) } != 0);
        ensure!(server == pid && listener_pid(port)? == pid);
        ensure!(unsafe { WaitForSingleObject(raw, 0) } == WAIT_TIMEOUT);
        Ok(peer)
    }
}

fn image(process: HANDLE) -> Result<Vec<u16>> {
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: live process, buffer length in UTF-16 units. Native paths avoid
    // interpreting a peer-supplied drive letter or following a filesystem link.
    ensure!(
        unsafe {
            QueryFullProcessImageNameW(process, PROCESS_NAME_NATIVE, path.as_mut_ptr(), &mut length)
        } != 0
    );
    ensure!(length > 0 && length as usize <= path.len());
    path.truncate(length as usize);
    Ok(path)
}

fn logon(process: HANDLE) -> Result<(i32, u32)> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: live process, output is owned on success and closed by OwnedHandle.
    ensure!(unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } != 0);
    let _token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut stats = TOKEN_STATISTICS::default();
    let mut len = 0;
    let size = size_of::<TOKEN_STATISTICS>() as u32;
    // SAFETY: TokenStatistics has fixed size and the output lives across the call.
    ensure!(
        unsafe {
            GetTokenInformation(
                raw,
                TokenStatistics,
                (&raw mut stats).cast(),
                size,
                &mut len,
            )
        } != 0
    );
    ensure!(len == size);
    Ok((
        stats.AuthenticationId.HighPart,
        stats.AuthenticationId.LowPart,
    ))
}

fn listener_pid(port: u16) -> Result<u32> {
    // MIB_TCPTABLE_OWNER_PID is one DWORD followed by DWORD-aligned rows.
    // The table can grow between calls. Bound both retries and allocation.
    let mut table = vec![0u32; 1024];
    for _ in 0..4 {
        let mut bytes = (table.len() * 4) as u32;
        // SAFETY: aligned, initialized storage with the supplied byte capacity.
        let result = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut bytes,
                0,
                AF_INET.into(),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if result == ERROR_INSUFFICIENT_BUFFER {
            ensure!((4..=4 * 1024 * 1024).contains(&bytes));
            table.resize(bytes.div_ceil(4) as usize, 0);
            continue;
        }
        ensure!(result == 0);
        let count = table[0] as usize;
        ensure!(count <= (table.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>());
        // SAFETY: count is checked above. Each repr(C) row consists only of u32s.
        let rows = unsafe { std::slice::from_raw_parts(table[1..].as_ptr().cast(), count) };
        return unique_owner(rows, port);
    }
    anyhow::bail!("Listener table changed")
}

fn unique_owner(rows: &[MIB_TCPROW_OWNER_PID], port: u16) -> Result<u32> {
    let localhost = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
    let mut matches = rows.iter().filter(|row| {
        u16::from_be(row.dwLocalPort as u16) == port
            && (row.dwLocalAddr == localhost || row.dwLocalAddr == 0)
    });
    let Some(row) = matches.next() else {
        anyhow::bail!("No local listener")
    };
    ensure!(row.dwLocalAddr == localhost && row.dwOwningPid != 0 && matches.next().is_none());
    Ok(row.dwOwningPid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, process::Command};

    #[test]
    fn accepts_only_one_exact_loopback_listener() {
        let row = MIB_TCPROW_OWNER_PID {
            dwLocalAddr: u32::from_ne_bytes([127, 0, 0, 1]),
            dwLocalPort: 8747u16.to_be().into(),
            dwOwningPid: 42,
            ..Default::default()
        };
        let all = MIB_TCPROW_OWNER_PID {
            dwLocalAddr: 0,
            ..row
        };
        assert_eq!(unique_owner(&[row], 8747).unwrap(), 42);
        assert!(unique_owner(&[row], 8748).is_err());
        assert!(unique_owner(&[row, row], 8747).is_err());
        assert!(unique_owner(&[all], 8747).is_err());
        assert!(unique_owner(&[all, row], 8747).is_err());
        assert!(
            unique_owner(
                &[MIB_TCPROW_OWNER_PID {
                    dwOwningPid: 0,
                    ..row
                }],
                8747
            )
            .is_err()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn matching_process_and_profile_only() -> Result<()> {
        let state = Path::new("sample state");
        let profile = Profile::new(state, None, false, false)?;
        const CHILD: &str = "OFFLINE_VAULT_TEST_RECONNECT_PORT";
        if let Ok(port) = std::env::var(CHILD) {
            let port = port.parse()?;
            assert_ne!(listener_pid(port)?, process::id());
            profile.verify(port)?;
            return Ok(());
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        assert!(profile.verify(port).is_err());
        let ready = profile.register(port)?;
        for wrong in [
            Profile::new(Path::new("other"), None, false, false)?,
            Profile::new(state, None, true, false)?,
            Profile::new(state, None, false, true)?,
            Profile::new(state, Some(r"C:\sample"), false, false)?,
        ] {
            assert!(wrong.verify(port).is_err());
        }
        // Real Windows cross-process ownership checks without launching Explorer.
        for _ in 0..3 {
            let status = Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "reconnect::tests::matching_process_and_profile_only",
                    "--nocapture",
                ])
                .env(CHILD, port.to_string())
                .status()?;
            ensure!(status.success());
        }
        drop(ready);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(profile.verify(port).is_err());
        listener.set_nonblocking(true)?;
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        Ok(())
    }

    #[test]
    fn shell_uses_windows_folder() -> Result<()> {
        let cmd = crate::explorer()?;
        let path = Path::new(cmd.get_program());
        assert!(path.is_absolute() && path.is_file() && path.ends_with("explorer.exe"));
        Ok(())
    }
}
