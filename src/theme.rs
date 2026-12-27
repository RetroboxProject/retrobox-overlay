//! The look of the overlay's screens: es-theme-imago's, dark and with a blue accent, the same
//! whatever theme EmulationStation uses. From EmulationStation it takes only its settings
//! (`es_settings.cfg`): the language, the sizes, the clock and the buttons.

use std::path::{Path, PathBuf};

use retrobox_input::es_settings::Interface;

use crate::ui::glyphs::Glyph;
use crate::ui::metrics::Metrics;

/// A colour: `RRGGBBAA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Rgba {
    /// The tiny-skia colour.
    pub fn to_color(self) -> tiny_skia::Color {
        let [r, g, b, a] = self.0.to_be_bytes();
        tiny_skia::Color::from_rgba8(r, g, b, a)
    }

    /// The same colour with its opacity scaled by `alpha` (0..=255).
    pub fn with_alpha(self, alpha: u8) -> Self {
        let [r, g, b, a] = self.0.to_be_bytes();
        let a = (u16::from(a) * u16::from(alpha) / 255) as u8;
        Self(u32::from_be_bytes([r, g, b, a]))
    }

    /// The cosmic-text colour.
    pub fn to_text_color(self) -> cosmic_text::Color {
        let [r, g, b, a] = self.0.to_be_bytes();
        cosmic_text::Color::rgba(r, g, b, a)
    }
}

/// How the text of a kind of element is.
#[derive(Debug, Clone)]
pub struct TextStyle {
    /// The font's file.
    pub font: PathBuf,
    pub color: Rgba,
}

/// The look of es-theme-imago's menus with its dark colours and its azure
/// blue accent, as retrostation shows them over the whole screen.
mod look {
    use super::Rgba;

    /// Behind the entries: darker than there, as this look is the only one.
    pub const PAGE: Rgba = Rgba(0x1F1F_27FF);
    /// The bands of the title and the help.
    pub const EDGE: Rgba = Rgba(0x1717_1FFF);
    /// The names of the groups.
    pub const GROUP: Rgba = Rgba(0x1717_1FFF);
    pub const TEXT: Rgba = Rgba(0xF2F2_F7FF);
    /// Secondary text: the disc line, a notice's.
    pub const TEXT_DIM: Rgba = Rgba(0xA0A0_ADFF);
    pub const SEPARATOR: Rgba = Rgba(0xF2F2_F71E);
    /// The line at the edge of a band.
    pub const EDGE_LINE: Rgba = Rgba(0xF2F2_F740);
    pub const ACCENT: Rgba = Rgba(0x1CC2_F8FF);
    pub const ACCENT_TEXT: Rgba = Rgba(0x1111_18FF);
    /// The status line and the help.
    pub const STATUS: Rgba = Rgba(0xF0F0_F0FF);
    pub const HELP: Rgba = Rgba(0xF0F0_F0F2);
}

/// Retrobox's interface font, retrobox-core's Nunito, and the companion of
/// the help.
const REGULAR: &str = "Nunito-Regular.ttf";
const MEDIUM: &str = "Nunito-Medium.ttf";
const CONDENSED: &str = "RetroboxCondensed-Regular.ttf";

/// A font of retrobox-core (a static one, with its `-Bold` next to it): through the layered
/// `share/` (so `~/.config/retrobox/fonts/` or `/etc/retrobox/fonts/` can replace it), else at
/// the fixed paths the packages and `install.sh` link it at.
fn core_font(file: &str) -> Option<PathBuf> {
    const FIXED: [&str; 2] = [
        "/usr/share/retrobox/fonts",
        "/usr/local/share/retrobox/fonts",
    ];
    retrobox_input::paths::layered_file(&format!("fonts/{file}")).or_else(|| {
        FIXED
            .iter()
            .map(|dir| Path::new(dir).join(file))
            .find(|path| path.is_file())
    })
}

/// Nunito. Empty when there is none: the fallbacks of
/// [`Fonts`](crate::ui::text::Fonts) take over.
pub fn retrobox_font() -> PathBuf {
    core_font(REGULAR).unwrap_or_default()
}

/// What every screen of the overlay is drawn with.
#[derive(Debug, Clone)]
pub struct MenuTheme {
    /// EmulationStation's settings that count here.
    pub interface: Interface,
    pub background: Rgba,
    /// The bands of the title and the help, and the line at their edge.
    pub edge: Rgba,
    pub edge_line: Rgba,
    /// The selected entry, and the text on it.
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub separator: Rgba,
    pub text: TextStyle,
    pub text_small: TextStyle,
    /// The names of the groups of entries, and the band they are on.
    pub group: TextStyle,
    pub group_band: Rgba,
    pub status: TextStyle,
    pub help: TextStyle,
}

impl Default for MenuTheme {
    fn default() -> Self {
        Self::new(Interface::default())
    }
}

impl MenuTheme {
    /// The overlay's theme, with EmulationStation's settings.
    pub fn load() -> Self {
        Self::new(Interface::load())
    }

    fn new(interface: Interface) -> Self {
        let regular = retrobox_font();
        let style = |file: &str, color| TextStyle {
            font: core_font(file).unwrap_or_else(|| regular.clone()),
            color,
        };
        Self {
            interface,
            background: look::PAGE,
            edge: look::EDGE,
            edge_line: look::EDGE_LINE,
            accent: look::ACCENT,
            accent_text: look::ACCENT_TEXT,
            separator: look::SEPARATOR,
            text: style(MEDIUM, look::TEXT),
            text_small: style(REGULAR, look::TEXT_DIM),
            group: style(MEDIUM, look::ACCENT),
            group_band: look::GROUP,
            status: style(REGULAR, look::STATUS),
            help: style(CONDENSED, look::HELP),
        }
    }

    /// The buttons ES confirms and goes back with (its
    /// `InputConfig::AssignActionButtons`).
    pub const fn ok_and_back(&self) -> (Glyph, Glyph) {
        if self.interface.invert_buttons {
            (Glyph::East, Glyph::South)
        } else {
            (Glyph::South, Glyph::East)
        }
    }

    /// The sizes on a screen (width, height).
    pub fn metrics(&self, screen: (u32, u32)) -> Metrics {
        Metrics::new(screen, &self.interface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_are_es_s() {
        let mut theme = MenuTheme::default();
        assert_eq!(theme.ok_and_back(), (Glyph::South, Glyph::East));
        theme.interface.invert_buttons = true;
        assert_eq!(theme.ok_and_back(), (Glyph::East, Glyph::South));
    }
}
