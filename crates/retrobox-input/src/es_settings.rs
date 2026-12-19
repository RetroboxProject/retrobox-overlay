//! EmulationStation's own settings (`es_settings.cfg`, the options of its
//! advanced menu).

use crate::paths;

/// The option "RIGHT ANALOG STICK CHANGES VOLUME" of ES's advanced menu.
const RIGHT_STICK_VOLUME: &str = "RightStickVolume";

/// The option "ENABLE NAVIGATION SOUNDS" of ES's sound settings.
const NAVIGATION_SOUNDS: &str = "EnableSounds";

/// The option "Language" of ES's settings.
const LANGUAGE: &str = "Language";

/// The option of the 12-hour clock.
const CLOCK_12H: &str = "ClockMode12";

/// The option "INVERT BUTTONS" of ES's input settings.
const INVERT_BUTTONS: &str = "InvertButtons";

/// Whether the right stick sets the volume: ES's option, which is on unless
/// the file says otherwise (ES does not write an option that has its default
/// value).
pub fn right_stick_volume() -> bool {
    option(RIGHT_STICK_VOLUME).unwrap_or(true)
}

/// Whether the menu plays its sounds: ES's option, on by default (Retrobox's
/// EmulationStation turns it on, upstream's has it off).
pub fn navigation_sounds() -> bool {
    option(NAVIGATION_SOUNDS).unwrap_or(true)
}

/// The option "Language" of ES's settings: a locale such as `es_ES`, empty when ES follows the
/// system's language (the option is not written then).
pub fn language() -> String {
    settings_file()
        .and_then(|text| string(&text, LANGUAGE))
        .unwrap_or_default()
}

/// The option "USE A 12-HOUR CLOCK" of ES's settings: off unless the file says otherwise.
pub fn clock12h() -> bool {
    option(CLOCK_12H).unwrap_or(false)
}

/// The option "INVERT BUTTONS" of ES's settings: off unless the file says otherwise.
pub fn invert_buttons() -> bool {
    option(INVERT_BUTTONS).unwrap_or(false)
}

/// The user's `es_settings.cfg`, when it can be read.
fn settings_file() -> Option<String> {
    paths::config_dirs()
        .pop()
        .map(|dir| dir.join("frontend/.emulationstation/es_settings.cfg"))
        .and_then(|file| std::fs::read_to_string(file).ok())
}

/// A boolean option of the user's `es_settings.cfg`, when it is written.
fn option(name: &str) -> Option<bool> {
    settings_file().and_then(|text| boolean(&text, name))
}

/// The boolean option `name` of `text` (`es_settings.cfg`), if it has it. The
/// file may have no single root element, so it is read as the lines it has:
/// `<bool name="..." value="true" />`.
fn boolean(text: &str, name: &str) -> Option<bool> {
    value(text, "bool", name).map(|value| value.trim().eq_ignore_ascii_case("true"))
}

/// The text option `name` of `text`: `<string name="..." value="es_ES" />`.
fn string(text: &str, name: &str) -> Option<String> {
    value(text, "string", name)
}

/// The `value` of the `<kind name="...">` element of `text`.
fn value(text: &str, kind: &str, name: &str) -> Option<String> {
    let wrapped = format!(
        "<settings>{}</settings>",
        text.lines()
            .filter(|line| !line.trim_start().starts_with("<?xml"))
            .collect::<String>()
    );
    let document = roxmltree::Document::parse(&wrapped).ok()?;
    document
        .descendants()
        .find(|node| node.has_tag_name(kind) && node.attribute("name") == Some(name))
        .and_then(|node| node.attribute("value"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_boolean_option() {
        let text = "<?xml version=\"1.0\"?>\n<bool name=\"A\" value=\"true\" />\n<string name=\"B\" value=\"true\" />\n<bool name=\"C\" value=\"false\" />\n";
        assert_eq!(boolean(text, "A"), Some(true));
        assert_eq!(boolean(text, "C"), Some(false));
        // not a boolean, and not there
        assert_eq!(boolean(text, "B"), None);
        assert_eq!(boolean(text, "missing"), None);
        assert_eq!(boolean("not xml <", "A"), None);
    }

    #[test]
    fn reads_a_text_option() {
        let text = "<?xml version=\"1.0\"?>\n<string name=\"Language\" value=\"es_ES\" />\n<bool name=\"B\" value=\"true\" />\n";
        assert_eq!(string(text, "Language").as_deref(), Some("es_ES"));
        // a boolean is not a text option, and a missing one is not there
        assert_eq!(string(text, "B"), None);
        assert_eq!(string(text, "missing"), None);
    }
}
