# Controllers as a keyboard

For the games that only know about a keyboard or a mouse. A profile is a `.keys` file, in the format of
[evmapy](https://github.com/kempniu/evmapy) that Batocera uses, with a few more things. Retrobox chooses the one of each
game ([where they go](https://github.com/RetroboxProject/retrobox-core/blob/main/docs/configuration.md#changing-systems-and-options))
and adds its own shortcuts.

```json
{
    "actions_player1": [
        {"trigger": "a", "type": "key", "target": "KEY_SPACE"},
        {"trigger": ["hotkey", "x"], "type": "key", "target": ["KEY_LEFTALT", "KEY_ENTER"]},
        {"trigger": "joystick1", "type": "mouse", "speed": 800},
        {"trigger": "start", "type": "exec", "target": "notify-send hello"}
    ]
}
```

`actions_player<N>` is the one of each player, and `actions_keyboard` the one of the keyboards.

**`trigger`** is a button, with the names of EmulationStation (`a`, `b`, `x`, `y`, `up`, `start`, `pageup` is L1,
`pagedown` is R1, `joystick1` is the left stick...), or several at once. The longest combination wins.

| `type` | |
|---|---|
| `key` | Holds the key, or keys, or the button of a mouse, while the trigger is held |
| `exec` | Runs a command |
| `mouse`, `scroll` | A stick moves the mouse or the wheel, with `speed`, `deadzone` and `acceleration` |

| More options | |
|---|---|
| `mode` | With several inputs: `all` of them, `any`, or in `sequence` |
| `hold` | Only after holding it these seconds |
| `tap` | `true`: only when it is let go at once, with nothing else pressed |
| `cooldown` | Seconds until it can be done again |
| `condition` | Other inputs that have to be held |

The game also gets the buttons: nothing is taken from it.

## The other mode of a game

In a session of `retrobox-console-settings`, L1 and R1 held for a second with the menu over a game (`hold_ms`, in the
`[mouse]` section of `overlay.ini`) change what the controller of the first player is, and again to go back:

- In a game it becomes a mouse, with the profile of the apps of Retrobox (`apps.keys`). The game does not get the
  controller meanwhile.
- In an app, where it is a mouse already, it becomes a controller and nothing else.

The shortcuts with Hotkey work in both. The next game starts as always.
