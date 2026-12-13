use cpui::Ui;

use crate::app::ExplorerApp;
use crate::ops::{ConflictPolicy, FileOpRequest};
use crate::state::DialogState;
use crate::state::action::{Action, reduce};

/// Renders accessible modal dialogs for permanent delete confirmation, file conflicts, and rename.
pub fn render_dialogs(app: &mut ExplorerApp, ui: &mut Ui<'_>) {
    match app.state.dialog.clone() {
        DialogState::None => {}
        DialogState::ConfirmPermanentDelete { paths } => {
            let key = "confirm_permanent_delete";
            if !ui.is_dialog_open(key) {
                ui.open_dialog(key);
            }
            let title = format!("Permanently delete {} item(s)?", paths.len());
            if ui
                .alert_dialog(key, title)
                .description("These items will be permanently removed and cannot be recovered from the Recycle Bin.")
                .cancel("Cancel")
                .confirm("Delete Permanently")
                .danger()
                .confirmed()
            {
                reduce(&mut app.state, Action::CloseDialog);
                app.worker
                    .request_file_op(FileOpRequest::PermanentDelete { paths });
            } else if ui.dialog_dismissed(key) {
                reduce(&mut app.state, Action::CloseDialog);
            }
        }
        DialogState::ResolveConflict {
            source,
            destination,
            is_move,
        } => {
            let key = "resolve_conflict";
            if !ui.is_dialog_open(key) {
                ui.open_dialog(key);
            }
            let name = destination
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut chosen: Option<ConflictPolicy> = None;
            ui.dialog(key)
                .title(format!("'{}' already exists", name))
                .children(|ui| {
                    ui.column().gap(12).children(|ui| {
                        ui.text("Choose how to handle the existing item at the destination.");
                        ui.row().gap(8).children(|ui| {
                            if ui.button("Replace").danger().clicked() {
                                chosen = Some(ConflictPolicy::Replace);
                                ui.close_dialog(key);
                            }
                            if ui.button("Keep Both").primary().clicked() {
                                chosen = Some(ConflictPolicy::KeepBoth);
                                ui.close_dialog(key);
                            }
                            if ui.button("Skip").clicked() {
                                chosen = Some(ConflictPolicy::Skip);
                                ui.close_dialog(key);
                            }
                        });
                    });
                });
            if let Some(policy) = chosen {
                app.resolve_conflict(source, destination, is_move, policy);
            } else if ui.dialog_dismissed(key) {
                reduce(&mut app.state, Action::CloseDialog);
            }
        }
    }

    // Inline/modal rename prompt when F2 is active.
    if let Some(mut rename) = app.state.rename.clone() {
        let key = "rename_entry";
        if !ui.is_dialog_open(key) {
            ui.open_dialog(key);
        }
        let mut submit = false;
        let mut cancel = false;
        ui.dialog(key).title("Rename").children(|ui| {
            ui.column().gap(10).children(|ui| {
                let resp = ui
                    .text_input(&mut rename.draft_name)
                    .autofocus()
                    .placeholder("Enter new name");
                if resp.submitted() {
                    submit = true;
                }
                if let Some(err) = &rename.error {
                    ui.alert(err).danger();
                }
                ui.row().gap(8).children(|ui| {
                    if ui.button("Rename").primary().clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                        ui.close_dialog(key);
                    }
                });
            });
        });

        app.state.rename = Some(rename.clone());
        if submit {
            reduce(&mut app.state, Action::ValidateRename);
            if app.state.rename.as_ref().is_some_and(|r| r.error.is_none()) {
                let target = rename.target_path;
                let new_name = rename.draft_name;
                reduce(&mut app.state, Action::CancelRename);
                ui.close_dialog(key);
                app.worker.request_file_op(FileOpRequest::Rename {
                    path: target,
                    new_name,
                });
            }
        } else if cancel || ui.dialog_dismissed(key) {
            reduce(&mut app.state, Action::CancelRename);
        }
    }
}
