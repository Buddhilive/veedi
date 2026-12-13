use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cpui::{App, AppControl, Frame, Rect, Ui, Waker};
use crossbeam_channel::{Receiver, Sender};

use crate::fs::DirectoryEntry;
use crate::fs::enumerate::{enumerate_directory, list_child_directories};
use crate::fs::search::search_recursive;
use crate::ops::executor::{
    copy_entry, create_folder, move_entry, permanent_delete_all, rename_entry,
};
use crate::ops::{ConflictPolicy, FileOpOutcome, FileOpRequest};
use crate::prefs::{UserPreferences, default_preferences_path, load_preferences, save_preferences};
use crate::shell::ShellPort;
use crate::state::action::{Action, reduce};
use crate::state::{AppState, PaneId, SplitAxis, TabKind, ThemeMode};
use crate::terminal::PtyEvent;
use crate::terminal::manager::PtyManager;
use crate::terminal::shells::{ShellProfile, default_shell, discover_shells};
use crate::ui::terminal::canvas::TerminalSelection;

/// Commands sent from the UI thread to the background worker thread.
enum WorkerCommand {
    Enumerate {
        tab_id: u64,
        path: PathBuf,
        cancel: Arc<AtomicBool>,
    },
    ListTreeChildren {
        path: PathBuf,
        show_hidden: bool,
    },
    Search {
        tab_id: u64,
        root: PathBuf,
        query: String,
        show_hidden: bool,
        cancel: Arc<AtomicBool>,
    },
    FileOp {
        request: FileOpRequest,
        cancel: Arc<AtomicBool>,
    },
}

/// Events sent from the background worker thread back to the UI thread.
pub enum WorkerEvent {
    DirectoryLoaded {
        tab_id: u64,
        path: PathBuf,
        entries: Vec<DirectoryEntry>,
    },
    DirectoryError {
        tab_id: u64,
        message: String,
    },
    TreeChildrenLoaded {
        path: PathBuf,
        children: Vec<PathBuf>,
    },
    SearchBatch {
        tab_id: u64,
        entries: Vec<DirectoryEntry>,
    },
    SearchFinished {
        tab_id: u64,
    },
    FileOp(FileOpOutcome),
}

/// Background worker pool using `std::thread` + `crossbeam-channel`.
pub struct WorkerPool {
    cmd_tx: Sender<WorkerCommand>,
    evt_rx: Receiver<WorkerEvent>,
    waker: Option<Waker>,
    active_enum_cancel: Option<Arc<AtomicBool>>,
    active_search_cancel: Option<Arc<AtomicBool>>,
}

impl WorkerPool {
    pub fn new(shell: Arc<dyn ShellPort>) -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<WorkerCommand>();
        let (evt_tx, evt_rx) = crossbeam_channel::unbounded::<WorkerEvent>();

        std::thread::Builder::new()
            .name("veedi-fs-worker".to_string())
            .spawn(move || worker_loop(cmd_rx, evt_tx, shell))
            .expect("failed to spawn filesystem worker thread");

        Self {
            cmd_tx,
            evt_rx,
            waker: None,
            active_enum_cancel: None,
            active_search_cancel: None,
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn request_enumerate(&mut self, tab_id: u64, path: PathBuf) {
        if let Some(prev) = self.active_enum_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_enum_cancel = Some(cancel.clone());
        let _ = self.cmd_tx.send(WorkerCommand::Enumerate {
            tab_id,
            path,
            cancel,
        });
    }

    pub fn request_tree_children(&self, path: PathBuf, show_hidden: bool) {
        let _ = self
            .cmd_tx
            .send(WorkerCommand::ListTreeChildren { path, show_hidden });
    }

    pub fn request_search(&mut self, tab_id: u64, root: PathBuf, query: String, show_hidden: bool) {
        self.cancel_search();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_search_cancel = Some(cancel.clone());
        let _ = self.cmd_tx.send(WorkerCommand::Search {
            tab_id,
            root,
            query,
            show_hidden,
            cancel,
        });
    }

    pub fn cancel_search(&mut self) {
        if let Some(prev) = self.active_search_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
    }

    pub fn request_file_op(&self, request: FileOpRequest) {
        let cancel = Arc::new(AtomicBool::new(false));
        let _ = self.cmd_tx.send(WorkerCommand::FileOp { request, cancel });
    }

    pub fn drain_events(&self) -> Vec<WorkerEvent> {
        self.evt_rx.try_iter().collect()
    }
}

fn worker_loop(
    cmd_rx: Receiver<WorkerCommand>,
    evt_tx: Sender<WorkerEvent>,
    shell: Arc<dyn ShellPort>,
) {
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            WorkerCommand::Enumerate {
                tab_id,
                path,
                cancel,
            } => {
                let evt = match enumerate_directory(&path, Some(&cancel)) {
                    Ok(entries) => WorkerEvent::DirectoryLoaded {
                        tab_id,
                        path,
                        entries,
                    },
                    Err(err) => {
                        if err.kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        WorkerEvent::DirectoryError {
                            tab_id,
                            message: err.to_string(),
                        }
                    }
                };
                let _ = evt_tx.send(evt);
            }
            WorkerCommand::ListTreeChildren { path, show_hidden } => {
                if let Ok(children) = list_child_directories(&path, show_hidden) {
                    let _ = evt_tx.send(WorkerEvent::TreeChildrenLoaded { path, children });
                }
            }
            WorkerCommand::Search {
                tab_id,
                root,
                query,
                show_hidden,
                cancel,
            } => {
                let _ = search_recursive(&root, &query, show_hidden, &cancel, |batch| {
                    let _ = evt_tx.send(WorkerEvent::SearchBatch {
                        tab_id,
                        entries: batch,
                    });
                });
                let _ = evt_tx.send(WorkerEvent::SearchFinished { tab_id });
            }
            WorkerCommand::FileOp { request, cancel } => {
                let outcome = execute_file_op(shell.as_ref(), request, &cancel);
                let _ = evt_tx.send(WorkerEvent::FileOp(outcome));
            }
        }
    }
}

fn execute_file_op(
    shell: &dyn ShellPort,
    request: FileOpRequest,
    cancel: &AtomicBool,
) -> FileOpOutcome {
    match request {
        FileOpRequest::CreateFolder { parent, name } => match create_folder(&parent, &name) {
            Ok(created) => FileOpOutcome::Completed {
                message: format!("Created folder '{}'.", name),
                refresh_dir: parent,
                select_path: Some(created),
            },
            Err(err) => FileOpOutcome::Failed {
                message: err.to_string(),
            },
        },
        FileOpRequest::Rename { path, new_name } => match rename_entry(&path, &new_name) {
            Ok(renamed) => FileOpOutcome::Completed {
                message: format!("Renamed to '{}'.", new_name),
                refresh_dir: path.parent().map(PathBuf::from).unwrap_or(path),
                select_path: Some(renamed),
            },
            Err(err) => FileOpOutcome::Failed {
                message: err.to_string(),
            },
        },
        FileOpRequest::Copy {
            sources,
            destination_dir,
            policy,
        } => {
            for src in &sources {
                match copy_entry(src, &destination_dir, policy, cancel) {
                    Ok(_) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                        return FileOpOutcome::Conflict {
                            source: src.clone(),
                            destination: destination_dir.join(src.file_name().unwrap_or_default()),
                            is_move: false,
                        };
                    }
                    Err(err) => {
                        return FileOpOutcome::Failed {
                            message: err.to_string(),
                        };
                    }
                }
            }
            FileOpOutcome::Completed {
                message: format!("Copied {} item(s).", sources.len()),
                refresh_dir: destination_dir,
                select_path: None,
            }
        }
        FileOpRequest::Move {
            sources,
            destination_dir,
            policy,
        } => {
            for src in &sources {
                match move_entry(src, &destination_dir, policy, cancel) {
                    Ok(_) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                        return FileOpOutcome::Conflict {
                            source: src.clone(),
                            destination: destination_dir.join(src.file_name().unwrap_or_default()),
                            is_move: true,
                        };
                    }
                    Err(err) => {
                        return FileOpOutcome::Failed {
                            message: err.to_string(),
                        };
                    }
                }
            }
            FileOpOutcome::Completed {
                message: format!("Moved {} item(s).", sources.len()),
                refresh_dir: destination_dir,
                select_path: None,
            }
        }
        FileOpRequest::MoveToTrash { paths } => {
            let refresh_dir = paths
                .first()
                .and_then(|p| p.parent())
                .map(PathBuf::from)
                .unwrap_or_default();
            match shell.move_to_trash(&paths) {
                Ok(()) => FileOpOutcome::Completed {
                    message: format!("Moved {} item(s) to Recycle Bin.", paths.len()),
                    refresh_dir,
                    select_path: None,
                },
                Err(err) => FileOpOutcome::Failed {
                    message: err.to_string(),
                },
            }
        }
        FileOpRequest::PermanentDelete { paths } => {
            let refresh_dir = paths
                .first()
                .and_then(|p| p.parent())
                .map(PathBuf::from)
                .unwrap_or_default();
            match permanent_delete_all(shell, &paths) {
                Ok(()) => FileOpOutcome::Completed {
                    message: format!("Permanently deleted {} item(s).", paths.len()),
                    refresh_dir,
                    select_path: None,
                },
                Err(err) => FileOpOutcome::Failed {
                    message: err.to_string(),
                },
            }
        }
    }
}

/// Top-level CPUI application controller.
pub struct ExplorerApp {
    pub state: AppState,
    pub worker: WorkerPool,
    pub pty: PtyManager,
    pub available_shells: Vec<ShellProfile>,
    pub terminal_selections: HashMap<PaneId, TerminalSelection>,
    pub shell: Arc<dyn ShellPort>,
    pub prefs_path: PathBuf,
    pub tree_selected: Option<PathBuf>,
    pub tree_expanded: BTreeSet<PathBuf>,
    pub tree_children: HashMap<PathBuf, Vec<PathBuf>>,
    pub table_selected_rows: BTreeSet<usize>,
    pub pending_conflict_sources: Vec<PathBuf>,
    pub recursive_search_query: String,
    pub last_applied_theme: Option<ThemeMode>,
}

impl ExplorerApp {
    pub fn new(shell: Arc<dyn ShellPort>, prefs_path: Option<PathBuf>) -> Self {
        let prefs_path = prefs_path.unwrap_or_else(default_preferences_path);
        let prefs = load_preferences(&prefs_path);
        let drives = shell.list_drives();
        let quick_access = shell.known_folders();
        let initial_path = quick_access
            .first()
            .map(|q| q.path.clone())
            .or_else(|| drives.first().map(|d| d.root.clone()))
            .unwrap_or_else(|| PathBuf::from(r"C:\"));

        let mut state = AppState::new(
            initial_path.clone(),
            prefs.show_hidden,
            prefs.theme,
            prefs.sidebar_width,
        );
        state.drives = drives;
        state.quick_access = quick_access;
        state.last_explorer_sort = prefs.sort;
        state.term_sidebar_width = prefs.term_sidebar_width;
        if let Some(tab) = state.current_explorer_tab_mut() {
            tab.sort = prefs.sort;
        }

        let mut worker = WorkerPool::new(shell.clone());
        let tab_id = state.current_tab().id();
        worker.request_enumerate(tab_id, initial_path.clone());
        let available_shells = discover_shells();

        Self {
            state,
            worker,
            pty: PtyManager::new(),
            available_shells,
            terminal_selections: HashMap::new(),
            shell,
            prefs_path,
            tree_selected: Some(initial_path),
            tree_expanded: BTreeSet::new(),
            tree_children: HashMap::new(),
            table_selected_rows: BTreeSet::new(),
            pending_conflict_sources: Vec::new(),
            recursive_search_query: String::new(),
            last_applied_theme: None,
        }
    }

    pub fn navigate_to(&mut self, path: PathBuf) {
        self.table_selected_rows.clear();
        self.tree_selected = Some(path.clone());
        let Some(tab_id) = self.state.current_explorer_tab().map(|t| t.id) else {
            return;
        };
        reduce(&mut self.state, Action::Navigate(path.clone()));
        self.worker.request_enumerate(tab_id, path);
    }

    pub fn refresh_current(&mut self) {
        let Some(tab) = self.state.current_explorer_tab() else {
            return;
        };
        let tab_id = tab.id;
        let path = tab.current_path.clone();
        reduce(&mut self.state, Action::SetLoading(true));
        self.worker.request_enumerate(tab_id, path);
    }

    pub fn save_current_prefs(&self) {
        let sort = self
            .state
            .current_explorer_tab()
            .map(|t| t.sort)
            .unwrap_or(self.state.last_explorer_sort);
        let prefs = UserPreferences {
            theme: self.state.theme,
            show_hidden: self.state.show_hidden,
            sort,
            sidebar_width: self.state.sidebar_width,
            window_width: 1120.0,
            window_height: 720.0,
            default_shell: None,
            scrollback_lines: 10_000,
            term_sidebar_open: self
                .state
                .current_terminal_tab()
                .map(|t| t.sidebar_open)
                .unwrap_or(true),
            term_sidebar_width: self.state.term_sidebar_width,
        };
        let _ = save_preferences(&self.prefs_path, &prefs);
    }

    pub fn resolve_conflict(
        &mut self,
        source: PathBuf,
        destination: PathBuf,
        is_move: bool,
        policy: ConflictPolicy,
    ) {
        let dest_dir = destination
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                self.state
                    .current_explorer_tab()
                    .map(|t| t.current_path.clone())
                    .unwrap_or_else(|| PathBuf::from(r"C:\"))
            });
        let req = if is_move {
            FileOpRequest::Move {
                sources: vec![source],
                destination_dir: dest_dir,
                policy,
            }
        } else {
            FileOpRequest::Copy {
                sources: vec![source],
                destination_dir: dest_dir,
                policy,
            }
        };
        reduce(&mut self.state, Action::CloseDialog);
        self.worker.request_file_op(req);
    }

    fn process_worker_events(&mut self) {
        for event in self.worker.drain_events() {
            match event {
                WorkerEvent::DirectoryLoaded {
                    tab_id,
                    path,
                    entries,
                } => {
                    reduce(
                        &mut self.state,
                        Action::DirectoryLoaded {
                            tab_id,
                            path,
                            entries,
                        },
                    );
                }
                WorkerEvent::DirectoryError { tab_id, message } => {
                    reduce(&mut self.state, Action::DirectoryError { tab_id, message });
                }
                WorkerEvent::TreeChildrenLoaded { path, children } => {
                    self.tree_children.insert(path, children);
                }
                WorkerEvent::SearchBatch { tab_id, entries } => {
                    if let Some(tab) = self
                        .state
                        .tabs
                        .iter_mut()
                        .find_map(|t| t.as_explorer_mut().filter(|e| e.id == tab_id))
                    {
                        let list = tab.search_results.get_or_insert_with(Vec::new);
                        list.extend(entries);
                    }
                }
                WorkerEvent::SearchFinished { tab_id } => {
                    if let Some(tab) = self
                        .state
                        .tabs
                        .iter_mut()
                        .find_map(|t| t.as_explorer_mut().filter(|e| e.id == tab_id))
                    {
                        tab.search_active = false;
                    }
                }
                WorkerEvent::FileOp(outcome) => match outcome {
                    FileOpOutcome::Completed {
                        message,
                        refresh_dir,
                        ..
                    } => {
                        reduce(&mut self.state, Action::SetStatusNotice(Some(message)));
                        if self
                            .state
                            .current_explorer_tab()
                            .is_some_and(|t| t.current_path == refresh_dir)
                        {
                            self.refresh_current();
                        }
                    }
                    FileOpOutcome::Conflict {
                        source,
                        destination,
                        is_move,
                    } => {
                        self.state.dialog = crate::state::DialogState::ResolveConflict {
                            source,
                            destination,
                            is_move,
                        };
                    }
                    FileOpOutcome::Failed { message } => {
                        reduce(&mut self.state, Action::SetStatusNotice(Some(message)));
                    }
                },
            }
        }
    }

    pub fn open_terminal_tab(&mut self, profile: Option<ShellProfile>, cwd: Option<PathBuf>) {
        let profile = profile.unwrap_or_else(|| default_shell(&self.available_shells));
        let target_cwd = cwd.unwrap_or_else(|| match self.state.current_tab() {
            TabKind::Explorer(t) => t.current_path.clone(),
            TabKind::Terminal(t) => t
                .focused_meta()
                .map(|m| m.cwd.clone())
                .unwrap_or_else(|| PathBuf::from(r"C:\")),
        });

        reduce(
            &mut self.state,
            Action::NewTerminalTab {
                shell_name: profile.display_name.clone(),
                shell_kind: profile.kind,
                cwd: target_cwd.clone(),
                sidebar_open: true,
            },
        );
        if let Some(term) = self.state.current_terminal_tab() {
            let tab_id = term.id;
            let pane_id = term.focused_pane;
            if let Err(err) = self.pty.spawn_pane(
                tab_id,
                pane_id,
                profile.build_command(),
                &target_cwd,
                24,
                80,
                10_000,
            ) {
                reduce(
                    &mut self.state,
                    Action::SetStatusNotice(Some(format!("Failed to launch shell: {err}"))),
                );
            }
        }
    }

    pub fn split_active_terminal(&mut self, axis: SplitAxis) {
        let Some(term) = self.state.current_terminal_tab() else {
            return;
        };
        let tab_id = term.id;
        let (shell_name, cwd) = term
            .focused_meta()
            .map(|m| (m.shell_name.clone(), m.cwd.clone()))
            .unwrap_or_else(|| ("PowerShell".to_string(), PathBuf::from(r"C:\")));
        let profile = self
            .available_shells
            .iter()
            .find(|p| p.display_name == shell_name)
            .cloned()
            .unwrap_or_else(|| default_shell(&self.available_shells));

        reduce(&mut self.state, Action::SplitPane { axis });
        if let Some(term) = self.state.current_terminal_tab() {
            let new_pane_id = term.focused_pane;
            let _ = self.pty.spawn_pane(
                tab_id,
                new_pane_id,
                profile.build_command(),
                &cwd,
                24,
                80,
                10_000,
            );
        }
    }

    pub fn restart_terminal_pane(&mut self, pane_id: PaneId) {
        let Some(term) = self.state.current_terminal_tab() else {
            return;
        };
        let tab_id = term.id;
        let Some(meta) = term.panes.get(&pane_id).cloned() else {
            return;
        };
        let profile = self
            .available_shells
            .iter()
            .find(|p| p.display_name == meta.shell_name)
            .cloned()
            .unwrap_or_else(|| default_shell(&self.available_shells));

        self.pty.close_pane(pane_id);
        reduce(&mut self.state, Action::TerminalRestarted { tab_id, pane_id });
        let _ = self.pty.spawn_pane(
            tab_id,
            pane_id,
            profile.build_command(),
            &meta.cwd,
            24,
            80,
            10_000,
        );
    }

    pub fn close_terminal_pane(&mut self, pane_id: PaneId) {
        self.pty.close_pane(pane_id);
        self.terminal_selections.remove(&pane_id);
        reduce(&mut self.state, Action::ClosePane(pane_id));
    }

    pub fn close_tab_with_cleanup(&mut self, index: usize) {
        if self.state.tabs.len() <= 1 || index >= self.state.tabs.len() {
            return;
        }
        if let TabKind::Terminal(term) = &self.state.tabs[index] {
            let pane_ids = term.root.all_panes();
            for pid in &pane_ids {
                self.terminal_selections.remove(pid);
            }
            self.pty.close_panes(&pane_ids);
        }
        reduce(&mut self.state, Action::CloseTab(index));
        self.table_selected_rows.clear();
    }

    fn process_pty_events(&mut self) {
        for event in self.pty.drain_events() {
            match event {
                PtyEvent::TitleChanged {
                    tab_id,
                    pane_id,
                    title,
                } => {
                    reduce(
                        &mut self.state,
                        Action::TerminalTitleChanged {
                            tab_id,
                            pane_id,
                            title,
                        },
                    );
                }
                PtyEvent::CwdChanged {
                    tab_id,
                    pane_id,
                    cwd,
                } => {
                    reduce(
                        &mut self.state,
                        Action::TerminalCwdChanged {
                            tab_id,
                            pane_id,
                            cwd,
                        },
                    );
                }
                PtyEvent::Exited {
                    tab_id,
                    pane_id,
                    code,
                } => {
                    reduce(
                        &mut self.state,
                        Action::TerminalExited {
                            tab_id,
                            pane_id,
                            code,
                        },
                    );
                }
            }
        }
    }
}

impl App for ExplorerApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        self.worker.set_waker(app.waker());
        self.pty.set_waker(app.waker());
        self.process_worker_events();
        self.process_pty_events();
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.process_worker_events();
        self.process_pty_events();
        crate::ui::render_ui(self, ui);
    }

    fn paint(&mut self, _tag: u32, _frame: &mut Frame<'_>, _rect: Rect) {}

    fn close_requested(&mut self, _window: cpui::Window) -> bool {
        self.pty.shutdown_all();
        self.save_current_prefs();
        true
    }
}
