use std::collections::BTreeSet;
use std::path::PathBuf;

use cpui::{IconName, Ui};

use crate::app::ExplorerApp;

/// Renders the resizable left sidebar `Tree` with Quick Access folders and Windows drives.
pub fn render_sidebar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let mut next_nav: Option<PathBuf> = None;
    let mut newly_expanded: Vec<PathBuf> = Vec::new();
    let prev_expanded = app.tree_expanded.clone();

    let quick_access = app.state.quick_access.clone();
    let drives = app.state.drives.clone();
    let tree_children = &app.tree_children;

    ui.column().w_fill().h_fill().p(8).gap(8).children(|ui| {
        ui.text("Quick Access").muted();
        ui.tree(&mut app.tree_selected)
            .expanded(&mut app.tree_expanded)
            .children(|tree| {
                for item in &quick_access {
                    let resp = tree
                        .item(item.path.clone(), &item.name)
                        .icon(IconName::Folder)
                        .show();
                    if resp.clicked() {
                        next_nav = Some(item.path.clone());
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
                                    let grand = tree_children.get(child);
                                    let c_resp = sub
                                        .item(child.clone(), label)
                                        .icon(IconName::Folder)
                                        .children(|sub2| {
                                            if let Some(gdirs) = grand {
                                                for g in gdirs {
                                                    let glabel = g
                                                        .file_name()
                                                        .map(|n| n.to_string_lossy().into_owned())
                                                        .unwrap_or_default();
                                                    if sub2
                                                        .item(g.clone(), glabel)
                                                        .icon(IconName::Folder)
                                                        .show()
                                                        .clicked()
                                                    {
                                                        next_nav = Some(g.clone());
                                                    }
                                                }
                                            }
                                        });
                                    if c_resp.clicked() {
                                        next_nav = Some(child.clone());
                                    }
                                }
                            }
                        });
                    if resp.clicked() {
                        next_nav = Some(drive.root.clone());
                    }
                }
            });
    });

    // Lazy-load newly expanded folder children off-thread.
    let diff: BTreeSet<PathBuf> = app
        .tree_expanded
        .difference(&prev_expanded)
        .cloned()
        .collect();
    for path in diff {
        if !app.tree_children.contains_key(&path) {
            newly_expanded.push(path);
        }
    }
    for path in newly_expanded {
        app.worker
            .request_tree_children(path, app.state.show_hidden);
    }

    if let Some(target) = next_nav {
        app.navigate_to(target);
    }
}
