# Architecture review, December 2026

A critique of mittens written by another AI model made five claims. This page
checks each one against the code (alacritty_terminal 0.26.0, vte 0.15.0 and the
vendored portable-pty), says what is true, and lists what is worth doing, in
order. Nothing here was measured on a real Windows PC: the speed numbers from
`mittens --bench` still have to be taken there.

## The claims, checked

| Claim | Verdict | What the code really does |
|---|---|---|
| One codepoint per cell is drawn, no text shaping | **True, with two details wrong** | GDI draws one cell at a time. `cmap.rs` only answers "which font has this character" for fallback; it is not the drawing path. Combining accents are drawn: the base letter and its marks go to GDI together and are stacked, without OpenType mark positioning. What is missing is real shaping: joined emoji (ZWJ), flags and skin tones do not become one glyph, emoji are single-color, and there are no ligatures. |
| alacritty_terminal is a ceiling | **Half true** | No kitty graphics and no sixel: true. Kitty keyboard protocol: the library has it (mode stack, off by default); mittens does not turn it on and `keys.rs` does not write the CSI-u form, so the missing piece is in mittens. "Slow byte parser": outdated, vte 0.15 skips plain text with a SIMD search (`memchr`) and validates UTF-8 in bulk; only escape sequences go through the state machine. |
| portable-pty hides ConPTY; load a bundled `conpty.dll` first | **False, already done** | The vendored copy (`vendor/portable-pty/src/win/psuedocon.rs`) already looks for `conpty.dll` + `OpenConsole.exe` next to the exe and in `%LOCALAPPDATA%\mittens\conpty` (full paths only), and falls back to the one in kernel32. It creates the console with flags `0`, like Alacritty. `scripts/get-conpty.ps1` and the installer task fetch Microsoft's build. |
| The tab bar and dividers are tied to the text grid | **Was true, now mostly fixed** | Batch 6 draws dividers and the title bar as pixel rectangles (`Scene.fills`). Only the tab bar is still a hidden text terminal. |
| A frameless window is hard (NCCALCSIZE, NCHITTEST, DPI, Snap Layouts) | **Handled, Snap Layouts untried on Windows 11** | `WM_NCCALCSIZE`, `WM_NCHITTEST` (resize edges, caption) and `WM_DPICHANGED` are done in `win/app/proc.rs` and `win/app/titlebar.rs`. Snap Layouts (`HTMAXBUTTON` over the maximize button) is written; the flyout itself still has to be tried on a real Windows 11 PC. |

## What the critique's "recommended path" is worth

- **Direct ConPTY module.** Not a speed gain, because the sideloading is done.
  It would remove a vendored crate that also carries Unix and serial code
  mittens never uses. A cleanup; do it when nothing else is pending.
- **DirectWrite shaping.** Worth it in two steps (below). It adds startup work, so
  the GDI path stays and shaping is measured before it becomes the default.
- **A 2D quad pass.** Exists now. Moving the tab bar onto it is optional.

## What to do, in order

Sizes: S = a day or less, M = a few days, L = a week or more.

1. **Comment cleanup (S).** Own code has 1,716 comment lines for 14,983 code lines
   (11%), but a few small files are mostly comments (`config/shell.rs`,
   `config/shortcuts.rs`, `lib.rs`, `config/group.rs`). Remove the comments that
   say what the next line does; keep one-line `///` on public items and
   `// SAFETY:` on `unsafe` blocks unless you want those gone too. The
   `///` on settings fields are plain attributes of the `settings!` macro, not
   data, so removing them is safe.
2. **See what accents and emoji sequences really do (S). Done.** The fixture
   `unicode_marks.ans`, the tests in `tests/unicode_marks.rs` and the pictures
   `marks-gdi` and `marks-gpu` show it: marks stack on their letter, flags,
   skin tones and joined emoji are not merged (the same cell widths as
   Alacritty). Merging them would make the screen disagree with how shells count
   cells, so it waits for shaping (step 5). One finding: under Wine the default
   line height cut accents on capitals and the comma below `ș` `ț`; `line_height`
   fixes it, and real Windows fonts still have to be looked at.
   See [Accents, flags and emoji](unicode.md).
3. **Kitty keyboard protocol (M). Done, off by default.** The setting
   `kitty_keyboard` turns on the protocol in the terminal model, and
   `kitty_keys.rs` encodes all five enhancements. What is still open is how
   ConPTY treats `CSI u` coming in for programs running through it (WSL, MSYS2):
   published tests disagree, and it needs one try on a real PC. See
   [The kitty keyboard protocol](kitty-keyboard.md).
4. **Snap Layouts (S to M). Done, to be tried on Windows 11.** `HTMAXBUTTON` is
   returned over the maximize button; the price was that hover and press on that
   button then arrive as non-client messages, which `win/app/titlebar.rs` and
   `win/app/proc.rs` now handle. Wine checks the messages
   (`titlebar-maximize`), not the flyout. See [The title bar](title-bar.md).
5. **Color emoji (M, roadmap M1.5b). Done** with the font's own color layers,
   without DirectWrite. Still open: **opt-in ligatures and joined emoji by
   shaping runs of cells (L).** Measure startup and frame time before and after.
6. **Kitty graphics (L),** then sixel. mittens owns the read loop in
   `session.rs`, so the APC/DCS sequences can be taken out of the stream before
   alacritty_terminal sees them. Images need textured quads and have to scroll
   with the text. Only after 2 to 4.
7. **Direct ConPTY module (S to M),** as cleanup.
8. **Tab bar as pixels (M),** optional.

## Making the project more professional

- **CI toolchain.** The Windows job runs the newest stable clippy, so a new lint
  can break `main` with no code change (it did, `chunks_exact_to_as_chunks`).
  Pin the toolchain in `rust-toolchain.toml` and add a separate scheduled job on
  the newest stable that is allowed to fail, to see lints coming.
- **Enforce the privacy rule.** `cargo deny` with a ban list (`reqwest`,
  `hyper`, `ureq`, `curl`, `openssl`...) turns "no network code, ever" from a
  sentence in `AGENTS.md` into a failing check.
- **Numbers.** Take a baseline with `mittens --bench` on the HP Victus and keep it
  in `docs/performance.md`; every speed claim should point at a number.
- **Smaller files.** `win/app.rs` was 2,307 lines and `win/gpu.rs` 1,128; both are
  now split by responsibility (see [Architecture](architecture.md)). The largest file
  left is `boxdraw.rs` at 762 lines, and it is one table of shapes.
- **Releases. Done.** A tag builds the installer and a zip on a Windows runner and
  leaves a draft GitHub release ([Releasing](releasing.md)); it has not run yet, and
  signing comes after the installer has been tried on a real PC.
- **Issues.** Each numbered item above is one issue with a milestone, from the
  existing templates, one branch and one pull request each.

## Working with Codex and Claude on the same project

Both read `AGENTS.md`, so the rules are the same for both: a branch per issue,
the four checks before finishing, nothing from `tests/fixtures` changed, and
`%TEMP%\mittens.log` never pasted into a prompt (it records keystrokes,
including passwords). Useful repositories to connect as references: Microsoft's
Windows Terminal (ConPTY and its renderer), Alacritty (keyboard encoding),
kitty (the graphics protocol text) and WezTerm (ConPTY sideloading, DirectWrite).

No scripting language inside mittens: a runtime costs startup time and lets a
config run arbitrary code. TOML, profiles, commands and live reload cover the
need; if something more is wanted later, an opt-in local control channel is the
safer shape.
