# Architecture

mittens is one Rust crate with two halves: a **library** that knows nothing
about Windows, and the **window**, which is Windows only.

```
src/
  lib.rs        the library: everything that can run (and be tested) on any OS
  main.rs       the program: under #[cfg(windows)], re-imports the library and starts win::app

  -- the library: the "backend" ------------------------------------------------
  config/       settings, one file per group (see below); also themes.rs (the
                bundled color themes), profiles.rs ([[profiles]]), reload.rs (what a
                changed file changes) and edit.rs (saving one key into the file)
  keymap.rs     shortcuts: the Command enum, key combinations, the default bindings
  keys.rs       keyboard events -> the bytes a terminal program expects
  kitty_keys.rs the kitty keyboard protocol: the same events as `CSI … u` codes
  session.rs    tabs, panes, focus, zoom, split plans, resizing; no window in it
  layout.rs     the tree of split panes: sizes, focus movement, resizing
  term.rs       terminal state (alacritty_terminal does the VT parsing)
  select.rs     selections: word, line, block, text, links
  search.rs     searching the grid: the matches, the one you are on, the colors of a mark
  mouse.rs      click counting and mouse reports for programs
  shell.rs      finds installed shells, decides how to launch each one
  git.rs        the branch of a folder, read from .git/HEAD (never starts git)
  cwd.rs        the folder a shell reports (OSC 7, OSC 9;9), and path conversions
  theme.rs      the color palette and color resolution
  trail.rs      the cursor trail: the maths (the renderers draw rectangles)
  chrome.rs     the lines between panes and the tab bar, drawn as text
  titlebar.rs   when the hidden title bar shows, how far it has slid, and how it looks
  menu.rs       the entries of the right-click menus, and what each one saves
  options.rs    the Settings window: pages, fields, what each one writes (layout.rs: where)
  dialog.rs     a Windows dialog template built in memory
  boxdraw.rs    pixel-exact box drawing, blocks, braille, powerline
  cmap.rs       reads which characters a font has (TrueType cmap)
  cli.rs        command-line flags

  -- the window: Windows only --------------------------------------------------
  win/app.rs            the state of the window (`App`) and small helpers
  win/app/startup.rs    arguments, config, window creation, renderer, the message loop
  win/app/proc.rs       the window procedure: every Windows message arrives here
  win/app/input.rs      keys, the commands they run, paste
  win/app/output.rs     what a shell's output, exit or bell does to the window
  win/app/tabs.rs       creating, splitting, focusing and closing tabs and panes
  win/app/paint.rs      one frame: layers, the `Scene`, the GPU hand-over
  win/app/find.rs       the search box: opening, typing, keeping the matches up to date
  win/app/place.rs      refreshing each pane's folder and git branch after output
  win/app/system.rs     window size and title, clipboard, screenshot
  win/app/pointer.rs    the mouse: selection, reports, divider drags, right click, wheel
  win/app/titlebar.rs   the frameless window, the bar, the pop-up menus
  win/app/settings.rs   the Settings window
  win/app/opacity.rs    whole-window transparency
  win/app/pacer.rs      a thread that ticks once per display frame while the bar slides
  win/app/reload.rs     live config reload: look at the file, apply what changed
  win/tabs.rs           aliases that fix `session` to the real ConPTY type
  win/pty.rs            ConPTY (via portable-pty): runs the shell
  win/procdir.rs        reads the current folder of a running shell from its process
  win/fonts.rs          picks and measures the font, finds fallbacks (both renderers)
  win/glyph.rs          draws one character: box drawing, text, fallback icon (both)
  win/render.rs         chooses GPU or GDI, recovers from a lost GPU; the Scene to draw
  win/gpu.rs            Direct3D 11 renderer: the screen in one draw call
  win/gpu/device.rs     creates the device, picks the adapter, compiles and caches shaders
  win/gpu/atlas.rs      the glyph atlas: each character drawn once, kept in one texture
  win/gdi.rs            GDI fallback renderer

  -- around the code -----------------------------------------------------------
  installer/    mittens.iss, the Inno Setup script (see docs/installer.md)
  scripts/      get-conpty.ps1, build-installer.ps1, github-setup.sh
  tests/        see docs/testing.md; tests/wine/ takes real screenshots under Wine
  docs/         this manual
```

## Why the split

You asked for the backend to be separate from the UI ("like a TUI": the
interface is only a skin on something that works without it). Everything that
decides *what happens* is in the library and has unit tests that run anywhere
(`cargo test` on Linux works): which pane gets focus, what a double click
selects, which line of the config a menu entry writes, when the title bar shows.
The window code only turns Windows messages into calls on those, and results
into pixels.

`src/session.rs` is the clearest example. A `Session<C>` is the tabs and panes
and the rules for them (focus, closing, zoom, resizing, splitting). It is
generic over the child process: the window uses `Session<Pty>` (the aliases in
`win/tabs.rs`), the tests use a fake child that records what is written to it.
Closing the last pane of the last tab, moving a tab, `Alt+9` meaning "the last
tab" are all tested without a window or a shell.

## Why the config is not a program

kitty has Python, WezTerm and nvim have Lua. mittens has TOML, and it is a
decision, not a missing feature:

- **Speed.** A scripting language has to start before the first frame. mittens
  starts the shell before the window exists; a config that is data costs
  microseconds to read, a program costs a runtime.
- **Privacy and safety.** A config file you downloaded, or a theme a friend
  sent, can't run code. A scripting config can read your files and use the
  network with your rights.
- **Predictability.** Data can be checked: a typo is reported with its line,
  `config::parse` is tested, and a menu or the Settings window can edit one line
  of the file without understanding a program.

What scripting is for (do something when X happens, build a layout) is covered
by profiles, `--commands`, shortcuts, and live reload. If more is ever needed it
will be a small local control channel, not a language inside the config, and it
will be off until you turn it on.

## Settings and shortcuts are different classes

`config/` has one file per group of settings (`shell`, `font`, `typography`,
`window`, `cursor`, `mouse`, `terminal`, `render`, `colors`) and one for
shortcuts, plus `template.rs` (the commented file written on first start) and
`edit.rs` (change one line of a user's file). Each group is read on its own, so
an error message names the line of the file, and each group knows its own
limits (`validate`). Nothing outside `config/` knows about TOML.
`keymap.rs` is the shortcuts class: commands, key combinations and defaults.
Adding a setting is a one-line change in its group (see
[Configuration](configuration.md#for-developers)).

## Data flow

1. **Input.** `wndproc` (win/app/proc.rs) receives a Windows message. Keys go through
   `keymap` (a command?) and `keys` (else bytes for the shell). The mouse goes to
   `win/app/pointer.rs`, which uses `mouse`, `select` and `session`.
2. **Output.** A reader thread per pane reads the ConPTY output and posts a
   message. The window feeds the bytes to that pane's `Terminal` (`term.rs`).
3. **Drawing.** The window builds a `Scene` (a list of panes, each with its
   terminal, its pixel origin, dimming; plus overlays and the trail), and the
   renderer draws it: GPU or GDI, same result. The tab bar, the lines between
   panes and the hover title bar are small hidden terminals built from text
   (`chrome.rs`, `titlebar.rs`), so they use the same fonts and need no extra
   drawing code.

## Rules the code follows

- A module in the library must not use `windows-sys`. (`cargo test` on Linux
  would not build otherwise.)
- Logic gets a test in the library; the window calls it.
- Nested Windows messages: `with_app` hands out the `App` only once. A
  function that makes Windows send messages synchronously (`ShowWindow`,
  `SetWindowPos`, a menu's message loop) must not run inside `with_app`; it
  posts a message to itself instead (`WM_APP_FRAME`, `WM_SYSCOMMAND`), or runs
  outside the borrow (`titlebar::pop_up`).
- Anything the user can see changing is covered by a screenshot scenario
  ([Testing](testing.md)).
