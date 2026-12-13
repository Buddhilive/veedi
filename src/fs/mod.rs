pub mod enumerate;
pub mod search;

use std::path::PathBuf;
use std::time::SystemTime;

/// Kind of filesystem entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
    Symlink,
}

/// Metadata for a single item in a directory listing or search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub path: PathBuf,
    pub kind: EntryKind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub is_hidden: bool,
    pub is_system: bool,
    pub is_readonly: bool,
    pub is_reparse_point: bool,
    pub type_label: String,
}

/// Mounted Windows drive root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveInfo {
    pub root: PathBuf,
    pub letter: String,
    pub label: String,
}

/// Quick Access pinned folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAccessItem {
    pub name: String,
    pub path: PathBuf,
}
