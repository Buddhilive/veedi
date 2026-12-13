use std::sync::atomic::{AtomicBool, Ordering};

use tempfile::tempdir;
use veedi::fs::search::search_recursive;

#[test]
fn recursive_search_finds_nested_matches_and_supports_cancel() {
    let dir = tempdir().unwrap();
    let nested = dir.path().join("a").join("b");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(dir.path().join("top_report.txt"), b"1").unwrap();
    std::fs::write(nested.join("deep_report.txt"), b"2").unwrap();
    std::fs::write(nested.join("other.log"), b"3").unwrap();

    let cancel = AtomicBool::new(false);
    let mut found = Vec::new();
    search_recursive(dir.path(), "report", false, &cancel, |batch| {
        found.extend(batch);
    })
    .unwrap();

    assert_eq!(found.len(), 2);

    // Pre-cancelled search exits with Interrupted.
    cancel.store(true, Ordering::Relaxed);
    let res = search_recursive(dir.path(), "report", false, &cancel, |_| {});
    assert!(res.is_err());
}
