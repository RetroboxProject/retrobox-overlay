# From other programs

`retrobox-overlay` can also be run by a script, or by a key of the desktop.

## Notices

A notice at the top of the screen, over the game, that goes away by itself:

```bash
retrobox-overlay --toast --title "Controller disconnected" --icon gamepad-2 --sound back
```

| | |
|---|---|
| `--title`, `--text` | What it says, as it is shown |
| `--icon` | The name of a file of [`assets/icons`](../assets/icons), without `.svg` |
| `--sound` | `select`, `back`, `scroll` or `none` |
| `--seconds` | How long it stays (6) |

If there is one already, the next one waits. While the menu is open they are not shown.

## Volume keys

```bash
retrobox-overlay --volume up      # or down, or mute
```

It changes the volume by 5 %. With `toast = true` in the `[volume]` section of `overlay.ini` it also shows it on the screen,
for the desktops that do not.

## The power button

```bash
retrobox-overlay --power
```

It shows sleep, restart and turn off in the middle of the screen, or takes them away. To have it in the power button, the
system must not turn off first: `HandlePowerKey=ignore` in logind, and this in labwc's `rc.xml`:

```xml
<keybind key="XF86PowerOff"><action name="Execute" command="retrobox-overlay --power"/></keybind>
```
