# Tests

Four layers, from quick to thorough. All of them are in this folder except
the unit tests, which sit next to the code they test (`src/*.rs`, at the bottom).

| What | Run | Needs |
|---|---|---|
| Unit + integration tests | `cargo test` | any OS, runs in about a second |
| Screenshot tests under Wine | `tests/wine/run.sh` | Linux with Wine, Xvfb, xdotool, ImageMagick, Pillow |
| Smoke test on real Windows | `powershell -File tests\windows\smoke.ps1` | Windows, the Rust toolchain |

## `cargo test`

Everything that doesn't need a window is a library (`src/lib.rs`), so it is tested
on any OS:

- `tests/screen.rs` feeds known terminal output (`tests/fixtures/*.ans`) into the terminal
  and compares what's on the screen with `tests/golden/*.txt`: a shell session, an
  nvim-like screen with icons, wide characters, scrolling regions, colors and
  underline styles; plus answers to queries, titles, synchronized updates, reflow
  on resize and scrollback.
- `tests/layout.rs` does random splits, closes, resizes and divider drags and checks that
  the panes and divider lines always cover the window exactly, with no pane too small.
- `tests/keymap_config.rs` checks the default shortcuts, that programs keep the keys they need
  (Ctrl+C, Alt+B ...), rebinding from the config, and that the config template loads.
- `src/trail.rs` has its own tests at the bottom: when a trail starts, which corners
  move fastest, that it always ends on the cursor, and how the shape is filled in pixels.
- `common/mod.rs` holds the helpers (`Screen`, `fixture`, `golden`).

**Adding a screen test:** put the raw output in `tests/fixtures/name.ans` (an
escape sequence is a real ESC byte, see the Python snippets in git history or use
`printf`), add a test that feeds it, and run

```
UPDATE_GOLDEN=1 cargo test
```

to create `tests/golden/*.txt`. *Read the golden file before you keep it*: it
is only as right as you check it is.

## Screenshot tests under Wine (`tests/wine/`)

These start the real `mittens.exe` under Wine on a virtual screen with known
output, press keys and click with `xdotool`, take screenshots and compare them
with `tests/wine/reference/*.png`. They catch drawing changes by accident
(a refactor that moves things by a pixel, icons that vanish, dividers in the wrong
place), for both renderers.

```
rustup target add x86_64-pc-windows-gnu      # once; also needs mingw-w64
cargo build --target x86_64-pc-windows-gnu
tests/wine/run.sh                  # all scenarios
tests/wine/run.sh splits           # only the ones with "splits" in the name
UPDATE=1 tests/wine/run.sh         # accept the current look as the new reference
```

There is also a `trail` scenario: it clicks the other pane so the cursor jumps, takes
pictures right away (a trail must show) and later (it must be gone). All the other
scenarios run with `tests/wine/config.toml`, which turns the trail off so no
picture is caught mid-smear, and a config of yours never changes the pictures.

Pictures land in `target/wine-shots/`; when one differs, `NAME.diff.png` shows where.
Set `MITTENS_EXE` to test another build. The reference images were made with
Wine's fonts, so for example Chinese characters show as empty boxes in them: Wine
here has no font for them. On real Windows they draw. Differences from real
Windows are what the next test is for.

## Smoke test on real Windows (`tests/windows/smoke.ps1`)

Runs `cargo test`, builds the release exe, and starts it on the same known
screens with both renderers (plus your real shell), saving a picture of each
window with the `--screenshot` option. It zips them to `target\smoke.zip`.
That is the way to see on a real PC what Wine can only guess at.

## Handy options for testing

```
mittens --replay file.ans              show a file instead of starting a shell
mittens --commands split_right,new_tab run commands at startup
mittens --screenshot out.bmp --exit-after 3000
```
