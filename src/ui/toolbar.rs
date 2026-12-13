use std::path::PathBuf;

use cpui::{Key, Ui};

use crate::app::ExplorerApp;
use crate::ops::FileOpRequest;
use crate::state::ThemeMode;
use crate::state::action::{Action, reduce};

/// Renders the navigation bar, breadcrumbs/address bar (`Ctrl+L`), action buttons, filter (`Ctrl+F`), and theme selector.
pub fn render_toolbar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let Some(tab) = app.state.current_explorer_tab() else {
        return;
    };
    let can_back = !tab.back_stack.is_empty();
    let can_forward = !tab.forward_stack.is_empty();
    let can_up = tab.current_path.parent().is_some();
    let current_path = tab.current_path.clone();
    let show_hidden = app.state.show_hidden;
    let filter_open = tab.filter_open;
    let search_active = tab.search_active;

    let mut nav_target: Option<PathBuf> = None;
    let mut go_back = false;
    let mut go_forward = false;
    let mut go_up = false;
    let mut refresh = false;
    let mut create_folder = false;
    let mut open_terminal_here = false;
    let mut toggle_hidden = false;
    let mut next_theme: Option<ThemeMode> = None;
    let mut trigger_search = false;
    let mut cancel_search = false;

    ui.column().w_fill().gap(6).p(8).children(|ui| {
        ui.row().w_fill().gap(6).children(|ui| {
            if ui.button("Back").disabled(!can_back).clicked() {
                go_back = true;
            }
            if ui.button("Forward").disabled(!can_forward).clicked() {
                go_forward = true;
            }
            if ui.button("Up").disabled(!can_up).clicked() {
                go_up = true;
            }
            if ui.button("Refresh").clicked() {
                refresh = true;
            }

            if app.state.address_editing {
                let resp = ui
                    .text_input(&mut app.state.address_draft)
                    .w_fill()
                    .autofocus()
                    .placeholder("Enter Windows path (e.g. C:\\Users)");
                if resp.submitted() {
                    let trimmed = app.state.address_draft.trim();
                    if !trimmed.is_empty() {
                        nav_target = Some(PathBuf::from(trimmed));
                    }
                } else if ui.key_pressed(Key::Escape) {
                    reduce(&mut app.state, Action::CancelAddressEdit);
                }
            } else {
                ui.row().w_fill().gap(4).children(|ui| {
                    let segments = path_breadcrumbs(&current_path);
                    ui.breadcrumb().children(|bc| {
                        let last_idx = segments.len().saturating_sub(1);
                        for (idx, (label, seg_path)) in segments.iter().enumerate() {
                            if idx == last_idx {
                                bc.current(label);
                            } else if bc.item(label).clicked() {
                                nav_target = Some(seg_path.clone());
                            }
                        }
                    });
                    if ui.button("Edit Path").ghost().clicked() {
                        reduce(&mut app.state, Action::BeginAddressEdit);
                    }
                });
            }

            if ui.button("New Folder").clicked() {
                create_folder = true;
            }
            if ui
                .button("Terminal")
                .ghost()
                .aria_label("Open terminal in current folder")
                .tooltip("Open Terminal Here (Ctrl+Shift+T)")
                .clicked()
            {
                open_terminal_here = true;
            }
            let hidden_label = if show_hidden {
                "Hidden: On"
            } else {
                "Hidden: Off"
            };
            if ui.button(hidden_label).ghost().clicked() {
                toggle_hidden = true;
            }

            let theme_label = match app.state.theme {
                ThemeMode::System => "Theme: System",
                ThemeMode::Light => "Theme: Light",
                ThemeMode::Dark => "Theme: Dark",
            };
            if ui.button(theme_label).ghost().clicked() {
                next_theme = Some(match app.state.theme {
                    ThemeMode::System => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::System,
                });
            }
        });

        if filter_open {
            ui.row().w_fill().gap(6).children(|ui| {
                let mut query = app
                    .state
                    .current_explorer_tab()
                    .map(|t| t.filter_query.clone())
                    .unwrap_or_default();
                let resp = ui
                    .text_input(&mut query)
                    .w_fill()
                    .autofocus()
                    .placeholder("Filter current folder or run recursive search...")
                    .response();
                let changed = resp.changed();
                let submitted = resp.submitted();
                if changed {
                    reduce(&mut app.state, Action::UpdateFilter(query));
                }
                if submitted {
                    trigger_search = true;
                }
                if search_active {
                    if ui.button("Cancel Search").danger().clicked() {
                        cancel_search = true;
                    }
                } else if ui.button("Search Subfolders").clicked() {
                    trigger_search = true;
                }
                if ui.button("Close").ghost().clicked() || ui.key_pressed(Key::Escape) {
                    app.worker.cancel_search();
                    reduce(&mut app.state, Action::CloseFilter);
                }
            });
        }
    });

    if go_back {
        reduce(&mut app.state, Action::GoBack);
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, tab.current_path.clone());
        }
    } else if go_forward {
        reduce(&mut app.state, Action::GoForward);
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, tab.current_path.clone());
        }
    } else if go_up {
        reduce(&mut app.state, Action::GoUp);
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, tab.current_path.clone());
        }
    } else if refresh {
        app.refresh_current();
    }

    if let Some(target) = nav_target {
        app.navigate_to(target);
    }

    if create_folder {
        let name = next_new_folder_name(&current_path);
        app.worker.request_file_op(FileOpRequest::CreateFolder {
            parent: current_path.clone(),
            name,
        });
    } else if open_terminal_here {
        app.open_terminal_tab(None, Some(current_path.clone()));
    }

    if toggle_hidden {
        reduce(&mut app.state, Action::ToggleHiddenFiles);
        app.save_current_prefs();
    }

    if let Some(theme) = next_theme {
        reduce(&mut app.state, Action::SetTheme(theme));
        app.save_current_prefs();
    }

    if trigger_search {
        if let Some((tab_id, query)) = app
            .state
            .current_explorer_tab()
            .map(|t| (t.id, t.filter_query.clone()))
            && !query.trim().is_empty()
        {
            if let Some(tab) = app.state.current_explorer_tab_mut() {
                tab.search_active = true;
                tab.search_results = Some(Vec::new());
            }
            app.worker
                .request_search(tab_id, current_path, query, app.state.show_hidden);
        }
    } else if cancel_search {
        app.worker.cancel_search();
        if let Some(tab) = app.state.current_explorer_tab_mut() {
            tab.search_active = false;
        }
    }
}

fn path_breadcrumbs(path: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut segments = Vec::new();
    let mut accum = PathBuf::new();
    for comp in path.components() {
        accum.push(comp.as_os_str());
        let label = comp.as_os_str().to_string_lossy().into_owned();
        if label == r"\" {
            continue;
        }
        segments.push((label, accum.clone()));
    }
    if segments.is_empty() {
        segments.push((path.to_string_lossy().into_owned(), path.to_path_buf()));
    }
    segments
}

fn next_new_folder_name(parent: &std::path::Path) -> String {
    let base = "New Folder";
    if !parent.join(base).exists() {
        return base.to_string();
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{base} ({n})");
        if !parent.join(&candidate).exists() {
            return candidate;
        }
        n += 1;
    }
}
