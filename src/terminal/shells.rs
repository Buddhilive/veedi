use std::collections::HashSet;
use std::path::{Path, PathBuf};

use portable_pty::CommandBuilder;

use crate::terminal::quoting::ShellKind;

/// Descriptor for an available local Windows shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellProfile {
    pub id: String,
    pub display_name: String,
    pub kind: ShellKind,
    pub executable: PathBuf,
    pub args: Vec<String>,
}

impl ShellProfile {
    /// Builds a [`CommandBuilder`] configured for this shell and optional OSC 7 CWD hooks.
    pub fn build_command(&self) -> CommandBuilder {
        let mut cmd = CommandBuilder::new(&self.executable);
        for arg in &self.args {
            cmd.arg(arg);
        }
        match self.kind {
            ShellKind::PowerShell => {
                // Emit OSC 7 on every prompt so the terminal sidebar stays synced.
                cmd.arg("-NoLogo");
                cmd.arg("-NoExit");
                cmd.arg("-Command");
                cmd.arg(
                    "function prompt { $e=[char]27; $a=[char]7; $p=($PWD.Path -replace '\\\\','/'); Write-Host -NoNewline \"$e]7;file://localhost/$p$a\"; \"PS $($executionContext.SessionState.Path.CurrentLocation)$('>' * ($nestedPromptLevel + 1)) \" }",
                );
            }
            ShellKind::GitBash => {
                cmd.env(
                    "PROMPT_COMMAND",
                    r#"printf '\e]7;file://localhost/%s\a' "$(cygpath -m "$PWD" 2>/dev/null || pwd)""#,
                );
            }
            ShellKind::Cmd | ShellKind::Wsl => {}
        }
        cmd
    }
}

/// Discovers available local Windows shells in priority order.
pub fn discover_shells() -> Vec<ShellProfile> {
    let path_env = std::env::var_os("PATH").unwrap_or_default();
    let path_dirs: Vec<PathBuf> = std::env::split_paths(&path_env).collect();
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let program_files_x86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let comspec = std::env::var_os("ComSpec").map(PathBuf::from);

    discover_shells_with(
        &path_dirs,
        program_files.as_deref(),
        program_files_x86.as_deref(),
        local_app_data.as_deref(),
        &system_root,
        comspec.as_deref(),
        |p| p.is_file(),
    )
}

/// Testable shell discovery accepting explicit probe directories and an existence predicate.
pub fn discover_shells_with<F>(
    path_dirs: &[PathBuf],
    program_files: Option<&Path>,
    program_files_x86: Option<&Path>,
    local_app_data: Option<&Path>,
    system_root: &Path,
    comspec: Option<&Path>,
    exists: F,
) -> Vec<ShellProfile>
where
    F: Fn(&Path) -> bool,
{
    let mut profiles = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    let mut push_unique = |id: &str,
                           display_name: &str,
                           kind: ShellKind,
                           candidate: PathBuf,
                           args: Vec<String>| {
        if !exists(&candidate) {
            return;
        }
        let key = candidate.to_string_lossy().to_ascii_lowercase();
        if seen_paths.insert(key) {
            profiles.push(ShellProfile {
                id: id.to_string(),
                display_name: display_name.to_string(),
                kind,
                executable: candidate,
                args,
            });
        }
    };

    // 1. PowerShell 7+ (pwsh.exe)
    for dir in path_dirs {
        push_unique(
            "pwsh",
            "PowerShell 7",
            ShellKind::PowerShell,
            dir.join("pwsh.exe"),
            Vec::new(),
        );
    }
    if let Some(pf) = program_files {
        push_unique(
            "pwsh",
            "PowerShell 7",
            ShellKind::PowerShell,
            pf.join("PowerShell").join("7").join("pwsh.exe"),
            Vec::new(),
        );
    }

    // 2. Windows PowerShell (powershell.exe)
    let win_ps = system_root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    push_unique(
        "powershell",
        "Windows PowerShell",
        ShellKind::PowerShell,
        win_ps,
        Vec::new(),
    );

    // 3. Command Prompt (cmd.exe)
    if let Some(cs) = comspec {
        push_unique(
            "cmd",
            "Command Prompt",
            ShellKind::Cmd,
            cs.to_path_buf(),
            Vec::new(),
        );
    }
    push_unique(
        "cmd",
        "Command Prompt",
        ShellKind::Cmd,
        system_root.join("System32").join("cmd.exe"),
        Vec::new(),
    );

    // 4. Git Bash
    let mut git_bash_candidates = Vec::new();
    if let Some(pf) = program_files {
        git_bash_candidates.push(pf.join("Git").join("bin").join("bash.exe"));
    }
    if let Some(pf86) = program_files_x86 {
        git_bash_candidates.push(pf86.join("Git").join("bin").join("bash.exe"));
    }
    if let Some(lad) = local_app_data {
        git_bash_candidates.push(
            lad.join("Programs")
                .join("Git")
                .join("bin")
                .join("bash.exe"),
        );
    }
    for cand in git_bash_candidates {
        push_unique(
            "git-bash",
            "Git Bash",
            ShellKind::GitBash,
            cand,
            vec!["--login".to_string(), "-i".to_string()],
        );
    }

    // 5. WSL
    push_unique(
        "wsl",
        "WSL",
        ShellKind::Wsl,
        system_root.join("System32").join("wsl.exe"),
        Vec::new(),
    );

    profiles
}

/// Returns the default shell profile (prefers `pwsh` > `powershell` > `cmd`).
pub fn default_shell(profiles: &[ShellProfile]) -> ShellProfile {
    profiles
        .first()
        .cloned()
        .unwrap_or_else(|| ShellProfile {
            id: "cmd".to_string(),
            display_name: "Command Prompt".to_string(),
            kind: ShellKind::Cmd,
            executable: PathBuf::from("cmd.exe"),
            args: Vec::new(),
        })
}
