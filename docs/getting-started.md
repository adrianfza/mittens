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
comment for it. You rarely need it: right-click in the terminal for a menu, or
choose **Settings…** there (Ctrl+Shift+,) for the
[Settings window](settings.md). To edit the file, choose **Open config file**. **Save the file and the open window follows within a second**: colors,
themes, font, cursor, shortcuts and shell; only the renderer and the starting
size need a restart. A file with a mistake changes nothing and the error shows
in the window. The settings you change from the menu or the Settings window are
saved into the file. See [Configuration](configuration.md).

## Command line

```
mittens --shell <name|path>   zsh, bash, fish, gitbash, pwsh, powershell, cmd, wsl, auto
mittens --list-shells         show which shells were found
mittens --import-theme <f>   turn a kitty theme file (.conf) into a mittens theme and exit
mittens --init-config         write the config file if there is none (the installer uses this)
mittens --directory <folder>  start the shell in this folder (-d for short)
mittens --add-explorer-menu   put "Open mittens here" in the right-click menu of folders
mittens --remove-explorer-menu  take that entry out again
mittens --bench               show startup timings in the title bar
mittens --log                 record all shell input/output to %TEMP%\mittens.log (for debugging)
mittens --profile <name>      start the profile of that name from [[profiles]] in the config
mittens --config <file>       use a different config file
mittens --renderer <name>     gpu, gdi or auto
mittens --replay <file>       show a file of raw terminal output instead of a shell (testing)
mittens --session <file>      open a saved layout, or run the commands in a text file, at startup
mittens --no-startup-session  don't open the startup_session file of the config
mittens --dropdown            a window at the top of the screen that a key shows and hides
mittens --dropdown --hidden   the same, out of sight until the key is pressed
mittens --commands <list>     run commands at startup, e.g. split_right,split_down,new_tab
mittens --screenshot <f.bmp>  save a picture of the window when closing (with --exit-after <ms>)
mittens --exit-after <ms>     close the window after that many milliseconds (testing)
mittens --help, --version     the flags, and the version
```

`--replay`, `--commands` and `--screenshot` exist for the tests ([Testing](testing.md)).

## Open a folder from Explorer

Like "Open Git Bash Here": right-click a folder, the empty space inside one, or a
drive, and choose **Open mittens here**. The installer adds this entry (a task that
is on by default). If you run `mittens.exe` without installing it, add it yourself,
once:

```
mittens --add-explorer-menu
```

- On Windows 11 the entry is under **Show more options** (or press Shift+F10 on
  the folder). The short menu only takes apps installed as Store packages.
- The entry points at the `mittens.exe` you ran that command with. If you move or
  delete it, run the command again from the new place.
- It is written for your user only (`HKEY_CURRENT_USER\Software\Classes`), needs no
  administrator, and `mittens --remove-explorer-menu` takes it out.
- It runs `mittens --directory <that folder>`. New tabs and splits of that window
  start in the same folder, and `startup_session` is not opened.

## Drop-down window

A terminal that slides down from the top of the screen when you press a key, in
whatever program you are, and slides away again.

```
mittens --dropdown
```

- The key is **Win+`** (the key under Esc). Change it with `dropdown_hotkey`.
- One press shows the window. When it is in front, one press hides it. When you
  can see it but are typing somewhere else, one press brings you back to it.
- It covers the full width of the screen the mouse pointer is on, above other
  windows, with no title bar and no taskbar button. `dropdown_height` is how much
  of the height it takes.
- The shell keeps running while the window is hidden. `exit`, or closing it, quits
  mittens: the key then does nothing until you start it again.
- Don't want it at all? Settings, Drop-down, untick **Allow the drop-down
  window** (`dropdown = false`).
- Only one program can have a key. If another one has it (Windows Terminal uses
  Win+` while it is running), mittens says so and opens a normal window.

To have it ready every time you sign in: press **Win+R**, type `shell:startup`,
and in the folder that opens make a shortcut to `mittens.exe`. Then add
` --dropdown --hidden` at the end of the shortcut's **Target**.

The [right-click menu](settings.md#the-right-click-menu) and the Settings window
work there too, without the entries that move or resize a window.

## Your usual layout

Arrange the tabs and splits the way you like them, then press **Ctrl+Shift+S**
(`save_layout`, or "Save Layout" in the [right-click menu](settings.md#the-right-click-menu), under Window).
To open it every time mittens starts, tick "Open Layout at Start" in the same menu,
or put this in the config:

```toml
startup_session = "layout.txt"
```

The layout is saved in `layout.txt`, next to the config file, and the one saved before
it is kept as `layout.previous.txt`. It holds the tabs, the splits and their sizes,
which pane had the focus, the folder of each pane and the name of its profile. It does
**not** hold any text from the screen, the scrollback, commands or your history, and the
programs that were running are not started again: each pane gets a fresh shell.

- A pane is saved with the folder mittens knows for it ([how](git-branch.md)). Folders
  on another computer (`\\server\share`) are never saved or opened, because opening one
  contacts that computer.
- A folder or profile that is gone is said in the pane, which then starts as usual.
- A shell chosen with `--shell` is not saved; a [profile](configuration.md#profiles) is.
- `startup_session` is skipped when you start mittens with `--shell`, `--profile`,
  `--directory`, `--session`, `--replay` or `--no-startup-session`, and by "New
  Window" in the menu.
  A missing or broken startup file never stops mittens from opening.

The file is plain text and you can edit it. The first word of each line is `tab`,
`columns`, `rows` or `pane`; a split is followed by its two halves, and the number is
the percentage the first half gets. The indentation is only for reading.

```text
tab current
  columns 60
    pane focus folder=C:\dev\mittens
    rows 50
      pane profile=work folder=C:\dev
      pane
tab
  pane folder=C:\Users\you\notes
```

### A file of commands

`--session` (and `startup_session`) also take a file with one command per line, the
same names as in [Shortcuts](shortcuts.md), run right after the window opens. Start
mittens with a shortcut whose target ends in `--session C:\Users\you\work.txt`.

```text
# work.txt: two tabs, the first one split in three
split_right
split_down        # bottom right
new_tab
```

A line may hold several commands separated by commas, `#` starts a comment, and empty
lines don't matter. With `--session`, a name that is not a command stops mittens before
the window opens and says which line it is. The file is read once, at startup, so it
costs nothing otherwise, and it can only run the commands in the shortcuts list: it can't
start programs. To open a tab with a program in it, use a [profile](configuration.md#profiles)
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
