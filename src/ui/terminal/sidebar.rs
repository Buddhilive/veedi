use std::collections::BTreeSet;
use std::path::PathBuf;

use cpui::{IconName, Ui};

use crate::app::ExplorerApp;
use crate::state::action::{Action, reduce};
use crate::terminal::quoting::{format_cd_command, quote_path_for_shell};

/// Renders the MobaXterm-style collapsible & CWD-synced directory sidebar for a Terminal tab.
pub fn render_terminal_sidebar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let Some(term) = app.state.current_terminal_tab() else {
        return;
    };
    let focused_pane = term.focused_pane;
    let shell_kind = term
        .focused_meta()
        .map(|m| m.shell_kind)
        .unwrap_or(crate::terminal::quoting::ShellKind::PowerShell);
    let cwd = term.focused_meta().map(|m| m.cwd.clone());
    let sync = term.sidebar_sync;

    if sync
        && let Some(ref cwd_path) = cwd
        && app.tree_selected.as_ref() != Some(cwd_path)
    {
        app.tree_selected = Some(cwd_path.clone());
        // Expand ancestors up to drive root so synced folder is visible.
        let mut cur = cwd_path.parent();
        while let Some(p) = cur {
            if app.tree_expanded.insert(p.to_path_buf())
                && !app.tree_children.contains_key(p)
            {
                app.worker
                    .request_tree_children(p.to_path_buf(), app.state.show_hidden);
            }
            cur = p.parent();
        }
    }

    let mut cd_target: Option<PathBuf> = None;
    let mut insert_target: Option<PathBuf> = None;
    let mut open_explorer_target: Option<PathBuf> = None;
    let mut newly_expanded: Vec<PathBuf> = Vec::new();
    let prev_expanded = app.tree_expanded.clone();

    let quick_access = app.state.quick_access.clone();
    let drives = app.state.drives.clone();
    let tree_children = &app.tree_children;

    ui.column().w_fill().h_fill().p(8).gap(6).children(|ui| {
        ui.row().w_fill().gap(4).children(|ui| {
            ui.text("Folders").muted();
            ui.spacer();
            if let Some(sel) = app.tree_selected.clone()
                && ui
                    .button("cd")
                    .ghost()
                    .tooltip("Change terminal directory to selected folder")
                    .clicked()
            {
                cd_target = Some(sel);
            }
            if let Some(sel) = app.tree_selected.clone()
                && ui
                    .button("Path")
                    .ghost()
                    .tooltip("Insert quoted path into terminal")
                    .clicked()
            {
                insert_target = Some(sel);
            }
        });

        ui.tree(&mut app.tree_selected)
            .expanded(&mut app.tree_expanded)
            .children(|tree| {
                for item in &quick_access {
                    let resp = tree
                        .item(item.path.clone(), &item.name)
                        .icon(IconName::Folder)
                        .show();
                    if resp.double_clicked() {
                        cd_target = Some(item.path.clone());
                    }
                }
                for drive in &drives {
                    let children = tree_children.get(&drive.root);
                    let resp = tree
                        .item(drive.root.clone(), &drive.label)
                        .icon(IconName::HardDrive)
                        .children(|sub| {
                            if let Some(dirs) = children {
                                for child in dirs {
                                    let label = child
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| child.to_string_lossy().into_owned());
                                    let c_resp = sub
                                        .item(child.clone(), label)
                                        .icon(IconName::Folder)
                                        .show();
                                    if c_resp.double_clicked() {
                                        cd_target = Some(child.clone());
                                    }
                                }
                            }
                        });
                    if resp.double_clicked() {
                        cd_target = Some(drive.root.clone());
                    }
                }
            });

        if let Some(sel) = app.tree_selected.clone()
            && ui
                .button("Open in Explorer Tab")
                .ghost()
                .clicked()
        {
            open_explorer_target = Some(sel);
        }
    });

    let added: BTreeSet<PathBuf> = app
        .tree_expanded
        .difference(&prev_expanded)
        .cloned()
        .collect();
    for path in added {
        if !app.tree_children.contains_key(&path) {
            newly_expanded.push(path);
        }
    }
    for path in newly_expanded {
        app.worker
            .request_tree_children(path, app.state.show_hidden);
    }

    if let Some(path) = cd_target
        && let Ok(cmd) = format_cd_command(&path, shell_kind)
    {
        app.pty.write_pane(focused_pane, format!("{cmd}\r").as_bytes());
    }
    if let Some(path) = insert_target
        && let Ok(quoted) = quote_path_for_shell(&path, shell_kind)
    {
        app.pty.write_pane(focused_pane, quoted.as_bytes());
    }
    if let Some(path) = open_explorer_target {
        reduce(&mut app.state, Action::NewTab(Some(path.clone())));
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, path);
        }
    }
}
