//! The status line's clock, as retrostation writes its own: in 12 or 24 hours,
//! with the seconds or without them, and the AM/PM marker apart (it is drawn
//! smaller).

use chrono::{DateTime, TimeZone};
use retrobox_input::es_settings::Interface;

/// The time, and AM or PM on a 12-hour clock.
pub fn texts<Zone: TimeZone>(
    now: &DateTime<Zone>,
    interface: &Interface,
) -> (String, Option<String>)
where
    Zone::Offset: std::fmt::Display,
{
    let format = match (interface.clock_12h, interface.clock_seconds) {
        (true, true) => "%I:%M:%S",
        (true, false) => "%I:%M",
        (false, true) => "%H:%M:%S",
        (false, false) => "%H:%M",
    };
    let marker = interface.clock_12h.then(|| now.format("%p").to_string());
    (now.format(format).to_string(), marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_written_as_the_settings_say() {
        let now = chrono::Utc
            .with_ymd_and_hms(2026, 12, 27, 21, 5, 9)
            .unwrap();
        let of = |clock_12h, clock_seconds| {
            let interface = Interface {
                clock_12h,
                clock_seconds,
                ..Interface::default()
            };
            texts(&now, &interface)
        };
        assert_eq!(of(false, false), ("21:05".to_owned(), None));
        assert_eq!(of(false, true), ("21:05:09".to_owned(), None));
        assert_eq!(of(true, false), ("09:05".to_owned(), Some("PM".to_owned())));
        assert_eq!(
            of(true, true),
            ("09:05:09".to_owned(), Some("PM".to_owned()))
        );
    }
}
