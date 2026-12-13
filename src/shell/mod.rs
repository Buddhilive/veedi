use std::io;
use std::path::{Path, PathBuf};

use crate::fs::{DriveInfo, QuickAccessItem};

#[cfg(windows)]
pub mod windows;

/// Abstraction over Windows shell and OS-level filesystem queries.
///
/// Keeping OS calls behind this trait lets state and file-operation tests
/// run without launching external apps or mutating the real Recycle Bin.
pub trait ShellPort: Send + Sync {
    /// Opens a file or folder with its default OS-associated application.
    fn open_file(&self, path: &Path) -> io::Result<()>;

    /// Moves one or more paths to the OS Recycle Bin / Trash.
    fn move_to_trash(&self, paths: &[PathBuf]) -> io::Result<()>;

    /// Permanently deletes a single file or directory.
    fn permanent_delete(&self, path: &Path, is_dir: bool) -> io::Result<()>;

    /// Lists mounted drive roots visible to the user.
    fn list_drives(&self) -> Vec<DriveInfo>;

    /// Lists Quick Access known folders (Desktop, Downloads, Documents, Pictures).
    fn known_folders(&self) -> Vec<QuickAccessItem>;
}
