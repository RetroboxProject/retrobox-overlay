//! The sizes of what the overlay draws: the ones that retrostation gives its
//! menus when they take the whole screen, from the same settings (its
//! `UiMetrics.h`, `Renderer.cpp` and `HelpStyle.cpp`; what is said there of
//! each number holds here). The fonts are the ones of the menus of
//! es-theme-imago.

use retrobox_input::es_settings::Interface;

/// The density the status line's sizes are given for, at 720 pixels of
/// height.
const REFERENCE_DPI: f32 = 158.0;
const REFERENCE_HEIGHT: f32 = 720.0;

/// The fonts, relative to the screen's shorter side: the entries, the small
/// text, the names of the groups (which are never close to the entries'
/// size), the help and the notices.
const TEXT: f32 = 0.027;
const SMALL: f32 = 0.022;
const GROUP_OF_TEXT: f32 = 0.85;
const HELP: f32 = 0.035;
const HELP_FACTOR: f32 = 0.85;
const NOTICE: f32 = 0.026 * 0.92;
const MENU_FONT_FACTOR: f32 = 0.93;
/// The title's font, relative to its row.
const TITLE_OF_ROW: f32 = 0.74;
/// An entry's height: twice its letters'.
const ROW: f32 = 2.0 * 0.026;
/// The space at each side of an entry, relative to the screen's width.
const ROW_PADDING: f32 = 0.0135;

/// The side menu's width: this many capitals of its font, no less than a
/// third of the screen and no more than half.
const WIDTH_IN_LETTERS: f32 = 33.0;
/// ...and with room for a whole status line, relative to its unit.
const STATUS_ROOM: f32 = 0.3;

/// The sizes, in pixels, for a screen and what the user has chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub width: f32,
    pub height: f32,
    /// What the status line is in proportion to: the height of a screen of
    /// the density in the settings, or this one's when there is none.
    pub unit: f32,
    /// The size of the menus the user has chosen (1: 100 %).
    pub scale: f32,
    /// How much larger the fonts are: the menus', and the help's.
    font_scale: f32,
    help_scale: f32,
}

impl Metrics {
    pub fn new(screen: (u32, u32), interface: &Interface) -> Self {
        let (width, height) = (screen.0 as f32, screen.1 as f32);
        // the letters are larger on the smallest screens
        let small_screen = match screen.0.min(screen.1) {
            ..320 => 1.5,
            320..720 => 1.31,
            _ => 1.0,
        };
        Self {
            width,
            height,
            unit: if interface.dpi > 0.0 {
                interface.dpi * REFERENCE_HEIGHT / REFERENCE_DPI
            } else {
                height
            },
            scale: interface.menu_scale,
            font_scale: small_screen * interface.menu_scale * MENU_FONT_FACTOR,
            help_scale: interface.font_scale.unwrap_or(small_screen),
        }
    }

    pub fn shorter(&self) -> f32 {
        self.width.min(self.height)
    }

    /// A menu's font (they are cut to whole pixels twice, as there).
    fn font(&self, size: f32) -> f32 {
        ((size * self.shorter()).floor() * self.font_scale).floor()
    }

    pub fn text(&self) -> f32 {
        self.font(TEXT)
    }

    pub fn small(&self) -> f32 {
        self.font(SMALL)
    }

    pub fn group(&self) -> f32 {
        (self.text() * GROUP_OF_TEXT).ceil()
    }

    pub fn notice(&self) -> f32 {
        self.font(NOTICE)
    }

    pub fn help(&self) -> f32 {
        (((HELP * self.shorter()).floor() * HELP_FACTOR).round() * self.help_scale).floor()
    }

    pub fn title(&self) -> f32 {
        (self.title_height() * TITLE_OF_ROW).round()
    }

    pub fn row_height(&self) -> f32 {
        (ROW * self.shorter() * self.scale).round()
    }

    pub fn row_padding(&self) -> f32 {
        (self.width * ROW_PADDING * self.scale).round()
    }

    /// The row of the title: under the status line.
    pub fn title_top(&self) -> f32 {
        (self.height * 0.055).max(32.0) * 1.1
    }

    pub fn title_height(&self) -> f32 {
        (self.title_top() * 0.93 * (self.scale / 1.25).max(1.0)).round()
    }

    /// The space between the title and what is under it.
    pub fn title_gap(&self) -> f32 {
        self.title_top() * 0.23
    }

    /// The round button before the title of a page.
    pub fn back_button(&self) -> f32 {
        (self.title_height() * 1.1).round()
    }

    /// Where the title and the help's band end and start.
    pub fn page_top(&self) -> f32 {
        (self.title_top() + self.title_height() + self.title_gap()).round()
    }

    pub fn page_bottom(&self) -> f32 {
        (self.height * 0.94).round()
    }

    /// The help's place from the edge, and the space after a glyph (twice
    /// that after a label).
    pub fn help_left(&self) -> f32 {
        self.width * 0.012
    }

    pub fn help_gap(&self) -> f32 {
        self.width * 0.0042
    }

    /// The line at the edge of a band.
    pub fn line(&self) -> f32 {
        (self.unit / 540.0).round().max(1.0)
    }

    /// The corners of a panel.
    pub fn radius(&self) -> f32 {
        (self.height * 0.014).max(4.0)
    }

    /// The side menu's width, with entries whose capital S is this wide.
    pub fn menu_width(&self, letter: f32) -> f32 {
        (letter * WIDTH_IN_LETTERS)
            .min(self.width * 0.5)
            .max(self.width / 3.0)
            .max(self.unit * STATUS_ROOM)
            .min(self.width)
            .round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(screen: (u32, u32), menu_scale: f32) -> Metrics {
        let interface = Interface {
            menu_scale,
            ..Interface::default()
        };
        Metrics::new(screen, &interface)
    }

    /// Measured on retrostation's settings, at 1920x1080.
    #[test]
    fn the_sizes_are_retrostation_s() {
        let sizes = metrics((1920, 1080), 1.0);
        let all = [
            sizes.page_top(),
            sizes.row_height(),
            sizes.page_bottom(),
            sizes.row_padding(),
            sizes.text(),
            sizes.line(),
        ];
        assert_eq!(all.map(|size| size as u32), [141, 56, 1015, 26, 26, 2]);
    }

    #[test]
    fn the_menu_scale_is_of_everything_but_the_status_line_and_the_help() {
        let (normal, large) = (metrics((1280, 720), 1.0), metrics((1280, 720), 1.5));
        assert!(large.row_height() > normal.row_height() * 1.4);
        assert!(large.text() > normal.text() * 1.4);
        assert!(large.title() > normal.title());
        assert_eq!((large.unit, large.help()), (normal.unit, normal.help()));
    }

    #[test]
    fn the_status_line_follows_the_dpi_or_the_height() {
        let of = |dpi| {
            let interface = Interface {
                dpi,
                ..Interface::default()
            };
            Metrics::new((1280, 720), &interface).unit
        };
        assert_eq!((of(237.0), of(0.0)), (1080.0, 720.0));
    }

    #[test]
    fn the_menu_is_between_a_third_and_half_of_the_screen() {
        let sizes = metrics((1920, 1080), 1.0);
        let widths = [1.0, 25.0, 100.0].map(|letter| sizes.menu_width(letter) as u32);
        assert_eq!(widths, [640, 825, 960]);
    }
}
