# How it works, and building it

## The two programs

```mermaid
flowchart LR
    core["Retrobox<br/>(what starts the games)"] -- "starts it" --> inputd["retrobox-inputd"]
    core -- "session.json" --> overlay
    inputd -- "the hotkey is held" --> overlay["retrobox-overlay"]
    inputd -- "profile of the game" --> uinput["virtual keyboard<br/>and mouse"]
    overlay -- "save, change the disc..." --> core
```

- **`retrobox-inputd`** runs while Retrobox is open. It reads the controllers and keyboards, opens the menu, and presses the
  keys of the [profiles](pad-profiles.md). It has no window.
- **`retrobox-overlay`** is all that is seen: the menu, the keyboard, the notices. Each one is a process that ends when it is
  closed.

Retrobox starts the daemon as a systemd user unit, or as a process of its own where there is no systemd, and it ends with
Retrobox whatever happens. [`component.ini`](../component.ini) tells it how
([the format](https://github.com/RetroboxProject/retrobox-core/blob/main/components/README.md)).

What the menu reads, in `$XDG_RUNTIME_DIR/retrobox`:

- `session.json`: the game, its controllers, what its emulator can do, and the channel to ask for it. Retrobox does it as
  each emulator allows.
- `launch.json`: whether a game is starting or ending. The menu does not open then.

And, from EmulationStation, `es_settings.cfg` (language, sizes, clock, buttons, sounds), `es_input.cfg` (the controllers) and
`/tmp/game.xml` (name and time played). In the sessions of retrobox-console-settings, the defaults of the machine are under
`es_settings.cfg`: `/etc/retrobox/retrostation.cfg` and `retrostation.cfg.d/*.cfg`.

## Why it is made this way

- **The game goes first.** The menu runs with less priority, sends to the screen only what changes, and never more frames
  than it shows. Even so, while something is over a full-screen game the compositor has more to do, as with Steam's.
- **The game keeps the focus** when the menu is opened from a controller, as many games slow down or pause without it. The
  buttons of the menu do not reach the game: it takes the controllers while it is open. A few emulators read some controllers
  in a way that cannot be taken from them (`hidraw`), and see them.
- **The volume** goes through `wpctl` or `pactl`; the **brightness**, through the kernel, logind or `brightnessctl`; and the
  **performance profiles** of a Switch, through NVIDIA's `nvpmodel`.
- **It looks like a page of retrostation's menus** with es-theme-imago, dark and in its azure blue, and follows its settings:
  the size of the menus, the dpi, the 12 or 24 hours, the seconds and the icons of the buttons. The colours are in
  `src/theme.rs`, and the sizes in `src/ui/metrics.rs`, which has the formulas of its `UiMetrics.h`: change both. The buttons
  (`assets/help`) are copies of its `resources/help`.
- The status line (`src/system/status.rs`, `src/ui/battery.rs`) is the same as the one of
  [retrobox-greeter](https://github.com/RetroboxProject/retrobox-greeter): change both.

## Building it

```bash
cargo build --release          # target/release/retrobox-overlay and retrobox-inputd
cargo test && cargo clippy     # what the CI checks
./build.sh                     # the AppImage, in dist/, with Docker; or ./build.sh arm64
scripts/package.sh deb         # or rpm
```

It needs the development files of `libxkbcommon`; the packages, `cargo-deb` and `cargo-generate-rpm`. `build.sh` needs
nothing but Docker: it makes the AppImage in a container of Debian 12 ([`Dockerfile`](../Dockerfile)), as the workflow does,
with what is in the folder, committed or not. What to install for it is in
[the guide of Retrostation](https://github.com/RetroboxProject/retrostation/blob/master/docs/building.md).

| | |
|---|---|
| `src/` | The menu |
| `crates/retrobox-inputd` | The daemon |
| `crates/retrobox-input` | What both use: controllers, settings, paths |
| `share/settings` | Its page in `retrobox --settings` |

```bash
RUST_LOG=debug retrobox-overlay --demo     # the menu, without a game
RUST_LOG=debug retrobox-inputd             # the daemon
```

The logs are in `~/.local/state/retrobox/logs/overlay.log` and in `journalctl --user -u retrobox-inputd`.

Each push to `main` publishes a pre-release, and the workflow run by hand with a version, a release.

## Looking for what makes it slow

With `RETROBOX_OVERLAY_TRACE` it writes everything that it does and how long it takes. `scripts/probe.py` notes the CPU and
the GPU meanwhile, and `scripts/trace_report.py` puts both together:

```bash
systemctl --user set-environment RETROBOX_OVERLAY_TRACE=/tmp/overlay-trace.log
systemctl --user restart retrobox-inputd
sudo scripts/probe.py --out /tmp/probe.log     # play, open the menu, and Ctrl+C
scripts/trace_report.py /tmp/overlay-trace.log --probe /tmp/probe.log
systemctl --user unset-environment RETROBOX_OVERLAY_TRACE
```
