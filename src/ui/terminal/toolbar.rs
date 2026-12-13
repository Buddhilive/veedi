use cpui::{IconName, Ui};

use crate::app::ExplorerApp;
use crate::state::SplitAxis;
use crate::state::action::{Action, reduce};

/// Renders the compact toolbar for an active Terminal tab.
pub fn render_terminal_toolbar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let Some(term) = app.state.current_terminal_tab() else {
        return;
    };
    let sidebar_open = term.sidebar_open;
    let sidebar_sync = term.sidebar_sync;
    let find_open = term.find_open;
    let (shell_name, cwd_text) = term
        .focused_meta()
        .map(|m| (m.shell_name.clone(), m.cwd.display().to_string()))
        .unwrap_or_else(|| ("Terminal".to_string(), String::new()));

    let mut toggle_sidebar = false;
    let mut toggle_sync = false;
    let mut split_h = false;
    let mut split_v = false;
    let mut toggle_find = false;
    let mut open_explorer = false;

    ui.row().w_fill().p(6).gap(6).children(|ui| {
        if ui
            .button(if sidebar_open { "Hide Files" } else { "Files" })
            .ghost()
            .aria_label(if sidebar_open {
                "Collapse folder sidebar"
            } else {
                "Expand folder sidebar"
            })
            .tooltip("Toggle folder sidebar (Ctrl+Shift+B)")
            .clicked()
        {
            toggle_sidebar = true;
        }

        if sidebar_open
            && ui
                .button(if sidebar_sync { "Sync: On" } else { "Sync: Off" })
                .ghost()
                .tooltip("Follow terminal working directory in sidebar")
                .clicked()
        {
            toggle_sync = true;
        }

        ui.separator();
        ui.badge(&shell_name);
        ui.text(&cwd_text).mono().muted();

        ui.spacer();

        if ui
            .button("Explorer")
            .icon(IconName::Folder)
            .ghost()
            .tooltip("Open this folder in an Explorer tab")
            .clicked()
        {
            open_explorer = true;
        }

        if ui
            .button("")
            .icon(IconName::Search)
            .ghost()
            .aria_label("Find in terminal")
            .tooltip("Find in terminal (Ctrl+Shift+F)")
            .clicked()
        {
            toggle_find = true;
        }

        if ui
            .button("Split Right")
            .ghost()
            .tooltip("Split terminal horizontally (Ctrl+Shift+D)")
            .clicked()
        {
            split_h = true;
        }

        if ui
            .button("Split Down")
            .ghost()
            .tooltip("Split terminal vertically (Ctrl+Shift+E)")
            .clicked()
        {
            split_v = true;
        }
    });

    if toggle_sidebar {
        reduce(&mut app.state, Action::ToggleTerminalSidebar);
        app.save_current_prefs();
    } else if toggle_sync {
        reduce(&mut app.state, Action::ToggleTerminalSidebarSync);
    } else if split_h {
        app.split_active_terminal(SplitAxis::Horizontal);
    } else if split_v {
        app.split_active_terminal(SplitAxis::Vertical);
    } else if toggle_find {
        if find_open {
            reduce(&mut app.state, Action::CloseTerminalFind);
        } else {
            reduce(&mut app.state, Action::OpenTerminalFind);
        }
    } else if open_explorer {
        let cwd = app
            .state
            .current_terminal_tab()
            .and_then(|t| t.focused_meta())
            .map(|m| m.cwd.clone());
        reduce(&mut app.state, Action::NewTab(cwd));
        if let Some(tab) = app.state.current_explorer_tab() {
            app.worker.request_enumerate(tab.id, tab.current_path.clone());
        }
    }
}
