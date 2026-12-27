//! EmulationStation's own settings (`es_settings.cfg`, the options of its
//! menus).

use std::collections::HashMap;
use std::path::PathBuf;

use crate::paths;

/// The option "RIGHT ANALOG STICK CHANGES VOLUME" of ES's advanced menu.
const RIGHT_STICK_VOLUME: &str = "RightStickVolume";

/// The option "ENABLE NAVIGATION SOUNDS" of ES's sound settings.
const NAVIGATION_SOUNDS: &str = "EnableSounds";

/// Whether the right stick sets the volume: ES's option, which is on unless
/// the file says otherwise (ES does not write an option that has its default
/// value).
pub fn right_stick_volume() -> bool {
    Options::load().boolean(RIGHT_STICK_VOLUME).unwrap_or(true)
}

/// Whether the menu plays its sounds: ES's option, on by default (Retrobox's
/// EmulationStation turns it on, upstream's has it off).
pub fn navigation_sounds() -> bool {
    Options::load().boolean(NAVIGATION_SOUNDS).unwrap_or(true)
}

/// How ES's interface is: what the overlay's has the same. An option that is
/// not written has ES's default value.
#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    /// A locale such as `es_ES`, empty when ES follows the system's language.
    pub language: String,
    /// "INVERT BUTTONS".
    pub invert_buttons: bool,
    /// "SHOW CLOCK IN 12-HOUR FORMAT" (with AM or PM).
    pub clock_12h: bool,
    /// "SHOW SECONDS ON CLOCK".
    pub clock_seconds: bool,
    /// The screen's pixels per inch, for the status line's size (0: it
    /// follows the screen's height).
    pub dpi: f32,
    /// "SIZE OF THE MENUS" (1: 100 %).
    pub menu_scale: f32,
    /// "THEME FONT SCALE", which is the size of the help too (None: by the
    /// screen).
    pub font_scale: Option<f32>,
    /// "BUTTON ICONS": a folder of its `resources/help`, empty when the
    /// theme decides.
    pub button_glyphs: String,
}

impl Default for Interface {
    fn default() -> Self {
        Self::of(&Options::default())
    }
}

impl Interface {
    pub fn load() -> Self {
        Self::of(&Options::load())
    }

    fn of(options: &Options) -> Self {
        let number = |name| options.get(name)?.trim().parse::<f32>().ok();
        // what ES takes as a scale
        let scale = |name| number(name).filter(|scale| *scale > 0.0 && *scale < 4.0);
        let text = |name| options.get(name).unwrap_or_default().to_owned();
        Self {
            language: text("Language"),
            invert_buttons: options.boolean("InvertButtons").unwrap_or(false),
            clock_12h: options.boolean("ClockMode12").unwrap_or(false),
            clock_seconds: options.boolean("ClockSeconds").unwrap_or(false),
            dpi: number("OverlayDpi").unwrap_or(237.0).max(0.0),
            menu_scale: scale("MenuFontScale").unwrap_or(1.0),
            font_scale: scale("FontScale"),
            button_glyphs: text("ButtonGlyphs"),
        }
    }
}

/// The options that are written, by their names.
#[derive(Debug, Default)]
struct Options(HashMap<String, String>);

impl Options {
    /// The machine's (ES reads them in Retrobox's own sessions alone), then
    /// the user's over them.
    fn load() -> Self {
        let mut options = Self::default();
        for file in files() {
            if let Ok(text) = std::fs::read_to_string(file) {
                options.read(&text);
            }
        }
        options
    }

    /// Add the options of `text` (`es_settings.cfg`): `<bool name="..."
    /// value="true" />`. The file may have no single root element, so it is
    /// read as the lines it has.
    fn read(&mut self, text: &str) {
        let wrapped = format!(
            "<settings>{}</settings>",
            text.lines()
                .filter(|line| !line.trim_start().starts_with("<?xml"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let Ok(document) = roxmltree::Document::parse(&wrapped) else {
            return;
        };
        for node in document.descendants() {
            if let (Some(name), Some(value)) = (node.attribute("name"), node.attribute("value")) {
                self.0.insert(name.to_owned(), value.to_owned());
            }
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    fn boolean(&self, name: &str) -> Option<bool> {
        self.get(name)
            .map(|value| value.trim().eq_ignore_ascii_case("true"))
    }
}

/// A file of the machine and the ones of its folder (`<file>.d`, with the same
/// extension, by their names), in the order in which they are read.
fn with_drop_ins(file: PathBuf) -> Vec<PathBuf> {
    let mut folder = file.clone().into_os_string();
    folder.push(".d");
    let mut others: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension() == file.extension())
        .collect();
    others.sort();
    others.insert(0, file);
    others
}

/// Where the options are, the later ones going before.
fn files() -> Vec<PathBuf> {
    let mut dirs = paths::config_dirs();
    let user = dirs
        .pop()
        .map(|dir| dir.join("frontend/.emulationstation/es_settings.cfg"));
    let own_session = std::env::var("RETROBOX_SESSION")
        .is_ok_and(|session| matches!(session.as_str(), "labwc" | "openbox"));
    dirs.into_iter()
        .filter(|_| own_session)
        .flat_map(|dir| with_drop_ins(dir.join("retrostation.cfg")))
        .chain(user)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(texts: &[&str]) -> Options {
        let mut options = Options::default();
        for text in texts {
            options.read(text);
        }
        options
    }

    #[test]
    fn reads_the_options_with_a_root_or_without_it() {
        for text in [
            "<?xml version=\"1.0\"?>\n<bool name=\"A\" value=\"true\" />\n<bool name=\"C\" value=\"false\" />\n",
            "<?xml version=\"1.0\"?>\n<config>\n<!-- a\n note -->\n<bool name=\"A\"\nvalue=\"true\" />\n<bool name=\"C\" value=\"false\" />\n</config>\n",
        ] {
            let options = options(&[text]);
            assert_eq!(options.boolean("A"), Some(true));
            assert_eq!(options.boolean("C"), Some(false));
            assert_eq!(options.boolean("missing"), None);
        }
        assert_eq!(options(&["not xml <"]).boolean("A"), None);
    }

    #[test]
    fn the_interface_is_es_s() {
        let machine = "<string name=\"MenuFontScale\" value=\"1.5\" /><int name=\"OverlayDpi\" value=\"96\" />";
        let user = "<string name=\"Language\" value=\"es_ES\" />\n<bool name=\"ClockSeconds\" value=\"true\" />\n<string name=\"MenuFontScale\" value=\"1.25\" />\n<string name=\"ButtonGlyphs\" value=\"xbox_color\" />";
        let interface = Interface::of(&options(&[machine, user]));
        assert_eq!(
            interface,
            Interface {
                language: "es_ES".into(),
                clock_seconds: true,
                dpi: 96.0,
                menu_scale: 1.25,
                button_glyphs: "xbox_color".into(),
                ..Interface::default()
            }
        );
        assert!(!interface.clock_12h && !interface.invert_buttons);
    }

    #[test]
    fn the_folder_of_a_file_is_read_after_it() {
        let dir = std::env::temp_dir().join(format!("retrobox-drop-ins-{}", std::process::id()));
        let file = dir.join("retrostation.cfg");
        assert_eq!(with_drop_ins(file.clone()), std::slice::from_ref(&file));

        let folder = dir.join("retrostation.cfg.d");
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["20-switch.cfg", "10-sizes.cfg", "10-sizes.cfg.bak"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let files = with_drop_ins(file.clone());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            files,
            [
                file,
                folder.join("10-sizes.cfg"),
                folder.join("20-switch.cfg")
            ]
        );
    }

    #[test]
    fn a_scale_that_es_does_not_take_is_none() {
        for value in ["0", "4", "Auto", "-1", ""] {
            let text = format!("<string name=\"MenuFontScale\" value=\"{value}\" />");
            let interface = Interface::of(&options(&[&text]));
            assert!((interface.menu_scale - 1.0).abs() < f32::EPSILON, "{value}");
        }
    }
}
