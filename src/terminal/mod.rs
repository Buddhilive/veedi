//! Terminal backend: ConPTY sessions, shell discovery, path quoting, and process-tree cleanup.

pub mod job;
pub mod manager;
pub mod quoting;
pub mod session;
pub mod shells;

use std::path::PathBuf;

use crate::state::PaneId;

/// Events emitted from background PTY reader threads to the UI thread.
#[derive(Debug, Clone)]
pub enum PtyEvent {
    TitleChanged {
        tab_id: u64,
        pane_id: PaneId,
        title: String,
    },
    CwdChanged {
        tab_id: u64,
        pane_id: PaneId,
        cwd: PathBuf,
    },
    Exited {
        tab_id: u64,
        pane_id: PaneId,
        code: i32,
    },
}
