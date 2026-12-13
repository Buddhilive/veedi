use cpui::{Sizing, Ui};

use crate::app::ExplorerApp;
use crate::state::action::{Action, reduce};
use crate::state::{PaneId, SplitAxis, SplitNode};
use crate::ui::terminal::canvas::render_terminal_pane;
use crate::ui::terminal::find_bar::render_find_bar;
use crate::ui::terminal::sidebar::render_terminal_sidebar;

/// Renders the active Terminal tab body (optional collapsible sidebar + split-pane tree).
pub fn render_terminal_tab(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    let Some(term) = app.state.current_terminal_tab() else {
        return;
    };
    let sidebar_open = term.sidebar_open;
    let root = term.root.clone();
    let focused_pane = term.focused_pane;
    let pane_count = term.panes.len();
    let find_open = term.find_open;
    let find_query = term.find_query.clone();
    let find_case = term.find_case_sensitive;

    let render_panes = |app: &mut ExplorerApp, ui: &mut Ui<'_>| {
        ui.column().w_fill().h_fill().gap(4).children(|ui| {
            if find_open {
                render_find_bar(app, ui);
            }
            render_split_node(
                app,
                ui,
                &root,
                focused_pane,
                pane_count > 1,
                if find_open {
                    Some(find_query.as_str())
                } else {
                    None
                },
                find_case,
            );
        });
    };

    if sidebar_open {
        let mut width = app.state.term_sidebar_width;
        ui.resizable(&mut width)
            .min(160)
            .max(420)
            .first(|ui| render_terminal_sidebar(app, ui))
            .second(|ui| render_panes(app, ui));
        app.state.term_sidebar_width = width;
    } else {
        render_panes(app, ui);
    }
}

fn render_split_node(
    app: &mut ExplorerApp,
    ui: &mut Ui<'_>,
    node: &SplitNode,
    focused_pane: PaneId,
    show_split_border: bool,
    find_query: Option<&str>,
    find_case: bool,
) {
    match node {
        SplitNode::Leaf(pane_id) => {
            render_pane_with_banner(
                app,
                ui,
                *pane_id,
                *pane_id == focused_pane,
                show_split_border,
                find_query,
                find_case,
            );
        }
        SplitNode::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let first_pane = first.all_panes().into_iter().next().unwrap_or(focused_pane);
            let mut first_px = (*ratio * 600.0).clamp(120.0, 900.0);
            let resizable = ui.resizable(&mut first_px).min(120).max(900);
            let resizable = match axis {
                SplitAxis::Horizontal => resizable,
                SplitAxis::Vertical => resizable.vertical(),
            };
            resizable
                .first(|ui| {
                    render_split_node(
                        app,
                        ui,
                        first,
                        focused_pane,
                        show_split_border,
                        find_query,
                        find_case,
                    );
                })
                .second(|ui| {
                    render_split_node(
                        app,
                        ui,
                        second,
                        focused_pane,
                        show_split_border,
                        find_query,
                        find_case,
                    );
                });
            let new_ratio = (first_px / 600.0).clamp(0.15, 0.85);
            if (new_ratio - *ratio).abs() > 0.02 {
                reduce(
                    &mut app.state,
                    Action::ResizeSplit {
                        first_pane,
                        ratio: new_ratio,
                    },
                );
            }
        }
    }
}

fn render_pane_with_banner(
    app: &mut ExplorerApp,
    ui: &mut Ui<'_>,
    pane_id: PaneId,
    is_focused: bool,
    show_split_border: bool,
    find_query: Option<&str>,
    find_case: bool,
) {
    let exited_code = app
        .state
        .current_terminal_tab()
        .and_then(|t| t.panes.get(&pane_id))
        .and_then(|m| m.exited_code);

    ui.column().w_fill().h_fill().gap(4).children(|ui| {
        if let Some(code) = exited_code {
            let mut restart = false;
            let mut close = false;
            ui.row()
                .w(Sizing::FILL)
                .p(6)
                .gap(8)
                .children(|ui| {
                    ui.alert(format!("Process exited with code {code}."));
                    if ui.button("Restart").clicked() {
                        restart = true;
                    }
                    if ui.button("Close Pane").ghost().clicked() {
                        close = true;
                    }
                });
            if restart {
                app.restart_terminal_pane(pane_id);
            } else if close {
                app.close_terminal_pane(pane_id);
                return;
            }
        }

        render_terminal_pane(
            app,
            ui,
            pane_id,
            is_focused,
            show_split_border,
            find_query,
            find_case,
        );
    });
}
