//! Setup owns one small location record. Never follow the library path to forget it.
use super::{Recent, catalog, identity};
use anyhow::{Result, ensure};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    time::SystemTime,
};

#[derive(PartialEq)]
pub(super) struct Stamp {
    folder: String,
    file: String,
    modified: SystemTime,
    hash: blake3::Hash,
}

pub(super) struct Record {
    pub entry: Recent,
    pub stamp: Stamp,
    file: File,
}

impl Record {
    pub fn read(state: &Path, deleting: bool) -> Result<Self> {
        let state = std::path::absolute(state)?;
        // Reject redirected ancestors. Keep the state folder pinned while opening
        // the fixed leaf. The saved library might no longer be connected.
        #[cfg(windows)]
        let mut parents = Vec::new();
        for p in state.ancestors().collect::<Vec<_>>().into_iter().rev() {
            catalog::plain(p)?;
            #[cfg(windows)]
            if deleting {
                use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
                use windows_sys::Win32::Storage::FileSystem::{
                    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
                    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
                };
                let handle = fs::OpenOptions::new()
                    .access_mode(0)
                    .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(p)?;
                let meta = handle.metadata()?;
                ensure!(
                    meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                );
                parents.push(handle);
            }
        }
        let folder = super::directory(&state)?;
        let path = state.join("last-vault.json");
        catalog::plain(&path)?;
        let mut opts = fs::OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                DELETE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_SHARE_READ,
            };
            opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .share_mode(if deleting { 0 } else { FILE_SHARE_READ })
                .access_mode(FILE_GENERIC_READ | if deleting { DELETE } else { 0 });
        }
        let file = opts.open(path)?;
        let info = file.metadata()?;
        ensure!(info.is_file() && info.len() < 4096);
        ensure!(!deleting || !info.permissions().readonly());
        #[cfg(windows)]
        {
            use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
                GetFileInformationByHandle,
            };
            ensure!(info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0);
            let mut details = BY_HANDLE_FILE_INFORMATION::default();
            ensure!(
                unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut details) } != 0
                    && details.nNumberOfLinks == 1
            );
        }
        let mut data = Vec::new();
        (&file).take(4096).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == info.len());
        let entry: Recent = serde_json::from_slice(&data)?;
        ensure!(entry.id.len() == 64 && entry.id.bytes().all(|b| b.is_ascii_hexdigit()));
        crate::locations::local_path_syntax(&entry.path)?;
        ensure!(entry.path.to_string_lossy().encode_utf16().count() <= 180);
        let stamp = Stamp {
            folder: identity(&folder)?,
            file: identity(&file)?,
            modified: info.modified()?,
            hash: blake3::hash(&data),
        };
        Ok(Self { entry, stamp, file })
    }

    pub fn writable(&self) -> bool {
        cfg!(windows)
            && self
                .file
                .metadata()
                .is_ok_and(|m| !m.permissions().readonly())
    }

    pub fn forget(state: &Path, expected: Stamp) -> Result<()> {
        let record = Self::read(state, true)?;
        ensure!(record.stamp == expected);
        // Delete through the exclusively held, revalidated handle. Never resolve
        // a path again for deletion, even if a different file takes its place.
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_DISPOSITION_INFO, FileDispositionInfo, SetFileInformationByHandle,
            };
            let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
            ensure!(
                unsafe {
                    SetFileInformationByHandle(
                        record.file.as_raw_handle(),
                        FileDispositionInfo,
                        (&raw const disposition).cast(),
                        size_of_val(&disposition) as u32,
                    )
                } != 0
            );
            Ok(())
        }
        #[cfg(not(windows))]
        anyhow::bail!("Forgetting the saved location requires Windows.")
    }
}
