#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use cpui::Options;
use veedi::app::ExplorerApp;
use veedi::prefs::{default_preferences_path, load_preferences};
use veedi::shell::windows::WindowsShellPort;
use veedi::ui::theme::{dark_theme, light_theme, to_cpui_appearance};

fn main() -> Result<(), cpui::Error> {
    let prefs_path = default_preferences_path();
    let prefs = load_preferences(&prefs_path);
    let shell = Arc::new(WindowsShellPort);

    let options = Options::new("veedi — File Explorer")
        .size(prefs.window_width, prefs.window_height)
        .min_size(720, 480)
        .centered()
        .appearance(to_cpui_appearance(prefs.theme))
        .themes(light_theme(), dark_theme());

    cpui::run(options, ExplorerApp::new(shell, Some(prefs_path)))
}
