use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use tempfile::tempdir;
use veedi::fs::enumerate::enumerate_directory;
use veedi::fs::{DriveInfo, EntryKind, QuickAccessItem};
use veedi::ops::ConflictPolicy;
use veedi::ops::executor::{
    copy_entry, create_folder, move_entry, permanent_delete_all, rename_entry,
};
use veedi::shell::ShellPort;

#[derive(Default)]
struct MockShell {
    deleted: Mutex<Vec<PathBuf>>,
}

impl ShellPort for MockShell {
    fn open_file(&self, _path: &Path) -> io::Result<()> {
        Ok(())
    }

    fn move_to_trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        self.deleted.lock().unwrap().extend(paths.iter().cloned());
        Ok(())
    }

    fn permanent_delete(&self, path: &Path, is_dir: bool) -> io::Result<()> {
        self.deleted.lock().unwrap().push(path.to_path_buf());
        if is_dir {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    }

    fn list_drives(&self) -> Vec<DriveInfo> {
        Vec::new()
    }

    fn known_folders(&self) -> Vec<QuickAccessItem> {
        Vec::new()
    }
}

#[test]
fn file_operations_create_rename_copy_move_conflict_and_delete() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    let sub = create_folder(root, "SubFolder").unwrap();
    assert!(sub.is_dir());

    let file_a = root.join("hello.txt");
    std::fs::write(&file_a, b"hello world").unwrap();

    let renamed = rename_entry(&file_a, "greeting.txt").unwrap();
    assert!(renamed.exists());
    assert!(!file_a.exists());

    let cancel = AtomicBool::new(false);
    let copied = copy_entry(&renamed, &sub, ConflictPolicy::Prompt, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(&copied).unwrap(), b"hello world");

    // Conflict with KeepBoth creates a distinct copy.
    let kept = copy_entry(&renamed, &sub, ConflictPolicy::KeepBoth, &cancel)
        .unwrap()
        .unwrap();
    assert_ne!(copied, kept);
    assert!(kept.exists());

    // Move with Skip leaves destination untouched.
    let skipped = move_entry(&renamed, &sub, ConflictPolicy::Skip, &cancel).unwrap();
    assert!(skipped.is_none());
    assert!(renamed.exists());

    let shell = MockShell::default();
    permanent_delete_all(&shell, &[kept]).unwrap();
    assert_eq!(shell.deleted.lock().unwrap().len(), 1);
}

#[test]
fn enumerate_10000_entries_completes_quickly() {
    let dir = tempdir().unwrap();
    for i in 0..10_000 {
        let p = dir.path().join(format!("file_{i:05}.txt"));
        std::fs::File::create(p).unwrap();
    }

    let start = Instant::now();
    let entries = enumerate_directory(dir.path(), None).unwrap();
    let elapsed = start.elapsed();

    assert_eq!(entries.len(), 10_000);
    assert!(entries.iter().all(|e| matches!(e.kind, EntryKind::File)));
    // Sanity bound on enumeration speed (target < 200ms on SSD, generous CI margin 2s).
    assert!(elapsed.as_secs_f64() < 2.0, "took {elapsed:?}");
}
