//! Which player each controller is, also when it goes and comes back.
//!
//! The launcher says it once, by the devices there are when the game starts. A controller that
//! comes back can have another device, or the one that another controller had.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use evdev::Device;

/// What is known of a controller, apart from its device.
#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    /// Vendor, product and name.
    model: (u16, u16, String),
    /// Its serial number or Bluetooth address, and the port where it is. Not every driver says
    /// them: without them, two controllers of the same model are the same one here.
    unique: String,
    port: String,
}

impl Identity {
    pub fn of(device: &Device) -> Self {
        let id = device.input_id();
        let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
        Self {
            model: (id.vendor(), id.product(), text(device.name())),
            unique: text(device.unique_name()),
            port: text(device.physical_path()),
        }
    }
}

/// The place of a player.
#[derive(Debug)]
struct Seat {
    player: u32,
    device: PathBuf,
    /// The last controller that was in it.
    pad: Option<Identity>,
    taken: bool,
}

/// The places of the players of a game.
#[derive(Debug, Default)]
pub struct Seats(Vec<Seat>);

impl Seats {
    /// The ones of these devices, empty until `take`.
    pub fn new(players: &HashMap<PathBuf, u32>) -> Self {
        Self(
            players
                .iter()
                .map(|(device, &player)| Seat {
                    player,
                    device: device.clone(),
                    pad: None,
                    taken: false,
                })
                .collect(),
        )
    }

    /// The player of a controller that appears: of the empty places, its own one, else the one of
    /// another of its model, else the one of its device. None: it does not play.
    pub fn take(&mut self, device: &Path, pad: Identity) -> Option<u32> {
        let (_, seat) = self
            .0
            .iter_mut()
            .filter(|seat| !seat.taken)
            .filter_map(|seat| {
                let same = seat.pad.as_ref() == Some(&pad);
                let model = seat.pad.as_ref().is_some_and(|had| had.model == pad.model);
                let place = seat.device == device;
                (model || place).then_some(((!same, !model, !place, seat.player), seat))
            })
            .min_by_key(|(rank, _)| *rank)?;
        device.clone_into(&mut seat.device);
        seat.pad = Some(pad);
        seat.taken = true;
        Some(seat.player)
    }

    /// The controller of this device is gone.
    pub fn leave(&mut self, device: &Path) {
        for seat in &mut self.0 {
            if seat.device == device {
                seat.taken = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(name: &str, unique: &str, port: &str) -> Identity {
        Identity {
            model: (0x057e, 0x2009, name.to_owned()),
            unique: unique.to_owned(),
            port: port.to_owned(),
        }
    }

    /// Player 1 in event7 and player 2 in event9, both there.
    fn two(first: Identity, second: Identity) -> Seats {
        let mut seats = Seats::new(&HashMap::from([("7".into(), 1), ("9".into(), 2)]));
        assert_eq!(seats.take(Path::new("9"), second), Some(2));
        assert_eq!(seats.take(Path::new("7"), first), Some(1));
        seats
    }

    fn gone(seats: &mut Seats, devices: &[&str]) {
        for device in devices {
            seats.leave(Path::new(device));
        }
    }

    #[test]
    fn one_that_comes_back_with_another_device_is_the_same_player() {
        let mut seats = two(pad("Pro", "", ""), pad("Xbox", "", ""));
        gone(&mut seats, &["7"]);
        assert_eq!(seats.take(Path::new("12"), pad("Pro", "", "")), Some(1));
        // and again, from there
        gone(&mut seats, &["12"]);
        assert_eq!(seats.take(Path::new("7"), pad("Pro", "", "")), Some(1));
    }

    #[test]
    fn two_of_the_same_model_do_not_swap() {
        // by their Bluetooth address, or by their port
        for (a, b) in [
            (pad("Pro", "aa", "x"), pad("Pro", "bb", "x")),
            (pad("Pro", "", "usb-1"), pad("Pro", "", "usb-2")),
        ] {
            let mut seats = two(a.clone(), b.clone());
            gone(&mut seats, &["7", "9"]);
            // the second one comes back first, with the device of the first one
            assert_eq!(seats.take(Path::new("7"), b), Some(2));
            assert_eq!(seats.take(Path::new("9"), a), Some(1));
        }
    }

    #[test]
    fn two_that_cannot_be_told_apart_are_never_the_same_player() {
        let mut seats = two(pad("Pro", "", ""), pad("Pro", "", ""));
        gone(&mut seats, &["7", "9"]);
        assert_eq!(seats.take(Path::new("20"), pad("Pro", "", "")), Some(1));
        assert_eq!(seats.take(Path::new("21"), pad("Pro", "", "")), Some(2));
        assert_eq!(seats.take(Path::new("22"), pad("Pro", "", "")), None);
    }

    #[test]
    fn another_model_only_plays_in_the_place_of_one_that_is_gone() {
        let mut seats = two(pad("Pro", "", ""), pad("Xbox", "", ""));
        assert_eq!(seats.take(Path::new("12"), pad("PS4", "", "")), None);
        gone(&mut seats, &["7"]);
        assert_eq!(seats.take(Path::new("12"), pad("PS4", "", "")), None);
        assert_eq!(seats.take(Path::new("7"), pad("PS4", "", "")), Some(1));
    }
}
