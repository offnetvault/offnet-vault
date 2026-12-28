//! A private Windows pipe gives the server a single line and EOF through
//! --api-key-file. Only the random pipe name is visible in its arguments.
use anyhow::{Result, ensure};
use std::{
    fs::File,
    io::{self, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    process::Child,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND},
    System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_NOWAIT,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    },
};

pub(super) struct KeyPipe {
    name: String,
    server: File,
}

impl KeyPipe {
    pub(super) fn new() -> Result<Self> {
        let nonce = hex::encode(rand::random::<[u8; 24]>());
        let name = format!(r"\\.\pipe\OfflineVault-{nonce}");
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        // SAFETY: wide is nul terminated. No inheritable handle or asynchronous
        // I/O. The worker owns the only writer until it returns, even on error.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_NOWAIT | PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                0,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error().into());
        }
        // SAFETY: transfer sole ownership of the newly created handle.
        let server = unsafe { File::from_raw_handle(handle) };
        Ok(Self { name, server })
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    // Only called after job attachment. The model worker is a dedicated
    // thread. Polling keeps Stop responsive without a pending I/O operation.
    pub(super) fn deliver(
        self,
        child: &mut Child,
        key: &str,
        stopped: impl Fn() -> bool,
    ) -> Result<()> {
        self.send(child, key, stopped, Duration::from_secs(30))
    }

    fn send(
        mut self,
        child: &mut Child,
        key: &str,
        stopped: impl Fn() -> bool,
        limit: Duration,
    ) -> Result<()> {
        let start = Instant::now();
        let handle = self.server.as_raw_handle();
        loop {
            ensure!(!stopped() && child.try_wait()?.is_none() && start.elapsed() < limit);
            // SAFETY: the server is alive and was created without OVERLAPPED.
            // A nonzero initial result in NOWAIT mode can just mean listening.
            if unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) } == 0 {
                let err = io::Error::last_os_error();
                match err.raw_os_error().map(|n| n as u32) {
                    Some(ERROR_PIPE_CONNECTED) => break,
                    Some(ERROR_PIPE_LISTENING) => {}
                    _ => return Err(err.into()),
                }
            }
            thread::sleep(Duration::from_millis(25));
        }
        let mut peer = 0;
        // SAFETY: the connected server owns this handle throughout the call
        // and the output is a live, writable process ID.
        let ok = unsafe { GetNamedPipeClientProcessId(handle, &mut peer) };
        ensure!(ok != 0 && peer == child.id() && child.try_wait()?.is_none() && !stopped());
        let mut line = [b'\n'; 65];
        line[..64].copy_from_slice(key.as_bytes());
        ensure!(self.server.write(&line)? == line.len());
        // Closing the only writer here lets a line reader finish at EOF.
        Ok(())
    }
}

#[cfg(all(test, target_env = "msvc"))]
mod tests;
