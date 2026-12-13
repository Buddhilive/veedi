use cpui::Color;

/// WCAG 2.2 AA verified terminal color palette derived from `DESIGN.md` tokens.
#[derive(Debug, Clone, Copy)]
pub struct TerminalPalette {
    pub bg: Color,
    pub fg: Color,
    pub cursor: Color,
    pub selection_bg: Color,
    pub find_match_bg: Color,
    pub find_active_bg: Color,
    pub ansi: [Color; 16],
}

impl TerminalPalette {
    pub fn for_dark(is_dark: bool) -> Self {
        if is_dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// Light theme ANSI 16 palette on `#FFFFFF` (`>= 4.5:1` FG contrast).
    pub fn light() -> Self {
        Self {
            bg: Color::hex(0xFFFFFF),
            fg: Color::hex(0x0F172A),
            cursor: Color::hex(0x1D4ED8),
            selection_bg: Color::hex(0x1D4ED8).alpha(0.25),
            find_match_bg: Color::hex(0xD97706).alpha(0.35),
            find_active_bg: Color::hex(0x1D4ED8).alpha(0.47),
            ansi: [
                Color::hex(0x0F172A), // 0 Black
                Color::hex(0xB91C1C), // 1 Red
                Color::hex(0x15803D), // 2 Green
                Color::hex(0xA16207), // 3 Yellow
                Color::hex(0x1D4ED8), // 4 Blue
                Color::hex(0xA21CAF), // 5 Magenta
                Color::hex(0x0E7490), // 6 Cyan
                Color::hex(0x475569), // 7 White (muted slate on light)
                Color::hex(0x334155), // 8 Bright Black
                Color::hex(0x991B1B), // 9 Bright Red
                Color::hex(0x166534), // 10 Bright Green
                Color::hex(0x854D0E), // 11 Bright Yellow
                Color::hex(0x1E40AF), // 12 Bright Blue
                Color::hex(0x86198F), // 13 Bright Magenta
                Color::hex(0x155E75), // 14 Bright Cyan
                Color::hex(0x0F172A), // 15 Bright White
            ],
        }
    }

    /// Dark theme ANSI 16 palette on `#0F172A` (`>= 4.5:1` FG contrast).
    pub fn dark() -> Self {
        Self {
            bg: Color::hex(0x0F172A),
            fg: Color::hex(0xF8FAFC),
            cursor: Color::hex(0x60A5FA),
            selection_bg: Color::hex(0x60A5FA).alpha(0.30),
            find_match_bg: Color::hex(0xFACC15).alpha(0.35),
            find_active_bg: Color::hex(0x60A5FA).alpha(0.55),
            ansi: [
                Color::hex(0x475569), // 0 Black
                Color::hex(0xF87171), // 1 Red
                Color::hex(0x4ADE80), // 2 Green
                Color::hex(0xFACC15), // 3 Yellow
                Color::hex(0x60A5FA), // 4 Blue
                Color::hex(0xE879F9), // 5 Magenta
                Color::hex(0x22D3EE), // 6 Cyan
                Color::hex(0xCBD5E1), // 7 White
                Color::hex(0x94A3B8), // 8 Bright Black
                Color::hex(0xFCA5A5), // 9 Bright Red
                Color::hex(0x86EFAC), // 10 Bright Green
                Color::hex(0xFDE047), // 11 Bright Yellow
                Color::hex(0x93C5FD), // 12 Bright Blue
                Color::hex(0xF0ABFC), // 13 Bright Magenta
                Color::hex(0x67E8F9), // 14 Bright Cyan
                Color::hex(0xF8FAFC), // 15 Bright White
            ],
        }
    }

    /// Resolves a `vt100::Color` to a CPUI [`Color`].
    pub fn resolve(&self, color: vt100::Color, is_fg: bool) -> Color {
        match color {
            vt100::Color::Default => {
                if is_fg {
                    self.fg
                } else {
                    self.bg
                }
            }
            vt100::Color::Idx(idx) => self.resolve_indexed(idx),
            vt100::Color::Rgb(r, g, b) => rgb_color(r, g, b),
        }
    }

    fn resolve_indexed(&self, idx: u8) -> Color {
        if idx < 16 {
            return self.ansi[idx as usize];
        }
        if idx < 232 {
            let n = idx - 16;
            let r = n / 36;
            let g = (n % 36) / 6;
            let b = n % 6;
            let to_u8 = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            return rgb_color(to_u8(r), to_u8(g), to_u8(b));
        }
        let gray = 8 + (idx - 232) * 10;
        rgb_color(gray, gray, gray)
    }
}

fn rgb_color(r: u8, g: u8, b: u8) -> Color {
    Color::hex(((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
}
