use std::collections::HashMap;

use cpui::{Color, CursorIcon, Font, Key, KeyCode, Rect, Response, Shortcut, Sizing, Ui};

use crate::app::ExplorerApp;
use crate::state::{PaneId, SplitAxis, action::{Action, reduce}};
use crate::ui::terminal::palette::TerminalPalette;

/// Cell coordinates `(row, col)` in the visible terminal viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CellPos {
    pub row: u16,
    pub col: u16,
}

/// Active mouse selection range inside a terminal pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSelection {
    pub anchor: CellPos,
    pub focus: CellPos,
}

impl TerminalSelection {
    pub fn ordered(&self) -> (CellPos, CellPos) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        let (start, end) = self.ordered();
        let pos = CellPos { row, col };
        pos >= start && pos <= end
    }
}

/// Renders a single interactive terminal pane using `Ui::canvas(...).ime()`.
pub fn render_terminal_pane(
    app: &mut ExplorerApp,
    ui: &mut Ui<'_>,
    pane_id: PaneId,
    is_focused_pane: bool,
    show_split_border: bool,
    find_query: Option<&str>,
    find_case_sensitive: bool,
) -> Response {
    let font_size = 13.0_f32;
    let base_font = Font::mono(font_size);

    let (shell_name, cwd_label) = app
        .state
        .current_terminal_tab()
        .and_then(|t| t.panes.get(&pane_id))
        .map(|m| (m.shell_name.clone(), m.cwd.display().to_string()))
        .unwrap_or_else(|| ("Terminal".to_string(), String::new()));

    let mut computed_size: Option<(u16, u16)> = None;
    let mut cell_metrics: (f32, f32) = (8.0, 18.0);
    let mut cursor_caret_rect: Option<Rect> = None;

    let session_parser = app
        .pty
        .get(pane_id)
        .map(|s| (s.parser().clone(), s.scrollback_offset()));
    let selection = app.terminal_selections.get(&pane_id).copied();

    let resp = ui
        .canvas(Sizing::FILL, Sizing::FILL)
        .ime()
        .rounded(4.0)
        .aria_label(format!("Terminal: {shell_name} ({cwd_label})"))
        .aria_description(
            "Press F6 to move focus to toolbar or sidebar. Use Ctrl+Shift+C to copy, Ctrl+Shift+V to paste.",
        )
        .paint(|p| {
            let (w, h) = p.size();
            let is_dark = p.theme().background == Color::hex(0x0F172A);
            let palette = TerminalPalette::for_dark(is_dark);

            p.rect(Rect::new(0.0, 0.0, w, h), palette.bg);

            let cell_w = p.measure(base_font, "M").max(6.0);
            let cell_h = (font_size * 1.4).ceil();
            cell_metrics = (cell_w, cell_h);

            let cols = (w / cell_w).floor().max(4.0) as u16;
            let rows = (h / cell_h).floor().max(2.0) as u16;
            computed_size = Some((rows, cols));

            if let Some((parser_arc, scroll_offset)) = &session_parser
                && let Ok(parser) = parser_arc.lock()
            {
                let screen = parser.screen();
                let (screen_rows, screen_cols) = screen.size();
                let draw_rows = rows.min(screen_rows);
                let draw_cols = cols.min(screen_cols);

                let query_lower = find_query
                    .filter(|q| !q.is_empty())
                    .map(|q| {
                        if find_case_sensitive {
                            q.to_string()
                        } else {
                            q.to_lowercase()
                        }
                    });

                for r in 0..draw_rows {
                    let y = f32::from(r) * cell_h;

                    // Optional Find-in-Terminal row match ranges.
                    let row_matches = query_lower
                        .as_deref()
                        .map(|q| find_row_matches(screen, r, draw_cols, q, find_case_sensitive))
                        .unwrap_or_default();

                    // 1. Background pass (run-length batched per color).
                    let mut bg_run_start: Option<(u16, Color)> = None;
                    for c in 0..draw_cols {
                        let cell = screen.cell(r, c);
                        let (mut cell_bg, inverse) = cell
                            .map(|cl| (palette.resolve(cl.bgcolor(), false), cl.inverse()))
                            .unwrap_or((palette.bg, false));
                        if inverse {
                            cell_bg = cell
                                .map(|cl| palette.resolve(cl.fgcolor(), true))
                                .unwrap_or(palette.fg);
                        }
                        if selection.is_some_and(|s| s.contains(r, c)) {
                            cell_bg = palette.selection_bg;
                        } else if row_matches.iter().any(|&(s, e)| c >= s && c < e) {
                            cell_bg = palette.find_match_bg;
                        }

                        match bg_run_start {
                            Some((_start_c, prev_col)) if prev_col == cell_bg => {}
                            Some((start_c, prev_col)) => {
                                if prev_col != palette.bg {
                                    p.rect(
                                        Rect::new(
                                            f32::from(start_c) * cell_w,
                                            y,
                                            f32::from(c - start_c) * cell_w,
                                            cell_h,
                                        ),
                                        prev_col,
                                    );
                                }
                                bg_run_start = Some((c, cell_bg));
                            }
                            None => bg_run_start = Some((c, cell_bg)),
                        }
                    }
                    if let Some((start_c, prev_col)) = bg_run_start
                        && prev_col != palette.bg
                    {
                        p.rect(
                            Rect::new(
                                f32::from(start_c) * cell_w,
                                y,
                                f32::from(draw_cols - start_c) * cell_w,
                                cell_h,
                            ),
                            prev_col,
                        );
                    }

                    // 2. Foreground text pass (batched by (fg, bold, italic)).
                    let mut text_buf = String::new();
                    let mut run_start_col: u16 = 0;
                    let mut run_style: Option<(Color, bool, bool)> = None;

                    for c in 0..draw_cols {
                        let Some(cell) = screen.cell(r, c) else {
                            continue;
                        };
                        if cell.is_wide_continuation() {
                            continue;
                        }
                        let fg = if cell.inverse() {
                            palette.resolve(cell.bgcolor(), false)
                        } else {
                            palette.resolve(cell.fgcolor(), true)
                        };
                        let style = (fg, cell.bold(), cell.italic());
                        let ch = cell.contents();
                        let ch_str = if ch.is_empty() { " " } else { &ch };

                        if run_style == Some(style) {
                            text_buf.push_str(ch_str);
                        } else {
                            if let Some((prev_fg, bold, italic)) = run_style
                                && !text_buf.trim().is_empty()
                            {
                                let mut font = base_font;
                                if bold {
                                    font = font.bold();
                                }
                                if italic {
                                    font = font.italic();
                                }
                                p.text(font, (f32::from(run_start_col) * cell_w, y + 1.0), &text_buf, prev_fg);
                            }
                            text_buf.clear();
                            text_buf.push_str(ch_str);
                            run_start_col = c;
                            run_style = Some(style);
                        }
                    }
                    if let Some((prev_fg, bold, italic)) = run_style
                        && !text_buf.trim().is_empty()
                    {
                        let mut font = base_font;
                        if bold {
                            font = font.bold();
                        }
                        if italic {
                            font = font.italic();
                        }
                        p.text(font, (f32::from(run_start_col) * cell_w, y + 1.0), &text_buf, prev_fg);
                    }
                }

                // 3. Cursor when at live bottom and not hidden.
                if *scroll_offset == 0 && !screen.hide_cursor() {
                    let (cur_r, cur_c) = screen.cursor_position();
                    if cur_r < draw_rows && cur_c < draw_cols {
                        let cx = f32::from(cur_c) * cell_w;
                        let cy = f32::from(cur_r) * cell_h;
                        let caret_rect = Rect::new(cx, cy, cell_w.max(2.0), cell_h);
                        cursor_caret_rect = Some(caret_rect);
                        let cursor_color = if is_focused_pane {
                            palette.cursor
                        } else {
                            palette.cursor.alpha(0.4)
                        };
                        p.rect(Rect::new(cx, cy, 2.0, cell_h), cursor_color);
                    }
                }
            }

            if show_split_border && is_focused_pane {
                let accent = p.theme().accent;
                p.rect(Rect::new(0.0, 0.0, w, 2.0), accent);
                p.rect(Rect::new(0.0, h - 2.0, w, 2.0), accent);
                p.rect(Rect::new(0.0, 0.0, 2.0, h), accent);
                p.rect(Rect::new(w - 2.0, 0.0, 2.0, h), accent);
            }
        });

    if let Some((rows, cols)) = computed_size {
        app.pty.resize_pane(pane_id, rows, cols);
    }
    if let Some(session) = app.pty.get(pane_id) {
        session.reset_dirty();
    }

    if let Some(caret) = cursor_caret_rect
        && resp.focused()
    {
        ui.set_ime_caret(&resp, caret);
    }

    // Focus pane on click.
    if resp.pressed() {
        reduce(&mut app.state, Action::FocusPane(pane_id));
        ui.focus(&resp);
    }

    // Mouse selection & wheel scroll.
    handle_mouse_and_scroll(app, ui, &resp, pane_id, cell_metrics);

    // Keyboard & IME input -> ConPTY.
    if resp.focused() {
        handle_terminal_input(app, ui, &resp, pane_id);
    }

    // Context menu for Copy, Paste, Clear Scrollback, Split, Find.
    let has_sel = app.terminal_selections.contains_key(&pane_id);
    let mut do_copy = false;
    let mut do_paste = false;
    let mut do_clear = false;
    let mut do_split_h = false;
    let mut do_split_v = false;
    let mut do_find = false;

    ui.context_menu(&resp).children(|ui| {
        if has_sel && ui.menu_item("Copy (Ctrl+Shift+C)").clicked() {
            do_copy = true;
        }
        if ui.menu_item("Paste (Ctrl+Shift+V)").clicked() {
            do_paste = true;
        }
        ui.separator();
        if ui.menu_item("Find in Terminal (Ctrl+Shift+F)").clicked() {
            do_find = true;
        }
        if ui.menu_item("Clear Scrollback").clicked() {
            do_clear = true;
        }
        ui.separator();
        if ui.menu_item("Split Right").clicked() {
            do_split_h = true;
        }
        if ui.menu_item("Split Down").clicked() {
            do_split_v = true;
        }
    });

    if do_copy {
        copy_terminal_selection(app, ui, pane_id);
    } else if do_paste {
        paste_to_terminal(app, ui, pane_id);
    } else if do_clear {
        app.pty.write_pane(pane_id, b"\x1b[2J\x1b[3J\x1b[H");
        if let Some(s) = app.pty.get_mut(pane_id) {
            s.set_scrollback_offset(0);
        }
    } else if do_split_h {
        app.split_active_terminal(SplitAxis::Horizontal);
    } else if do_split_v {
        app.split_active_terminal(SplitAxis::Vertical);
    } else if do_find {
        reduce(&mut app.state, Action::OpenTerminalFind);
    }

    resp
}

fn handle_mouse_and_scroll(
    app: &mut ExplorerApp,
    ui: &mut Ui<'_>,
    resp: &Response,
    pane_id: PaneId,
    (cell_w, cell_h): (f32, f32),
) {
    if resp.hovered() {
        ui.set_cursor(CursorIcon::Text);
        let scroll_y = ui.input().scroll;
        if scroll_y.abs() > 0.1 {
            let lines = (scroll_y / cell_h).round() as isize;
            let delta = if lines == 0 {
                if scroll_y > 0.0 { 3 } else { -3 }
            } else {
                lines * 3
            };
            if let Some(session) = app.pty.get_mut(pane_id) {
                session.adjust_scrollback(delta);
            }
        }
    }

    let rect = resp.rect();
    if let Some(pointer) = ui.input().pointer {
        let to_cell = |pt: (f32, f32)| -> CellPos {
            let col = ((pt.0 - rect.x).max(0.0) / cell_w).floor() as u16;
            let row = ((pt.1 - rect.y).max(0.0) / cell_h).floor() as u16;
            CellPos { row, col }
        };

        if resp.pressed() {
            let pos = to_cell(pointer);
            app.terminal_selections.insert(
                pane_id,
                TerminalSelection {
                    anchor: pos,
                    focus: pos,
                },
            );
        } else if ui.input().down
            && let Some(sel) = app.terminal_selections.get_mut(&pane_id)
        {
            sel.focus = to_cell(pointer);
        } else if resp.released()
            && let Some(sel) = app.terminal_selections.get(&pane_id)
            && sel.anchor == sel.focus
        {
            app.terminal_selections.remove(&pane_id);
        }
    }
}

fn handle_terminal_input(
    app: &mut ExplorerApp,
    ui: &mut Ui<'_>,
    resp: &Response,
    pane_id: PaneId,
) {
    // Copy / Paste terminal chords.
    if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('c')).shift()) {
        copy_terminal_selection(app, ui, pane_id);
        return;
    }
    if ui.shortcut_pressed(Shortcut::command(KeyCode::Char('v')).shift()) {
        paste_to_terminal(app, ui, pane_id);
        return;
    }

    // Ctrl+C copies if selection exists, otherwise sends SIGINT (0x03).
    if ui.key_pressed_on(resp, Key::Copy)
        || ui.shortcut_pressed(Shortcut::command(KeyCode::Char('c')))
    {
        if app.terminal_selections.contains_key(&pane_id) {
            copy_terminal_selection(app, ui, pane_id);
        } else {
            app.pty.write_pane(pane_id, &[0x03]);
        }
        return;
    }

    // Ctrl+<letter> control bytes (0x01..=0x1A).
    for b in b'a'..=b'z' {
        if b != b'c' && ui.shortcut_pressed(Shortcut::command(KeyCode::Char(b as char))) {
            let ctrl_byte = b - b'a' + 1;
            app.pty.write_pane(pane_id, &[ctrl_byte]);
            return;
        }
    }

    // Committed text from IME / keyboard.
    if let Some(ime) = ui.ime_on(resp) {
        let text = ime.text();
        if !text.is_empty() {
            app.terminal_selections.remove(&pane_id);
            if let Some(s) = app.pty.get_mut(pane_id) {
                s.set_scrollback_offset(0);
            }
            app.pty.write_pane(pane_id, text.as_bytes());
        }
    }

    let app_cursor = app
        .pty
        .get(pane_id)
        .and_then(|s| s.parser().lock().ok().map(|p| p.screen().application_cursor()))
        .unwrap_or(false);

    let named_seq: Option<&[u8]> = if ui.key_pressed_on(resp, Key::Enter) {
        Some(b"\r")
    } else if ui.key_pressed_on(resp, Key::Backspace) {
        Some(b"\x7f")
    } else if ui.key_pressed_on(resp, Key::Tab) {
        Some(b"\t")
    } else if ui.key_pressed_on(resp, Key::Escape) {
        Some(b"\x1b")
    } else if ui.key_pressed_on(resp, Key::Up) {
        Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" })
    } else if ui.key_pressed_on(resp, Key::Down) {
        Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" })
    } else if ui.key_pressed_on(resp, Key::Right) {
        Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" })
    } else if ui.key_pressed_on(resp, Key::Left) {
        Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" })
    } else if ui.key_pressed_on(resp, Key::Home) {
        Some(b"\x1b[H")
    } else if ui.key_pressed_on(resp, Key::End) {
        Some(b"\x1b[F")
    } else if ui.key_pressed_on(resp, Key::PageUp) {
        Some(b"\x1b[5~")
    } else if ui.key_pressed_on(resp, Key::PageDown) {
        Some(b"\x1b[6~")
    } else if ui.key_pressed_on(resp, Key::Insert) {
        Some(b"\x1b[2~")
    } else if ui.key_pressed_on(resp, Key::Delete) {
        Some(b"\x1b[3~")
    } else {
        None
    };

    if let Some(seq) = named_seq {
        if let Some(s) = app.pty.get_mut(pane_id) {
            s.set_scrollback_offset(0);
        }
        app.pty.write_pane(pane_id, seq);
    }
}

pub fn copy_terminal_selection(app: &mut ExplorerApp, ui: &mut Ui<'_>, pane_id: PaneId) {
    let Some(sel) = app.terminal_selections.get(&pane_id).copied() else {
        return;
    };
    let Some(session) = app.pty.get(pane_id) else {
        return;
    };
    let Ok(parser) = session.parser().lock() else {
        return;
    };
    let screen = parser.screen();
    let (rows, cols) = screen.size();
    let (start, end) = sel.ordered();
    let mut lines = Vec::new();
    for r in start.row..=end.row.min(rows.saturating_sub(1)) {
        let c_start = if r == start.row { start.col } else { 0 };
        let c_end = if r == end.row {
            end.col.min(cols.saturating_sub(1))
        } else {
            cols.saturating_sub(1)
        };
        let mut line = String::new();
        for c in c_start..=c_end {
            if let Some(cell) = screen.cell(r, c)
                && !cell.is_wide_continuation()
            {
                let contents = cell.contents();
                line.push_str(if contents.is_empty() { " " } else { &contents });
            }
        }
        lines.push(line.trim_end().to_string());
    }
    ui.copy_text(lines.join("\n"));
    app.terminal_selections.remove(&pane_id);
}

pub fn paste_to_terminal(app: &mut ExplorerApp, ui: &mut Ui<'_>, pane_id: PaneId) {
    let Some(text) = ui.clipboard_text() else {
        return;
    };
    if text.is_empty() {
        return;
    }
    let bracketed = app
        .pty
        .get(pane_id)
        .and_then(|s| s.parser().lock().ok().map(|p| p.screen().bracketed_paste()))
        .unwrap_or(false);
    if bracketed {
        let mut payload = Vec::with_capacity(text.len() + 12);
        payload.extend_from_slice(b"\x1b[200~");
        payload.extend_from_slice(text.as_bytes());
        payload.extend_from_slice(b"\x1b[201~");
        app.pty.write_pane(pane_id, &payload);
    } else {
        app.pty.write_pane(pane_id, text.as_bytes());
    }
}

fn find_row_matches(
    screen: &vt100::Screen,
    row: u16,
    cols: u16,
    query: &str,
    case_sensitive: bool,
) -> Vec<(u16, u16)> {
    let mut row_text = String::with_capacity(cols as usize);
    let mut col_map = Vec::with_capacity(cols as usize);
    for c in 0..cols {
        if let Some(cell) = screen.cell(row, c)
            && !cell.is_wide_continuation()
        {
            let ch = cell.contents();
            let s = if ch.is_empty() { " " } else { &ch };
            for _ in 0..s.len() {
                col_map.push(c);
            }
            row_text.push_str(s);
        }
    }
    let hay = if case_sensitive {
        row_text
    } else {
        row_text.to_lowercase()
    };
    let mut matches = Vec::new();
    let mut start = 0;
    while let Some(idx) = hay[start..].find(query) {
        let byte_start = start + idx;
        let byte_end = byte_start + query.len();
        if let (Some(&c_start), Some(&c_last)) = (
            col_map.get(byte_start),
            col_map.get(byte_end.saturating_sub(1)),
        ) {
            matches.push((c_start, c_last + 1));
        }
        start = byte_end.max(start + 1);
    }
    matches
}

/// Counts total matches for `query` across the current terminal screen.
pub fn count_terminal_matches(
    parser: &vt100::Parser,
    query: &str,
    case_sensitive: bool,
) -> usize {
    if query.is_empty() {
        return 0;
    }
    let screen = parser.screen();
    let (rows, cols) = screen.size();
    let q = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    (0..rows)
        .map(|r| find_row_matches(screen, r, cols, &q, case_sensitive).len())
        .sum()
}

#[allow(dead_code)]
fn _unused_map_check(_: HashMap<PaneId, TerminalSelection>) {}
