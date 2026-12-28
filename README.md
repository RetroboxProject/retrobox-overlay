# retrobox-overlay

A menu that opens over any game with a button of the controller: save and load, change the disc, set the volume, or
leave. It is part of [Retrobox](https://github.com/RetroboxProject/retrobox-core), which turns a Linux computer into a
retro gaming console.

![The menu over Super Mario World](docs/screenshots/menu.webp)

## Install

Retrobox's installer brings it:

```bash
curl -fsSL https://retroboxproject.github.io/install.sh | bash
```

It does not work on its own: it needs to know which game is running, and Retrobox tells it.

## What it does

- **The menu.** What the emulator of the game can do: load and save states, reset, open the tray or change the disc.
  Under it, the volume and, in a laptop or a handheld, the brightness.
- **Save states with their picture**, in ten slots. When a game saves by itself on leaving, holding *Save and quit*
  leaves without saving.
- **An on-screen keyboard** for the web pages, with Hotkey + Y.
- **Shortcuts in every emulator**, and controllers that work as a keyboard in the games that need one.
- **A mouse out of the controller**, or a controller again, holding L1 and R1 with the menu over a game. Only in the
  sessions of [`retrobox-console-settings`](https://github.com/RetroboxProject/retrobox-console-settings).
- **Outside a game** it opens too, with the volume, the brightness and sleep. In a Nintendo Switch with Linux, also its
  performance profiles.
- **A reminder to rest** after two hours playing.

| | |
|---|---|
| ![Load a state](docs/screenshots/save-states.webp) | ![The keyboard over a web page](docs/screenshots/on-screen-keyboard.webp) |

It takes a few MB, and runs only while it is shown. The game goes on under it: pause it first if it has to wait.

## Using it

| | Controller | Keyboard | Mouse or finger |
|---|---|---|---|
| Open | Hold Home, Guide or, without them, Select | Ctrl + Shift + O | |
| Move | D-pad or left stick | Arrows | Hover, drag |
| Choose | The button that chooses in Retrobox | Enter | Click |
| Back | The one that goes back, or Home | Esc | Click outside |
| Between the list and the sliders | L1 / R1 | Page up / down | |
| Volume | Right stick, anywhere | | Drag the slider |

Home without holding it goes to the first screen of Retrobox.

## Settings

They are in `retrobox --settings`, or in `~/.config/retrobox/overlay.ini`: the side of the menu, its sounds, the
reminder... [`data/overlay.ini`](data/overlay.ini) has all of them, explained.

The language, the size of the menus, the clock (12 or 24 hours, the seconds), which button chooses and the icons of the
buttons are the ones of Retrobox, in its user interface settings. It is in English, Spanish, Catalan,
Galician, Basque, Portuguese, French, Italian, German, Dutch, Polish and Russian.

## What it needs

- X11, or a Wayland desktop with `wlr-layer-shell`: KDE Plasma, labwc, sway... In GNOME it opens through XWayland.
- To read the controllers and use `/dev/uinput`. Retrobox's installer sets it up; `retrobox --doctor` checks it.

## Documentation

- [From other programs](docs/commands.md): notices, volume keys, the power button
- [Controllers as a keyboard](docs/pad-profiles.md)
- [How it works, and building it](docs/development.md)

## License and credits

GPL-3.0-only, see [LICENSE](LICENSE). The icons are of [Remix Icon](https://remixicon.com),
[Lucide](https://lucide.dev) and EmulationStation ([which is which](assets/icons/NOTICE)), the ones of the buttons, of
[retrostation](https://github.com/RetroboxProject/retrostation) ([notice](assets/help/NOTICE)), and the sounds of the
[iconic-es-de](https://github.com/Siddy212/iconic-es-de) theme, by Siddy212. The screenshots use pictures of the
[libretro thumbnails](https://github.com/libretro-thumbnails/libretro-thumbnails).
