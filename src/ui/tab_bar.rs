use cpui::{IconName, Ui};

use crate::app::ExplorerApp;
use crate::state::TabKind;
use crate::state::action::{Action, reduce};
use crate::terminal::shells::ShellProfile;

/// Renders the multi-tab strip (`Ctrl+T`, `Ctrl+Shift+T`, `Ctrl+W`, `Ctrl+Tab`).
pub fn render_tab_bar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let mut active = app.state.active_tab;
    let mut closed: Option<usize> = None;
    let tabs: Vec<(usize, String)> = app
        .state
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let label = match t {
                TabKind::Explorer(_) => t.title(),
                TabKind::Terminal(_) => format!(">_ {}", t.title()),
            };
            (i, label)
        })
        .collect();

    let mut open_new_tab = false;
    let mut open_terminal_profile: Option<ShellProfile> = None;
    let mut open_default_terminal = false;
    let shells = app.available_shells.clone();

    ui.row().w_fill().gap(4).children(|ui| {
        ui.tabs(&mut active, &tabs).closable(&mut closed).line();
        if ui
            .button("")
            .icon(IconName::Plus)
            .ghost()
            .aria_label("New explorer tab")
            .tooltip("New Explorer tab (Ctrl+T)")
            .clicked()
        {
            open_new_tab = true;
        }
        if ui
            .button(">_")
            .ghost()
            .aria_label("New default terminal tab")
            .tooltip("New Terminal tab (Ctrl+Shift+T)")
            .clicked()
        {
            open_default_terminal = true;
        }
        let picker_btn = ui
            .button("")
            .icon(IconName::ChevronDown)
            .ghost()
            .aria_label("New terminal shell menu")
            .tooltip("Choose terminal shell")
            .response();
        ui.dropdown_menu(&picker_btn).children(|ui| {
            for profile in &shells {
                if ui.menu_item(&profile.display_name).clicked() {
                    open_terminal_profile = Some(profile.clone());
                }
            }
            ui.separator();
            if ui.menu_item("New Explorer Tab (Ctrl+T)").clicked() {
                open_new_tab = true;
            }
        });
    });

    if let Some(idx) = closed {
        app.close_tab_with_cleanup(idx);
    } else if active != app.state.active_tab {
        reduce(&mut app.state, Action::SwitchTab(active));
        app.table_selected_rows.clear();
    }

    if open_new_tab {
        reduce(&mut app.state, Action::NewTab(None));
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, tab.current_path.clone());
        }
    } else if open_default_terminal {
        app.open_terminal_tab(None, None);
    } else if let Some(profile) = open_terminal_profile {
        app.open_terminal_tab(Some(profile), None);
    }
}
