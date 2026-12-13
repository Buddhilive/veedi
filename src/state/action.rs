use std::path::PathBuf;

use crate::fs::DirectoryEntry;
use crate::state::validation::{sanitize_terminal_title, validate_windows_filename};
use crate::state::{
    AppState, ClipboardMode, ClipboardState, DialogState, PaneId, RenameState, SortColumn,
    SortDirection, SplitAxis, SplitNode, TabKind, TabState, TerminalPaneMeta, TerminalTabState,
    ThemeMode, sort_entries,
};
use crate::terminal::quoting::ShellKind;

/// Pure state transitions emitted by the UI or worker completions.
#[derive(Debug, Clone)]
pub enum Action {
    Navigate(PathBuf),
    GoBack,
    GoForward,
    GoUp,
    SetLoading(bool),
    DirectoryLoaded {
        tab_id: u64,
        path: PathBuf,
        entries: Vec<DirectoryEntry>,
    },
    DirectoryError {
        tab_id: u64,
        message: String,
    },
    ToggleSort(SortColumn),
    SelectSingle(usize),
    SelectRange(usize),
    ToggleSelect(usize),
    SelectAll,
    ClearSelection,
    BeginAddressEdit,
    UpdateAddressDraft(String),
    CancelAddressEdit,
    ToggleHiddenFiles,
    CopySelected,
    CutSelected,
    BeginRename,
    UpdateRenameDraft(String),
    CancelRename,
    ValidateRename,
    OpenPermanentDeleteDialog,
    CloseDialog,
    NewTab(Option<PathBuf>),
    CloseTab(usize),
    SwitchTab(usize),
    NextTab,
    OpenFilter,
    UpdateFilter(String),
    CloseFilter,
    SetTheme(ThemeMode),
    SetStatusNotice(Option<String>),
    NewTerminalTab {
        shell_name: String,
        shell_kind: ShellKind,
        cwd: PathBuf,
        sidebar_open: bool,
    },
    TerminalTitleChanged {
        tab_id: u64,
        pane_id: PaneId,
        title: String,
    },
    TerminalCwdChanged {
        tab_id: u64,
        pane_id: PaneId,
        cwd: PathBuf,
    },
    TerminalExited {
        tab_id: u64,
        pane_id: PaneId,
        code: i32,
    },
    TerminalRestarted {
        tab_id: u64,
        pane_id: PaneId,
    },
    ToggleTerminalSidebar,
    ToggleTerminalSidebarSync,
    SplitPane {
        axis: SplitAxis,
    },
    FocusPane(PaneId),
    FocusNextPane,
    FocusPrevPane,
    ClosePane(PaneId),
    ResizeSplit {
        first_pane: PaneId,
        ratio: f32,
    },
    OpenTerminalFind,
    UpdateTerminalFind(String),
    CloseTerminalFind,
    ToggleTerminalFindCase,
    ToggleTerminalFindRegex,
}

/// Applies an [`Action`] to [`AppState`] deterministically.
pub fn reduce(state: &mut AppState, action: Action) {
    match action {
        Action::Navigate(path) => {
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            if tab.current_path != path {
                let prev = std::mem::replace(&mut tab.current_path, path.clone());
                tab.back_stack.push(prev);
                tab.forward_stack.clear();
            }
            tab.selected_paths.clear();
            tab.focused_index = None;
            tab.anchor_index = None;
            tab.search_results = None;
            tab.search_active = false;
            tab.error_message = None;
            tab.is_loading = true;
            state.address_editing = false;
            state.address_draft = path.to_string_lossy().into_owned();
            state.rename = None;
        }
        Action::GoBack => {
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            if let Some(prev) = tab.back_stack.pop() {
                let current = std::mem::replace(&mut tab.current_path, prev.clone());
                tab.forward_stack.push(current);
                tab.selected_paths.clear();
                tab.focused_index = None;
                tab.anchor_index = None;
                tab.search_results = None;
                tab.error_message = None;
                tab.is_loading = true;
                state.address_editing = false;
                state.address_draft = prev.to_string_lossy().into_owned();
            }
        }
        Action::GoForward => {
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            if let Some(next) = tab.forward_stack.pop() {
                let current = std::mem::replace(&mut tab.current_path, next.clone());
                tab.back_stack.push(current);
                tab.selected_paths.clear();
                tab.focused_index = None;
                tab.anchor_index = None;
                tab.search_results = None;
                tab.error_message = None;
                tab.is_loading = true;
                state.address_editing = false;
                state.address_draft = next.to_string_lossy().into_owned();
            }
        }
        Action::GoUp => {
            let parent = state
                .current_explorer_tab()
                .and_then(|t| t.current_path.parent().map(PathBuf::from));
            if let Some(parent) = parent {
                reduce(state, Action::Navigate(parent));
            }
        }
        Action::SetLoading(loading) => {
            if let Some(tab) = state.current_explorer_tab_mut() {
                tab.is_loading = loading;
            }
        }
        Action::DirectoryLoaded {
            tab_id,
            path,
            mut entries,
        } => {
            if let Some(tab) = state
                .tabs
                .iter_mut()
                .find_map(|t| t.as_explorer_mut().filter(|e| e.id == tab_id))
            {
                sort_entries(&mut entries, tab.sort);
                tab.current_path = path;
                tab.entries = entries;
                tab.is_loading = false;
                tab.error_message = None;
                tab.selected_paths
                    .retain(|p| tab.entries.iter().any(|e| &e.path == p));
            }
        }
        Action::DirectoryError { tab_id, message } => {
            if let Some(tab) = state
                .tabs
                .iter_mut()
                .find_map(|t| t.as_explorer_mut().filter(|e| e.id == tab_id))
            {
                tab.is_loading = false;
                tab.error_message = Some(message);
            }
        }
        Action::ToggleSort(column) => {
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            if tab.sort.column == column {
                tab.sort.direction = match tab.sort.direction {
                    SortDirection::Ascending => SortDirection::Descending,
                    SortDirection::Descending => SortDirection::Ascending,
                };
            } else {
                tab.sort.column = column;
                tab.sort.direction = SortDirection::Ascending;
            }
            sort_entries(&mut tab.entries, tab.sort);
            state.last_explorer_sort = tab.sort;
        }
        Action::SelectSingle(idx) => {
            let show_hidden = state.show_hidden;
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            let visible: Vec<PathBuf> = tab
                .visible_entries(show_hidden)
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            if let Some(path) = visible.get(idx) {
                tab.selected_paths.clear();
                tab.selected_paths.insert(path.clone());
                tab.focused_index = Some(idx);
                tab.anchor_index = Some(idx);
            }
        }
        Action::SelectRange(idx) => {
            let show_hidden = state.show_hidden;
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            let visible: Vec<PathBuf> = tab
                .visible_entries(show_hidden)
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            if idx < visible.len() {
                let anchor = tab.anchor_index.unwrap_or(idx).min(visible.len() - 1);
                let (start, end) = if anchor <= idx {
                    (anchor, idx)
                } else {
                    (idx, anchor)
                };
                tab.selected_paths.clear();
                for path in &visible[start..=end] {
                    tab.selected_paths.insert(path.clone());
                }
                tab.focused_index = Some(idx);
            }
        }
        Action::ToggleSelect(idx) => {
            let show_hidden = state.show_hidden;
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            let visible: Vec<PathBuf> = tab
                .visible_entries(show_hidden)
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            if let Some(path) = visible.get(idx) {
                if !tab.selected_paths.remove(path) {
                    tab.selected_paths.insert(path.clone());
                }
                tab.focused_index = Some(idx);
                tab.anchor_index = Some(idx);
            }
        }
        Action::SelectAll => {
            let show_hidden = state.show_hidden;
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            let visible: Vec<PathBuf> = tab
                .visible_entries(show_hidden)
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            tab.selected_paths = visible.into_iter().collect();
        }
        Action::ClearSelection => {
            let Some(tab) = state.current_explorer_tab_mut() else {
                return;
            };
            tab.selected_paths.clear();
            tab.focused_index = None;
            tab.anchor_index = None;
        }
        Action::BeginAddressEdit => {
            let Some(tab) = state.current_explorer_tab() else {
                return;
            };
            state.address_draft = tab.current_path.to_string_lossy().into_owned();
            state.address_editing = true;
        }
        Action::UpdateAddressDraft(text) => {
            state.address_draft = text;
        }
        Action::CancelAddressEdit => {
            state.address_editing = false;
            if let Some(tab) = state.current_explorer_tab() {
                state.address_draft = tab.current_path.to_string_lossy().into_owned();
            }
        }
        Action::ToggleHiddenFiles => {
            state.show_hidden = !state.show_hidden;
        }
        Action::CopySelected => {
            let Some(tab) = state.current_explorer_tab() else {
                return;
            };
            let paths: Vec<PathBuf> = tab.selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.clipboard = Some(ClipboardState {
                    mode: ClipboardMode::Copy,
                    paths,
                });
            }
        }
        Action::CutSelected => {
            let Some(tab) = state.current_explorer_tab() else {
                return;
            };
            let paths: Vec<PathBuf> = tab.selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.clipboard = Some(ClipboardState {
                    mode: ClipboardMode::Cut,
                    paths,
                });
            }
        }
        Action::BeginRename => {
            let Some(tab) = state.current_explorer_tab() else {
                return;
            };
            if tab.selected_paths.len() == 1
                && let Some(path) = tab.selected_paths.iter().next()
            {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                state.rename = Some(RenameState {
                    target_path: path.clone(),
                    draft_name: name,
                    error: None,
                });
            }
        }
        Action::UpdateRenameDraft(draft) => {
            if let Some(rename) = &mut state.rename {
                rename.draft_name = draft;
                rename.error = None;
            }
        }
        Action::CancelRename => {
            state.rename = None;
        }
        Action::ValidateRename => {
            if let Some(rename) = &mut state.rename {
                match validate_windows_filename(&rename.draft_name) {
                    Ok(()) => rename.error = None,
                    Err(err) => rename.error = Some(err.to_string()),
                }
            }
        }
        Action::OpenPermanentDeleteDialog => {
            let Some(tab) = state.current_explorer_tab() else {
                return;
            };
            let paths: Vec<PathBuf> = tab.selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.dialog = DialogState::ConfirmPermanentDelete { paths };
            }
        }
        Action::CloseDialog => {
            state.dialog = DialogState::None;
        }
        Action::NewTab(path) => {
            let target = path.unwrap_or_else(|| match state.current_tab() {
                TabKind::Explorer(t) => t.current_path.clone(),
                TabKind::Terminal(t) => t
                    .focused_meta()
                    .map(|m| m.cwd.clone())
                    .unwrap_or_else(|| PathBuf::from(r"C:\")),
            });
            let sort = state
                .current_explorer_tab()
                .map(|t| t.sort)
                .unwrap_or(state.last_explorer_sort);
            let id = state.next_tab_id;
            state.next_tab_id += 1;
            let mut tab = TabState::new(id, target.clone(), sort);
            tab.is_loading = true;
            state.tabs.push(TabKind::Explorer(tab));
            state.active_tab = state.tabs.len() - 1;
            state.address_editing = false;
            state.address_draft = target.to_string_lossy().into_owned();
        }
        Action::CloseTab(index) => {
            if state.tabs.len() > 1 && index < state.tabs.len() {
                state.tabs.remove(index);
                if state.active_tab >= state.tabs.len() {
                    state.active_tab = state.tabs.len() - 1;
                }
                if let Some(tab) = state.current_explorer_tab() {
                    state.address_draft = tab.current_path.to_string_lossy().into_owned();
                }
            }
        }
        Action::SwitchTab(index) => {
            if index < state.tabs.len() {
                state.active_tab = index;
                state.address_editing = false;
                if let Some(tab) = state.current_explorer_tab() {
                    state.address_draft = tab.current_path.to_string_lossy().into_owned();
                }
                state.rename = None;
            }
        }
        Action::NextTab => {
            if !state.tabs.is_empty() {
                let next = (state.active_tab + 1) % state.tabs.len();
                reduce(state, Action::SwitchTab(next));
            }
        }
        Action::OpenFilter => {
            if let Some(tab) = state.current_explorer_tab_mut() {
                tab.filter_open = true;
            }
        }
        Action::UpdateFilter(query) => {
            if let Some(tab) = state.current_explorer_tab_mut() {
                tab.filter_query = query;
            }
        }
        Action::CloseFilter => {
            if let Some(tab) = state.current_explorer_tab_mut() {
                tab.filter_open = false;
                tab.filter_query.clear();
                tab.search_active = false;
                tab.search_results = None;
            }
        }
        Action::SetTheme(theme) => {
            state.theme = theme;
        }
        Action::SetStatusNotice(notice) => {
            state.status_notice = notice;
        }
        Action::NewTerminalTab {
            shell_name,
            shell_kind,
            cwd,
            sidebar_open,
        } => {
            let tab_id = state.next_tab_id;
            state.next_tab_id += 1;
            let pane_id = state.next_pane_id;
            state.next_pane_id += 1;
            let term = TerminalTabState::new(
                tab_id,
                pane_id,
                shell_name,
                shell_kind,
                cwd,
                sidebar_open,
            );
            state.tabs.push(TabKind::Terminal(term));
            state.active_tab = state.tabs.len() - 1;
            state.address_editing = false;
            state.rename = None;
        }
        Action::TerminalTitleChanged {
            tab_id,
            pane_id,
            title,
        } => {
            let clean = sanitize_terminal_title(&title);
            if let Some(pane) = find_terminal_pane_mut(state, tab_id, pane_id) {
                pane.title = if clean.is_empty() { None } else { Some(clean) };
            }
        }
        Action::TerminalCwdChanged {
            tab_id,
            pane_id,
            cwd,
        } => {
            if let Some(pane) = find_terminal_pane_mut(state, tab_id, pane_id) {
                pane.cwd = cwd;
            }
        }
        Action::TerminalExited {
            tab_id,
            pane_id,
            code,
        } => {
            if let Some(pane) = find_terminal_pane_mut(state, tab_id, pane_id) {
                pane.exited_code = Some(code);
            }
        }
        Action::TerminalRestarted { tab_id, pane_id } => {
            if let Some(pane) = find_terminal_pane_mut(state, tab_id, pane_id) {
                pane.exited_code = None;
                pane.title = None;
            }
        }
        Action::ToggleTerminalSidebar => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.sidebar_open = !tab.sidebar_open;
            }
        }
        Action::ToggleTerminalSidebarSync => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.sidebar_sync = !tab.sidebar_sync;
            }
        }
        Action::SplitPane { axis } => {
            let new_pane_id = state.next_pane_id;
            let split_ok = {
                let Some(tab) = state.current_terminal_tab_mut() else {
                    return;
                };
                let target = tab.focused_pane;
                let Some(source_meta) = tab.panes.get(&target).cloned() else {
                    return;
                };
                if tab.root.split(target, axis, new_pane_id) {
                    tab.panes.insert(
                        new_pane_id,
                        TerminalPaneMeta {
                            id: new_pane_id,
                            shell_name: source_meta.shell_name,
                            shell_kind: source_meta.shell_kind,
                            cwd: source_meta.cwd,
                            title: None,
                            exited_code: None,
                        },
                    );
                    tab.focused_pane = new_pane_id;
                    true
                } else {
                    false
                }
            };
            if split_ok {
                state.next_pane_id += 1;
            }
        }
        Action::FocusPane(pane_id) => {
            if let Some(tab) = state.current_terminal_tab_mut()
                && tab.panes.contains_key(&pane_id)
            {
                tab.focused_pane = pane_id;
            }
        }
        Action::FocusNextPane => {
            if let Some(tab) = state.current_terminal_tab_mut()
                && let Some(next) = tab.root.next_pane(tab.focused_pane)
            {
                tab.focused_pane = next;
            }
        }
        Action::FocusPrevPane => {
            if let Some(tab) = state.current_terminal_tab_mut()
                && let Some(prev) = tab.root.prev_pane(tab.focused_pane)
            {
                tab.focused_pane = prev;
            }
        }
        Action::ClosePane(pane_id) => {
            let active_idx = state.active_tab;
            let is_last_pane = state
                .current_terminal_tab()
                .map(|t| t.panes.len() <= 1 && t.panes.contains_key(&pane_id))
                .unwrap_or(false);
            if is_last_pane {
                reduce(state, Action::CloseTab(active_idx));
                return;
            }
            if let Some(tab) = state.current_terminal_tab_mut()
                && tab.panes.contains_key(&pane_id)
            {
                let fallback = tab
                    .root
                    .next_pane(pane_id)
                    .filter(|&id| id != pane_id)
                    .or_else(|| tab.root.prev_pane(pane_id).filter(|&id| id != pane_id));
                let root = std::mem::replace(&mut tab.root, SplitNode::Leaf(pane_id));
                if let Some(new_root) = root.remove(pane_id) {
                    tab.root = new_root;
                    tab.panes.remove(&pane_id);
                    if tab.focused_pane == pane_id
                        && let Some(next_id) = fallback
                    {
                        tab.focused_pane = next_id;
                    }
                }
            }
        }
        Action::ResizeSplit { first_pane, ratio } => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.root.set_ratio(first_pane, ratio);
            }
        }
        Action::OpenTerminalFind => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.find_open = true;
            }
        }
        Action::UpdateTerminalFind(query) => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.find_query = query;
            }
        }
        Action::CloseTerminalFind => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.find_open = false;
            }
        }
        Action::ToggleTerminalFindCase => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.find_case_sensitive = !tab.find_case_sensitive;
            }
        }
        Action::ToggleTerminalFindRegex => {
            if let Some(tab) = state.current_terminal_tab_mut() {
                tab.find_regex = !tab.find_regex;
            }
        }
    }
}

fn find_terminal_pane_mut(
    state: &mut AppState,
    tab_id: u64,
    pane_id: PaneId,
) -> Option<&mut TerminalPaneMeta> {
    state
        .tabs
        .iter_mut()
        .find_map(|t| t.as_terminal_mut().filter(|term| term.id == tab_id))
        .and_then(|term| term.panes.get_mut(&pane_id))
}
