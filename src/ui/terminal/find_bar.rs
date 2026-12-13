use cpui::{Key, Ui};

use crate::app::ExplorerApp;
use crate::state::action::{Action, reduce};
use crate::ui::terminal::canvas::count_terminal_matches;

/// Renders the Find-in-Terminal search bar (`Ctrl+Shift+F`).
pub fn render_find_bar(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let Some(term) = app.state.current_terminal_tab() else {
        return;
    };
    let mut query = term.find_query.clone();
    let case_sensitive = term.find_case_sensitive;
    let focused_pane = term.focused_pane;

    let match_count = app
        .pty
        .get(focused_pane)
        .and_then(|s| s.parser().lock().ok().map(|p| count_terminal_matches(&p, &query, case_sensitive)))
        .unwrap_or(0);

    let mut close = false;
    let mut toggle_case = false;

    ui.row().w_fill().p(6).gap(6).children(|ui| {
        let input = ui
            .text_input(&mut query)
            .placeholder("Find in terminal...")
            .autofocus()
            .w(240);
        if input.changed() {
            reduce(&mut app.state, Action::UpdateTerminalFind(query.clone()));
        }
        if ui.key_pressed(Key::Escape) {
            close = true;
        }

        let label = if query.is_empty() {
            "0 matches".to_string()
        } else {
            format!("{match_count} matches")
        };
        ui.text(label).muted();

        if ui
            .button("Aa")
            .ghost()
            .aria_label("Toggle case-sensitive search")
            .tooltip("Case sensitive")
            .clicked()
        {
            toggle_case = true;
        }

        ui.spacer();
        if ui
            .button("×")
            .ghost()
            .aria_label("Close find bar")
            .tooltip("Close (Esc)")
            .clicked()
        {
            close = true;
        }
    });

    if toggle_case {
        reduce(&mut app.state, Action::ToggleTerminalFindCase);
    } else if close {
        reduce(&mut app.state, Action::CloseTerminalFind);
    }
}
