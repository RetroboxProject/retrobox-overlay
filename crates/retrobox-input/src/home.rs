//! EmulationStation's Home mode: the frontend stays open behind a running game.
//!
//! While it is the window in front, EmulationStation says so in `home.json`
//! next to `session.json` (`{"version": 1, "pid": 4242, "focused": true}`; its
//! own pid, written again whenever the focus changes, removed when the game
//! ends). The game's session is still there, but the controllers belong to
//! EmulationStation then: the daemon does not map them to the game's keys (they
//! would reach EmulationStation as well) and does not shield the hotkey (its
//! shortcuts, Hotkey+B back to the game, are EmulationStation's to read).

use std::path::Path;

use nix::errno::Errno;
use nix::sys::signal::kill;
use nix::unistd::Pid;
use serde_json::Value;

/// The file, in the runtime directory.
pub const HOME_FILE: &str = "home.json";

/// Whether EmulationStation says it is the window in front. A file left by a
/// frontend that is gone says nothing.
pub fn es_in_front(runtime_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(runtime_dir.join(HOME_FILE)) else {
        return false;
    };
    let Ok(home) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let focused = home.get("focused").and_then(Value::as_bool) == Some(true);
    let pid = home
        .get("pid")
        .and_then(Value::as_i64)
        .and_then(|pid| i32::try_from(pid).ok());
    focused && pid.is_some_and(alive)
}

fn alive(pid: i32) -> bool {
    match kill(Pid::from_raw(pid), None) {
        Ok(()) | Err(Errno::EPERM) => true,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("home-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_a_live_frontend_that_is_focused_counts() {
        let dir = dir("front");
        assert!(!es_in_front(&dir));

        let mine = std::process::id();
        std::fs::write(
            dir.join(HOME_FILE),
            format!(r#"{{"version": 1, "pid": {mine}, "focused": true}}"#),
        )
        .unwrap();
        assert!(es_in_front(&dir));

        std::fs::write(
            dir.join(HOME_FILE),
            format!(r#"{{"version": 1, "pid": {mine}, "focused": false}}"#),
        )
        .unwrap();
        assert!(!es_in_front(&dir));

        // a pid that is not running, and a file that is not JSON
        std::fs::write(
            dir.join(HOME_FILE),
            r#"{"version": 1, "pid": 4194999, "focused": true}"#,
        )
        .unwrap();
        assert!(!es_in_front(&dir));
        std::fs::write(dir.join(HOME_FILE), "{").unwrap();
        assert!(!es_in_front(&dir));
        std::fs::remove_dir_all(&dir).ok();
    }
}
