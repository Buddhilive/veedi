pub mod action;
pub mod validation;

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::fs::{DirectoryEntry, DriveInfo, EntryKind, QuickAccessItem};

/// Column used to sort the main file table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortColumn {
    #[default]
    Name,
    Size,
    Type,
    DateModified,
}

/// Sort direction for the active column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

/// Active sort state for a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SortState {
    pub column: SortColumn,
    pub direction: SortDirection,
}

/// User-selectable color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Clipboard operation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

/// Pending file clipboard state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardState {
    pub mode: ClipboardMode,
    pub paths: Vec<PathBuf>,
}

/// Active inline rename session in the file table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameState {
    pub target_path: PathBuf,
    pub draft_name: String,
    pub error: Option<String>,
}

/// Active modal dialog state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DialogState {
    #[default]
    None,
    ConfirmPermanentDelete {
        paths: Vec<PathBuf>,
    },
    ResolveConflict {
        source: PathBuf,
        destination: PathBuf,
        is_move: bool,
    },
}

/// State for a single explorer tab.
#[derive(Debug, Clone)]
pub struct TabState {
    pub id: u64,
    pub current_path: PathBuf,
    pub back_stack: Vec<PathBuf>,
    pub forward_stack: Vec<PathBuf>,
    pub entries: Vec<DirectoryEntry>,
    pub selected_paths: HashSet<PathBuf>,
    pub focused_index: Option<usize>,
    pub anchor_index: Option<usize>,
    pub sort: SortState,
    pub filter_open: bool,
    pub filter_query: String,
    pub search_active: bool,
    pub search_results: Option<Vec<DirectoryEntry>>,
    pub is_loading: bool,
    pub error_message: Option<String>,
}

impl TabState {
    pub fn new(id: u64, initial_path: PathBuf, sort: SortState) -> Self {
        Self {
            id,
            current_path: initial_path,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            entries: Vec::new(),
            selected_paths: HashSet::new(),
            focused_index: None,
            anchor_index: None,
            sort,
            filter_open: false,
            filter_query: String::new(),
            search_active: false,
            search_results: None,
            is_loading: false,
            error_message: None,
        }
    }

    /// Returns visible entries after applying hidden-file visibility and active filter/search.
    pub fn visible_entries(&self, show_hidden: bool) -> Vec<&DirectoryEntry> {
        let source = self.search_results.as_deref().unwrap_or(&self.entries);
        let query = self.filter_query.trim().to_ascii_lowercase();

        source
            .iter()
            .filter(|entry| show_hidden || (!entry.is_hidden && !entry.is_system))
            .filter(|entry| query.is_empty() || entry.name.to_ascii_lowercase().contains(&query))
            .collect()
    }

    /// Returns a human-readable tab title derived from the current directory name.
    pub fn title(&self) -> String {
        self.current_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.current_path.to_string_lossy().into_owned())
    }
}

/// Root application state rendered by CPUI.
#[derive(Debug, Clone)]
pub struct AppState {
    pub tabs: Vec<TabState>,
    pub active_tab: usize,
    pub next_tab_id: u64,
    pub drives: Vec<DriveInfo>,
    pub quick_access: Vec<QuickAccessItem>,
    pub show_hidden: bool,
    pub theme: ThemeMode,
    pub sidebar_width: f32,
    pub address_editing: bool,
    pub address_draft: String,
    pub clipboard: Option<ClipboardState>,
    pub rename: Option<RenameState>,
    pub dialog: DialogState,
    pub status_notice: Option<String>,
}

impl AppState {
    pub fn new(
        initial_path: PathBuf,
        show_hidden: bool,
        theme: ThemeMode,
        sidebar_width: f32,
    ) -> Self {
        let addr = initial_path.to_string_lossy().into_owned();
        let tab = TabState::new(1, initial_path, SortState::default());
        Self {
            tabs: vec![tab],
            active_tab: 0,
            next_tab_id: 2,
            drives: Vec::new(),
            quick_access: Vec::new(),
            show_hidden,
            theme,
            sidebar_width,
            address_editing: false,
            address_draft: addr,
            clipboard: None,
            rename: None,
            dialog: DialogState::None,
            status_notice: None,
        }
    }

    pub fn current_tab(&self) -> &TabState {
        &self.tabs[self.active_tab]
    }

    pub fn current_tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.active_tab]
    }
}

/// Deterministic comparison for sorting entries (directories grouped before files).
pub fn sort_entries(entries: &mut [DirectoryEntry], sort: SortState) {
    entries.sort_by(|a, b| {
        let a_is_dir = matches!(a.kind, EntryKind::Directory);
        let b_is_dir = matches!(b.kind, EntryKind::Directory);
        if a_is_dir != b_is_dir {
            return b_is_dir.cmp(&a_is_dir);
        }

        let ord = match sort.column {
            SortColumn::Name => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
            SortColumn::Size => a.size.cmp(&b.size),
            SortColumn::Type => a
                .type_label
                .to_ascii_lowercase()
                .cmp(&b.type_label.to_ascii_lowercase()),
            SortColumn::DateModified => a.modified.cmp(&b.modified),
        };

        let ordered = match sort.direction {
            SortDirection::Ascending => ord,
            SortDirection::Descending => ord.reverse(),
        };

        ordered.then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
}
