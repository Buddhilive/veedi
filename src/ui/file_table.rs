use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use cpui::{Align, Sort, TableColumn, Ui};

use crate::app::ExplorerApp;
use crate::fs::{DirectoryEntry, EntryKind};
use crate::ops::{ConflictPolicy, FileOpRequest};
use crate::state::action::{Action, reduce};
use crate::state::{ClipboardMode, SortColumn, SortDirection};

/// Renders the virtualized sortable `Table` for directory entries and context menu actions.
pub fn render_file_table(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let show_hidden = app.state.show_hidden;
    let Some(tab) = app.state.current_explorer_tab() else {
        return;
    };
    let is_loading = tab.is_loading;
    let error_msg = tab.error_message.clone();
    let current_path = tab.current_path.clone();

    if let Some(err) = error_msg {
        ui.column().w_fill().h_fill().p(24).gap(8).children(|ui| {
            ui.alert(format!("Unable to open {}", current_path.display()))
                .danger();
            ui.text(err).muted();
            if ui.button("Retry").clicked() {
                app.refresh_current();
            }
        });
        return;
    }

    let visible: Vec<DirectoryEntry> = app
        .state
        .current_explorer_tab()
        .map(|t| t.visible_entries(show_hidden).into_iter().cloned().collect())
        .unwrap_or_default();

    if is_loading && visible.is_empty() {
        ui.column().w_fill().h_fill().p(24).gap(8).children(|ui| {
            ui.spinner();
            ui.text("Loading directory...").muted();
        });
        return;
    }

    if visible.is_empty() {
        ui.empty("This folder is empty");
        return;
    }

    let columns = [
        TableColumn::new("Name").w_fill().sortable().resizable(),
        TableColumn::new("Size")
            .w(110)
            .align(Align::End)
            .sortable()
            .resizable(),
        TableColumn::new("Type").w(130).sortable().resizable(),
        TableColumn::new("Date Modified")
            .w(160)
            .sortable()
            .resizable(),
    ];

    let (sort_col, sort_dir) = app
        .state
        .current_explorer_tab()
        .map(|t| (t.sort.column, t.sort.direction))
        .unwrap_or_default();
    let mut cpui_sort = Some(to_cpui_sort(sort_col, sort_dir));

    let table_resp = ui
        .table(&columns, visible.len())
        .h_fill()
        .selection(&mut app.table_selected_rows)
        .sort(&mut cpui_sort)
        .show(|row, idx| {
            let entry = &visible[idx];
            let prefix = match entry.kind {
                EntryKind::Directory => "[DIR] ",
                EntryKind::Symlink => "[LNK] ",
                EntryKind::File => "",
            };
            row.text(format!("{prefix}{}", entry.name));
            if matches!(entry.kind, EntryKind::File) {
                row.text(format_bytes(entry.size)).muted();
            } else {
                row.text("—").muted();
            }
            row.text(&entry.type_label).muted();
            row.text(format_timestamp(entry.modified)).muted();
        });

    // Sync selected row indices into AppState::selected_paths.
    if table_resp.changed() {
        let selected_paths = app
            .table_selected_rows
            .iter()
            .filter_map(|&idx| visible.get(idx).map(|e| e.path.clone()))
            .collect();
        if let Some(tab) = app.state.current_explorer_tab_mut() {
            tab.selected_paths = selected_paths;
        }
    }

    if table_resp.sort_changed()
        && let Some(new_sort) = cpui_sort
    {
        let col = match new_sort.column {
            0 => SortColumn::Name,
            1 => SortColumn::Size,
            2 => SortColumn::Type,
            _ => SortColumn::DateModified,
        };
        reduce(&mut app.state, Action::ToggleSort(col));
    }

    let mut open_entry: Option<DirectoryEntry> = None;
    if let Some(idx) = table_resp.activated()
        && let Some(entry) = visible.get(idx)
    {
        open_entry = Some(entry.clone());
    }

    let mut open_in_new_tab: Option<PathBuf> = None;
    let mut open_terminal_at: Option<PathBuf> = None;
    let mut trigger_paste = false;
    let mut trigger_trash = false;

    let (has_selection, single_dir) = if let Some(tab) = app.state.current_explorer_tab() {
        let has_sel = !tab.selected_paths.is_empty();
        let single = if tab.selected_paths.len() == 1 {
            tab.selected_paths
                .iter()
                .next()
                .and_then(|p| visible.iter().find(|e| &e.path == p))
                .filter(|e| matches!(e.kind, EntryKind::Directory))
                .map(|e| e.path.clone())
        } else {
            None
        };
        (has_sel, single)
    } else {
        (false, None)
    };

    let can_paste = app.state.clipboard.is_some();

    ui.context_menu(&table_resp.response()).children(|ui| {
        if has_selection {
            if ui.menu_item("Open").clicked()
                && let Some(&first_idx) = app.table_selected_rows.iter().next()
                && let Some(entry) = visible.get(first_idx)
            {
                open_entry = Some(entry.clone());
            }
            if let Some(dir_path) = &single_dir
                && ui.menu_item("Open in New Tab").clicked()
            {
                open_in_new_tab = Some(dir_path.clone());
            }
            if let Some(dir_path) = &single_dir
                && ui.menu_item("Open Terminal Here").clicked()
            {
                open_terminal_at = Some(dir_path.clone());
            }
            ui.menu_separator();
            if ui.menu_item("Copy").clicked() {
                reduce(&mut app.state, Action::CopySelected);
            }
            if ui.menu_item("Cut").clicked() {
                reduce(&mut app.state, Action::CutSelected);
            }
        }
        if can_paste && ui.menu_item("Paste").clicked() {
            trigger_paste = true;
        }
        if !has_selection && ui.menu_item("Open Terminal Here").clicked() {
            open_terminal_at = Some(current_path.clone());
        }
        if has_selection {
            ui.menu_separator();
            if app
                .state
                .current_explorer_tab()
                .is_some_and(|t| t.selected_paths.len() == 1)
                && ui.menu_item("Rename").clicked()
            {
                reduce(&mut app.state, Action::BeginRename);
            }
            if ui.menu_item("Delete").danger().clicked() {
                trigger_trash = true;
            }
            if ui.menu_item("Delete Permanently").danger().clicked() {
                reduce(&mut app.state, Action::OpenPermanentDeleteDialog);
            }
        }
    });

    if let Some(entry) = open_entry {
        match entry.kind {
            EntryKind::Directory => app.navigate_to(entry.path),
            EntryKind::File | EntryKind::Symlink => {
                if let Err(err) = app.shell.open_file(&entry.path) {
                    reduce(
                        &mut app.state,
                        Action::SetStatusNotice(Some(format!("Failed to open file: {err}"))),
                    );
                }
            }
        }
    }

    if let Some(dir_path) = open_in_new_tab {
        reduce(&mut app.state, Action::NewTab(Some(dir_path.clone())));
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, dir_path);
        }
    } else if let Some(dir_path) = open_terminal_at {
        app.open_terminal_tab(None, Some(dir_path));
    }

    if trigger_paste {
        dispatch_paste(app);
    }
    if trigger_trash {
        dispatch_trash(app);
    }
}

pub fn dispatch_paste(app: &mut ExplorerApp) {
    let Some(clip) = app.state.clipboard.clone() else {
        return;
    };
    let Some(dest_dir) = app
        .state
        .current_explorer_tab()
        .map(|t| t.current_path.clone())
    else {
        return;
    };
    let req = match clip.mode {
        ClipboardMode::Copy => FileOpRequest::Copy {
            sources: clip.paths,
            destination_dir: dest_dir,
            policy: ConflictPolicy::Prompt,
        },
        ClipboardMode::Cut => {
            app.state.clipboard = None;
            FileOpRequest::Move {
                sources: clip.paths,
                destination_dir: dest_dir,
                policy: ConflictPolicy::Prompt,
            }
        }
    };
    app.worker.request_file_op(req);
}

pub fn dispatch_trash(app: &mut ExplorerApp) {
    let paths: Vec<PathBuf> = app
        .state
        .current_explorer_tab()
        .map(|t| t.selected_paths.iter().cloned().collect())
        .unwrap_or_default();
    if !paths.is_empty() {
        app.worker
            .request_file_op(FileOpRequest::MoveToTrash { paths });
    }
}

fn to_cpui_sort(column: SortColumn, direction: SortDirection) -> Sort {
    let col = match column {
        SortColumn::Name => 0,
        SortColumn::Size => 1,
        SortColumn::Type => 2,
        SortColumn::DateModified => 3,
    };
    match direction {
        SortDirection::Ascending => Sort::ascending(col),
        SortDirection::Descending => Sort::descending(col),
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn format_timestamp(time: Option<std::time::SystemTime>) -> String {
    let Some(t) = time else {
        return "—".to_string();
    };
    let Ok(dur) = t.duration_since(UNIX_EPOCH) else {
        return "—".to_string();
    };
    let secs = dur.as_secs();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hours = rem / 3600;
    let mins = (rem % 3600) / 60;
    format!("Day {days} {hours:02}:{mins:02}")
}
