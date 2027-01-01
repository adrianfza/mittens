# Testing

Four kinds of test, from fast to slow. `cargo test` runs the first three on any
OS; the Wine one needs Linux with Wine.

| Kind | Where | What it catches |
|---|---|---|
| Unit tests | `#[cfg(test)]` in `src/**` | Logic: config parsing and errors, shortcuts, layout, sessions, selections, mouse reports, the title bar timing, the menu, shell launch specs |
| Golden screens | `tests/screen.rs`, `tests/golden/` | The terminal emulation: a recorded shell session or nvim-like screen is fed in and the resulting text/colors are compared with a file |
| Integration | `tests/keymap_config.rs`, `tests/layout.rs`, `tests/docs.rs`, `tests/installer.rs`, `tests/workflows.rs`, `tests/kitty_keyboard.rs`, `tests/unicode_marks.rs`, `tests/assets.rs` | The pieces working together, that these docs mention every setting and command, that the installer script agrees with the program (it can't be built here, so this is all that is checked off Windows), that the release workflow keeps its safety rules, the kitty keyboard protocol as a program uses it, how accents and emoji sequences are stored, and that the icon files are the right size |
| Screenshots under Wine | `tests/wine/` | What the window looks like and does: both renderers, tabs, splits, mouse, selection, typography, the cursor trail, the title bar |

Run them:

```sh
cargo test                          # the first three kinds
cargo clippy --all-targets          # lints (CI uses -D warnings on the Windows build)
cargo fmt --all --check             # formatting

tests/wine/run.sh                   # all the screenshot scenarios
tests/wine/run.sh titlebar          # only scenarios with "titlebar" in the name
UPDATE=1 tests/wine/run.sh select   # accept the current pictures as the new references
```

## Golden files

`UPDATE_GOLDEN=1 cargo test` rewrites the golden files; look at `git diff` to
see that the change is the one you meant.

## Screenshot scenarios

`tests/wine/run.sh` starts the Windows exe under Wine, in a virtual X screen,
with known terminal output (`--replay tests/fixtures/*.ans`) and
`--config tests/wine/config.toml`, so your own config can't change a picture. It
uses `xdotool` for real mouse and keys, `import` for screenshots and
`compare.py` to compare with `tests/wine/reference/*.png`. Each scenario runs
for the GDI renderer and the GPU renderer.

Helpers in `tests/wine/lib.sh`: `shot`, `shot_screen` (the whole screen, for
pop-up menus), `key`, `click`, `drag`, `check` (compare with the reference),
`same` (two pictures of this run must match) and `has_line` (a file must have
a line like this). A scenario is a few lines in `run.sh`. Use `CONFIG=<file>`
in front of `scenario` to use another config.

Scenarios now: `session`, `nvim`, `icons`, `colors`, `unicode`, `splits`,
`session-file` (`--session` must give the same window as the same `--commands`),
`layout` (`save_layout` writes `layout.txt`; opening it with `--session` or
`startup_session` must give the same window),
`tabs`, `keys`, `mouse`, `typography`, `select`, `titlebar`, `titlebar-menu`,
`titlebar-toggle` (Ctrl+Shift+B between the Windows bar and the hidden one),
`titlebar-slide` (the bar slides in and out over several frames; films the window,
so it needs `ffmpeg` and is skipped without it), `titlebar-maximize` (the maximize
button answers `HTMAXBUTTON` and its click becomes `SC_MAXIMIZE`; read from Wine's
message trace), `search` (Ctrl+Shift+F, typing, next match, no match, closing) and `search-pane` (moving to another pane closes the box),
`hints` (Ctrl+Shift+H: every label shows, a picked one is copied or typed and nothing else reaches the program,
which is read from the `--log` file; Escape and a click leave the screen as it was), `padding`
(a program that paints every cell: the margin must match), `padding-split`,
`statusline` (a real Neovim screen with a tree, a tab line and a status line, in a window a few
pixels larger than the text: the colored blocks must not stretch into the margin), `trail`,
`link-hover` (Ctrl held on a web address underlines it; moving off or letting go takes the line
away; only the strip of that row is compared, with `shot_band`),
`search-title` (the search box slides down under the title bar and back) and `git-branch`
(a replayed `OSC 9;9` points at a folder with a `.git/HEAD`: the branch must show in the
title bar and on the tab, a detached head shows a short hash, and `git_branch = false`
shows nothing; it looks at the top 72 pixels only, with `shot_top`, so the small label
can't hide in the tolerance of a whole-window comparison), and
`underlines` (the top lines of `colors.ans`: single, double, curly, dotted and dashed underlines
and a red one from `SGR 58`, in both renderers; only the top 72 pixels, because thin lines
are a tiny share of a whole window), `import-theme` (`--import-theme` writes the theme next to the config, refuses to replace one,
and writes nothing for a file with no colors; no window, like `init-config`) and `git-prompt`
(the prompt line bash prints with the branch icons: the octocat head, the branch glyph and the
powerline branch must all be drawn, in both renderers) and `color-emoji` (Wine has no color
emoji font, so a tiny one made for the test is added; its colors must be on screen in both
renderers, a plain `✔` must keep the text's color, and `color_emoji = false` must leave no
color). `profile-theme` opens a tab of a profile with a light `theme`: that tab must be light
and the first one dark. `dropdown` (`--dropdown`) checks that the window is at the top across
the screen, that its key hides it and brings it back the same, and that `--hidden` starts out
of sight; `tests/wine/hotkey.c` presses the key for a hidden window, which xdotool can't.
`dropdown-off` checks that with `dropdown = false` the same flag gives a normal window.
`context-menu` opens the terminal's right-click menu, takes the title bar away from it
(nothing may slide in at the top) and brings it back, and `settings-window` opens the
Settings window, applies one change, checks that only that line was written, and closes it
with Escape.

`tests/prompt.rs` is the other half of the prompt icons: it runs the real `bash` (Linux
and macOS only) with the environment mittens hands over, in a folder with a made-up
`.git/HEAD`, and checks what the prompt prints, including an interactive shell.

`tests/exe_icon.rs` needs Windows (or Wine) too: it asks the shell for the icons of the built
`mittens.exe` and checks that there is exactly one and that it can be read at both sizes. Under
Wine: `cargo test --target x86_64-pc-windows-gnu --test exe_icon --no-run`, then run the
`exe_icon-<hash>.exe` it names with `wine64`. The Windows build of the CI runs it.

`src/win/procdir.rs` has tests of its own that need Windows (or Wine): they read the folder of
the test program and of a child `cmd`. With the Windows target and Wine installed:
`cargo test --target x86_64-pc-windows-gnu --no-run`, then run the `mittens-<hash>.exe` that
contains `win::` with `wine64 <exe> procdir`.

The references were made with Wine's fonts, so they only match on a similar
setup. They catch accidental changes when you rebuild, not differences between
Wine and real Windows. Wine has no window manager, so things that depend on one
(snapping, maximizing the X window) are not covered; the Win32 messages are.

Things to know when scripting the suite:

- Never put the program's exe name in a shell command line of a script that
  kills processes by name; keep it inside the script files.
- Before a run, stop old Wine processes by exact name (`pkill -x wineserver`,
  ...), never `pkill -f wine`.
- Start Xvfb first if the first scenario can't find a window.

## On a real Windows PC

`tests/windows/` has a smoke test to run by hand on Windows. See
`tests/README.md`.

The drop-down window on a real PC: Win+` from another program, a second screen
(it opens where the pointer is, and at the right size when the two have different
scaling), a screen placed above the other, sleep and resume, and whether the slide
is smooth.

Two things only a real PC shows about scrolling: that a touchpad really sends
movements smaller than a notch (Wine and the tests can only send whole ones), and
that the text follows the fingers without tearing or lag.

## Line endings

The files in `tests/fixtures/` are raw terminal output, and their lines end in
CR LF on purpose. Git must not change them. On Windows, `core.autocrlf` used
to remove every CR when the files were committed, and the screen tests then
failed on GitHub while they passed on the PC. `.gitattributes` fixes that
(`tests/fixtures/** -text`, and LF for every other text file on every system),
and `tests/common/mod.rs` stops with an explanation if a fixture has lost its
CRs anyway.

## CI

`.github/workflows/ci.yml` runs on every pull request: **Format and tests**
(Ubuntu: `scripts/check-tracked.sh`, `cargo fmt --all --check`, `cargo test --locked`)
and **Windows build**
(clippy with `-D warnings`, tests, a release build, and the exe as an artifact).
Both must pass, and so must **Dependencies** (below), before a pull request can be merged ([Workflow](workflow.md)).
They use a pinned Rust version (`RUST_VERSION` in the file), so a new lint in a
new compiler cannot break `main` by itself.

Two more jobs: **Dependencies** (required too) runs `cargo deny` with `deny.toml`, which fails
if a network or telemetry crate (`reqwest`, `hyper`, `openssl`, `sentry`...) or
a crate with a known security advisory enters the dependency tree; it is how
the privacy rule is enforced. **Newest Rust** (not required) runs every Monday and by hand, on
`stable` and `beta`, and is allowed to fail: it shows new lints before they
reach the pinned version. When it does, fix them and raise `RUST_VERSION`.
