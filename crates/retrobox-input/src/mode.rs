//! What the controller is in a game: a controller, or a mouse. `session.json`
//! names the profile of the game's own mode and that of the other one
//! (`other_mode`, `other_profile`); the overlay is where the player changes
//! it, and the daemon, which maps the controllers, is who does.

/// The overlay ends with this status to have the daemon change the mode.
pub const SWITCH_STATUS: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadMode {
    Pad,
    Mouse,
}

impl PadMode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pad => "pad",
            Self::Mouse => "mouse",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Pad, Self::Mouse]
            .into_iter()
            .find(|mode| mode.name() == name)
    }

    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Pad => Self::Mouse,
            Self::Mouse => Self::Pad,
        }
    }
}
