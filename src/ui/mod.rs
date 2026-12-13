pub mod dialogs;
pub mod file_table;
pub mod sidebar;
pub mod tab_bar;
pub mod theme;
pub mod toolbar;

use cpui::{Key, KeyCode, Shortcut, Ui};

use crate::app::ExplorerApp;
use crate::state::action::{Action, reduce};
use crate::ui::dialogs::render_dialogs;
use crate::ui::file_table::{dispatch_paste, dispatch_trash, render_file_table};
use crate::ui::sidebar::render_sidebar;
use crate::ui::tab_bar::render_tab_bar;
use crate::ui::theme::to_cpui_appearance;
use crate::ui::toolbar::render_toolbar;

/// Renders the entire CPUI explorer frame and handles global keyboard shortcuts.
pub fn render_ui(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    if app.last_applied_theme != Some(app.state.theme) {
        ui.set_appearance(to_cpui_appearance(app.state.theme));
        app.last_applied_theme = Some(app.state.theme);
    }

    handle_shortcuts(app, ui);

    ui.column().w_fill().h_fill().children(|ui| {
        render_tab_bar(app, ui);
        render_toolbar(app, ui);

        let mut sidebar_width = app.state.sidebar_width;
        ui.resizable(&mut sidebar_width)
            .min(160)
            .max(420)
            .first(|ui| render_sidebar(app, ui))
            .second(|ui| render_file_table(app, ui));
        app.state.sidebar_width = sidebar_width;

        render_status_bar(app, ui);
    });

    render_dialogs(app, ui);
}

fn handle_shortcuts(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    // Avoid hijacking global shortcuts while typing in an active dialog or rename input.
    if app.state.rename.is_some() {
        return;
    }

    if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('l'))) {
        reduce(&mut app.state, Action::BeginAddressEdit);
    } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('f'))) {
        reduce(&mut app.state, Action::OpenFilter);
    } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('h'))) {
        reduce(&mut app.state, Action::ToggleHiddenFiles);
        app.save_current_prefs();
    } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('t'))) {
        reduce(&mut app.state, Action::NewTab(None));
        let tab_id = app.state.current_tab().id;
        let path = app.state.current_tab().current_path.clone();
        app.worker.request_enumerate(tab_id, path);
    } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('w'))) {
        let idx = app.state.active_tab;
        reduce(&mut app.state, Action::CloseTab(idx));
    } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Named(Key::Tab))) {
        reduce(&mut app.state, Action::NextTab);
    } else if ui.key_pressed(Key::F5) {
        app.refresh_current();
    } else if ui.back_pressed()
        || ui.shortcut_pressed(Shortcut::new(KeyCode::Named(Key::Left)).alt())
    {
        reduce(&mut app.state, Action::GoBack);
        let tab_id = app.state.current_tab().id;
        let path = app.state.current_tab().current_path.clone();
        app.worker.request_enumerate(tab_id, path);
    } else if ui.forward_pressed()
        || ui.shortcut_pressed(Shortcut::new(KeyCode::Named(Key::Right)).alt())
    {
        reduce(&mut app.state, Action::GoForward);
        let tab_id = app.state.current_tab().id;
        let path = app.state.current_tab().current_path.clone();
        app.worker.request_enumerate(tab_id, path);
    } else if ui.shortcut_pressed(Shortcut::new(KeyCode::Named(Key::Up)).alt()) {
        reduce(&mut app.state, Action::GoUp);
        let tab_id = app.state.current_tab().id;
        let path = app.state.current_tab().current_path.clone();
        app.worker.request_enumerate(tab_id, path);
    } else if !app.state.address_editing && !app.state.current_tab().filter_open {
        if ui.key_pressed(Key::F2) {
            reduce(&mut app.state, Action::BeginRename);
        } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('a'))) {
            reduce(&mut app.state, Action::SelectAll);
        } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('c'))) {
            reduce(&mut app.state, Action::CopySelected);
        } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('x'))) {
            reduce(&mut app.state, Action::CutSelected);
        } else if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('v'))) {
            dispatch_paste(app);
        } else if ui.shortcut_pressed(Shortcut::new(KeyCode::Named(Key::Delete)).shift()) {
            reduce(&mut app.state, Action::OpenPermanentDeleteDialog);
        } else if ui.key_pressed(Key::Delete) {
            dispatch_trash(app);
        }
    }
}

fn render_status_bar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let total = app
        .state
        .current_tab()
        .visible_entries(app.state.show_hidden)
        .len();
    let selected = app.state.current_tab().selected_paths.len();
    let notice = app.state.status_notice.as_deref().unwrap_or("");

    ui.row().w_fill().p(6).gap(12).children(|ui| {
        ui.text(format!("{total} items")).muted();
        if selected > 0 {
            ui.text(format!("{selected} selected")).muted();
        }
        if !notice.is_empty() {
            ui.text(notice);
        }
    });
}
