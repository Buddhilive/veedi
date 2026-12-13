use std::path::PathBuf;

use crate::fs::DirectoryEntry;
use crate::state::validation::validate_windows_filename;
use crate::state::{
    AppState, ClipboardMode, ClipboardState, DialogState, RenameState, SortColumn, SortDirection,
    TabState, ThemeMode, sort_entries,
};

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
}

/// Applies an [`Action`] to [`AppState`] deterministically.
pub fn reduce(state: &mut AppState, action: Action) {
    match action {
        Action::Navigate(path) => {
            let tab = state.current_tab_mut();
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
            let tab = state.current_tab_mut();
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
            let tab = state.current_tab_mut();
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
            if let Some(parent) = state.current_tab().current_path.parent().map(PathBuf::from) {
                reduce(state, Action::Navigate(parent));
            }
        }
        Action::SetLoading(loading) => {
            state.current_tab_mut().is_loading = loading;
        }
        Action::DirectoryLoaded {
            tab_id,
            path,
            mut entries,
        } => {
            if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == tab_id) {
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
            if let Some(tab) = state.tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.is_loading = false;
                tab.error_message = Some(message);
            }
        }
        Action::ToggleSort(column) => {
            let tab = state.current_tab_mut();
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
        }
        Action::SelectSingle(idx) => {
            let show_hidden = state.show_hidden;
            let tab = state.current_tab_mut();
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
            let tab = state.current_tab_mut();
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
            let tab = state.current_tab_mut();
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
            let tab = state.current_tab_mut();
            let visible: Vec<PathBuf> = tab
                .visible_entries(show_hidden)
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            tab.selected_paths = visible.into_iter().collect();
        }
        Action::ClearSelection => {
            let tab = state.current_tab_mut();
            tab.selected_paths.clear();
            tab.focused_index = None;
            tab.anchor_index = None;
        }
        Action::BeginAddressEdit => {
            state.address_editing = true;
            state.address_draft = state
                .current_tab()
                .current_path
                .to_string_lossy()
                .into_owned();
        }
        Action::UpdateAddressDraft(text) => {
            state.address_draft = text;
        }
        Action::CancelAddressEdit => {
            state.address_editing = false;
            state.address_draft = state
                .current_tab()
                .current_path
                .to_string_lossy()
                .into_owned();
        }
        Action::ToggleHiddenFiles => {
            state.show_hidden = !state.show_hidden;
        }
        Action::CopySelected => {
            let paths: Vec<PathBuf> = state.current_tab().selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.clipboard = Some(ClipboardState {
                    mode: ClipboardMode::Copy,
                    paths,
                });
            }
        }
        Action::CutSelected => {
            let paths: Vec<PathBuf> = state.current_tab().selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.clipboard = Some(ClipboardState {
                    mode: ClipboardMode::Cut,
                    paths,
                });
            }
        }
        Action::BeginRename => {
            let tab = state.current_tab();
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
            let paths: Vec<PathBuf> = state.current_tab().selected_paths.iter().cloned().collect();
            if !paths.is_empty() {
                state.dialog = DialogState::ConfirmPermanentDelete { paths };
            }
        }
        Action::CloseDialog => {
            state.dialog = DialogState::None;
        }
        Action::NewTab(path) => {
            let target = path.unwrap_or_else(|| state.current_tab().current_path.clone());
            let sort = state.current_tab().sort;
            let id = state.next_tab_id;
            state.next_tab_id += 1;
            let mut tab = TabState::new(id, target.clone(), sort);
            tab.is_loading = true;
            state.tabs.push(tab);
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
                state.address_draft = state
                    .current_tab()
                    .current_path
                    .to_string_lossy()
                    .into_owned();
            }
        }
        Action::SwitchTab(index) => {
            if index < state.tabs.len() {
                state.active_tab = index;
                state.address_editing = false;
                state.address_draft = state
                    .current_tab()
                    .current_path
                    .to_string_lossy()
                    .into_owned();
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
            state.current_tab_mut().filter_open = true;
        }
        Action::UpdateFilter(query) => {
            state.current_tab_mut().filter_query = query;
        }
        Action::CloseFilter => {
            let tab = state.current_tab_mut();
            tab.filter_open = false;
            tab.filter_query.clear();
            tab.search_active = false;
            tab.search_results = None;
        }
        Action::SetTheme(theme) => {
            state.theme = theme;
        }
        Action::SetStatusNotice(notice) => {
            state.status_notice = notice;
        }
    }
}
