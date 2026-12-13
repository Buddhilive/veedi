use std::collections::HashMap;
use std::io;
use std::path::Path;

use cpui::Waker;
use crossbeam_channel::{Receiver, Sender, unbounded};
use portable_pty::CommandBuilder;

use crate::state::PaneId;
use crate::terminal::PtyEvent;
use crate::terminal::session::PtySession;

/// Owns all active ConPTY sessions and routes I/O, resize, and lifecycle events.
pub struct PtyManager {
    sessions: HashMap<PaneId, PtySession>,
    evt_tx: Sender<PtyEvent>,
    evt_rx: Receiver<PtyEvent>,
    waker: Option<Waker>,
}

impl Default for PtyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PtyManager {
    pub fn new() -> Self {
        let (evt_tx, evt_rx) = unbounded();
        Self {
            sessions: HashMap::new(),
            evt_tx,
            evt_rx,
            waker: None,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Spawns a ConPTY session for `pane_id` using the provided [`CommandBuilder`].
    pub fn spawn_pane(
        &mut self,
        tab_id: u64,
        pane_id: PaneId,
        mut cmd: CommandBuilder,
        cwd: &Path,
        rows: u16,
        cols: u16,
        scrollback_len: usize,
    ) -> io::Result<()> {
        if cwd.exists() {
            cmd.cwd(cwd);
        }
        let session = PtySession::spawn(
            tab_id,
            pane_id,
            cmd,
            rows,
            cols,
            scrollback_len,
            self.evt_tx.clone(),
            self.waker.clone(),
        )?;
        self.sessions.insert(pane_id, session);
        Ok(())
    }

    pub fn get(&self, pane_id: PaneId) -> Option<&PtySession> {
        self.sessions.get(&pane_id)
    }

    pub fn get_mut(&mut self, pane_id: PaneId) -> Option<&mut PtySession> {
        self.sessions.get_mut(&pane_id)
    }

    pub fn write_pane(&self, pane_id: PaneId, bytes: &[u8]) {
        if let Some(session) = self.sessions.get(&pane_id) {
            session.write_bytes(bytes);
        }
    }

    pub fn resize_pane(&mut self, pane_id: PaneId, rows: u16, cols: u16) {
        if let Some(session) = self.sessions.get_mut(&pane_id) {
            session.resize(rows, cols);
        }
    }

    pub fn close_pane(&mut self, pane_id: PaneId) {
        if let Some(mut session) = self.sessions.remove(&pane_id) {
            session.shutdown();
        }
    }

    pub fn close_panes(&mut self, pane_ids: &[PaneId]) {
        for &pane_id in pane_ids {
            self.close_pane(pane_id);
        }
    }

    pub fn shutdown_all(&mut self) {
        for (_, mut session) in self.sessions.drain() {
            session.shutdown();
        }
    }

    pub fn drain_events(&self) -> Vec<PtyEvent> {
        self.evt_rx.try_iter().collect()
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}
