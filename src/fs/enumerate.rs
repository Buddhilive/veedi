use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

use crate::fs::{DirectoryEntry, EntryKind};
use crate::state::validation::to_extended_length_path;

const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0000_0004;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

/// Extracts Windows file attributes `(hidden, system, readonly, reparse_point)`.
pub fn extract_attributes(meta: &std::fs::Metadata) -> (bool, bool, bool, bool) {
    #[cfg(windows)]
    {
        let attrs = meta.file_attributes();
        (
            (attrs & FILE_ATTRIBUTE_HIDDEN) != 0,
            (attrs & FILE_ATTRIBUTE_SYSTEM) != 0,
            (attrs & FILE_ATTRIBUTE_READONLY) != 0,
            (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0,
        )
    }
    #[cfg(not(windows))]
    {
        (
            false,
            false,
            meta.permissions().readonly(),
            meta.file_type().is_symlink(),
        )
    }
}

fn format_type_label(path: &Path, kind: EntryKind) -> String {
    match kind {
        EntryKind::Directory => "Folder".to_string(),
        EntryKind::Symlink => "Link".to_string(),
        EntryKind::File => match path.extension().and_then(|e| e.to_str()) {
            Some(ext) if !ext.is_empty() => format!("{} File", ext.to_ascii_uppercase()),
            _ => "File".to_string(),
        },
    }
}

/// Enumerates a single directory without descending into subdirectories.
pub fn enumerate_directory(
    path: &Path,
    cancel: Option<&AtomicBool>,
) -> io::Result<Vec<DirectoryEntry>> {
    let target = to_extended_length_path(path);
    let read_dir = std::fs::read_dir(&target)?;
    let mut entries = Vec::new();

    for item in read_dir {
        if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Enumeration cancelled",
            ));
        }

        let Ok(entry) = item else {
            continue;
        };
        let entry_path = path.join(entry.file_name());
        let name = entry.file_name().to_string_lossy().into_owned();

        // Use symlink_metadata so broken/cyclic junctions don't fail or follow loops.
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let (is_hidden, is_system, is_readonly, is_reparse_point) = extract_attributes(&meta);
        let kind = if meta.file_type().is_symlink() || is_reparse_point {
            EntryKind::Symlink
        } else if meta.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::File
        };

        let size = if matches!(kind, EntryKind::File) {
            meta.len()
        } else {
            0
        };
        let modified = meta.modified().ok();
        let type_label = format_type_label(&entry_path, kind);

        entries.push(DirectoryEntry {
            name,
            path: entry_path,
            kind,
            size,
            modified,
            is_hidden,
            is_system,
            is_readonly,
            is_reparse_point,
            type_label,
        });
    }

    Ok(entries)
}

/// Lists immediate non-hidden child directories for lazy-loading the sidebar tree.
pub fn list_child_directories(path: &Path, show_hidden: bool) -> io::Result<Vec<PathBuf>> {
    let entries = enumerate_directory(path, None)?;
    let mut dirs: Vec<PathBuf> = entries
        .into_iter()
        .filter(|e| matches!(e.kind, EntryKind::Directory))
        .filter(|e| show_hidden || (!e.is_hidden && !e.is_system))
        .map(|e| e.path)
        .collect();
    dirs.sort_by(|a, b| {
        a.file_name()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .cmp(&b.file_name().unwrap_or_default().to_ascii_lowercase())
    });
    Ok(dirs)
}
