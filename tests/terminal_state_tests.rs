use std::collections::HashSet;
use std::path::{Path, PathBuf};

use veedi::terminal::quoting::{PathQuoteError, ShellKind, format_cd_command, quote_path_for_shell};
use veedi::terminal::shells::{default_shell, discover_shells_with};

#[test]
fn discover_shells_priority_dedup_and_fallback() {
    let path_a = PathBuf::from(r"C:\Tools\pwsh");
    let path_b = PathBuf::from(r"C:\Tools\pwsh");
    let pf = PathBuf::from(r"C:\Program Files");
    let pf86 = PathBuf::from(r"C:\Program Files (x86)");
    let lad = PathBuf::from(r"C:\Users\Test\AppData\Local");
    let sys = PathBuf::from(r"C:\Windows");
    let comspec = PathBuf::from(r"C:\Windows\System32\cmd.exe");

    let existing: HashSet<PathBuf> = [
        path_a.join("pwsh.exe"),
        pf.join("PowerShell").join("7").join("pwsh.exe"),
        sys.join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe"),
        comspec.clone(),
        pf.join("Git").join("bin").join("bash.exe"),
        sys.join("System32").join("wsl.exe"),
    ]
    .into_iter()
    .collect();

    let shells = discover_shells_with(
        &[path_a.clone(), path_b],
        Some(&pf),
        Some(&pf86),
        Some(&lad),
        &sys,
        Some(&comspec),
        |p| existing.contains(p),
    );

    let ids: Vec<&str> = shells.iter().map(|s| s.id.as_str()).collect();
    // pwsh.exe from PATH + ProgramFiles are distinct paths, plus powershell, cmd (deduped), git-bash, wsl.
    assert_eq!(ids[0], "pwsh");
    assert!(ids.contains(&"powershell"));
    assert_eq!(ids.iter().filter(|&&id| id == "cmd").count(), 1);
    assert!(ids.contains(&"git-bash"));
    assert!(ids.contains(&"wsl"));

    let def = default_shell(&shells);
    assert_eq!(def.id, "pwsh");

    // Empty discovery falls back cleanly to cmd.exe.
    let empty = discover_shells_with(&[], None, None, None, &sys, None, |_| false);
    assert!(empty.is_empty());
    assert_eq!(default_shell(&empty).kind, ShellKind::Cmd);
}

#[test]
fn quote_path_for_shell_all_flavors() {
    let p = Path::new(r"C:\My Projects\O'Brien & Co");
    assert_eq!(
        quote_path_for_shell(p, ShellKind::PowerShell).unwrap(),
        r"'C:\My Projects\O''Brien & Co'"
    );
    assert_eq!(
        quote_path_for_shell(p, ShellKind::Cmd).unwrap(),
        r#""C:\My Projects\O'Brien & Co""#
    );
    assert_eq!(
        quote_path_for_shell(p, ShellKind::GitBash).unwrap(),
        "'/c/My Projects/O'\\''Brien & Co'"
    );
    assert_eq!(
        format_cd_command(p, ShellKind::Wsl).unwrap(),
        "cd '/mnt/c/My Projects/O'\\''Brien & Co'"
    );
    assert_eq!(
        quote_path_for_shell(Path::new("C:\\evil\r\nwhoami"), ShellKind::PowerShell),
        Err(PathQuoteError::ControlCharacter)
    );
}
