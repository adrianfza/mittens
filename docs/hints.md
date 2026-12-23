# Hints

Press **Ctrl+Shift+H** to pick something off the screen with the keyboard, the way kitty's hints
do. The pane freezes, a small label (`a`, `s`, `d`, ...) appears on every link, path, commit
hash and IP address you can see, and typing a label picks it.

| Key | What happens |
|---|---|
| The label | A web link opens in your browser. Anything else is copied. |
| Shift + the label | Copy it, a link too |
| Ctrl + the label | Type it at your prompt, as if you had typed it |
| Backspace | Take back a letter of a two-letter label |
| Escape, or Ctrl+Shift+H again | Leave |

If there is nothing on the screen to pick, nothing happens (with `bell = "sound"` or `"both"` you
hear it).

The labels at the bottom of the screen are the easiest ones, so what a command just printed is
`a`, `s`, `d`. The same text in two places has one label. With more than 26 things to pick, every
label is two letters; after the first one the others fade out.

Letters are read by the key you press, so this works with a Russian or other non-Latin keyboard
layout switched on.

## What gets a label

| Kind | Examples |
|---|---|
| Web links | `https://github.com/adrianfza/mittens` (`http`, `https`, `ftp`) |
| Windows paths | `C:\src\main.rs:42`, `C:/dev/mittens`, `\\server\share\file.txt`, `%APPDATA%\mittens\config.toml` |
| Other paths | `src/main.rs:42:7`, `./run.sh`, `~/.config/mittens`, `/etc/hosts`, `docs/` |
| File names | `Cargo.toml`, `README.md`, `.gitignore`, `Foo.java:42` |
| Commit hashes | `050ced8`, a full 40 characters, container ids, checksums |
| IP addresses | `192.168.1.10`, `127.0.0.1:8080`, `fe80::1`, `[::1]:3000` |

A position after a file name belongs to it: `main.rs:42`, `main.rs:42:7` and MSVC's
`main.cpp(42,7)`.

A path with spaces is found when the program printed it in quotes, as Python and most installers
do. Without quotes there is no telling where it ends, so it is cut at the space.

It is a guess from the text alone. mittens does not look at your disk to see whether a file
exists, so now and then an ordinary word with slashes gets a label, or a file with a rare
extension and no folder is missed.

## Safety

The text on the screen can come from anywhere, a web page or a file you only printed, so:

- A **path is never opened**, only copied or typed. Opening a file can run a program.
- Only `http`, `https` and `ftp` links are opened, and only after you type their label.
- Typing at the prompt never presses Enter and drops control characters. Anything a shell would
  read as more than one plain word is put in quotes, so a `$(...)` in it is not run. In the rare
  case where no quoting works in every shell, it is copied instead. Read the line before you
  run it. One exception to know: bash and zsh read a `\\server\share` path typed this way with
  one backslash fewer, so for those copy it and paste it between single quotes.
- Hidden text (the kind a password prompt can use) is neither labelled nor shown.

Nothing is stored or sent anywhere. The labels are gone when you leave, click, scroll the wheel,
switch to another window, or change the size of the pane.
