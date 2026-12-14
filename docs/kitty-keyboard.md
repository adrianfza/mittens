# The kitty keyboard protocol

Terminals have always sent the same bytes for some different keys. Ctrl+I and
Tab are both byte 9, Ctrl+M and Enter are both byte 13, and Esc is the byte
every escape code starts with, so a program has to guess whether you pressed it
or a code is coming. Shift+Enter, Ctrl+Enter and Ctrl+Backspace cannot be told
apart from the plain keys at all, and a program never learns when a key is
let go.

The [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)
fixes that: a program asks the terminal for it, and from then on keys come as
`CSI … u` codes. Neovim, Helix, fish and others ask for it when the terminal
supports it. mittens implements it **but it is off until you turn it on**.

```toml
kitty_keyboard = true
```

The window follows the file as soon as you save it. Programs ask for the
protocol when they start, so restart the ones that are already open.

## What is supported

All five enhancements a program can ask for:

| Flag | What it does in mittens |
|---|---|
| 1 disambiguate | Esc is `CSI 27 u`. Ctrl+letter and Alt+letter are `CSI code;mods u`. Enter, Tab and Backspace stay as they were until a modifier is held (Shift+Enter is `CSI 13;2 u`). Typed text stays text. |
| 2 event types | Key repeat (`:2`) and key release (`:3`). |
| 4 alternate keys | The shifted key and the key on a US keyboard, so Ctrl+Ф works as Ctrl+A for programs that look at it. |
| 8 all keys | Every key, typed text included, is a code. Modifier keys, lock keys, the keypad, Menu, Pause and Print Screen are reported too. |
| 16 associated text | The text a key types is added to its code. |

Arrows, Home, End, Insert, Delete, Page Up, Page Down and F1 to F24 keep their
xterm codes; with a modifier or an event type they get the `1;mods` form, and F3
is `CSI 13 ~`.

## What is not

- Caps Lock and Num Lock are not added to the modifier number.
- The Windows key, Hyper, Meta, ISO level shifts and media keys are not reported.
- The keypad is only told apart from the main keys when a program asks for flag 8.
- With flag 8, a dead key (an accent you type before a letter) is sent as the
  finished text, not as a code.

## Why it is off by default

Keys do not go from mittens straight to the program. They go through Windows'
console host (ConPTY) first, and I could not test, on a real Windows PC, that it
hands `CSI … u` codes on untouched. What I found when looking:

- Two independent tests of ConPTY report that it passes these codes through
  byte for byte, on Windows' own console host and on the OpenConsole that mittens
  ships.
- A third project's audit says ConPTY switches on its own keyboard mode, which
  can sit in front of a terminal's own encoding.

The two do not agree, so the setting waits until it has been tried on your PC.
The part that is certain is tested here: the codes themselves, and how a
program turns the protocol on and off.

## Trying it

In Git Bash or WSL, run this and press Ctrl+I within ten seconds:

```
printf '\e[>1u'; read -rs -t 10 -d u k; printf '\e[<u'; printf '%s\n' "$k" | cat -v
```

`^[[105;5` means it works. `^I` means the key arrived as a plain Tab, so ConPTY
did not pass the code on; leave the setting off and tell me.

## If a program leaves it on

A program that crashes can leave the protocol switched on, and then Ctrl+C
reaches the shell as a code instead of stopping anything. Enter still works, so
type `reset` and press Enter, or set `kitty_keyboard = false` and save: that
clears it in every open pane.
