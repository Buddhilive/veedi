use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ops::ConflictPolicy;
use crate::shell::ShellPort;
use crate::state::validation::{to_extended_length_path, validate_windows_filename};

/// Creates a new folder under `parent` after validating its Windows filename.
pub fn create_folder(parent: &Path, name: &str) -> io::Result<PathBuf> {
    validate_windows_filename(name)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err.to_string()))?;
    let target = parent.join(name);
    std::fs::create_dir(to_extended_length_path(&target))?;
    Ok(target)
}

/// Renames `path` to `new_name` in the same parent directory.
pub fn rename_entry(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    validate_windows_filename(new_name)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err.to_string()))?;
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Cannot rename a drive root.")
    })?;
    let target = parent.join(new_name);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("'{}' already exists.", new_name),
        ));
    }
    std::fs::rename(
        to_extended_length_path(path),
        to_extended_length_path(&target),
    )?;
    Ok(target)
}

fn unique_copy_destination(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }

    let path_obj = Path::new(file_name);
    let stem = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path_obj.extension().and_then(|e| e.to_str());

    let mut counter = 1u32;
    loop {
        let suffix = if counter == 1 {
            "Copy".to_string()
        } else {
            format!("Copy {counter}")
        };
        let next_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({suffix}).{e}"),
            _ => format!("{stem} ({suffix})"),
        };
        let next = dest_dir.join(next_name);
        if !next.exists() {
            return next;
        }
        counter += 1;
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path, cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Copy cancelled"));
    }
    std::fs::create_dir_all(to_extended_length_path(dst))?;
    for item in std::fs::read_dir(to_extended_length_path(src))? {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Copy cancelled"));
        }
        let entry = item?;
        let meta = std::fs::symlink_metadata(entry.path())?;
        // Skip symlinks/junctions to prevent infinite directory recursion.
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_recursive(&entry.path(), &target, cancel)?;
        } else {
            std::fs::copy(
                to_extended_length_path(&entry.path()),
                to_extended_length_path(&target),
            )?;
        }
    }
    Ok(())
}

/// Copies a file or directory into `dest_dir` respecting `policy`.
pub fn copy_entry(
    src: &Path,
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &AtomicBool,
) -> io::Result<Option<PathBuf>> {
    let file_name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing source name."))?;
    let name_str = file_name.to_string_lossy();
    let initial_dest = dest_dir.join(file_name);

    let final_dest = if initial_dest.exists() {
        match policy {
            ConflictPolicy::Prompt => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    initial_dest.to_string_lossy().into_owned(),
                ));
            }
            ConflictPolicy::Skip => return Ok(None),
            ConflictPolicy::Replace => initial_dest,
            ConflictPolicy::KeepBoth => unique_copy_destination(dest_dir, &name_str),
        }
    } else {
        initial_dest
    };

    let meta = std::fs::symlink_metadata(to_extended_length_path(src))?;
    if meta.is_dir() {
        copy_dir_recursive(src, &final_dest, cancel)?;
    } else {
        std::fs::copy(
            to_extended_length_path(src),
            to_extended_length_path(&final_dest),
        )?;
    }
    Ok(Some(final_dest))
}

/// Moves a file or directory into `dest_dir` respecting `policy`.
pub fn move_entry(
    src: &Path,
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &AtomicBool,
) -> io::Result<Option<PathBuf>> {
    let file_name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing source name."))?;
    let name_str = file_name.to_string_lossy();
    let initial_dest = dest_dir.join(file_name);

    if initial_dest == src {
        return Ok(Some(initial_dest));
    }

    let final_dest = if initial_dest.exists() {
        match policy {
            ConflictPolicy::Prompt => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    initial_dest.to_string_lossy().into_owned(),
                ));
            }
            ConflictPolicy::Skip => return Ok(None),
            ConflictPolicy::Replace => {
                if initial_dest.is_dir() {
                    std::fs::remove_dir_all(to_extended_length_path(&initial_dest))?;
                } else {
                    std::fs::remove_file(to_extended_length_path(&initial_dest))?;
                }
                initial_dest
            }
            ConflictPolicy::KeepBoth => unique_copy_destination(dest_dir, &name_str),
        }
    } else {
        initial_dest
    };

    if std::fs::rename(
        to_extended_length_path(src),
        to_extended_length_path(&final_dest),
    )
    .is_ok()
    {
        return Ok(Some(final_dest));
    }

    // Cross-volume fallback: copy then remove source.
    let meta = std::fs::symlink_metadata(to_extended_length_path(src))?;
    if meta.is_dir() {
        copy_dir_recursive(src, &final_dest, cancel)?;
        std::fs::remove_dir_all(to_extended_length_path(src))?;
    } else {
        std::fs::copy(
            to_extended_length_path(src),
            to_extended_length_path(&final_dest),
        )?;
        std::fs::remove_file(to_extended_length_path(src))?;
    }
    Ok(Some(final_dest))
}

/// Permanently deletes all `paths` via [`ShellPort`].
pub fn permanent_delete_all(shell: &dyn ShellPort, paths: &[PathBuf]) -> io::Result<()> {
    for path in paths {
        let is_dir = std::fs::symlink_metadata(path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        shell.permanent_delete(path, is_dir)?;
    }
    Ok(())
}
