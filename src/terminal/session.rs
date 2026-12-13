use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpui::Waker;
use crossbeam_channel::{Sender, unbounded};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::state::PaneId;
use crate::state::validation::{parse_local_osc7_cwd, sanitize_terminal_title};
use crate::terminal::PtyEvent;
use crate::terminal::job::JobObject;

enum WriteMsg {
    Bytes(Vec<u8>),
    Shutdown,
}

/// An active ConPTY-backed terminal session for a single pane.
pub struct PtySession {
    pub tab_id: u64,
    pub pane_id: PaneId,
    master: Option<Box<dyn MasterPty + Send>>,
    write_tx: Sender<WriteMsg>,
    parser: Arc<Mutex<vt100::Parser>>,
    dirty: Arc<AtomicBool>,
    revision: Arc<AtomicU64>,
    last_size: (u16, u16),
    scrollback_offset: usize,
    job: Option<JobObject>,
}

impl PtySession {
    /// Spawns a new ConPTY session with the given [`CommandBuilder`] and dimensions.
    pub fn spawn(
        tab_id: u64,
        pane_id: PaneId,
        cmd: CommandBuilder,
        rows: u16,
        cols: u16,
        scrollback_len: usize,
        evt_tx: Sender<PtyEvent>,
        waker: Option<Waker>,
    ) -> io::Result<Self> {
        let rows = rows.max(2);
        let cols = cols.max(4);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(io::Error::other)?;

        let child = pair.slave.spawn_command(cmd).map_err(io::Error::other)?;
        // Drop slave immediately in parent so ConPTY signals EOF when child exits.
        drop(pair.slave);

        let job = JobObject::new().ok();
        if let (Some(j), Some(pid)) = (&job, child.process_id()) {
            let _ = j.assign_pid(pid);
        }

        let reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let writer = pair.master.take_writer().map_err(io::Error::other)?;

        let (write_tx, write_rx) = unbounded::<WriteMsg>();
        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, scrollback_len)));
        let dirty = Arc::new(AtomicBool::new(false));
        let revision = Arc::new(AtomicU64::new(1));

        spawn_writer_thread(pane_id, writer, write_rx);
        spawn_waiter_thread(
            tab_id,
            pane_id,
            child,
            revision.clone(),
            evt_tx.clone(),
            waker.clone(),
        );
        spawn_reader_thread(
            tab_id,
            pane_id,
            reader,
            parser.clone(),
            dirty.clone(),
            revision.clone(),
            evt_tx,
            waker,
        );

        Ok(Self {
            tab_id,
            pane_id,
            master: Some(pair.master),
            write_tx,
            parser,
            dirty,
            revision,
            last_size: (rows, cols),
            scrollback_offset: 0,
            job,
        })
    }

    pub fn write_bytes(&self, data: &[u8]) {
        if !data.is_empty() {
            let _ = self.write_tx.send(WriteMsg::Bytes(data.to_vec()));
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(4);
        if self.last_size == (rows, cols) {
            return;
        }
        self.last_size = (rows, cols);
        if let Some(master) = &self.master {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        if let Ok(mut parser) = self.parser.lock() {
            parser.set_size(rows, cols);
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn size(&self) -> (u16, u16) {
        self.last_size
    }

    pub fn parser(&self) -> &Arc<Mutex<vt100::Parser>> {
        &self.parser
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn reset_dirty(&self) {
        self.dirty.store(false, Ordering::Release);
    }

    pub fn scrollback_offset(&self) -> usize {
        self.scrollback_offset
    }

    pub fn set_scrollback_offset(&mut self, offset: usize) {
        if let Ok(mut parser) = self.parser.lock() {
            parser.set_scrollback(offset);
            self.scrollback_offset = parser.screen().scrollback();
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn adjust_scrollback(&mut self, delta_lines: isize) {
        let target = if delta_lines >= 0 {
            self.scrollback_offset.saturating_add(delta_lines as usize)
        } else {
            self.scrollback_offset.saturating_sub((-delta_lines) as usize)
        };
        self.set_scrollback_offset(target);
    }

    pub fn shutdown(&mut self) {
        let _ = self.write_tx.send(WriteMsg::Shutdown);
        if let Some(job) = self.job.take() {
            job.terminate();
        }
        drop(self.master.take());
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_writer_thread(
    pane_id: PaneId,
    mut writer: Box<dyn Write + Send>,
    rx: crossbeam_channel::Receiver<WriteMsg>,
) {
    let _ = std::thread::Builder::new()
        .name(format!("veedi-pty-write-{pane_id}"))
        .spawn(move || {
            while let Ok(msg) = rx.recv() {
                match msg {
                    WriteMsg::Bytes(bytes) => {
                        if writer.write_all(&bytes).is_err() {
                            break;
                        }
                        let _ = writer.flush();
                    }
                    WriteMsg::Shutdown => break,
                }
            }
        });
}

fn spawn_waiter_thread(
    tab_id: u64,
    pane_id: PaneId,
    mut child: Box<dyn portable_pty::Child + Send + Sync>,
    revision: Arc<AtomicU64>,
    evt_tx: Sender<PtyEvent>,
    waker: Option<Waker>,
) {
    let _ = std::thread::Builder::new()
        .name(format!("veedi-pty-wait-{pane_id}"))
        .spawn(move || {
            let code = child
                .wait()
                .map(|status| status.exit_code() as i32)
                .unwrap_or(-1);
            let _ = evt_tx.send(PtyEvent::Exited {
                tab_id,
                pane_id,
                code,
            });
            revision.fetch_add(1, Ordering::Release);
            if let Some(w) = &waker {
                w.wake();
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_reader_thread(
    tab_id: u64,
    pane_id: PaneId,
    mut reader: Box<dyn Read + Send>,
    parser: Arc<Mutex<vt100::Parser>>,
    dirty: Arc<AtomicBool>,
    revision: Arc<AtomicU64>,
    evt_tx: Sender<PtyEvent>,
    waker: Option<Waker>,
) {
    let _ = std::thread::Builder::new()
        .name(format!("veedi-pty-read-{pane_id}"))
        .spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            let mut osc_scanner = OscScanner::default();

            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = &buf[..n];
                        osc_scanner.feed(chunk, |kind, payload| match kind {
                            OscKind::Title => {
                                let clean = sanitize_terminal_title(payload);
                                let _ = evt_tx.send(PtyEvent::TitleChanged {
                                    tab_id,
                                    pane_id,
                                    title: clean,
                                });
                            }
                            OscKind::Cwd => {
                                if let Some(cwd) = parse_local_osc7_cwd(payload) {
                                    let _ = evt_tx.send(PtyEvent::CwdChanged {
                                        tab_id,
                                        pane_id,
                                        cwd,
                                    });
                                }
                            }
                        });

                        if let Ok(mut p) = parser.lock() {
                            p.process(chunk);
                        }
                        revision.fetch_add(1, Ordering::Release);
                        if !dirty.swap(true, Ordering::AcqRel)
                            && let Some(w) = &waker
                        {
                            w.wake();
                        }
                    }
                    Err(_) => break,
                }
            }
        });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OscKind {
    Title,
    Cwd,
}

#[derive(Default)]
struct OscScanner {
    state: OscScanState,
    buf: Vec<u8>,
}

#[derive(Default)]
enum OscScanState {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

impl OscScanner {
    fn feed<F: FnMut(OscKind, &str)>(&mut self, bytes: &[u8], mut on_osc: F) {
        const MAX_OSC_LEN: usize = 2048;

        for &b in bytes {
            match self.state {
                OscScanState::Ground => {
                    if b == 0x1b {
                        self.state = OscScanState::Esc;
                    }
                }
                OscScanState::Esc => {
                    if b == b']' {
                        self.buf.clear();
                        self.state = OscScanState::Osc;
                    } else if b == 0x1b {
                        self.state = OscScanState::Esc;
                    } else {
                        self.state = OscScanState::Ground;
                    }
                }
                OscScanState::Osc => {
                    if b == 0x07 {
                        self.emit(&mut on_osc);
                        self.state = OscScanState::Ground;
                    } else if b == 0x1b {
                        self.state = OscScanState::OscEsc;
                    } else if self.buf.len() < MAX_OSC_LEN {
                        self.buf.push(b);
                    } else {
                        self.buf.clear();
                        self.state = OscScanState::Ground;
                    }
                }
                OscScanState::OscEsc => {
                    if b == b'\\' {
                        self.emit(&mut on_osc);
                        self.state = OscScanState::Ground;
                    } else {
                        self.buf.clear();
                        self.state = OscScanState::Ground;
                    }
                }
            }
        }
    }

    fn emit<F: FnMut(OscKind, &str)>(&mut self, on_osc: &mut F) {
        let Ok(raw) = std::str::from_utf8(&self.buf) else {
            self.buf.clear();
            return;
        };
        if let Some(payload) = raw.strip_prefix("0;").or_else(|| raw.strip_prefix("2;")) {
            on_osc(OscKind::Title, payload);
        } else if let Some(payload) = raw.strip_prefix("7;") {
            on_osc(OscKind::Cwd, payload);
        }
        self.buf.clear();
    }
}
