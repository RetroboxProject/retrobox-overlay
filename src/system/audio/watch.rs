//! The changes of the volume from outside the overlay (the volume keys,
//! another mixer, another output becoming the default), as they happen.
//!
//! Nothing here polls. A child process tells when something changes: `pw-dump
//! --monitor` with `PipeWire`, `pactl subscribe` with `PulseAudio`. A thread
//! reads it, and has the volume read again (`Refresher`) when it is about an
//! output.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;

use super::Tool;
use crate::system::{Refresher, installed};

/// The process that tells what changes, and the thread reading it. Dropping
/// it stops them.
pub struct Watcher {
    child: Child,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Start following the sound server that `tool` talks to; None when there
    /// is no way to.
    pub fn start(tool: Tool, refresher: Refresher) -> Option<Self> {
        let (program, args, matters): (&str, &[&str], fn(&str) -> bool) =
            if tool == Tool::Wpctl && installed("pw-dump") {
                ("pw-dump", &["--monitor", "--no-colors"], pipewire_matters)
            } else {
                ("pactl", &["subscribe"], pulse_matters)
            };
        let mut child = Command::new(program)
            .args(args)
            // pactl writes its events in the user's language
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .inspect_err(|err| log::warn!("cannot run {program}: {err}"))
            .ok()?;
        let stdout = child.stdout.take();
        let mut watcher = Self {
            child,
            thread: None,
        };
        let lines = BufReader::new(stdout?).lines().map_while(Result::ok);
        watcher.thread = std::thread::Builder::new()
            .name("audio-watch".into())
            .spawn(move || {
                lines
                    .filter(|line| matters(line))
                    .for_each(|_| refresher.refresh());
            })
            .inspect_err(|err| log::warn!("cannot start a thread: {err}"))
            .ok();
        Some(watcher)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // the reader ends with the process
        self.child.kill().ok();
        self.child.wait().ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Whether a line of an object that changed says that it is an output, a card
/// or which output is the default. Those of other kinds come and go all the
/// time: every `wpctl` is a client.
fn pipewire_matters(line: &str) -> bool {
    [
        "\"Audio/Sink\"",
        "\"PipeWire:Interface:Device\"",
        "\"default.audio.sink\"",
    ]
    .iter()
    .any(|kind| line.contains(kind))
}

/// Likewise of an event: `Event 'change' on sink #52`.
fn pulse_matters(line: &str) -> bool {
    line.split_once("' on ").is_some_and(|(_, about)| {
        matches!(
            about.split(" #").next().map(str::trim),
            Some("sink" | "card" | "server")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_outputs_matter() {
        for line in [
            "        \"media.class\": \"Audio/Sink\",",
            "    \"type\": \"PipeWire:Interface:Device\",",
            "      { \"subject\": 0, \"key\": \"default.audio.sink\", \"type\": \"\" }",
        ] {
            assert!(pipewire_matters(line), "{line}");
        }
        assert!(!pipewire_matters(
            "\"type\": \"PipeWire:Interface:Client\","
        ));
        assert!(!pipewire_matters(
            "\"media.class\": \"Stream/Output/Audio\""
        ));

        for line in ["sink #52", "server", "card #3"] {
            assert!(pulse_matters(&format!("Event 'change' on {line}")));
        }
        assert!(!pulse_matters("Event 'new' on sink-input #90"));
        assert!(!pulse_matters("Event 'remove' on client #91"));
    }
}
