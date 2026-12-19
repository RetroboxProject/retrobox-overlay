//! The status line's clock: its format, with the seconds when asked for, and
//! the AM/PM marker apart (it is drawn smaller).

/// Whether a format already shows the seconds.
fn has_seconds(format: &str) -> bool {
    ["%S", "%T", "%X", "%r", "%+"]
        .iter()
        .any(|specifier| format.contains(specifier))
}

/// The format with the seconds after the minutes, unless it has them.
pub fn with_seconds(format: &str) -> String {
    if has_seconds(format) {
        format.to_owned()
    } else {
        format.replacen("%M", "%M:%S", 1)
    }
}

/// The format split into the time and the AM/PM marker (`%p` or `%P`), when
/// it has one: what comes around the marker stays with the time.
pub fn split_meridiem(format: &str) -> (String, Option<String>) {
    let Some((at, marker)) = ["%p", "%P"]
        .iter()
        .filter_map(|marker| format.find(marker).map(|at| (at, *marker)))
        .min_by_key(|(at, _)| *at)
    else {
        return (format.to_owned(), None);
    };
    let time = format!("{}{}", &format[..at], &format[at + marker.len()..]);
    (time.trim().to_owned(), Some(marker.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seconds_come_after_the_minutes() {
        assert_eq!(with_seconds("%H:%M"), "%H:%M:%S");
        assert_eq!(with_seconds("%-I:%M %p"), "%-I:%M:%S %p");
        assert_eq!(with_seconds("%H:%M:%S"), "%H:%M:%S");
        assert_eq!(with_seconds("%T"), "%T");
    }

    #[test]
    fn the_marker_is_split_from_the_time() {
        assert_eq!(
            split_meridiem("%-I:%M %p"),
            ("%-I:%M".to_owned(), Some("%p".to_owned()))
        );
        assert_eq!(
            split_meridiem("%p %-I:%M"),
            ("%-I:%M".to_owned(), Some("%p".to_owned()))
        );
        assert_eq!(split_meridiem("%H:%M"), ("%H:%M".to_owned(), None));
    }
}
