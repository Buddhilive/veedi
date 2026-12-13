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
use crate::state::{AppState, ThemeMode};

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
        state.current_tab_mut().sort = prefs.sort;

        let mut worker = WorkerPool::new(shell.clone());
        let tab_id = state.current_tab().id;
        worker.request_enumerate(tab_id, initial_path.clone());

        Self {
            state,
            worker,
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
        reduce(&mut self.state, Action::Navigate(path.clone()));
        let tab_id = self.state.current_tab().id;
        self.worker.request_enumerate(tab_id, path);
    }

    pub fn refresh_current(&mut self) {
        let tab = self.state.current_tab();
        let tab_id = tab.id;
        let path = tab.current_path.clone();
        reduce(&mut self.state, Action::SetLoading(true));
        self.worker.request_enumerate(tab_id, path);
    }

    pub fn save_current_prefs(&self) {
        let prefs = UserPreferences {
            theme: self.state.theme,
            show_hidden: self.state.show_hidden,
            sort: self.state.current_tab().sort,
            sidebar_width: self.state.sidebar_width,
            window_width: 1120.0,
            window_height: 720.0,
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
            .unwrap_or_else(|| self.state.current_tab().current_path.clone());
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
                    if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let list = tab.search_results.get_or_insert_with(Vec::new);
                        list.extend(entries);
                    }
                }
                WorkerEvent::SearchFinished { tab_id } => {
                    if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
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
                        if self.state.current_tab().current_path == refresh_dir {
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
}

impl App for ExplorerApp {
    fn update(&mut self, app: &mut AppControl<'_>) {
        self.worker.set_waker(app.waker());
        self.process_worker_events();
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.process_worker_events();
        crate::ui::render_ui(self, ui);
    }

    fn paint(&mut self, _tag: u32, _frame: &mut Frame<'_>, _rect: Rect) {}

    fn close_requested(&mut self, _window: cpui::Window) -> bool {
        self.save_current_prefs();
        true
    }
}
