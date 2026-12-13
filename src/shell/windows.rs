use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::MAX_PATH;
use windows_sys::Win32::Storage::FileSystem::{GetLogicalDriveStringsW, GetVolumeInformationW};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures,
    SHGetKnownFolderPath, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::fs::{DriveInfo, QuickAccessItem};
use crate::shell::ShellPort;

/// Production Windows implementation of [`ShellPort`].
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsShellPort;

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

impl ShellPort for WindowsShellPort {
    fn open_file(&self, path: &Path) -> io::Result<()> {
        let verb = to_wide_null(OsStr::new("open"));
        let target = to_wide_null(path.as_os_str());
        // ShellExecuteW avoids cmd.exe argument interpolation.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if (result as isize) <= 32 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for path in paths {
            if path.parent().is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("Cannot delete drive root: {}", path.display()),
                ));
            }
        }
        trash::delete_all(paths).map_err(|err| io::Error::other(err.to_string()))
    }

    fn permanent_delete(&self, path: &Path, is_dir: bool) -> io::Result<()> {
        if path.parent().is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Cannot delete drive root: {}", path.display()),
            ));
        }
        if is_dir {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    }

    fn list_drives(&self) -> Vec<DriveInfo> {
        let len = unsafe { GetLogicalDriveStringsW(0, null_mut()) };
        if len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
        if written == 0 {
            return Vec::new();
        }

        let mut drives = Vec::new();
        for slice in buf[..written as usize].split(|&c| c == 0) {
            if slice.is_empty() {
                continue;
            }
            let root_str = String::from_utf16_lossy(slice);
            let root = PathBuf::from(&root_str);
            let letter = root_str.trim_end_matches('\\').to_string();
            let mut vol_name = [0u16; MAX_PATH as usize + 1];
            let wide_root = to_wide_null(root.as_os_str());
            let ok = unsafe {
                GetVolumeInformationW(
                    wide_root.as_ptr(),
                    vol_name.as_mut_ptr(),
                    vol_name.len() as u32,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                )
            };
            let label = if ok != 0 {
                let name_len = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
                let parsed = String::from_utf16_lossy(&vol_name[..name_len]);
                if parsed.is_empty() {
                    format!("Local Disk ({letter})")
                } else {
                    format!("{parsed} ({letter})")
                }
            } else {
                format!("Drive ({letter})")
            };
            drives.push(DriveInfo {
                root,
                letter,
                label,
            });
        }
        drives
    }

    fn known_folders(&self) -> Vec<QuickAccessItem> {
        let specs = [
            ("Desktop", &FOLDERID_Desktop),
            ("Downloads", &FOLDERID_Downloads),
            ("Documents", &FOLDERID_Documents),
            ("Pictures", &FOLDERID_Pictures),
        ];

        let mut items = Vec::new();
        for (name, folder_id) in specs {
            let mut raw_ptr: *mut u16 = null_mut();
            let hr = unsafe { SHGetKnownFolderPath(folder_id, 0, null_mut(), &mut raw_ptr) };
            if hr == 0 && !raw_ptr.is_null() {
                let path_str = wide_ptr_to_string(raw_ptr);
                unsafe { CoTaskMemFree(raw_ptr.cast()) };
                if !path_str.is_empty() {
                    items.push(QuickAccessItem {
                        name: name.to_string(),
                        path: PathBuf::from(path_str),
                    });
                }
            }
        }
        items
    }
}
