//! The buttons in the help, as retrostation has them (its `ButtonGlyph` and
//! `resources/help`, copied in `assets/help`): in the set that its option
//! "BUTTON ICONS" names, or where the button is on the controller when that is
//! left to the theme.

use std::cell::RefCell;
use std::collections::HashMap;

use resvg::usvg;
use tiny_skia::{Pixmap, PremultipliedColorU8, Transform};

use crate::theme::Rgba;

/// How many rendered glyphs are kept (all of them are forgotten past that).
const RENDERS_KEPT: usize = 128;

/// A glyph's file, height and colour.
type Key = (&'static str, u32, u32);

thread_local! {
    /// The glyphs already rendered.
    static RENDERS: RefCell<HashMap<Key, Option<Pixmap>>> =
        RefCell::new(HashMap::new());
}

/// The files of `assets/help`, by name, built in.
macro_rules! files {
    ($($name:literal,)*) => {
        &[$(($name, include_str!(concat!("../../assets/help/", $name, ".svg"))),)*]
    };
}

const FILES: &[(&str, &str)] = files![
    "button_hotkey",
    "button_l",
    "button_lr",
    "button_lt",
    "button_r",
    "button_rt",
    "button_start",
    "buttons_east",
    "buttons_north",
    "buttons_south",
    "buttons_west",
    "dpad_leftright",
    "arcade_6b/button_l",
    "arcade_6b/button_lr",
    "arcade_6b/button_r",
    "arcade_6b/buttons_east",
    "arcade_6b/buttons_north",
    "arcade_6b/buttons_south",
    "arcade_6b/buttons_west",
    "arcade_8b/button_l",
    "arcade_8b/button_lr",
    "arcade_8b/button_lt",
    "arcade_8b/button_r",
    "arcade_8b/button_rt",
    "arcade_8b/buttons_east",
    "arcade_8b/buttons_north",
    "arcade_8b/buttons_south",
    "arcade_8b/buttons_west",
    "playstation_color/button_hotkey",
    "playstation_color/button_l",
    "playstation_color/button_lr",
    "playstation_color/button_lt",
    "playstation_color/button_r",
    "playstation_color/button_rt",
    "playstation_color/button_start",
    "playstation_color/buttons_east",
    "playstation_color/buttons_north",
    "playstation_color/buttons_south",
    "playstation_color/buttons_west",
    "playstation_color/dpad_leftright",
    "playstation_mono/button_hotkey",
    "playstation_mono/button_l",
    "playstation_mono/button_lr",
    "playstation_mono/button_lt",
    "playstation_mono/button_r",
    "playstation_mono/button_rt",
    "playstation_mono/button_start",
    "playstation_mono/buttons_east",
    "playstation_mono/buttons_north",
    "playstation_mono/buttons_south",
    "playstation_mono/buttons_west",
    "playstation_mono/dpad_leftright",
    "snes_color/buttons_east",
    "snes_color/buttons_north",
    "snes_color/buttons_south",
    "snes_color/buttons_west",
    "snes_mono/buttons_east",
    "snes_mono/buttons_north",
    "snes_mono/buttons_south",
    "snes_mono/buttons_west",
    "snes_usa_color/buttons_east",
    "snes_usa_color/buttons_north",
    "snes_usa_color/buttons_south",
    "snes_usa_color/buttons_west",
    "switch_mono/button_start",
    "switch_mono/buttons_east",
    "switch_mono/buttons_north",
    "switch_mono/buttons_south",
    "switch_mono/buttons_west",
    "xbox_color/button_hotkey",
    "xbox_color/buttons_east",
    "xbox_color/buttons_north",
    "xbox_color/buttons_south",
    "xbox_color/buttons_west",
    "xbox_mono/button_hotkey",
    "xbox_mono/button_l",
    "xbox_mono/button_lr",
    "xbox_mono/button_lt",
    "xbox_mono/button_r",
    "xbox_mono/button_rt",
    "xbox_mono/button_start",
    "xbox_mono/buttons_east",
    "xbox_mono/buttons_north",
    "xbox_mono/buttons_south",
    "xbox_mono/buttons_west",
    "xbox_mono/dpad_leftright",
    "xbox_one_color/button_hotkey",
    "xbox_one_color/button_l",
    "xbox_one_color/button_lr",
    "xbox_one_color/button_lt",
    "xbox_one_color/button_r",
    "xbox_one_color/button_rt",
    "xbox_one_color/button_start",
    "xbox_one_color/buttons_east",
    "xbox_one_color/buttons_north",
    "xbox_one_color/buttons_south",
    "xbox_one_color/buttons_west",
    "xbox_one_color/dpad_leftright",
];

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
    LeftRight,
    L,
    R,
    /// L and R together.
    LR,
    L2,
    R2,
    Start,
    Hotkey,
}

impl Glyph {
    /// The name of its files.
    const fn name(self) -> &'static str {
        match self {
            Self::South => "buttons_south",
            Self::East => "buttons_east",
            Self::West => "buttons_west",
            Self::North => "buttons_north",
            Self::LeftRight => "dpad_leftright",
            Self::L => "button_l",
            Self::R => "button_r",
            Self::LR => "button_lr",
            Self::L2 => "button_lt",
            Self::R2 => "button_rt",
            Self::Start => "button_start",
            Self::Hotkey => "button_hotkey",
        }
    }

    /// Its file in a set (`xbox_mono`, `snes_color`...; empty: none), and
    /// whether it has its own colours. What a set in colour does not have is
    /// in the plain one, and what none has, outside them.
    fn file(self, set: &str) -> Option<(&'static (&'static str, &'static str), bool)> {
        let find = |set: &str| {
            let name = format!("{set}/{}", self.name());
            let name = name.trim_start_matches('/');
            FILES.iter().find(|file| file.0 == name)
        };
        let colored = set.ends_with("_color").then(|| find(set)).flatten();
        if let Some(file) = colored {
            return Some((file, true));
        }
        find(&set.replace("_color", "_mono"))
            .or_else(|| find(""))
            .map(|file| (file, false))
    }

    /// The glyph `height` high, in `color` unless it has its own.
    pub fn render(self, set: &str, height: u32, color: Rgba) -> Option<Pixmap> {
        let ((name, svg), colored) = self.file(set)?;
        let color = if colored {
            Rgba(0xffff_ff00 | (color.0 & 0xff))
        } else {
            color
        };
        let key = (*name, height, color.0);
        if let Some(rendered) = RENDERS.with_borrow(|renders| renders.get(&key).cloned()) {
            return rendered;
        }
        let rendered = draw(svg, height.max(1), color);
        RENDERS.with_borrow_mut(|renders| {
            if renders.len() >= RENDERS_KEPT {
                renders.clear();
            }
            renders.insert(key, rendered.clone());
        });
        rendered
    }
}

/// An SVG at a height, its colours multiplied by `tint` (EmulationStation's
/// colour shift).
fn draw(svg: &str, height: u32, tint: Rgba) -> Option<Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())
        .inspect_err(|err| log::warn!("help glyph: {err}"))
        .ok()?;
    let size = tree.size();
    let scale = height as f32 / size.height();
    let width = (size.width() * scale).round().max(1.0) as u32;
    let mut pixmap = Pixmap::new(width, height)?;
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
        if let Some(tinted) = PremultipliedColorU8::from_rgba(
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

    const ALL: [Glyph; 12] = [
        Glyph::South,
        Glyph::East,
        Glyph::West,
        Glyph::North,
        Glyph::LeftRight,
        Glyph::L,
        Glyph::R,
        Glyph::LR,
        Glyph::L2,
        Glyph::R2,
        Glyph::Start,
        Glyph::Hotkey,
    ];

    #[test]
    fn every_file_renders_in_its_height() {
        for (name, svg) in FILES {
            let pixmap = draw(svg, 48, Rgba(0xffff_ffff)).unwrap();
            assert!(pixmap.height() == 48 && pixmap.width() >= 40, "{name}");
            let inked = pixmap.pixels().iter().any(|pixel| pixel.alpha() > 200);
            assert!(inked, "{name}");
        }
    }

    #[test]
    fn every_glyph_is_in_every_set() {
        for set in FILES.iter().filter_map(|file| file.0.split_once('/')) {
            for glyph in ALL {
                assert!(glyph.file(set.0).is_some(), "{glyph:?} in {set:?}");
            }
        }
    }

    #[test]
    fn a_glyph_comes_from_the_nearest_set() {
        let file = |glyph: Glyph, set| {
            let ((name, _), colored) = glyph.file(set).unwrap();
            (*name, colored)
        };
        assert_eq!(file(Glyph::South, ""), ("buttons_south", false));
        assert_eq!(
            file(Glyph::South, "xbox_color"),
            ("xbox_color/buttons_south", true)
        );
        assert_eq!(
            file(Glyph::Start, "xbox_color"),
            ("xbox_mono/button_start", false)
        );
        assert_eq!(file(Glyph::Start, "snes_mono"), ("button_start", false));
        assert_eq!(file(Glyph::South, "unknown"), ("buttons_south", false));
    }

    #[test]
    fn only_a_plain_glyph_takes_the_color() {
        let reds = |set| {
            let pixmap = Glyph::South.render(set, 48, Rgba(0xff00_00ff)).unwrap();
            pixmap
                .pixels()
                .iter()
                .all(|pixel| pixel.green() == 0 && pixel.blue() == 0)
        };
        assert!(reds("snes_mono") && !reds("snes_color"));
    }
}
