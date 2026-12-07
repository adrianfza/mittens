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

## Shortcuts

| Keys | Action |
|---|---|
| Ctrl+Shift+V, Shift+Insert | Paste |
| Ctrl+= / Ctrl+- / Ctrl+0 | Bigger / smaller / reset font |
| Shift+PageUp / PageDown | Scroll back a page |
| Mouse wheel | Scroll back (in less/vim it sends arrow keys) |

Ctrl+V is deliberately **not** paste: Neovim needs it for visual block mode.

## Command line

```
mittens --shell <name|path>   zsh, bash, fish, gitbash, pwsh, powershell, cmd, wsl, auto
mittens --list-shells         show which shells were found
mittens --bench               show startup timings in the title bar
mittens --log                 record all shell input/output to %TEMP%\mittens.log (for debugging)
mittens --config <file>       use a different config file
mittens --renderer <name>     gpu, gdi or auto
mittens --replay <file>       show a file of raw terminal output instead of a shell (testing)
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
  win/
    app.rs     window, message loop, input, startup order
    pty.rs     ConPTY (via portable-pty): runs the shell
    fonts.rs   picks and measures the font (shared by both renderers)
    render.rs  chooses GPU or GDI, recovers if the GPU is reset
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

`cargo test` runs the platform-independent tests (config, colors, keys, shell
detection, terminal parsing) on any OS.

## Roadmap

- [x] **M0**: window + ConPTY + shell, VT emulation, colors, scrollback, paste, zoom
- [x] **M1**: Direct3D 11 renderer (GPU glyph atlas, one draw call per frame, undercurl)
- [ ] **M1.5**: DirectWrite glyphs (color emoji, font fallback for Nerd Font icons and CJK)
- [ ] **M2**: cursor trail (kitty's smear), smooth scrolling, mouse selection + copy, mouse reporting
- [ ] **M3**: splits and tabs, kitty-style layouts
- [ ] **M4**: frameless window, themes, live config reload, shell profiles
- [ ] **M5**: installer (Inno Setup) with a shell picker that sets up MSYS2 and zsh
- [ ] **M6**: kitty keyboard and graphics protocols
