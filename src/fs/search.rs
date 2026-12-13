use std::collections::{HashSet, VecDeque};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::fs::enumerate::enumerate_directory;
use crate::fs::{DirectoryEntry, EntryKind};

/// Performs a breadth-first, cancellable recursive filename search.
///
/// Reparse points and symlinks are never descended into, and visited canonical
/// directories are tracked to prevent infinite NTFS junction cycles.
pub fn search_recursive(
    root: &Path,
    query: &str,
    show_hidden: bool,
    cancel: &AtomicBool,
    mut on_batch: impl FnMut(Vec<DirectoryEntry>),
) -> io::Result<()> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Ok(());
    }

    let mut visited = HashSet::new();
    if let Ok(canon) = std::fs::canonicalize(root) {
        visited.insert(canon);
    }

    let mut queue = VecDeque::new();
    queue.push_back(root.to_path_buf());

    while let Some(dir) = queue.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Search cancelled",
            ));
        }

        let Ok(entries) = enumerate_directory(&dir, Some(cancel)) else {
            continue;
        };

        let mut matches = Vec::new();
        for entry in entries {
            if !show_hidden && (entry.is_hidden || entry.is_system) {
                continue;
            }
            if entry.name.to_ascii_lowercase().contains(&needle) {
                matches.push(entry.clone());
            }
            if matches!(entry.kind, EntryKind::Directory)
                && !entry.is_reparse_point
                && let Ok(canon) = std::fs::canonicalize(&entry.path)
                && visited.insert(canon)
            {
                queue.push_back(entry.path);
            }
        }

        if !matches.is_empty() {
            on_batch(matches);
        }
    }

    Ok(())
}
