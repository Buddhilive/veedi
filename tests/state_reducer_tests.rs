use std::path::{Path, PathBuf};

use tempfile::tempdir;
use veedi::fs::{DirectoryEntry, EntryKind};
use veedi::prefs::{UserPreferences, load_preferences, save_preferences};
use veedi::state::action::{Action, reduce};
use veedi::state::validation::{
    FilenameError, parse_local_osc7_cwd, sanitize_terminal_title, to_extended_length_path,
    validate_windows_filename,
};
use veedi::state::{
    AppState, ClipboardMode, SortColumn, SortDirection, SplitAxis, SplitNode, ThemeMode,
};
use veedi::terminal::quoting::{PathQuoteError, ShellKind, format_cd_command, quote_path_for_shell};

fn make_entry(name: &str, kind: EntryKind, size: u64, is_hidden: bool) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_string(),
        path: PathBuf::from(format!(r"C:\test\{name}")),
        kind,
        size,
        modified: None,
        is_hidden,
        is_system: false,
        is_readonly: false,
        is_reparse_point: false,
        type_label: match kind {
            EntryKind::Directory => "Folder".to_string(),
            EntryKind::File => "TXT File".to_string(),
            EntryKind::Symlink => "Link".to_string(),
        },
    }
}

#[test]
fn navigation_history_back_forward_up() {
    let mut state = AppState::new(
        PathBuf::from(r"C:\Users\Test"),
        false,
        ThemeMode::System,
        240.0,
    );
    reduce(
        &mut state,
        Action::Navigate(PathBuf::from(r"C:\Users\Test\Docs")),
    );
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"C:\Users\Test\Docs")
    );
    assert_eq!(state.current_explorer_tab().unwrap().back_stack.len(), 1);

    reduce(&mut state, Action::GoBack);
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"C:\Users\Test")
    );
    assert_eq!(state.current_explorer_tab().unwrap().forward_stack.len(), 1);

    reduce(&mut state, Action::GoForward);
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"C:\Users\Test\Docs")
    );

    reduce(&mut state, Action::GoUp);
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"C:\Users\Test")
    );
}

#[test]
fn sorting_groups_directories_first_and_toggles_direction() {
    let mut state = AppState::new(PathBuf::from(r"C:\test"), false, ThemeMode::Light, 240.0);
    let entries = vec![
        make_entry("zebra.txt", EntryKind::File, 100, false),
        make_entry("alpha", EntryKind::Directory, 0, false),
        make_entry("beta.txt", EntryKind::File, 500, false),
    ];
    reduce(
        &mut state,
        Action::DirectoryLoaded {
            tab_id: 1,
            path: PathBuf::from(r"C:\test"),
            entries,
        },
    );

    let names: Vec<&str> = state
        .current_explorer_tab()
        .unwrap()
        .entries
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, vec!["alpha", "beta.txt", "zebra.txt"]);

    reduce(&mut state, Action::ToggleSort(SortColumn::Size));
    assert_eq!(
        state.current_explorer_tab().unwrap().sort.column,
        SortColumn::Size
    );
    assert_eq!(
        state.current_explorer_tab().unwrap().sort.direction,
        SortDirection::Ascending
    );

    reduce(&mut state, Action::ToggleSort(SortColumn::Size));
    assert_eq!(
        state.current_explorer_tab().unwrap().sort.direction,
        SortDirection::Descending
    );
    let names_desc: Vec<&str> = state
        .current_explorer_tab()
        .unwrap()
        .entries
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    // Directory stays first even when sorting files by descending size.
    assert_eq!(names_desc, vec!["alpha", "beta.txt", "zebra.txt"]);
}

#[test]
fn selection_and_clipboard_operations() {
    let mut state = AppState::new(PathBuf::from(r"C:\test"), false, ThemeMode::Light, 240.0);
    let entries = vec![
        make_entry("a.txt", EntryKind::File, 10, false),
        make_entry("b.txt", EntryKind::File, 20, false),
        make_entry("c.txt", EntryKind::File, 30, false),
        make_entry(".hidden", EntryKind::File, 5, true),
    ];
    reduce(
        &mut state,
        Action::DirectoryLoaded {
            tab_id: 1,
            path: PathBuf::from(r"C:\test"),
            entries,
        },
    );

    assert_eq!(state.current_explorer_tab().unwrap().visible_entries(false).len(), 3);
    assert_eq!(state.current_explorer_tab().unwrap().visible_entries(true).len(), 4);

    reduce(&mut state, Action::SelectSingle(0));
    reduce(&mut state, Action::SelectRange(2));
    assert_eq!(state.current_explorer_tab().unwrap().selected_paths.len(), 3);

    reduce(&mut state, Action::CopySelected);
    assert_eq!(
        state.clipboard.as_ref().map(|c| c.mode),
        Some(ClipboardMode::Copy)
    );
    assert_eq!(state.clipboard.as_ref().map(|c| c.paths.len()), Some(3));

    reduce(&mut state, Action::ToggleSelect(1));
    assert_eq!(state.current_explorer_tab().unwrap().selected_paths.len(), 2);

    reduce(&mut state, Action::SelectAll);
    assert_eq!(state.current_explorer_tab().unwrap().selected_paths.len(), 3);
}

#[test]
fn windows_filename_and_extended_path_validation() {
    assert_eq!(validate_windows_filename(""), Err(FilenameError::Empty));
    assert_eq!(
        validate_windows_filename("bad."),
        Err(FilenameError::TrailingDotOrSpace)
    );
    assert_eq!(
        validate_windows_filename("a<b"),
        Err(FilenameError::IllegalCharacter('<'))
    );
    assert_eq!(
        validate_windows_filename("CON.txt"),
        Err(FilenameError::ReservedDeviceName("CON".to_string()))
    );
    assert!(validate_windows_filename("Report 2026.pdf").is_ok());

    let long = PathBuf::from(format!(r"C:\{}", "a".repeat(250)));
    let ext = to_extended_length_path(&long);
    assert!(ext.to_string_lossy().starts_with(r"\\?\"));
    assert_eq!(
        to_extended_length_path(Path::new(r"C:\short")),
        Path::new(r"C:\short")
    );
}

#[test]
fn multi_tab_isolation_and_live_filter() {
    let mut state = AppState::new(PathBuf::from(r"C:\Tab1"), false, ThemeMode::System, 240.0);
    reduce(&mut state, Action::NewTab(Some(PathBuf::from(r"D:\Tab2"))));
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(state.active_tab, 1);
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"D:\Tab2")
    );

    reduce(&mut state, Action::SwitchTab(0));
    assert_eq!(
        state.current_explorer_tab().unwrap().current_path,
        PathBuf::from(r"C:\Tab1")
    );

    reduce(
        &mut state,
        Action::DirectoryLoaded {
            tab_id: 1,
            path: PathBuf::from(r"C:\Tab1"),
            entries: vec![
                make_entry("Invoice_2026.pdf", EntryKind::File, 100, false),
                make_entry("Notes.txt", EntryKind::File, 20, false),
            ],
        },
    );
    reduce(&mut state, Action::OpenFilter);
    reduce(&mut state, Action::UpdateFilter("invoice".to_string()));
    assert_eq!(state.current_explorer_tab().unwrap().visible_entries(false).len(), 1);

    reduce(&mut state, Action::CloseTab(1));
    assert_eq!(state.tabs.len(), 1);
}

#[test]
fn preferences_roundtrip_and_corrupt_fallback() {
    let dir = tempdir().unwrap();
    let prefs_path = dir.path().join("prefs.toml");

    // Missing file returns defaults.
    assert_eq!(load_preferences(&prefs_path), UserPreferences::default());

    let custom = UserPreferences {
        theme: ThemeMode::Dark,
        show_hidden: true,
        sidebar_width: 310.0,
        ..UserPreferences::default()
    };
    save_preferences(&prefs_path, &custom).unwrap();
    assert_eq!(load_preferences(&prefs_path), custom);

    // Corrupt TOML falls back to defaults.
    std::fs::write(&prefs_path, "not = [valid toml").unwrap();
    assert_eq!(load_preferences(&prefs_path), UserPreferences::default());
}

#[test]
fn terminal_tab_creation_guards_and_split_invariants() {
    let mut state = AppState::new(PathBuf::from(r"C:\Work"), false, ThemeMode::Dark, 240.0);
    reduce(
        &mut state,
        Action::NewTerminalTab {
            shell_name: "PowerShell".to_string(),
            shell_kind: ShellKind::PowerShell,
            cwd: PathBuf::from(r"C:\Work"),
            sidebar_open: true,
        },
    );
    assert_eq!(state.tabs.len(), 2);
    assert!(state.current_tab().is_terminal());

    // Explorer-only actions must be safe no-ops on Terminal tabs.
    reduce(&mut state, Action::Navigate(PathBuf::from(r"C:\Other")));
    reduce(&mut state, Action::OpenFilter);
    reduce(&mut state, Action::SelectAll);
    reduce(&mut state, Action::CopySelected);
    reduce(&mut state, Action::BeginRename);
    assert!(state.clipboard.is_none());
    assert!(state.rename.is_none());

    // Title sanitization strips control & BiDi override chars.
    let term_id = state.current_tab().id();
    let pane_1 = state.current_terminal_tab().unwrap().focused_pane;
    reduce(
        &mut state,
        Action::TerminalTitleChanged {
            tab_id: term_id,
            pane_id: pane_1,
            title: "pwsh\x1b[31m\u{202E} — repo\x07".to_string(),
        },
    );
    assert_eq!(state.current_tab().title(), "pwsh[31m — repo");

    // Split horizontal -> vertical -> close focused pane collapses cleanly.
    reduce(
        &mut state,
        Action::SplitPane {
            axis: SplitAxis::Horizontal,
        },
    );
    let pane_2 = state.current_terminal_tab().unwrap().focused_pane;
    assert_ne!(pane_1, pane_2);
    assert_eq!(state.current_terminal_tab().unwrap().root.all_panes(), vec![pane_1, pane_2]);

    reduce(
        &mut state,
        Action::ResizeSplit {
            first_pane: pane_1,
            ratio: 0.99,
        },
    );
    if let SplitNode::Split { ratio, .. } = &state.current_terminal_tab().unwrap().root {
        assert!((*ratio - 0.85).abs() < f32::EPSILON);
    } else {
        panic!("expected Split node");
    }

    reduce(&mut state, Action::ClosePane(pane_2));
    assert_eq!(
        state.current_terminal_tab().unwrap().root,
        SplitNode::Leaf(pane_1)
    );
    assert_eq!(state.current_terminal_tab().unwrap().focused_pane, pane_1);

    // Closing last pane closes the terminal tab.
    reduce(&mut state, Action::ClosePane(pane_1));
    assert_eq!(state.tabs.len(), 1);
    assert!(state.current_tab().is_explorer());
}

#[test]
fn terminal_quoting_and_osc7_security_sanitization() {
    let tricky = Path::new(r"C:\Users\O'Brien\$(whoami)\dir");
    assert_eq!(
        quote_path_for_shell(tricky, ShellKind::PowerShell).unwrap(),
        r"'C:\Users\O''Brien\$(whoami)\dir'"
    );
    assert_eq!(
        format_cd_command(tricky, ShellKind::PowerShell).unwrap(),
        r"Set-Location -LiteralPath 'C:\Users\O''Brien\$(whoami)\dir'"
    );
    assert_eq!(
        quote_path_for_shell(tricky, ShellKind::Wsl).unwrap(),
        "'/mnt/c/Users/O'\\''Brien/$(whoami)/dir'"
    );
    assert_eq!(
        quote_path_for_shell(Path::new("C:\\bad\npath"), ShellKind::Cmd),
        Err(PathQuoteError::ControlCharacter)
    );
    assert_eq!(
        quote_path_for_shell(Path::new(r"C:\%COMSPEC%"), ShellKind::Cmd),
        Err(PathQuoteError::UnsupportedCharacter('%'))
    );

    assert_eq!(
        sanitize_terminal_title("  hello\u{202E}\x07\nworld  "),
        "hello world"
    );
    assert_eq!(
        parse_local_osc7_cwd("file:///C:/Users/Buddhi/my%20repo"),
        Some(PathBuf::from(r"C:\Users\Buddhi\my repo"))
    );
    assert_eq!(
        parse_local_osc7_cwd("file://localhost/D:/dev"),
        Some(PathBuf::from(r"D:\dev"))
    );
    // Reject remote/UNC hosts to prevent SMB/NTLM leaks.
    assert_eq!(parse_local_osc7_cwd("file://evil.example.com/C:/share"), None);
}
