use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::state::{SortState, ThemeMode};

/// Persisted user preferences stored as TOML in `%APPDATA%\veedi\preferences.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPreferences {
    pub theme: ThemeMode,
    pub show_hidden: bool,
    pub sort: SortState,
    pub sidebar_width: f32,
    pub window_width: f32,
    pub window_height: f32,
    pub default_shell: Option<String>,
    pub scrollback_lines: usize,
    pub term_sidebar_open: bool,
    pub term_sidebar_width: f32,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            show_hidden: false,
            sort: SortState::default(),
            sidebar_width: 240.0,
            window_width: 1120.0,
            window_height: 720.0,
            default_shell: None,
            scrollback_lines: 10_000,
            term_sidebar_open: true,
            term_sidebar_width: 240.0,
        }
    }
}

/// Returns `%APPDATA%\veedi\preferences.toml` (falling back to `.veedi-preferences.toml`).
pub fn default_preferences_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata)
            .join("veedi")
            .join("preferences.toml")
    } else {
        PathBuf::from(".veedi-preferences.toml")
    }
}

/// Loads preferences from `path`, falling back to defaults if missing or corrupt.
pub fn load_preferences(path: &Path) -> UserPreferences {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return UserPreferences::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

/// Saves preferences atomically to `path`, creating parent directories if needed.
pub fn save_preferences(path: &Path, prefs: &UserPreferences) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let serialized = toml::to_string_pretty(prefs).map_err(io::Error::other)?;
    std::fs::write(path, serialized)
}
