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
