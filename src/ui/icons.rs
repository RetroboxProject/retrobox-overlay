//! The menu's icons, retrostation's: Remix Icon's (<https://remixicon.com>,
//! Apache License 2.0), filled where they can be but for the arrows, and the
//! ones made for Retrobox. They are built into the binary and take the colour of the text
//! next to them; see assets/icons/NOTICE for which is which.

use std::cell::RefCell;
use std::collections::HashMap;

use resvg::usvg;
use tiny_skia::{Pixmap, Transform};

use super::panel::MenuAction;
use crate::emulator::EmuAction;
use crate::savestates::StateMode;
use crate::system::SliderKind;
use crate::system::power::PowerAction;
use crate::system::status::Network;
use crate::theme::Rgba;

/// Both sets draw on a grid 24 high (24×24 but for the Switch's emblem).
const GRID: f32 = 24.0;

/// How many rendered icons are kept (all of them are forgotten past that).
const RENDERS_KEPT: usize = 512;

thread_local! {
    /// The icons already rendered, by size and colour: a menu draws the same
    /// ones every time, and parsing and rendering an SVG costs far more than
    /// copying its pixels.
    static RENDERS: RefCell<HashMap<(Icon, u32, u32), Option<Pixmap>>> =
        RefCell::new(HashMap::new());
}

/// An icon's name (its set's) and its SVG, built in.
macro_rules! icon {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../assets/icons/", $name, ".svg")),
        )
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Save,
    History,
    Eject,
    SkipForward,
    SkipBack,
    RotateCcw,
    RotateCw,
    Moon,
    Coffee,
    Settings,
    LogOut,
    Disc,
    Info,
    Timer,
    Check,
    Sun,
    VolumeX,
    Volume1,
    Volume2,
    Power,
    Download,
    Wifi,
    WifiHigh,
    WifiLow,
    WifiZero,
    WifiOff,
    EthernetPort,
    CornerDownLeft,
    ArrowBigUp,
    ArrowBigUpDash,
    Delete,
    Space,
    X,
    ArrowLeft,
    ArrowRight,
    ArrowRightToLine,
    /// At the end of an entry that opens a page.
    Arrow,
    /// Also the system menu's emblem when controllers are connected.
    Gamepad,
    Mouse,
    /// The emblem on a Nintendo Switch: wider than the others (57×24).
    Switch,
}

/// An icon's name without its kind.
fn bare(name: &str) -> &str {
    let name = name.strip_prefix("retrobox-").unwrap_or(name);
    name.strip_suffix("-fill")
        .or_else(|| name.strip_suffix("-line"))
        .unwrap_or(name)
}

impl Icon {
    /// Every icon (for `named`).
    pub const ALL: [Self; 41] = [
        Self::Play,
        Self::Save,
        Self::History,
        Self::Eject,
        Self::SkipForward,
        Self::SkipBack,
        Self::RotateCcw,
        Self::RotateCw,
        Self::Moon,
        Self::Coffee,
        Self::Settings,
        Self::LogOut,
        Self::Disc,
        Self::Info,
        Self::Timer,
        Self::Check,
        Self::Sun,
        Self::VolumeX,
        Self::Volume1,
        Self::Volume2,
        Self::Power,
        Self::Download,
        Self::Wifi,
        Self::WifiHigh,
        Self::WifiLow,
        Self::WifiZero,
        Self::WifiOff,
        Self::EthernetPort,
        Self::CornerDownLeft,
        Self::ArrowBigUp,
        Self::ArrowBigUpDash,
        Self::Delete,
        Self::Space,
        Self::X,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::ArrowRightToLine,
        Self::Arrow,
        Self::Gamepad,
        Self::Mouse,
        Self::Switch,
    ];

    /// The icon of `name`: its file's, or that without what says its kind
    /// (`cup-fill` or `cup`, `retrobox-settings` or `settings`), which is
    /// what other programs ask for (see `retrobox-overlay --toast`).
    pub fn named(name: &str) -> Option<Self> {
        let find = |same: &dyn Fn(&str) -> bool| {
            let mut icons = Self::ALL.into_iter();
            icons.find(|icon| same(icon.name()))
        };
        find(&|own| own == name).or_else(|| find(&|own| bare(own) == bare(name)))
    }

    /// The icon's name.
    pub const fn name(self) -> &'static str {
        self.file().0
    }

    /// The icon of a power option.
    pub const fn of_power(action: PowerAction) -> Self {
        match action {
            PowerAction::Standby => Self::Moon,
            PowerAction::Reboot => Self::RotateCw,
            PowerAction::PowerOff => Self::Power,
        }
    }

    /// The icon of a menu entry (none for the save state slots).
    pub const fn for_action(action: MenuAction) -> Option<Self> {
        Some(match action {
            MenuAction::States(StateMode::Save) | MenuAction::Emulator(EmuAction::SaveState) => {
                Self::Save
            }
            MenuAction::States(StateMode::Load) | MenuAction::Emulator(EmuAction::LoadState) => {
                Self::History
            }
            MenuAction::Emulator(EmuAction::DiscTray) => Self::Eject,
            MenuAction::Emulator(EmuAction::NextDisc) => Self::SkipForward,
            MenuAction::Emulator(EmuAction::PrevDisc) => Self::SkipBack,
            MenuAction::Emulator(EmuAction::Reset) => Self::RotateCcw,
            MenuAction::Emulator(EmuAction::Menu) | MenuAction::Power => Self::Settings,
            MenuAction::Quit { .. } => Self::LogOut,
            MenuAction::PowerOption(action) => Self::of_power(action),
            MenuAction::Slider(SliderKind::Brightness) => Self::Sun,
            MenuAction::Slider(SliderKind::Volume) => Self::Volume2,
            MenuAction::Slot(..) | MenuAction::Choice(_) => return None,
        })
    }

    /// The volume slider's icon at a value: more waves, louder.
    pub fn volume(value: f32) -> Self {
        if value <= 0.0 {
            Self::VolumeX
        } else if value < 0.5 {
            Self::Volume1
        } else {
            Self::Volume2
        }
    }

    /// The network's icon: a cable, or the Wi-Fi's signal.
    pub fn network(network: Network) -> Self {
        match network {
            Network::Wired => Self::EthernetPort,
            Network::Wifi(None) => Self::Wifi,
            Network::Wifi(Some(signal)) if signal >= 66 => Self::Wifi,
            Network::Wifi(Some(signal)) if signal >= 40 => Self::WifiHigh,
            Network::Wifi(Some(signal)) if signal >= 15 => Self::WifiLow,
            Network::Wifi(Some(_)) => Self::WifiZero,
        }
    }

    /// The icon's file, named as in retrostation.
    const fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Play => icon!("play-large-fill"),
            Self::Save => icon!("save-3-fill"),
            Self::History => icon!("history-line"),
            Self::Eject => icon!("eject-fill"),
            Self::SkipForward => icon!("skip-forward-fill"),
            Self::SkipBack => icon!("skip-back-fill"),
            Self::RotateCcw => icon!("reset-left-line"),
            Self::RotateCw => icon!("restart-line"),
            Self::Moon => icon!("moon-fill"),
            Self::Coffee => icon!("cup-fill"),
            Self::Settings => icon!("retrobox-settings"),
            Self::LogOut => icon!("retrobox-log-out"),
            Self::Disc => icon!("album-fill"),
            Self::Info => icon!("information-fill"),
            Self::Timer => icon!("timer-fill"),
            Self::Check => icon!("check-line"),
            Self::Sun => icon!("sun-fill"),
            Self::VolumeX => icon!("volume-mute-fill"),
            Self::Volume1 => icon!("volume-down-fill"),
            Self::Volume2 => icon!("volume-up-fill"),
            Self::Power => icon!("retrobox-shut-down"),
            Self::Download => icon!("download-line"),
            Self::Wifi => icon!("signal-wifi-fill"),
            Self::WifiHigh => icon!("retrobox-wifi-high"),
            Self::WifiLow => icon!("retrobox-wifi-low"),
            Self::WifiZero => icon!("retrobox-wifi-empty"),
            Self::WifiOff => icon!("signal-wifi-off-fill"),
            Self::EthernetPort => icon!("retrobox-ethernet"),
            Self::CornerDownLeft => icon!("corner-down-left-line"),
            Self::ArrowBigUp => icon!("arrow-up-line"),
            Self::ArrowBigUpDash => icon!("upload-line"),
            Self::Delete => icon!("delete-back-2-fill"),
            Self::Space => icon!("space"),
            Self::X => icon!("close-line"),
            Self::ArrowLeft => icon!("arrow-left-line"),
            Self::ArrowRight => icon!("arrow-right-line"),
            Self::ArrowRightToLine => icon!("skip-right-line"),
            Self::Arrow => icon!("arrow"),
            Self::Gamepad => icon!("retrobox-gamepad"),
            Self::Mouse => icon!("mouse-fill"),
            Self::Switch => icon!("switch"),
        }
    }

    const fn svg(self) -> &'static str {
        self.file().1
    }

    /// How much wider than high the icon is (1 but for the Switch's emblem).
    pub const fn aspect(self) -> f32 {
        match self {
            Self::Switch => 57.0 / GRID,
            _ => 1.0,
        }
    }

    /// The icon as an image `size` high (and as wide, but for the wider
    /// ones: see `aspect`) in `color`.
    pub fn render(self, size: u32, color: Rgba) -> Option<Pixmap> {
        let key = (self, size, color.0);
        if let Some(rendered) = RENDERS.with_borrow(|renders| renders.get(&key).cloned()) {
            return rendered;
        }
        let rendered = self.rasterize(size, color);
        RENDERS.with_borrow_mut(|renders| {
            if renders.len() >= RENDERS_KEPT {
                renders.clear();
            }
            renders.insert(key, rendered.clone());
        });
        rendered
    }

    fn rasterize(self, size: u32, color: Rgba) -> Option<Pixmap> {
        let [red, green, blue, alpha] = color.0.to_be_bytes();
        let fill = format!(
            "fill=\"#{red:02x}{green:02x}{blue:02x}\" fill-opacity=\"{:.3}\"",
            f32::from(alpha) / 255.0
        );
        let svg = self.svg().replace("fill=\"currentColor\"", &fill);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
            .inspect_err(|err| log::warn!("icon {self:?}: {err}"))
            .ok()?;
        let width = (size as f32 * self.aspect()).round() as u32;
        let mut pixmap = Pixmap::new(width.max(1), size)?;
        let scale = size as f32 / GRID;
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        Some(pixmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_go_by_their_sets_names() {
        assert_eq!(Icon::named("cup-fill"), Some(Icon::Coffee));
        assert_eq!(Icon::named("cup"), Some(Icon::Coffee));
        assert_eq!(Icon::named("history"), Some(Icon::History));
        assert_eq!(Icon::named("information-line"), Some(Icon::Info));
        assert_eq!(Icon::named("settings"), Some(Icon::Settings));
        assert_eq!(Icon::named("space"), Some(Icon::Space));
        assert_eq!(Icon::named("nope"), None);
        for icon in Icon::ALL {
            assert_eq!(Icon::named(icon.name()), Some(icon), "{icon:?}");
        }
    }

    #[test]
    fn every_icon_renders_in_its_colour() {
        for icon in Icon::ALL {
            let pixmap = icon.render(48, Rgba(0xff00_00ff)).unwrap();
            let drawn: Vec<_> = pixmap.pixels().iter().filter(|p| p.alpha() > 200).collect();
            assert!(!drawn.is_empty(), "{icon:?} is empty");
            assert!(
                drawn.iter().all(|p| p.red() > 200 && p.green() < 30),
                "{icon:?} is not red"
            );
        }
    }

    #[test]
    fn wide_icons_render_as_wide() {
        let pixmap = Icon::Switch.render(48, Rgba(0xff00_00ff)).unwrap();
        assert_eq!((pixmap.width(), pixmap.height()), (114, 48));
        let edge = |x| (0..48).any(|y| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 200));
        assert!(edge(1) && edge(112), "the Switch is not drawn edge to edge");
    }
}
