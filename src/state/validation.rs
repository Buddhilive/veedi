use std::fmt;
use std::path::{Path, PathBuf};

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const ILLEGAL_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Validation errors for Windows filenames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilenameError {
    Empty,
    TrailingDotOrSpace,
    IllegalCharacter(char),
    ControlCharacter,
    ReservedDeviceName(String),
    DotSegment,
}

impl fmt::Display for FilenameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Filename cannot be empty."),
            Self::TrailingDotOrSpace => {
                write!(f, "Filename cannot end with a space or period.")
            }
            Self::IllegalCharacter(ch) => {
                write!(f, "Filename cannot contain '{ch}'.")
            }
            Self::ControlCharacter => {
                write!(f, "Filename cannot contain control characters.")
            }
            Self::ReservedDeviceName(name) => {
                write!(f, "'{name}' is a reserved Windows device name.")
            }
            Self::DotSegment => write!(f, "Filename cannot be '.' or '..'."),
        }
    }
}

impl std::error::Error for FilenameError {}

/// Validates a single Windows filename (not a path).
pub fn validate_windows_filename(name: &str) -> Result<(), FilenameError> {
    if name.trim().is_empty() {
        return Err(FilenameError::Empty);
    }
    if name == "." || name == ".." {
        return Err(FilenameError::DotSegment);
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err(FilenameError::TrailingDotOrSpace);
    }
    for ch in name.chars() {
        if (ch as u32) < 0x20 {
            return Err(FilenameError::ControlCharacter);
        }
        if ILLEGAL_CHARS.contains(&ch) {
            return Err(FilenameError::IllegalCharacter(ch));
        }
    }

    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem.as_str()) {
        return Err(FilenameError::ReservedDeviceName(stem));
    }

    Ok(())
}

/// Converts paths approaching `MAX_PATH` to Windows extended-length (`\\?\`) form.
pub fn to_extended_length_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") || raw.len() < 240 {
        return path.to_path_buf();
    }
    if let Some(unc) = raw.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else if path.is_absolute() {
        PathBuf::from(format!(r"\\?\{raw}"))
    } else {
        path.to_path_buf()
    }
}

/// Sanitizes an untrusted terminal title (from OSC 0/2) by stripping control
/// and Unicode BiDi override characters, collapsing whitespace, and clamping length.
pub fn sanitize_terminal_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(128));
    let mut prev_space = false;

    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if ch.is_control() || is_bidi_override(ch) {
            continue;
        }
        prev_space = false;
        if out.chars().count() >= 128 {
            break;
        }
        out.push(ch);
    }

    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Parses an OSC 7 `file://` URI into a local [`PathBuf`].
///
/// Rejects remote/UNC hosts (anything other than empty or `localhost`) and
/// control characters to prevent NTLM/SMB leaks or path injection.
pub fn parse_local_osc7_cwd(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let slash_idx = rest.find('/')?;
    let host = &rest[..slash_idx];
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }

    let encoded_path = &rest[slash_idx..];
    let decoded = percent_decode_utf8(encoded_path)?;
    if decoded.chars().any(|c| c.is_control() || is_bidi_override(c)) {
        return None;
    }

    // Windows OSC 7 URIs commonly look like `file:///C:/Users/foo` or `file://HOST/C:/...`.
    let trimmed = decoded.strip_prefix('/').unwrap_or(&decoded);
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let win_path = trimmed.replace('/', "\\");
        return Some(PathBuf::from(win_path));
    }

    None
}

fn is_bidi_override(ch: char) -> bool {
    matches!(
        ch,
        '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
