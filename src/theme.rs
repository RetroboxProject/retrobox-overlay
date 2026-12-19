//! The look of the overlay's screens: Retrobox's own (dark, with a blue accent and Nunito
//! Sans), the same whatever theme EmulationStation uses. From EmulationStation it takes only
//! its settings (`es_settings.cfg`): the language, the 12-hour clock and the buttons' layout.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use retrobox_input::es_settings;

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

    /// `self` moved towards `other` by `amount` (0: self, 1: other), opacity
    /// included.
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let (from, to) = (self.0.to_be_bytes(), other.0.to_be_bytes());
        let channel = |index: usize| {
            let (from, to) = (f32::from(from[index]), f32::from(to[index]));
            (from + (to - from) * amount).round() as u8
        };
        Self(u32::from_be_bytes([
            channel(0),
            channel(1),
            channel(2),
            channel(3),
        ]))
    }

    /// `#rrggbb`, for an SVG (the opacity left out).
    pub fn hex(self) -> String {
        format!("#{:06x}", self.0 >> 8)
    }

    /// The cosmic-text colour.
    pub fn to_text_color(self) -> cosmic_text::Color {
        let [r, g, b, a] = self.0.to_be_bytes();
        cosmic_text::Color::rgba(r, g, b, a)
    }

    /// Parse `RRGGBB` or `RRGGBBAA` (with or without `#`).
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().trim_start_matches('#');
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Self((value << 8) | 0xFF)),
            8 => Some(Self(value)),
            _ => None,
        }
    }
}

/// A font: file and sizes in pixels on the reference screen (0: the size follows the screen).
#[derive(Debug, Clone, Default)]
pub struct FontSpec {
    pub path: PathBuf,
    pub size: f32,
    pub height: f32,
    pub letter_height: f32,
}

/// A text element of the menu (title, rows, small text, footer).
#[derive(Debug, Clone)]
pub struct TextStyle {
    pub font: FontSpec,
    pub color: Rgba,
    pub selected_color: Rgba,
    pub selector_color: Rgba,
    pub selector_color_end: Rgba,
    pub selector_gradient_type: String,
    pub separator_color: Rgba,
}

impl TextStyle {
    const fn with_colors(color: u32, selected: u32, selector: u32, separator: u32) -> Self {
        Self {
            font: FontSpec {
                path: PathBuf::new(),
                size: 0.0,
                height: 0.0,
                letter_height: 0.0,
            },
            color: Rgba(color),
            selected_color: Rgba(selected),
            selector_color: Rgba(selector),
            selector_color_end: Rgba(selector),
            selector_gradient_type: String::new(),
            separator_color: Rgba(separator),
        }
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        // ES's "Text" defaults
        Self::with_colors(0x7777_77FF, 0xFFFF_FFFF, 0x8787_87FF, 0xC6C7_C6FF)
    }
}

/// Where the help prompts' icons are when the theme names none: the
/// resources of Retrobox's EmulationStation.
pub fn es_help_icons() -> PathBuf {
    retrobox_input::paths::frontend_resource("help")
}

/// The help prompts at the bottom of the screen (`helpsystem` of the theme's
/// system view, ES's `HelpStyle`), in pixels on ES's screen.
#[derive(Debug, Clone)]
pub struct HelpTheme {
    /// ES's "Show help prompts".
    pub visible: bool,
    /// None: ES's default, near the bottom left corner.
    pub position: Option<(f32, f32)>,
    pub origin: (f32, f32),
    pub icon_color: Rgba,
    pub text_color: Rgba,
    pub font: FontSpec,
    /// The icon of each prompt (`up/down`, `a`, `l`...).
    pub icons: HashMap<String, PathBuf>,
    /// The icon names of confirm and back.
    pub ok: String,
    pub back: String,
}

impl Default for HelpTheme {
    fn default() -> Self {
        let icons = es_help_icons();
        let icon = |name: &str, file: &str| (name.to_owned(), icons.join(file));
        Self {
            visible: true,
            position: None,
            origin: (0.0, 0.0),
            icon_color: Rgba(0x7777_77FF),
            text_color: Rgba(0x7777_77FF),
            font: FontSpec::default(),
            icons: [
                icon("up/down", "dpad_updown.svg"),
                icon("left/right", "dpad_leftright.svg"),
                icon("up/down/left/right", "dpad_all.svg"),
                icon("a", "button_a.svg"),
                icon("b", "button_b.svg"),
                icon("x", "button_x.svg"),
                icon("l", "button_l.svg"),
                icon("r", "button_r.svg"),
                icon("lr", "button_lr.svg"),
                icon("y", "button_y.svg"),
                icon("start", "button_start.svg"),
            ]
            .into_iter()
            .collect(),
            // what ES shows with its default button settings
            ok: "b".into(),
            back: "a".into(),
        }
    }
}

/// Retrobox's own look: what every screen of the overlay is drawn with, whatever theme
/// EmulationStation is using.
mod look {
    use super::Rgba;

    /// The panel's background.
    pub const BACKGROUND: Rgba = Rgba(0x1818_21FF);
    pub const TEXT: Rgba = Rgba(0xF4F4_F6FF);
    /// Secondary text: the subtitle, the help prompts.
    pub const TEXT_DIM: Rgba = Rgba(0xC9C9_D1FF);
    /// The blue of the selection.
    pub const ACCENT: Rgba = Rgba(0x1AD0_F0FF);
    /// The text over the accent.
    pub const ON_ACCENT: Rgba = BACKGROUND;
    pub const SEPARATOR: Rgba = Rgba(0x2E2E_3AFF);
}

/// The font of Retrobox's screens, retrobox-core's Nunito Sans (a static Regular, with its
/// `-Bold` next to it): through the layered `share/` (so `~/.config/retrobox/fonts/` or
/// `/etc/retrobox/fonts/` can replace it), else at the fixed paths the packages and
/// `install.sh` link it at. Empty when there is none: the fallbacks of [`Fonts`](crate::ui::text::Fonts)
/// take over.
pub fn retrobox_font() -> PathBuf {
    const FILE: &str = "NunitoSans-Regular.ttf";
    const FIXED: [&str; 2] = [
        "/usr/share/retrobox/fonts",
        "/usr/local/share/retrobox/fonts",
    ];
    retrobox_input::paths::layered_file(&format!("fonts/{FILE}"))
        .or_else(|| {
            FIXED
                .iter()
                .map(|dir| Path::new(dir).join(FILE))
                .find(|path| path.is_file())
        })
        .unwrap_or_default()
}

/// The screen the sizes of a theme are given for: they are scaled to the real one.
#[derive(Debug, Clone, Copy)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
        }
    }
}

/// What every screen of the overlay is drawn with.
#[derive(Debug, Clone)]
pub struct MenuTheme {
    pub screen: Screen,
    pub language: String,
    pub invert_buttons: bool,
    pub clock12h: bool,
    pub background: Rgba,
    pub title: TextStyle,
    pub text: TextStyle,
    pub text_small: TextStyle,
    pub footer: TextStyle,
    pub help: HelpTheme,
}

impl Default for MenuTheme {
    fn default() -> Self {
        Self {
            screen: Screen::default(),
            language: String::new(),
            invert_buttons: false,
            clock12h: false,
            background: look::BACKGROUND,
            title: TextStyle::with_colors(0x5555_55FF, 0x5555_55FF, 0x5555_55FF, 0xFFFF_FFFF),
            text: TextStyle::default(),
            text_small: TextStyle::default(),
            footer: TextStyle::with_colors(0xC6C6_C6FF, 0xC6C6_C6FF, 0xC6C6_C6FF, 0xFFFF_FFFF),
            help: HelpTheme::default(),
        }
    }
}

impl MenuTheme {
    /// The overlay's theme: Retrobox's look, with the language, the 12-hour clock and the
    /// buttons' layout of EmulationStation's settings.
    pub fn load() -> Self {
        Self::from_settings(
            es_settings::language(),
            es_settings::clock12h(),
            es_settings::invert_buttons(),
        )
    }

    fn from_settings(language: String, clock12h: bool, invert_buttons: bool) -> Self {
        let mut theme = Self {
            language,
            invert_buttons,
            clock12h,
            ..Self::default()
        };
        // the buttons ES confirms and goes back with (its `InputConfig::AssignActionButtons`)
        let (ok, back) = if invert_buttons {
            ("a", "b")
        } else {
            ("b", "a")
        };
        theme.help.ok = ok.into();
        theme.help.back = back.into();
        theme.with_retrobox_look()
    }

    /// The same theme in Retrobox's look: dark, with a blue accent and Nunito Sans.
    #[must_use]
    pub fn with_retrobox_look(mut self) -> Self {
        let font = FontSpec {
            path: retrobox_font(),
            ..FontSpec::default()
        };
        let style = |color: Rgba| TextStyle {
            font: font.clone(),
            color,
            selected_color: look::ON_ACCENT,
            selector_color: look::ACCENT,
            selector_color_end: look::ACCENT,
            selector_gradient_type: String::new(),
            separator_color: look::SEPARATOR,
        };
        self.background = look::BACKGROUND;
        self.title = style(look::TEXT);
        self.text = style(look::TEXT);
        self.text_small = style(look::TEXT_DIM);
        self.footer = style(look::TEXT_DIM);
        self.help.position = None;
        self.help.icon_color = look::TEXT;
        self.help.text_color = look::TEXT_DIM;
        self.help.font = font;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colours() {
        assert_eq!(Rgba::parse("112233"), Some(Rgba(0x1122_33FF)));
        assert_eq!(Rgba::parse("#11223344"), Some(Rgba(0x1122_3344)));
        assert_eq!(Rgba::parse("xyz"), None);
    }

    #[test]
    fn mixes_colours() {
        assert_eq!(
            Rgba(0x0000_00FF).mix(Rgba(0xFF80_40FF), 0.5),
            Rgba(0x8040_20FF)
        );
        assert_eq!(Rgba(0x1234_56FF).hex(), "#123456");
    }

    #[test]
    fn the_look_is_retrobox_s_and_the_settings_are_es_s() {
        let theme = MenuTheme::from_settings("es_ES".into(), true, true);
        assert_eq!(theme.background, look::BACKGROUND);
        assert_eq!(theme.text.color, look::TEXT);
        assert_eq!(theme.text.selector_color, look::ACCENT);
        assert_eq!(theme.help.text_color, look::TEXT_DIM);
        assert_eq!(theme.help.position, None);
        assert!(
            theme.text.font.size.abs() < f32::EPSILON,
            "sizes follow the screen"
        );
        assert_eq!(theme.language, "es_ES");
        assert!(theme.clock12h && theme.invert_buttons);
        assert_eq!(
            (theme.help.ok.as_str(), theme.help.back.as_str()),
            ("a", "b")
        );
    }

    #[test]
    fn the_buttons_have_ess_default_layout() {
        let theme = MenuTheme::from_settings(String::new(), false, false);
        assert!(theme.language.is_empty() && !theme.clock12h && !theme.invert_buttons);
        assert_eq!(
            (theme.help.ok.as_str(), theme.help.back.as_str()),
            ("b", "a")
        );
    }
}
