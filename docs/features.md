# What mittens has, and what it does not

A check of mittens against the things a good terminal is expected to have (the list
comes from kitty, WezTerm, Windows Terminal and Alacritty). Every row says what
is there, where the code is, and what is missing. "Done" means written and tested
here; whatever has to be seen on a real Windows PC is listed in
[Testing](testing.md#on-a-real-windows-pc). The order of the work below is in
[Next](#next).

| # | Feature | Status | What there is | What is missing |
|---|---|---|---|---|
| 1 | Low input latency | Partly | One draw call per frame; output that answers a key press is painted at once and other output at most once per frame (`src/win/app/paint.rs`); and `mittens --bench`, which shows the time from key press to the screen (`key_us`) in the title bar | Numbers. Nobody has measured it with Typometer on a real PC, so there is no baseline to keep and no page of results |
| 2 | Unicode correctness | Partly | Accents (single or combining), wide Chinese, Japanese and Korean characters, emoji in one cell pair, tested by `tests/fixtures/unicode_marks.ans`; see [Unicode](unicode.md) | Flags, skin tones, joined emoji and scripts that reshape (Thai, Devanagari) need text shaping: DirectWrite (roadmap M1.5b) |
| 3 | Kitty graphics protocol | Missing | Only the kitty *keyboard* protocol ([Kitty keyboard](kitty-keyboard.md)) | Images. See [Graphics](#graphics) below |
| 4 | Kittens-style plugins | Missing, on purpose | | A plugin system means a scripting language or a runtime, and [AGENTS.md](../AGENTS.md) rules that out (speed and privacy come first). The useful kittens are built in instead: hints (#5), search (done) and, later, a unicode picker |
| 5 | Hints mode (labels on URLs, paths, hashes, IPs) | Missing | Ctrl+click opens the `http`, `https` or `ftp` link under the pointer (`src/select.rs`, `find_url`) | The keyboard mode. See [Hints](#hints) below |
| 6 | Plain-text config with live reload | Done | `config.toml`, themes as files, the file is read again when it is saved (`src/config/reload.rs`); [Configuration](configuration.md) | |
| 7 | Startup session file | Done, layout only | `mittens --session <file>`: one command per line, see [Getting started](getting-started.md#your-usual-layout-a-session-file) (`cli::session_commands`) | Starting a program in a pane from the file: use a profile and `new_tab_profile_N`. Saving the current layout (#19) |
| 8 | Fast startup, under about 100 ms | Partly | The window opens first and Direct3D is set up on a second thread; the title bar shows the timings with `--bench` (`first_frame_ms`) | Measured numbers on a real PC, and a check that they stay under 100 ms |
| 9 | Quake-style drop-down on a global hotkey | Missing | | See [Drop-down](#drop-down) below |
| 10 | Per-monitor DPI | Done | `PER_MONITOR_AWARE_V2`, `WM_DPICHANGED` resizes the window and the fonts (`src/win/app/startup.rs`, `proc.rs`) | Not tried between two monitors of different scale |
| 11 | Mica or acrylic, and true borderless | Partly | Borderless: the hidden title bar replaces the frame (`WM_NCCALCSIZE`, [Title bar](title-bar.md)) and the frame follows the dark mode | Mica and acrylic (`DWMWA_SYSTEMBACKDROP_TYPE`) need a window that is not opaque, so a transparent swap chain in the GPU renderer and a layered window in the GDI one. There is no opacity setting yet |
| 12 | Single portable exe, winget package | Partly | `cargo build --release` gives one `mittens.exe` that runs on its own (the faster ConPTY is optional); the installer and the release by tag are written ([Installer](installer.md), [Releasing](releasing.md)) | A winget manifest: it needs a published release with its URL and hash. A portable mode (config next to the exe) |
| 13 | IME for Chinese, Japanese and Korean | Partly | Finished text arrives like typing (`WM_CHAR`). Since batch 16 the text being composed and the candidate list open at the cursor (`src/ime.rs`, `src/win/app/ime.rs`) | Not tried with a real IME: Wine has none. There is no preview of the composed text inside the terminal. See [IME](#ime) below |
| 14 | Windows paths in hints (`C:\...`, `\\server\...`) | Missing | | It comes with hints (#5). See [Hints](#hints) |
| 15 | Accessibility (UI Automation) | Missing | The window has a title, and the program's text is not exposed | A UI Automation text provider so a screen reader can read the screen. Large (L). Windows Terminal has one and it took them a long time; it needs a real screen reader (Narrator, NVDA) to test |
| 16 | Sixel | Missing | | After kitty graphics: they share the part that puts an image on the grid (see [Graphics](#graphics)) |
| 17 | Synchronized output (DEC 2026) | Done | `src/term.rs`: a program's update is held back until it ends, or after a deadline | |
| 18 | Curly and colored underlines | Done | Curly, double, dotted, dashed, in the color of SGR 58, in both renderers; the shapes come from `src/underline.rs`, so the GDI fallback draws what the GPU renderer draws (Wine scenario `underlines`) | The GDI curl has no anti-aliasing |
| 19 | Save and restore sessions and layouts | Missing | `--session` starts a layout (#7) | A command that writes the current tabs and splits as a session file. Only the layout, never the text on screen: the scrollback can hold passwords, so saving it is not offered |
| 20 | Per-tab profiles and themes, theme import | Partly | Profiles with their own shell, arguments, folder, variables and title, one command each (`new_tab_profile_1` ... `9`) and `--profile`; ten bundled themes and your own theme files; `mittens --import-theme` turns a kitty theme file into one ([Appearance](appearance.md)) | A theme for one tab: colors are the window's, not the tab's. Import from other formats (Windows Terminal, Alacritty, iTerm2) |
| 21 | Notifications (OSC 9 and 777) as Windows toasts | Partly | Since batch 16 `OSC 9;text` and `OSC 777;notify;...` count as a bell: the `!` on the tab and the taskbar flash, and the text is never shown or kept ([Appearance](appearance.md#splits-and-tabs)). No toast yet | See [Notifications](#notifications) below |
| 22 | Visual bell: flash the tab, don't beep | Done | `bell = "flash"` (the default) marks a tab that is not the current one with `!` and a warm color until it is looked at, and flashes the taskbar button when the window is in the background; a sound only with `sound` or `both` | |

## Graphics

What it takes, in order. (1) Take the escape sequence that carries a picture
(`ESC _ G ... ESC \`) out of the byte stream before the terminal sees it; the
terminal library ignores it, so this is a small filter next to the one for `OSC 7`
(`src/cwd.rs`). (2) Accept only data sent in the stream itself. The kitty protocol
can also name a *file* or *shared memory* to read, and a program in the terminal must
not be able to make mittens read files: refuse those. (3) Decode PNG and raw pixels
(a decoder crate with no network use; `cargo deny` checks that). (4) Keep each picture
once, with its place on the grid, so that it scrolls with the text and goes with it.
(5) Draw it as one more rectangle in the GPU renderer; the GDI renderer shows nothing
or a gray box. Size: large. Sixel is a different way into step (3) with the same
steps after it.

## Hints

A command (say Ctrl+Shift+E) that puts a short label (`a`, `s`, `d`, ...) on every
URL, path, git hash and IP address on the screen, so that typing the label copies,
opens or pastes it. The matching is plain code in the library that is tested on any
system, like `select::find_url`, and the labels are drawn like the search box.
Windows paths (`C:\src\mittens\main.rs:42`, `\\server\share\file.txt`, the same with `/`)
are part of the first version, because they are the commonly printed thing on this
platform. Size: medium.

## Drop-down

A hotkey registered with `RegisterHotKey` (the system tells mittens when it is
pressed, mittens does not watch the keyboard) that slides the window down from the
top of the screen and hides it again. It has to stay running when hidden, so it needs
a decision from you: a hidden window with no tray icon, or a small tray icon. Setting:
`dropdown_hotkey`, empty by default. Size: medium.

## IME

**Done since batch 16:** on `WM_IME_STARTCOMPOSITION` and `WM_IME_COMPOSITION`, mittens tells
the input method where the cursor is (`ImmSetCompositionWindow` with the cursor cell,
`ImmSetCandidateWindow` just below it and with the cursor cell as the area to keep clear,
so the list moves above when there is no room under it). The math is `src/ime.rs`; the
calls are `src/win/app/ime.rs`. **Still to do:** a preview of the composed text inside
the terminal (the input method draws it itself for now). It can't be tried under Wine; it
needs a Windows PC with a Chinese, Japanese or Korean keyboard added (Settings, Time &
language, Language & region). Size: medium.

## Notifications

`OSC 9;text` (iTerm2 and ConEmu) and `OSC 777;notify;title;text` (urxvt and foot) are
how a long build says it is done. **Done since batch 16:** they count as a bell, so the
tab gets its `!` mark and the taskbar flashes, following the `bell` setting (`none` stays
silent). `OSC 9;4;...` (a progress bar, sent by `winget` and others), `OSC 9;9` (the
folder) and the other numbered ConEmu commands are not messages and are ignored. The text
of a notification is thrown away: it is never shown, stored or sent anywhere.

**Still to do:** a real toast needs an app identity (a Start menu shortcut with an
AppUserModelID, which the installer can make) and, being text from a program that goes
to the notification center, a setting that is off until you turn it on (`notifications`).

## Next

In the order of your rules, user interface first, then privacy and speed, then the rest:

1. Hints with Windows paths (#5, #14), then the layout saver (#19).
2. Numbers: Typometer and `--bench` on the HP Victus, kept in a `docs/performance.md` (#1, #8).
3. Notification toasts (#21, the bell part is done), then the drop-down (#9) and the transparent window (#11).
4. DirectWrite shaping and color emoji (#2), then graphics (#3, #16).
5. A winget manifest after the first release (#12); UI Automation (#15) last, because it
   is the largest and needs a screen reader to test.

More on how other tools do things: [tmux notes](tmux-notes.md),
[Architecture review](architecture-review.md), [Roadmap](roadmap.md).
