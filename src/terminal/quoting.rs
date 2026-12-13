use std::fmt;
use std::path::Path;

/// Supported local shell families for path quoting and command formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellKind {
    PowerShell,
    Cmd,
    GitBash,
    Wsl,
}

/// Errors returned when a path cannot be safely quoted for shell insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathQuoteError {
    ControlCharacter,
    UnsupportedCharacter(char),
    InvalidDrivePath,
}

impl fmt::Display for PathQuoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ControlCharacter => write!(f, "Path contains unsafe control characters."),
            Self::UnsupportedCharacter(ch) => {
                write!(f, "Path contains unsupported character '{ch}' for this shell.")
            }
            Self::InvalidDrivePath => write!(f, "Path could not be mapped to a POSIX drive path."),
        }
    }
}

impl std::error::Error for PathQuoteError {}

fn validate_no_controls(s: &str) -> Result<(), PathQuoteError> {
    if s.chars().any(|c| c.is_control()) {
        return Err(PathQuoteError::ControlCharacter);
    }
    Ok(())
}

/// Quotes a filesystem [`Path`] safely for insertion into the given [`ShellKind`].
pub fn quote_path_for_shell(path: &Path, shell: ShellKind) -> Result<String, PathQuoteError> {
    let raw = path.to_string_lossy();
    validate_no_controls(&raw)?;

    match shell {
        ShellKind::PowerShell => {
            let escaped = raw.replace('\'', "''");
            Ok(format!("'{escaped}'"))
        }
        ShellKind::Cmd => {
            for ch in raw.chars() {
                if ch == '"' || ch == '%' {
                    return Err(PathQuoteError::UnsupportedCharacter(ch));
                }
            }
            Ok(format!("\"{raw}\""))
        }
        ShellKind::GitBash => {
            let posix = windows_to_posix_path(&raw, "")?;
            Ok(posix_single_quote(&posix))
        }
        ShellKind::Wsl => {
            let posix = windows_to_posix_path(&raw, "/mnt")?;
            Ok(posix_single_quote(&posix))
        }
    }
}

/// Formats a `cd` command for the target [`ShellKind`] using safe path quoting.
pub fn format_cd_command(path: &Path, shell: ShellKind) -> Result<String, PathQuoteError> {
    let quoted = quote_path_for_shell(path, shell)?;
    Ok(match shell {
        ShellKind::PowerShell => format!("Set-Location -LiteralPath {quoted}"),
        ShellKind::Cmd => format!("cd /d {quoted}"),
        ShellKind::GitBash | ShellKind::Wsl => format!("cd {quoted}"),
    })
}

fn posix_single_quote(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

fn windows_to_posix_path(raw: &str, prefix: &str) -> Result<String, PathQuoteError> {
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = raw[2..].replace('\\', "/");
        if rest.is_empty() {
            Ok(format!("{prefix}/{drive}/"))
        } else if rest.starts_with('/') {
            Ok(format!("{prefix}/{drive}{rest}"))
        } else {
            Ok(format!("{prefix}/{drive}/{rest}"))
        }
    } else if raw.starts_with('/') {
        Ok(raw.to_string())
    } else {
        Err(PathQuoteError::InvalidDrivePath)
    }
}
