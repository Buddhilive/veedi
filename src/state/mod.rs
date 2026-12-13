pub mod action;
pub mod validation;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::fs::{DirectoryEntry, DriveInfo, EntryKind, QuickAccessItem};
use crate::terminal::quoting::ShellKind;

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

/// Unique identifier for a terminal pane within a terminal tab.
pub type PaneId = u64;

/// Orientation of a split container in a terminal tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

/// Recursive binary split tree for terminal panes inside a [`TerminalTabState`].
#[derive(Debug, Clone, PartialEq)]
pub enum SplitNode {
    Leaf(PaneId),
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    /// Splits `target` leaf into a `Split` with `first = Leaf(target)` and `second = Leaf(new_pane)`.
    pub fn split(&mut self, target: PaneId, axis: SplitAxis, new_pane: PaneId) -> bool {
        match self {
            Self::Leaf(id) if *id == target => {
                *self = Self::Split {
                    axis,
                    ratio: 0.5,
                    first: Box::new(Self::Leaf(target)),
                    second: Box::new(Self::Leaf(new_pane)),
                };
                true
            }
            Self::Leaf(_) => false,
            Self::Split { first, second, .. } => {
                first.split(target, axis, new_pane) || second.split(target, axis, new_pane)
            }
        }
    }

    /// Removes `target` leaf, collapsing its parent `Split` into the surviving sibling.
    /// Returns `None` if `self` is `Leaf(target)`.
    pub fn remove(self, target: PaneId) -> Option<Self> {
        match self {
            Self::Leaf(id) if id == target => None,
            Self::Leaf(_) => Some(self),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let in_first = first.contains(target);
                let in_second = second.contains(target);
                if in_first {
                    match first.remove(target) {
                        Some(new_first) => Some(Self::Split {
                            axis,
                            ratio,
                            first: Box::new(new_first),
                            second,
                        }),
                        None => Some(*second),
                    }
                } else if in_second {
                    match second.remove(target) {
                        Some(new_second) => Some(Self::Split {
                            axis,
                            ratio,
                            first,
                            second: Box::new(new_second),
                        }),
                        None => Some(*first),
                    }
                } else {
                    Some(Self::Split {
                        axis,
                        ratio,
                        first,
                        second,
                    })
                }
            }
        }
    }

    /// Returns `true` if `target` exists in this subtree.
    pub fn contains(&self, target: PaneId) -> bool {
        match self {
            Self::Leaf(id) => *id == target,
            Self::Split { first, second, .. } => first.contains(target) || second.contains(target),
        }
    }

    /// Returns all pane IDs in pre-order traversal.
    pub fn all_panes(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_panes(&mut out);
        out
    }

    fn collect_panes(&self, out: &mut Vec<PaneId>) {
        match self {
            Self::Leaf(id) => out.push(*id),
            Self::Split { first, second, .. } => {
                first.collect_panes(out);
                second.collect_panes(out);
            }
        }
    }

    /// Returns the next pane in pre-order traversal after `current`.
    pub fn next_pane(&self, current: PaneId) -> Option<PaneId> {
        let panes = self.all_panes();
        let idx = panes.iter().position(|&id| id == current)?;
        Some(panes[(idx + 1) % panes.len()])
    }

    /// Returns the previous pane in pre-order traversal before `current`.
    pub fn prev_pane(&self, current: PaneId) -> Option<PaneId> {
        let panes = self.all_panes();
        let idx = panes.iter().position(|&id| id == current)?;
        let prev = if idx == 0 { panes.len() - 1 } else { idx - 1 };
        Some(panes[prev])
    }

    /// Clamps and updates the split ratio on the node whose `first` child contains `first_pane`.
    pub fn set_ratio(&mut self, first_pane: PaneId, ratio: f32) -> bool {
        if !ratio.is_finite() {
            return false;
        }
        let clamped = ratio.clamp(0.15, 0.85);
        match self {
            Self::Leaf(_) => false,
            Self::Split {
                ratio: r,
                first,
                second,
                ..
            } => {
                if first.contains(first_pane) && !first.set_ratio(first_pane, clamped) {
                    *r = clamped;
                    return true;
                }
                second.set_ratio(first_pane, clamped)
            }
        }
    }
}

/// Lightweight metadata for a single terminal pane (PTY/VT grid live in `PtyManager`).
#[derive(Debug, Clone)]
pub struct TerminalPaneMeta {
    pub id: PaneId,
    pub shell_name: String,
    pub shell_kind: ShellKind,
    pub cwd: PathBuf,
    pub title: Option<String>,
    pub exited_code: Option<i32>,
}

/// State for a single terminal tab, supporting split panes and a MobaXterm sidebar.
#[derive(Debug, Clone)]
pub struct TerminalTabState {
    pub id: u64,
    pub root: SplitNode,
    pub focused_pane: PaneId,
    pub panes: HashMap<PaneId, TerminalPaneMeta>,
    pub sidebar_open: bool,
    pub sidebar_sync: bool,
    pub find_open: bool,
    pub find_query: String,
    pub find_case_sensitive: bool,
    pub find_regex: bool,
}

impl TerminalTabState {
    pub fn new(
        id: u64,
        pane_id: PaneId,
        shell_name: String,
        shell_kind: ShellKind,
        cwd: PathBuf,
        sidebar_open: bool,
    ) -> Self {
        let mut panes = HashMap::new();
        panes.insert(
            pane_id,
            TerminalPaneMeta {
                id: pane_id,
                shell_name,
                shell_kind,
                cwd,
                title: None,
                exited_code: None,
            },
        );
        Self {
            id,
            root: SplitNode::Leaf(pane_id),
            focused_pane: pane_id,
            panes,
            sidebar_open,
            sidebar_sync: true,
            find_open: false,
            find_query: String::new(),
            find_case_sensitive: false,
            find_regex: false,
        }
    }

    pub fn focused_meta(&self) -> Option<&TerminalPaneMeta> {
        self.panes.get(&self.focused_pane)
    }

    pub fn focused_meta_mut(&mut self) -> Option<&mut TerminalPaneMeta> {
        self.panes.get_mut(&self.focused_pane)
    }

    /// Returns a human-readable tab title from the focused pane's OSC title or shell + CWD.
    pub fn title(&self) -> String {
        if let Some(meta) = self.focused_meta() {
            if let Some(osc_title) = meta.title.as_deref().filter(|s| !s.is_empty()) {
                return osc_title.to_string();
            }
            let leaf = meta
                .cwd
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| meta.cwd.to_string_lossy().into_owned());
            return format!("{} — {}", meta.shell_name, leaf);
        }
        "Terminal".to_string()
    }
}

/// Heterogeneous tab kind in the unified tab bar.
#[derive(Debug, Clone)]
pub enum TabKind {
    Explorer(TabState),
    Terminal(TerminalTabState),
}

impl TabKind {
    pub fn id(&self) -> u64 {
        match self {
            Self::Explorer(t) => t.id,
            Self::Terminal(t) => t.id,
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::Explorer(t) => t.title(),
            Self::Terminal(t) => t.title(),
        }
    }

    pub fn is_explorer(&self) -> bool {
        matches!(self, Self::Explorer(_))
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Terminal(_))
    }

    pub fn as_explorer(&self) -> Option<&TabState> {
        match self {
            Self::Explorer(t) => Some(t),
            Self::Terminal(_) => None,
        }
    }

    pub fn as_explorer_mut(&mut self) -> Option<&mut TabState> {
        match self {
            Self::Explorer(t) => Some(t),
            Self::Terminal(_) => None,
        }
    }

    pub fn as_terminal(&self) -> Option<&TerminalTabState> {
        match self {
            Self::Terminal(t) => Some(t),
            Self::Explorer(_) => None,
        }
    }

    pub fn as_terminal_mut(&mut self) -> Option<&mut TerminalTabState> {
        match self {
            Self::Terminal(t) => Some(t),
            Self::Explorer(_) => None,
        }
    }
}

/// Root application state rendered by CPUI.
#[derive(Debug, Clone)]
pub struct AppState {
    pub tabs: Vec<TabKind>,
    pub active_tab: usize,
    pub next_tab_id: u64,
    pub next_pane_id: u64,
    pub last_explorer_sort: SortState,
    pub drives: Vec<DriveInfo>,
    pub quick_access: Vec<QuickAccessItem>,
    pub show_hidden: bool,
    pub theme: ThemeMode,
    pub sidebar_width: f32,
    pub term_sidebar_width: f32,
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
        let tab = TabKind::Explorer(TabState::new(1, initial_path, SortState::default()));
        Self {
            tabs: vec![tab],
            active_tab: 0,
            next_tab_id: 2,
            next_pane_id: 1,
            last_explorer_sort: SortState::default(),
            drives: Vec::new(),
            quick_access: Vec::new(),
            show_hidden,
            theme,
            sidebar_width,
            term_sidebar_width: sidebar_width,
            address_editing: false,
            address_draft: addr,
            clipboard: None,
            rename: None,
            dialog: DialogState::None,
            status_notice: None,
        }
    }

    pub fn current_tab(&self) -> &TabKind {
        &self.tabs[self.active_tab]
    }

    pub fn current_tab_mut(&mut self) -> &mut TabKind {
        &mut self.tabs[self.active_tab]
    }

    pub fn current_explorer_tab(&self) -> Option<&TabState> {
        self.current_tab().as_explorer()
    }

    pub fn current_explorer_tab_mut(&mut self) -> Option<&mut TabState> {
        self.current_tab_mut().as_explorer_mut()
    }

    pub fn current_terminal_tab(&self) -> Option<&TerminalTabState> {
        self.current_tab().as_terminal()
    }

    pub fn current_terminal_tab_mut(&mut self) -> Option<&mut TerminalTabState> {
        self.current_tab_mut().as_terminal_mut()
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
