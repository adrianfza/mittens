# mittens

A light, instant terminal for Windows. Kitty-style (hence the name), works with zsh, bash, fish,
Git Bash, PowerShell, cmd and WSL, and `pacman` works inside it through MSYS2.

**Status: Milestone 1 (GPU renderer)**: a working terminal drawn by the GPU.
One window, one shell, real VT emulation (nvim, htop and less work), 256 colors
and truecolor, scrollback, paste, zoom, DPI awareness, and every underline style
nvim uses (undercurl, double, dotted, dashed, colored).

## Build and run

You need Windows 10 (1809 or newer) or Windows 11, plus Rust.

1. Install Rust from https://rustup.rs. When the installer asks about the
   Visual Studio C++ build tools, let it install them.
   *Lighter option:* if you'd rather skip Visual Studio, run
   `rustup default stable-x86_64-pc-windows-gnu` after installing.
2. In this folder:

```sh
cargo run --release                 # starts with shell = "auto"
cargo run --release -- --shell zsh  # pick a shell
cargo build --release               # → target\release\mittens.exe
```

`target\release\mittens.exe` is a single file. Copy it anywhere and it runs.
Until the installer exists, `mittens` isn't on your PATH, so the examples below
that start with `mittens` mean `.\target\release\mittens.exe` (or
`cargo run --release -- <flags>`).

### Faster ConPTY (strongly recommended)

ConPTY is the Windows layer between a terminal and the shell. Windows has one
built in, but it's older and slower than the one Windows Terminal ships. Run
this once (it takes a few seconds):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\get-conpty.ps1
```

It downloads Microsoft's current ConPTY (`conpty.dll` + `OpenConsole.exe`) from
NuGet into `%LOCALAPPDATA%\mittens\conpty`. Every `mittens.exe` uses it from
there, wherever the exe is and however often you rebuild. Run the script again
to update. A copy of the two files next to `mittens.exe` takes priority, for a
portable setup.

### Getting zsh and pacman

zsh, bash and fish come from MSYS2 (https://www.msys2.org), which also provides
`pacman`. If MSYS2 is installed but zsh isn't, open the **MSYS2 UCRT64** shell
once and run:

```sh
pacman -Syu        # update (it may ask you to reopen the shell; then run it again)
pacman -S zsh
```

Then run `mittens --shell zsh`. You can use `pacman` straight from the terminal.

## Config

The first time it starts, mittens writes `%APPDATA%\mittens\config.toml` with every
option explained. You can set the shell, font, size, padding, cursor style,
colors and renderer there. If the file has a mistake, mittens still opens with
defaults and shows the error at the top of the window.

Your config file from an earlier version keeps working. New options use their
defaults until you add them.

## Cursor trail

Like kitty's `cursor_trail`: when the cursor jumps (pressing Enter, nvim moving
by a page, clicking another pane), a streak stretches from where it was to
where it is. The front of it arrives quickly and the back drags behind and
catches up. Text stays readable on top of it.

```toml
cursor_trail = 3                      # ms the cursor must have rested before a jump
                                      # gets a trail (so typing doesn't smear); 0 = off
cursor_trail_decay = [0.1, 0.4]       # seconds for the front and the back to catch up
cursor_trail_start_threshold = 2      # jumps shorter than this many cells get no trail
# cursor_trail_color = "#ff8800"      # the cursor color if left out
```

The trail follows the cursor shape (a thin streak for `beam`). It appears
instantly on a tab switch or resize without a streak, and works the same with
the GPU and GDI renderers.

## Icons, symbols and borders

nvim file trees, statuslines and prompts need three things, and mittens does
all of them without you installing anything:

- **Icons (Nerd Font).** mittens carries Symbols Nerd Font inside the exe
  (see `assets/fonts/LICENSE.md`), so file icons, git symbols and powerline
  glyphs show up with any font, Cascadia Mono included. Like kitty, an icon
  followed by a space gets two cells (the "icon, space, name" layout of
  nvim-tree); an icon with no space after it is shrunk to fit its cell.
- **Other symbols.** Characters your font doesn't have (checkmarks, emoji,
  Chinese, Japanese, Korean) come from Segoe UI Symbol, Segoe UI Emoji and the
  CJK fonts of Windows, found by reading each font's character map. To put
  your own font first, for example a patched Nerd Font, add
  `fallback_fonts = ["Cascadia Code NF"]` to the config. Emoji are drawn in one
  color for now; color emoji come with DirectWrite later.
- **Lines and blocks.** Box drawing (`─ │ ┌ ╔ ╭`), blocks (`▀ █ ░`), braille,
  sextants and the powerline arrows and half circles are drawn by mittens
  itself to fill the cell exactly. Window borders, tree guides and statusline
  arrows meet pixel for pixel, with no gaps between rows.

## Renderer

mittens draws with the GPU (Direct3D 11) by default and falls back to GDI on its
own if the GPU can't be used (some remote desktop sessions, very old drivers)
or takes longer than half a second to start. On laptops with two GPUs it uses
the one your screen is connected to, normally the integrated one: the gaming
GPU is usually powered off and can take a second to wake up.

```
mittens --renderer gpu    # force the GPU (shows why, if it can't)
mittens --renderer gdi    # the CPU renderer
```

## Measuring speed: `--bench`

`mittens --bench` shows timings in the title bar. Type a few keys and it reads like:

```
mittens · typing 7.9 ms (shell 6.1 + mittens 1.8) · window 41 ms · shell output 212 ms · gpu (AMD Radeon(TM) Graphics) · GPU ready 96 ms · ConPTY 1.22.x
```

- **typing**: from a keypress to mittens finishing the frame that shows the
  shell's answer (median of the last 32 keys). *shell* is the time the shell
  and ConPTY took to answer; *mittens* is reading that answer and drawing it.
  Add one or two screen refreshes for the display itself (that part is the
  same for every app).
- **window**: when the window appeared, counted from launch.
- **shell output**: when the shell's first output (usually the prompt) was on
  screen. Most of this is the shell starting up (bash/zsh config files).
- **ConPTY**: "built into Windows" means `scripts\get-conpty.ps1` hasn't been run.

If the title is cut off, make the window wider.

**If mittens doesn't open, or the window stays empty**, try
`mittens --renderer gdi`. If that works, set `renderer = "gdi"` in the config
and tell me your GPU. Compiled shaders are cached in `%LOCALAPPDATA%\mittens`;
deleting that folder is always safe.

## Splits and tabs

Split a window into panes like kitty's `splits` layout, and keep several
tabs. Every pane runs its own shell. The lines between panes are drawn with
box-drawing characters, so they line up with the text grid exactly. The line next
to the focused pane has the cursor's color, and text in the other panes is
dimmed a little (`inactive_pane_dim` in the config; 0 turns it off).

The tab bar shows up when there is more than one tab. `tab_bar = "always"` or
`"never"` in the config changes that. To switch it while mittens is running,
bind `toggle_tab_bar` to a key in `[keys]`.

With the mouse: click a pane to focus it, drag a line to resize, click a tab
to switch to it, middle-click a tab to close it. The mouse wheel scrolls the
pane under the pointer, focused or not.

## Shortcuts

All of them can be changed in the `[keys]` table of the config file, e.g.
`"ctrl+shift+t" = "new_tab"`; `"ctrl+shift+d" = "none"` turns one off.

| Keys | Action |
|---|---|
| Ctrl+Shift+D, Alt+Shift+= | Split right |
| Ctrl+Shift+E, Alt+Shift+- | Split down |
| Ctrl+Shift+Enter | Split across the pane's longer side |
| Ctrl+Shift+Arrows | Focus the pane in that direction |
| Ctrl+Shift+[ / ] | Previous / next pane |
| Ctrl+Shift+Alt+Arrows | Resize the pane |
| Ctrl+Shift+Z | Zoom the pane to fill the tab (again to undo) |
| Ctrl+Shift+W | Close the pane (the last pane closes the tab) |
| Ctrl+Shift+T | New tab |
| Ctrl+Shift+Q | Close the tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Alt+1 … Alt+9, Ctrl+Shift+1 … 9 | Go to tab 1 … 9 (9 = the last tab) |
| Ctrl+Shift+PageUp / PageDown | Move the tab left / right |
| Ctrl+Shift+V, Shift+Insert | Paste |
| Ctrl+= / Ctrl+- / Ctrl+0 | Bigger / smaller / reset font |
| Shift+PageUp / PageDown | Scroll back a page |
| Mouse wheel | Scroll back (in less/vim it sends arrow keys) |

Ctrl+V is deliberately **not** paste: Neovim needs it for visual block mode.
Alt+1…9 switch tabs; if a program of yours needs those keys, turn them off in `[keys]`.
Ctrl+Alt (AltGr on many keyboard layouts) is never used as a shortcut.

New panes and tabs start in the folder mittens was started from.

## Command line

```
mittens --shell <name|path>   zsh, bash, fish, gitbash, pwsh, powershell, cmd, wsl, auto
mittens --list-shells         show which shells were found
mittens --bench               show startup timings in the title bar
mittens --log                 record all shell input/output to %TEMP%\mittens.log (for debugging)
mittens --config <file>       use a different config file
mittens --renderer <name>     gpu, gdi or auto
mittens --replay <file>       show a file of raw terminal output instead of a shell (testing)
mittens --commands <list>     run commands at startup, e.g. split_right,split_down,new_tab
mittens --screenshot <f.bmp>  save a picture of the window when closing (with --exit-after <ms>)
```

## How it's built

```
src/
  main.rs      entry point
  cli.rs       command-line flags
  config.rs    config.toml loading and defaults
  shell.rs     finds installed shells, decides how to launch each one
  term.rs      terminal state (alacritty_terminal does the VT parsing)
  theme.rs     color palette and color resolution
  keys.rs      keyboard → escape sequences
  keymap.rs    shortcuts: which key runs which command (config [keys])
  layout.rs    the tree of split panes: sizes, focus movement, resizing
  chrome.rs    the lines between panes and the tab bar, drawn as text
  trail.rs     the cursor trail (the maths; the renderers draw it)
  cmap.rs      reads which characters a font has (TrueType cmap)
  boxdraw.rs   pixel-exact box drawing, blocks, braille, powerline
  win/
    app.rs     window, message loop, input, startup order
    pty.rs     ConPTY (via portable-pty): runs the shell
    fonts.rs   picks and measures the font, finds fallback fonts (shared by both renderers)
    glyph.rs   draws one character: box drawing, text or fallback icon (shared)
    render.rs  chooses GPU or GDI, recovers if the GPU is reset; the Scene of panes to draw
    tabs.rs    tabs and the panes in them
    gpu.rs     Direct3D 11 renderer: glyph atlas, the whole screen in one draw call
    gdi.rs     GDI fallback renderer
```

Why it's fast:
- The shell is launched before the window is created, so they start up in parallel.
- The window appears right away. The GPU starts on a helper thread meanwhile
  and draws the first frame, usually before the shell has printed its prompt.
- zsh and bash are started directly, without going through `msys2_shell.cmd`, so
  there's no extra cmd.exe step.
- Direct3D is loaded on demand on that helper thread, on the GPU that's
  already awake, and compiled shaders are cached.
- Each glyph is drawn once into a texture on the GPU and reused. A frame is one
  draw call no matter how much text is on screen, so nvim scrolling and redraws
  cost almost nothing on the CPU.
- A frame that answers a keypress is drawn the moment the shell's answer
  arrives and handed to Windows without waiting for the screen's refresh, so
  it makes the very next refresh. Floods of output (`cat huge.log`) are drawn
  at most about 60 times a second instead of thousands, which saves battery.
- The release build uses LTO, `panic = "abort"`, a statically linked CRT and a
  stripped binary.

`cargo test` runs the platform-independent tests (config, colors, keys, shortcuts,
split layout, dividers and tab bar, cursor trail, box drawing, shell detection,
terminal parsing, and known screens like a shell session or an nvim-like screen
compared with golden files) on any OS. `tests/README.md` explains the rest of
the tests: screenshot tests under Wine and a smoke test to run on a real Windows PC.

## Roadmap

- [x] **M0**: window + ConPTY + shell, VT emulation, colors, scrollback, paste, zoom
- [x] **M1**: Direct3D 11 renderer (GPU glyph atlas, one draw call per frame, undercurl)
- [x] **M1.5a**: font fallback (Nerd Font icons built in, symbols, CJK), pixel-exact box drawing and powerline
- [ ] **M1.5b**: DirectWrite color emoji
- [x] **M3**: splits and tabs (kitty-style `splits` layout), shortcuts you can change
- [x] **M2a**: cursor trail (kitty's smear)
- [ ] **M2b**: mouse selection + copy, mouse reporting for nvim, OSC 52, links, smooth scrolling
- [ ] **M4**: frameless window, themes, live config reload, shell profiles
- [ ] **M5**: installer (Inno Setup) with a shell picker that sets up MSYS2 and zsh
- [ ] **M6**: kitty keyboard and graphics protocols
