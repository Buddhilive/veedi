use cpui::{Appearance, BaseColor, Color, Theme};

use crate::state::ThemeMode;

/// Converts [`ThemeMode`] to CPUI's [`Appearance`].
pub fn to_cpui_appearance(mode: ThemeMode) -> Appearance {
    match mode {
        ThemeMode::System => Appearance::System,
        ThemeMode::Light => Appearance::Light,
        ThemeMode::Dark => Appearance::Dark,
    }
}

/// Builds the WCAG 2.2 AA verified Light theme matching `DESIGN.md`.
pub fn light_theme() -> Theme {
    let mut theme = Theme::light()
        .with_base_color(BaseColor::Slate)
        .with_accent(Color::hex(0x1D4ED8));
    theme.background = Color::hex(0xF8FAFC);
    theme.surface = Color::hex(0xFFFFFF);
    theme.muted = Color::hex(0xF1F5F9);
    theme.foreground = Color::hex(0x0F172A);
    theme.muted_foreground = Color::hex(0x475569);
    theme.border = Color::hex(0xCBD5E1);
    theme.danger = Color::hex(0xB91C1C);
    theme.danger_foreground = Color::hex(0xFFFFFF);
    theme.accent_foreground = Color::hex(0xFFFFFF);
    theme.radius_sm = 4.0;
    theme.radius = 6.0;
    theme.radius_lg = 8.0;
    theme
}

/// Builds the WCAG 2.2 AA verified Dark theme matching `DESIGN.md`.
pub fn dark_theme() -> Theme {
    let mut theme = Theme::dark()
        .with_base_color(BaseColor::Slate)
        .with_accent(Color::hex(0x60A5FA));
    theme.background = Color::hex(0x0F172A);
    theme.surface = Color::hex(0x1E293B);
    theme.muted = Color::hex(0x334155);
    theme.foreground = Color::hex(0xF8FAFC);
    theme.muted_foreground = Color::hex(0xCBD5E1);
    theme.border = Color::hex(0x475569);
    theme.danger = Color::hex(0xF87171);
    theme.danger_foreground = Color::hex(0x0F172A);
    theme.accent_foreground = Color::hex(0x0F172A);
    theme.radius_sm = 4.0;
    theme.radius = 6.0;
    theme.radius_lg = 8.0;
    theme
}
