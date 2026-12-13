pub mod executor;

use std::path::PathBuf;

/// How to handle an existing file or folder at the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    Prompt,
    Replace,
    Skip,
    KeepBoth,
}

/// Asynchronous file operation request dispatched to the worker pool.
#[derive(Debug, Clone)]
pub enum FileOpRequest {
    CreateFolder {
        parent: PathBuf,
        name: String,
    },
    Rename {
        path: PathBuf,
        new_name: String,
    },
    Copy {
        sources: Vec<PathBuf>,
        destination_dir: PathBuf,
        policy: ConflictPolicy,
    },
    Move {
        sources: Vec<PathBuf>,
        destination_dir: PathBuf,
        policy: ConflictPolicy,
    },
    MoveToTrash {
        paths: Vec<PathBuf>,
    },
    PermanentDelete {
        paths: Vec<PathBuf>,
    },
}

/// Outcome of a file operation batch.
#[derive(Debug, Clone)]
pub enum FileOpOutcome {
    Completed {
        message: String,
        refresh_dir: PathBuf,
        select_path: Option<PathBuf>,
    },
    Conflict {
        source: PathBuf,
        destination: PathBuf,
        is_move: bool,
    },
    Failed {
        message: String,
    },
}
