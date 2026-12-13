use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cpui::{Key, KeyCode, Shortcut};
use cpui_test::{Harness, Setup};
use tempfile::tempdir;
use veedi::app::ExplorerApp;
use veedi::fs::{DriveInfo, QuickAccessItem};
use veedi::shell::ShellPort;
use veedi::state::SplitAxis;
use veedi::state::action::{Action, reduce};

#[derive(Default)]
struct MockShell;

impl ShellPort for MockShell {
    fn open_file(&self, _path: &Path) -> io::Result<()> {
        Ok(())
    }

    fn move_to_trash(&self, _paths: &[PathBuf]) -> io::Result<()> {
        Ok(())
    }

    fn permanent_delete(&self, _path: &Path, _is_dir: bool) -> io::Result<()> {
        Ok(())
    }

    fn list_drives(&self) -> Vec<DriveInfo> {
        vec![DriveInfo {
            letter: "C".to_string(),
            label: "C:\\".to_string(),
            root: PathBuf::from(r"C:\"),
        }]
    }

    fn known_folders(&self) -> Vec<QuickAccessItem> {
        vec![QuickAccessItem {
            name: "Root".to_string(),
            path: PathBuf::from(r"C:\"),
        }]
    }
}

fn make_app(prefs_dir: &Path) -> ExplorerApp {
    ExplorerApp::new(Arc::new(MockShell), Some(prefs_dir.join("prefs.toml")))
}

#[test]
fn ui_tab_switching_and_shortcut_disambiguation() {
    let dir = tempdir().unwrap();
    let app = make_app(dir.path());
    let mut harness = Harness::with(Setup::new().size(1120, 720), app);

    assert_eq!(harness.app.state.tabs.len(), 1);
    assert!(harness.app.state.current_tab().is_explorer());

    // Open a Terminal tab via Ctrl+Shift+T.
    harness.shortcut(Shortcut::command(KeyCode::Char('t')).shift());
    assert_eq!(harness.app.state.tabs.len(), 2);
    assert!(harness.app.state.current_tab().is_terminal());

    // Explorer shortcuts (Ctrl+F, Ctrl+L, F2, Ctrl+A) must NOT mutate Explorer state in Terminal mode.
    harness.shortcut(Shortcut::command(KeyCode::Char('f')));
    harness.shortcut(Shortcut::command(KeyCode::Char('l')));
    harness.key(Key::F2);
    harness.shortcut(Shortcut::command(KeyCode::Char('a')));
    assert!(!harness.app.state.address_editing);
    assert!(harness.app.state.rename.is_none());
    assert!(harness.app.state.clipboard.is_none());

    // Ctrl+Tab switches back to Explorer tab.
    harness.shortcut(Shortcut::command(KeyCode::Named(Key::Tab)));
    assert_eq!(harness.app.state.active_tab, 0);
    assert!(harness.app.state.current_tab().is_explorer());

    // Ctrl+F now opens Explorer filter.
    harness.shortcut(Shortcut::command(KeyCode::Char('f')));
    assert!(harness.app.state.current_explorer_tab().unwrap().filter_open);

    // Clean shutdown of PTY on close.
    harness.app.pty.shutdown_all();
}

#[test]
fn ui_terminal_sidebar_toggle_split_and_find_bar() {
    let dir = tempdir().unwrap();
    let app = make_app(dir.path());
    let mut harness = Harness::with(Setup::new().size(1120, 720), app);

    harness.shortcut(Shortcut::command(KeyCode::Char('t')).shift());
    assert!(harness.app.state.current_terminal_tab().unwrap().sidebar_open);

    // Ctrl+Shift+B toggles terminal sidebar.
    harness.shortcut(Shortcut::command(KeyCode::Char('b')).shift());
    assert!(!harness.app.state.current_terminal_tab().unwrap().sidebar_open);

    // Ctrl+Shift+F opens Find-in-Terminal bar.
    harness.shortcut(Shortcut::command(KeyCode::Char('f')).shift());
    assert!(harness.app.state.current_terminal_tab().unwrap().find_open);

    // Split horizontal creates 2 panes; F6 cycles focus between them.
    harness.app.split_active_terminal(SplitAxis::Horizontal);
    let panes = harness
        .app
        .state
        .current_terminal_tab()
        .unwrap()
        .root
        .all_panes();
    assert_eq!(panes.len(), 2);
    let before = harness.app.state.current_terminal_tab().unwrap().focused_pane;
    harness.key(Key::F6);
    let after = harness.app.state.current_terminal_tab().unwrap().focused_pane;
    assert_ne!(before, after);

    // Close one pane -> returns to single pane.
    reduce(&mut harness.app.state, Action::ClosePane(after));
    assert_eq!(
        harness
            .app
            .state
            .current_terminal_tab()
            .unwrap()
            .root
            .all_panes()
            .len(),
        1
    );

    harness.app.pty.shutdown_all();
}
