use cpui::{IconName, Ui};

use crate::app::ExplorerApp;
use crate::state::action::{Action, reduce};

/// Renders the multi-tab strip (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`).
pub fn render_tab_bar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let mut active = app.state.active_tab;
    let mut closed: Option<usize> = None;
    let tabs: Vec<(usize, String)> = app
        .state
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| (i, t.title()))
        .collect();

    let mut open_new_tab = false;

    ui.row().w_fill().gap(4).children(|ui| {
        ui.tabs(&mut active, &tabs).closable(&mut closed).line();
        if ui
            .button("")
            .icon(IconName::Plus)
            .ghost()
            .tooltip("New tab (Ctrl+T)")
            .clicked()
        {
            open_new_tab = true;
        }
    });

    if let Some(idx) = closed {
        reduce(&mut app.state, Action::CloseTab(idx));
        app.table_selected_rows.clear();
    } else if active != app.state.active_tab {
        reduce(&mut app.state, Action::SwitchTab(active));
        app.table_selected_rows.clear();
    }

    if open_new_tab {
        reduce(&mut app.state, Action::NewTab(None));
        let tab_id = app.state.current_tab().id;
        let path = app.state.current_tab().current_path.clone();
        app.worker.request_enumerate(tab_id, path);
    }
}
