# Getting started

## Build and run

You need Windows 10 (1809 or newer) or Windows 11, and Rust (https://rustup.rs;
let it install the Visual Studio C++ build tools, or run
`rustup default stable-x86_64-pc-windows-gnu` for a lighter setup).
Everything else, including what is needed for tests and releases, is in [What you need](requirements.md).

```sh
cargo run --release                 # starts with shell = "auto"
cargo run --release -- --shell zsh  # pick a shell
cargo build --release               # target\release\mittens.exe, one file, copy it anywhere
```

## Faster ConPTY (recommended)

ConPTY is the Windows layer between a terminal and a shell. The one built into
Windows is older and slower than the one Windows Terminal ships. Once:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\get-conpty.ps1
```

It downloads Microsoft's current `conpty.dll` and `OpenConsole.exe` into
`%LOCALAPPDATA%\mittens\conpty`; every `mittens.exe` uses them from there. Files
placed next to `mittens.exe` win over that folder (a portable setup).

## The config file

The first start writes `%APPDATA%\mittens\config.toml`, with every option and a
comment for it. Open it from the title bar menu (right-click the bar, `Options…`)
or by hand. **Save the file and the open window follows within a second**: colors,
themes, font, cursor, shortcuts and shell; only the renderer and the starting
size need a restart. A file with a mistake changes nothing and the error shows
in the window. The settings you change from the title bar menu apply at once and
are saved into the file. See [Configuration](configuration.md).

## Command line

```
mittens --shell <name|path>   zsh, bash, fish, gitbash, pwsh, powershell, cmd, wsl, auto
mittens --list-shells         show which shells were found
mittens --import-theme <f>   turn a kitty theme file (.conf) into a mittens theme and exit
mittens --init-config         write the config file if there is none (the installer uses this)
mittens --bench               show startup timings in the title bar
mittens --log                 record all shell input/output to %TEMP%\mittens.log (for debugging)
mittens --profile <name>      start the profile of that name from [[profiles]] in the config
mittens --config <file>       use a different config file
mittens --renderer <name>     gpu, gdi or auto
mittens --replay <file>       show a file of raw terminal output instead of a shell (testing)
mittens --session <file>      run the commands in a text file at startup (your usual layout)
mittens --commands <list>     run commands at startup, e.g. split_right,split_down,new_tab
mittens --screenshot <f.bmp>  save a picture of the window when closing (with --exit-after <ms>)
mittens --exit-after <ms>     close the window after that many milliseconds (testing)
mittens --help, --version     the flags, and the version
```

`--replay`, `--commands` and `--screenshot` exist for the tests ([Testing](testing.md)).

## Your usual layout: a session file

`--session` reads a plain text file and runs each line as a command, the same names
as in [Shortcuts](shortcuts.md), right after the window opens. Write it once, then start
mittens with a shortcut whose target ends in `--session C:\Users\you\work.txt`.

```text
# work.txt: two tabs, the first one split in three
split_right
split_down        # bottom right
new_tab
```

A line may hold several commands separated by commas, `#` starts a comment, and empty
lines don't matter. A name that is not a command stops mittens before the window opens
and says which line it is. The file is read once, only when you pass `--session`, so it
costs nothing otherwise, and it can only run the commands in the shortcuts list: it can't
start programs. To open a tab with a program in it, use a [profile](configuration.md)
and the command `new_tab_profile_1` (up to 9).

## Renderer

mittens draws with the GPU (Direct3D 11) and falls back to GDI by itself when the
GPU can't be used (some remote desktop sessions, very old drivers) or takes
longer than half a second to start. On laptops with two GPUs it uses the one the
screen is connected to, normally the integrated one, because the gaming GPU is
usually powered off and can take a second to wake up. `--renderer gpu` forces
the GPU and shows why if it fails; `--renderer gdi` forces the CPU renderer.
If the window stays empty, try `--renderer gdi` and set `renderer = "gdi"`.
Compiled shaders are cached in `%LOCALAPPDATA%\mittens`; deleting that folder is
always safe.

## Measuring speed

`mittens --bench` shows timings in the title bar:

```
mittens · typing 7.9 ms (shell 6.1 + mittens 1.8) · window 41 ms · shell output 212 ms · gpu (...) · ConPTY 1.22.x
```

- **typing**: from a key press to mittens finishing the frame that shows the
  shell's answer (median of the last 32 keys). *shell* is what the shell and ConPTY
  took; *mittens* is reading the answer and drawing it.
- **window**: when the window appeared, counted from launch.
- **shell output**: when the first output (usually the prompt) was on screen.
- **ConPTY**: "built into Windows" means `get-conpty.ps1` hasn't been run.

## Why it is fast

- The shell is started before the window exists, so both start in parallel.
- The window appears at once; the GPU starts on a helper thread and draws the
  first frame, usually before the shell has printed its prompt.
- zsh and bash are started directly, not through `msys2_shell.cmd`.
- Each glyph is drawn once into a GPU texture and reused. A frame is one draw
  call, however much text is on screen.
- A frame that answers a key press is drawn the moment the answer arrives and
  handed to Windows without waiting for the screen refresh. A flood of output
  (`cat huge.log`) is drawn at most about 60 times a second.
- The release build uses LTO, `panic = "abort"`, a statically linked CRT and is stripped.
