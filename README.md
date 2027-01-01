<p align="center"><img src="assets/icon/mittens.png" alt="The mittens logo: a white mitten with a glowing prompt" width="128"></p>

# mittens

A light, instant terminal for Windows. Kitty-style (hence the name), works with zsh, bash, fish,
Git Bash, PowerShell, cmd and WSL, and `pacman` works inside it through MSYS2.

**Status:** a complete terminal you can live in, still before its first installer.
Direct3D 11 renderer with a GDI fallback, real VT emulation (nvim, htop, less,
tmux), splits and tabs like kitty, the cursor trail, Nerd Font icons built in,
mouse selection, copy and paste, links, keyboard hints for links and paths, mouse support for programs, a title bar
that stays hidden until you point at the top edge (or is gone altogether), a right-click menu and a
Settings window, transparency, 13 color themes, shell
profiles, a layout you can save and reopen, a drop-down window on a key, "Open mittens here" in Explorer, and a config file with every option
explained that **applies the moment you save it**. See the [roadmap](docs/roadmap.md).

**Privacy and speed come first.** mittens sends nothing anywhere, has no
telemetry and no update check, and there is no scripting language in the
config on purpose. Details in [Privacy](docs/privacy.md).

> **Not yet tried on a real Windows PC:** the hidden title bar (frameless
> window) was built and tested under Wine only. If anything about it is wrong
> on your PC, set `title_bar = "native"` in the config and tell me what you saw.

## Build and run

You need Windows 10 (1809 or newer) or Windows 11, plus Rust from https://rustup.rs
(let it install the Visual Studio C++ build tools, or run
`rustup default stable-x86_64-pc-windows-gnu` after installing for a lighter setup).

```sh
cargo run --release                 # starts with shell = "auto"
cargo run --release -- --shell zsh  # pick a shell
cargo build --release               # → target\release\mittens.exe, a single file
```

For the faster ConPTY, zsh and `pacman` through MSYS2, and the command line,
read [Getting started](docs/getting-started.md) and [Shells](docs/shells.md).

## Documentation

Everything is in [docs/](docs/index.md), one page for one thing:

| Page | What is in it |
|---|---|
| [Getting started](docs/getting-started.md) | Build, run, the first config file, the command line, speed |
| [Configuration](docs/configuration.md) | Every setting, group by group |
| [Shortcuts](docs/shortcuts.md) | Every key and command, and how to change them |
| [Mouse and clipboard](docs/mouse.md) | Selecting, copying, pasting, links, programs that use the mouse |
| [Hints](docs/hints.md) | Picking a link, path, commit hash or IP address from the screen with the keyboard |
| [Settings window and menu](docs/settings.md) | The right-click menu, the Settings window, transparency, no title bar |
| [The title bar](docs/title-bar.md) | The hidden title bar and its right-click menu |
| [What mittens has](docs/features.md) | The list of things a good terminal has, which ones mittens has, and what is missing |
| [Notes on tmux](docs/tmux-notes.md) | What tmux does for search, panes and status, and what mittens still lacks |
| [What you need](docs/requirements.md) | Every program needed to run, build, test and release mittens |
| [The git branch](docs/git-branch.md) | The branch in the title bar and on tabs, and how it is found without starting git |
| [Appearance](docs/appearance.md) | Fonts, icons, typography, themes, colors, the cursor trail |
| [Shells](docs/shells.md) | zsh, bash, fish, Git Bash, PowerShell, cmd, WSL; MSYS2 |
| [The installer](docs/installer.md) | The setup program (written, not yet tried on a real PC) |
| [Privacy](docs/privacy.md) | What mittens does and does not do with your data; the log file |
| [Architecture](docs/architecture.md) | How the code is divided, and why (and why the config is not a program) |
| [Testing](docs/testing.md) | The kinds of tests and how to run them |
| [Workflow](docs/workflow.md) | Issues, branches, pull requests, protected `main` |
| [Roadmap](docs/roadmap.md) | What is done and what comes next |

Working with an AI coding tool (Codex, Claude Code)? [AGENTS.md](AGENTS.md)
tells it the rules of this repository: privacy and speed first, which
commands to run, what never to touch.

A test (`tests/docs.rs`) fails when a setting or a command is missing from the
manual, or a link between pages is broken.

## Config in one minute

The first start writes `%APPDATA%\mittens\config.toml` with every option
explained. If the file has a mistake, mittens still opens with defaults and
shows the error, with its line number, at the top of the window.

```toml
shell = "zsh"
font_family = "Cascadia Mono"
font_size = 12
theme = "catppuccin-mocha"       # 13 bundled, or your own file in themes\
cursor_trail = 3                 # ms the cursor must stay put; 0 = off
title_bar = "hover"              # "native": the Windows one; "none": no title bar
opacity = 100                    # 20 to 100; below 100 the window is see-through

[colors]
cursor = "#f5e0dc"               # change single colors on top of the theme

[keys]
"ctrl+shift+t" = "new_tab"
"ctrl+shift+1" = "new_tab_profile_1"

[[profiles]]                     # a ready-made kind of tab
name = "work"
shell = "pwsh"
cwd = "C:\\work"
```

Save the file and the open window changes: colors, font, cursor, shortcuts and
shell take effect within a second, no restart. A mistake changes nothing and
is explained in the window. Settings and shortcuts are separate on purpose:
flat keys and `[colors]` are settings, `[keys]` is the shortcuts class,
`[[profiles]]` is the list of tab kinds.

## How it's built

```
src/
  lib.rs         everything that doesn't need Windows (tested on any OS)
  main.rs        entry point (Windows)
  cli.rs         command-line flags
  config/        settings in groups: shell, font, typography, window, cursor,
                 mouse, terminal, render, colors, shortcuts; themes.rs (the 13
                 bundled themes), profiles.rs ([[profiles]]), reload.rs (what
                 changed between two configs); edit.rs saves one key back
                 into your file
  session.rs     the backend: panes, tabs, shells, apart from the window
  shell.rs       finds installed shells, decides how to launch each one
  git.rs         the branch of a folder, read from .git/HEAD
  cwd.rs         the folder a shell reports (OSC 7, OSC 9;9)
  explorer.rs    "Open mittens here" and the --directory folder
  term.rs        terminal state (alacritty_terminal does the VT parsing)
  theme.rs       color palette and color resolution
  keys.rs        keyboard → escape sequences
  kitty_keys.rs  the kitty keyboard protocol (opt-in)
  keymap.rs      shortcuts: which key runs which command (config [keys])
  mouse.rs       mouse reports for programs, click counting, links
  select.rs      selections and copy text
  layout.rs      the tree of split panes: sizes, focus movement, resizing
  layout_file.rs saving the tabs and splits, and opening them again
  chrome.rs      the lines between panes and the tab bar, drawn as text
  titlebar.rs    the hidden title bar: reveal timing, drawing, buttons
  menu.rs        the right-click menus (what they contain and do)
  options.rs     the Settings window: its fields and what each one writes
  trail.rs       the cursor trail (the maths; the renderers draw it)
  cmap.rs        which characters a font has (TrueType cmap)
  boxdraw.rs     pixel-exact box drawing, blocks, braille, powerline
  win/           Windows only
    app.rs       window, message loop, startup order
    app/         pointer.rs (mouse), titlebar.rs (frameless window + menu),
                 reload.rs (watches the config file and applies changes live)
    pty.rs       ConPTY (via portable-pty): runs the shell
    fonts.rs     picks and measures the font, finds fallback fonts
    glyph.rs     draws one character (shared by both renderers)
    render.rs    chooses GPU or GDI, recovers if the GPU is reset
    tabs.rs      tabs and the panes in them
    gpu.rs       Direct3D 11 renderer: one draw call per frame
    gpu/         device.rs (device, adapter, shaders), atlas.rs (glyph atlas)
    gdi.rs       GDI fallback renderer
```

Why it's fast: the shell starts before the window exists, and the GPU starts on
a helper thread meanwhile; zsh and bash are launched directly, with no
`msys2_shell.cmd`; every glyph is drawn once into a GPU texture, and a frame is
one draw call; a frame that answers a keypress is drawn the moment the answer
arrives. More in [Getting started](docs/getting-started.md#why-it-is-fast), and
`mittens --bench` measures it on your PC.

## Tests

`cargo test` runs everything that doesn't need a window, on any OS: config,
colors, keys, shortcuts, layout, selection, mouse, title bar, menu, cursor
trail, box drawing, shell detection, known terminal screens compared with
golden files, and the manual (`tests/docs.rs`). Screenshot tests under Wine and
a smoke test for a real Windows PC are explained in [tests/README.md](tests/README.md)
and [Testing](docs/testing.md).

## Contributing

`main` is protected. Work on a branch, one problem per branch, and open a pull
request that closes an issue. See [CONTRIBUTING.md](CONTRIBUTING.md) and
[Workflow](docs/workflow.md).

## Roadmap

- [x] **M0**: window + ConPTY + shell, VT emulation, colors, scrollback, paste, zoom
- [x] **M1**: Direct3D 11 renderer (GPU glyph atlas, one draw call per frame, undercurl)
- [x] **M1.5a**: font fallback (Nerd Font icons built in, symbols, CJK), pixel-exact box drawing and powerline
- [x] **M1.5b** (not yet tried on Windows): color emoji
- [ ] **M1.5c**: DirectWrite text shaping (flags, joined emoji, ligatures)
- [x] **M2a**: cursor trail (kitty's smear)
- [x] **M2b** (mostly): mouse selection and copy, mouse reporting, focus events, OSC 52, links, right-click menu, scrolling by pixels (not yet tried on Windows).
- [x] **M3**: splits and tabs (kitty-style `splits` layout), shortcuts you can change
- [x] **M3.5**: settings in groups, a separate shortcuts class, typography, the backend apart from the window, the manual, the GitHub workflow
- [x] **M4a**: the hidden title bar with its menu
- [x] **M4b**: themes, live config reload, shell profiles
- [ ] **M5**: installer (Inno Setup) with a shell picker that sets up MSYS2 and zsh. *Script written (`installer/`), not yet built or tried on a real PC.*
- [ ] **M6**: kitty keyboard and graphics protocols
