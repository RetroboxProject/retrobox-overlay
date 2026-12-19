//! The help prompts' glyphs: each button as one solid shape (a disc with its letter or
//! symbol cut out), in the style of a console's own: Nintendo's, Xbox's or PlayStation's.
//! They are drawn from built-in SVGs (`assets/glyphs`, made by `scripts/gen_glyphs.py`) in
//! the colour of the text next to them.

use std::cell::RefCell;
use std::collections::HashMap;

use resvg::usvg;
use tiny_skia::{Pixmap, Transform};

use crate::theme::Rgba;

/// The glyphs drawn on a grid 24 high and wide.
const GRID: f32 = 24.0;

/// How many rendered glyphs are kept (all of them are forgotten past that).
const RENDERS_KEPT: usize = 128;

/// A glyph's set, shape, size and colour.
type Key = (GlyphSet, Glyph, u32, u32);

thread_local! {
    static RENDERS: RefCell<HashMap<Key, Option<Pixmap>>> = RefCell::new(HashMap::new());
}

/// Whose buttons the glyphs are (`[help] icons` of overlay.ini).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GlyphSet {
    #[default]
    Nintendo,
    Xbox,
    PlayStation,
}

impl GlyphSet {
    /// The set an overlay.ini value names (the SNES's face buttons are Nintendo's).
    pub fn named(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "nintendo" | "snes" => Some(Self::Nintendo),
            "xbox" => Some(Self::Xbox),
            "playstation" | "ps" | "sony" => Some(Self::PlayStation),
            _ => None,
        }
    }
}

/// A button, by where it is: a prompt does not care what the controller calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// The face button at the bottom: Nintendo's B, Xbox's A, PlayStation's cross.
    South,
    /// At the right: Nintendo's A.
    East,
    /// At the left: Nintendo's Y.
    West,
    /// At the top: Nintendo's X.
    North,
    UpDown,
    LeftRight,
}

impl Glyph {
    /// The glyph of an icon name of EmulationStation's help (`b` is its south button, which
    /// Nintendo labels B; `up/down`, `left/right`).
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "b" => Self::South,
            "a" => Self::East,
            "y" => Self::West,
            "x" => Self::North,
            "up/down" => Self::UpDown,
            "left/right" => Self::LeftRight,
            _ => return None,
        })
    }

    const fn svg(self, set: GlyphSet) -> &'static str {
        macro_rules! face {
            ($set:literal, $name:literal) => {
                include_str!(concat!("../../assets/glyphs/", $set, "/", $name, ".svg"))
            };
        }
        match (set, self) {
            (GlyphSet::Nintendo, Self::South) => face!("nintendo", "south"),
            (GlyphSet::Nintendo, Self::East) => face!("nintendo", "east"),
            (GlyphSet::Nintendo, Self::West) => face!("nintendo", "west"),
            (GlyphSet::Nintendo, Self::North) => face!("nintendo", "north"),
            (GlyphSet::Xbox, Self::South) => face!("xbox", "south"),
            (GlyphSet::Xbox, Self::East) => face!("xbox", "east"),
            (GlyphSet::Xbox, Self::West) => face!("xbox", "west"),
            (GlyphSet::Xbox, Self::North) => face!("xbox", "north"),
            (GlyphSet::PlayStation, Self::South) => face!("playstation", "south"),
            (GlyphSet::PlayStation, Self::East) => face!("playstation", "east"),
            (GlyphSet::PlayStation, Self::West) => face!("playstation", "west"),
            (GlyphSet::PlayStation, Self::North) => face!("playstation", "north"),
            (_, Self::UpDown) => face!("common", "dpad-updown"),
            (_, Self::LeftRight) => face!("common", "dpad-leftright"),
        }
    }

    /// The glyph as a square image `size` high in `color`.
    pub fn render(self, set: GlyphSet, size: u32, color: Rgba) -> Option<Pixmap> {
        let key = (set, self, size, color.0);
        if let Some(rendered) = RENDERS.with_borrow(|renders| renders.get(&key).cloned()) {
            return rendered;
        }
        let rendered = self.rasterize(set, size, color);
        RENDERS.with_borrow_mut(|renders| {
            if renders.len() >= RENDERS_KEPT {
                renders.clear();
            }
            renders.insert(key, rendered.clone());
        });
        rendered
    }

    fn rasterize(self, set: GlyphSet, size: u32, color: Rgba) -> Option<Pixmap> {
        let [red, green, blue, alpha] = color.0.to_be_bytes();
        let fill = format!(
            "fill=\"#{red:02x}{green:02x}{blue:02x}\" fill-opacity=\"{:.3}\"",
            f32::from(alpha) / 255.0
        );
        let svg = self.svg(set).replace("fill=\"currentColor\"", &fill);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
            .inspect_err(|err| log::warn!("glyph {self:?}: {err}"))
            .ok()?;
        let mut pixmap = Pixmap::new(size.max(1), size.max(1))?;
        let scale = size as f32 / GRID;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        Some(pixmap)
    }
}

/// An SVG file at a height, its colours multiplied by `tint` (EmulationStation's colour
/// shift): the on-screen keyboard's keys use the theme's own icons.
pub fn draw_svg(path: &std::path::Path, height: u32, tint: Rgba) -> Option<Pixmap> {
    let data = std::fs::read(path).ok()?;
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default())
        .inspect_err(|err| log::warn!("help icon {}: {err}", path.display()))
        .ok()?;
    let size = tree.size();
    let scale = height as f32 / size.height();
    let width = (size.width() * scale).round().max(1.0) as u32;
    let mut pixmap = Pixmap::new(width, height.max(1))?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let [red, green, blue, alpha] = tint.0.to_be_bytes();
    let multiply = |channel: u8, by: u8| ((u16::from(channel) * u16::from(by) + 127) / 255) as u8;
    for pixel in pixmap.pixels_mut() {
        // premultiplied: every channel is scaled, the colours stay under
        // the alpha
        if let Some(tinted) = tiny_skia::PremultipliedColorU8::from_rgba(
            multiply(multiply(pixel.red(), red), alpha),
            multiply(multiply(pixel.green(), green), alpha),
            multiply(multiply(pixel.blue(), blue), alpha),
            multiply(pixel.alpha(), alpha),
        ) {
            *pixel = tinted;
        }
    }
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Glyph; 6] = [
        Glyph::South,
        Glyph::East,
        Glyph::West,
        Glyph::North,
        Glyph::UpDown,
        Glyph::LeftRight,
    ];

    #[test]
    fn every_glyph_of_every_set_is_a_disc_with_a_hole() {
        for set in [GlyphSet::Nintendo, GlyphSet::Xbox, GlyphSet::PlayStation] {
            for glyph in ALL {
                let pixmap = glyph.render(set, 48, Rgba(0xff00_00ff)).unwrap();
                let alpha = |x, y| pixmap.pixel(x, y).unwrap().alpha();
                // the rim is solid, and something is cut out of the middle
                assert!(alpha(24, 2) > 200, "{set:?} {glyph:?} has no rim");
                let holes = (12..36)
                    .flat_map(|y| (12..36).map(move |x| (x, y)))
                    .filter(|&(x, y)| alpha(x, y) < 40)
                    .count();
                assert!(holes > 20, "{set:?} {glyph:?} has no hole");
                // outside the disc nothing is drawn
                assert_eq!(alpha(0, 0), 0, "{set:?} {glyph:?}");
            }
        }
    }

    #[test]
    fn es_names_are_positions() {
        assert_eq!(Glyph::named("b"), Some(Glyph::South));
        assert_eq!(Glyph::named("a"), Some(Glyph::East));
        assert_eq!(Glyph::named("left/right"), Some(Glyph::LeftRight));
        assert_eq!(Glyph::named("l"), None);
        assert_eq!(GlyphSet::named("SNES"), Some(GlyphSet::Nintendo));
        assert_eq!(GlyphSet::named("atari"), None);
    }
}
