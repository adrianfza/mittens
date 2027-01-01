# Internals

The notes that used to sit at the top of each source file. The code itself
has almost no comments; what a file is for and the rules it follows are here.

## `src/boxdraw.rs`

Box drawing, block elements, braille, sextants and powerline separators,
drawn to fill the cell exactly instead of taken from a font.

Fonts draw these slightly too short or too thin for the cell (their
line height rarely matches ours), which leaves gaps between rows in nvim's
window borders, tree guides and statusline arrows. Like kitty, WezTerm and
Windows Terminal, mittens draws them itself, so a line in one cell meets
the line in the next cell pixel for pixel.

## `src/cmap.rs`

Reads a font's character map (the TrueType/OpenType `cmap` table): which
characters the font has, and the glyph number for each.

Windows can hand us the raw table (`GetFontData`), and with it mittens
decides which font draws a character before drawing it, the way kitty
and WezTerm do, instead of finding out from an empty box on screen.

## `src/config/edit.rs`

Changing one setting in the config file without touching the rest of it.

The right-click menu and the Settings window save what you pick (theme, tab
bar, title bar...). The file is the user's own, with their comments and their
order, so this edits the text instead of writing it out again. `set_key`
changes one line; `save_keys` reads the file, changes several and writes it
once, and writes nothing if the result would not load.

## `src/config/group.rs`

The `settings!` macro: one place that says what a group of settings holds.

kitty keeps its options in groups (fonts, cursor, mouse, window, ...) in
`kitty/options/definition.py`. This is the same idea: every group is a
struct with its own defaults and its own list of `config.toml` keys, and
`Config` is just the groups side by side.

## `src/config/mod.rs`

User configuration, loaded from `%APPDATA%\mittens\config.toml`.

Every setting has a default, so an empty file (or no file) is valid. On
first launch the commented template in [`DEFAULT_CONFIG`] is written to disk
so the user has something to edit.

The settings are split in groups, one struct each, like the option groups of
kitty. The file itself stays flat (`font_size = 12`), plus the tables
`[colors]` and `[keys]` and the list `[[profiles]]`.

| group                    | in `Config`   | what it holds                              |
|--------------------------|---------------|--------------------------------------------|
| [`ShellSettings`]        | `shell`       | which shell, MSYS2 location                |
| [`FontSettings`]         | `font`        | font family, fallbacks, size               |
| [`TypographySettings`]   | `typography`  | line height, letter spacing                |
| [`WindowSettings`]       | `window`      | size, padding, title bar, tab bar          |
| [`CursorSettings`]       | `cursor`      | shape and the trail                        |
| [`MouseSettings`]        | `mouse`       | copy on select, right click, scrolling     |
| [`TerminalSettings`]     | `terminal`    | scrollback, OSC 52, bell                   |
| [`RenderSettings`]       | `render`      | GPU or GDI                                 |
| [`ThemeSettings`]        | `theme`       | which color theme                          |
| [`ColorSettings`]        | `colors`      | the theme and `[colors]` put together      |
| [`Shortcuts`]            | `shortcuts`   | `[keys]`                                   |

## `src/config/profiles.rs`

Shell profiles: named ways to start a shell.

```toml
default_profile = "work"        # optional: what new panes run

[[profiles]]
name = "work"
shell = "pwsh"
cwd = 'C:\work'
env = { EDITOR = "nvim" }

[[profiles]]
name = "arch-ish"
shell = "zsh"
```

The first nine profiles can be opened in a new tab with the commands
`new_tab_profile_1` to `new_tab_profile_9`, from the right-click menu, or the
first pane can use one with `mittens --profile work`.

## `src/config/reload.rs`

Live reload: what a freshly read config file changes in a running window.

mittens looks at the config file about once a second; when it was saved it
reads it again and compares the new settings with the ones in use. The
window then applies exactly what differs (`win/app/reload.rs`). A file with
a mistake in it changes nothing: the running settings stay, and the mistake
is shown in the window.

This module only decides *what* changed, so it is tested without a window.

## `src/config/shortcuts.rs`

Keyboard shortcuts: the `[keys]` table.

This is only what the user wrote. The defaults, the key names and the
commands are in `crate::keymap`, which combines them into the `Keymap`
the window uses.

## `src/config/themes.rs`

Color themes: the ones that come with mittens, and your own.

`theme = "nord"` in the config picks one. A theme sets the foreground,
background, cursor and the 16 palette colors; whatever the `[colors]` table
says is put on top of it, so a theme can be tweaked one color at a time.

Your own themes are files in `themes\` next to the config file
(`%APPDATA%\mittens\themes\mine.toml` is `theme = "mine"`). A theme file
has the same entries as the `[colors]` table, with no table header.

`src/config/import.rs` makes such a file from a kitty theme (`mittens
--import-theme`): `from_kitty(text)` keeps `foreground`, `background`, `cursor`
and `color0` to `color15` (the last line for a key wins, `#rgb` is widened, a
color that is not `#rgb` or `#rrggbb` is an error with its line number) and
`import_kitty(source, config_path)` writes `themes\<name>.toml`, refusing to
replace one that exists. The name comes from the file name, reduced to letters,
digits and `-`, so a file can't be written outside `themes\`.

## `src/dropdown.rs`

The drop-down window, the part that needs no window: reading `dropdown_hotkey`
(a shortcut with `win` added, and only combinations that don't take a typing key
away from other programs), the numbers `RegisterHotKey` wants, the rectangle at
the top of a screen, how far down the window is at each moment of a slide, and
what a press does (show, bring to the front, hide). The window part is
`win/app/quake.rs`.

## `src/explorer.rs`

"Open mittens here". `values` lists the registry values of the entry, below
`HKEY_CURRENT_USER`; `win/registry.rs` writes them for `--add-explorer-menu`, and
`tests/installer.rs` checks that the installer writes the same ones. The command is
`mittens --directory "%V\."`: for a drive Explorer passes `C:\`, and the backslash
before the closing quote would swallow it without the `.`. `folder` turns what was
given into an absolute folder, which also drops that `.` again.

The folder becomes the `cwd` of the shell that is resolved at startup (and again
after a config reload), so new tabs and splits start there too.

## `src/git.rs`

The branch of a folder, found by reading files and nothing else.

`branch(dir)` walks up from `dir` (at most 64 parents) to the first `.git`. A
`.git` *file* (`gitdir: path`, used by worktrees and submodules) is followed,
a relative path being relative to the file. `HEAD` is read up to 1 KiB; `ref:
refs/heads/x` is the branch `x`, anything else is a detached head and shows
as `@` and seven letters of the hash. Names lose control characters and are cut
at 48 characters, because a repository is somebody else's data and ends up in
the title bar. Git is never started: that would cost milliseconds per prompt
and make mittens depend on it. [The git branch](git-branch.md) is the user's side.

## `src/prompt.rs`

The icons before the branch name in a bash or zsh prompt.

bash takes functions from its environment: a variable called
`BASH_FUNC_name%%` whose value is `() { ... }` becomes the function `name`. So
`bash_env(icons)` returns five variables (three functions, the icons in
`MITTENS_GIT_ICONS`, and `PROMPT_COMMAND=__mittens_prompt_hook`) and
`Probe::launch` puts them in front of the other variables of a bash that is not
the WSL launcher (`wants_icons`). Profile variables come later and win. The
hook runs before the first prompt and defines `__git_ps1` over the one from
`git-prompt.sh`, which is loaded by the login files, after the shell has already
inherited the environment. A `PS1` that does not call it but has a `\w` outside
the window title (the MSYS2 default) gets `${__mittens_git_text}` after the last
`\w`; the hook fills that variable before each prompt, wrapping the color codes
in `\001` and `\002` so line editing counts the width right. The replacement finds `.git/HEAD` the way `src/git.rs`
does but in plain bash, so a prompt starts no process. The name is somebody
else's data: `\`, backtick, `$` and control characters become `?`, because
bash expands the prompt again, and the name is cut at 48 characters.
The icons are a variable and not part of the script so that nothing the user
types can end up inside shell code. The variable holds plain ASCII (`\xHH`
escapes, decoded by `printf %b`), so a locale or a code page between Windows and
the shell cannot damage the glyphs. `tests/prompt.rs` runs the real bash.
[The git branch](git-branch.md#in-the-prompt) is the user's side.

zsh takes no functions from its environment, so `src/prompt.zsh` is written to
`<config folder>/zsh/.zshenv` (`write_zsh_script`, only when it differs) and zsh is
pointed at it with `ZDOTDIR` (`zsh_env`). The script's first lines restore `ZDOTDIR`
and load the user's `.zshenv`, so keep them first and keep them unable to fail: if they
break, the user's zsh starts without their settings. The hook runs from
`precmd_functions`, after all the user's files. The branch goes into the prompt through
`psvar`, not `prompt_subst`, so it is never expanded. If the script can't be written,
zsh starts as if `git_prompt` were off. `tests/prompt.rs` runs the real zsh and skips
those tests where there is none.

## `src/resource.rs`

The program icon as a Windows resource, with no resource compiler and no crate.
`parse_ico` reads `assets/icon/mittens.ico` (and refuses a file Windows would
not accept: wrong header, pictures outside the file, pictures that are neither
PNG nor bitmap). `coff_object` writes the object file the linker takes: two
`.rsrc` sections, one with the resource directory (a picture type and a group
type, three levels deep: type, id, language) and one with the pictures and the
group that lists them, and one relocation per data entry so the linker can put
in the address. A third type is the program manifest (`MANIFEST`): it asks for
the current Windows controls, so the Settings window looks like the system's,
and says which Windows versions the program knows, which layered windows
need. The layout is the one `cvtres` writes, byte for byte (checked
against `llvm-cvtres` for x86, x64 and ARM64 when it was written).

`build.rs` is the only user at build time: on a Windows target it writes the
object to `OUT_DIR` and passes it to the linker for the binary
(`cargo:rustc-link-arg-bins`). It includes `src/resource.rs` with `#[path]`
instead of depending on the library, because a build script is built before
the library. The tests of `resource.rs` read the object back with a second,
independent reader, so a mistake in the writer cannot hide in the reader.

## `src/hints.rs`

Picking something off the screen with the keyboard ([Hints](hints.md) is the user's side).
`Hints::scan` reads the visible rows: each wrapped line is joined first (`select::logical_line`),
so a path that runs over two rows, or began above the screen, is whole. It keeps a copy of the
cells with their colors already resolved, so output that arrives afterwards cannot move a label
under your finger. `view` turns that copy into an ordinary `Terminal` with the labels written
into its cells and the rest faded; the window draws it in the pane's place, so neither renderer
knows that hints exist. Labels go from the bottom of the screen up and all have the same length,
so that no label is the start of another.

## `src/hints/matching.rs`

Finds what can be picked in one line of text, by hand and with no regular expressions of your
own, so it can be tested on any system. Links are claimed first, then quoted paths, then paths,
IP addresses and hashes, and nothing overlaps. What is and is not a path is a judgment from the
text alone: the disk is never looked at.

## `src/ime.rs`

Where the input method opens its windows. `spot` turns the cursor cell of the active pane
into the pixel the composition starts at, the pixel the candidate list starts at, and
the cell the list has to stay clear of, always inside the client area.
`src/win/app/ime.rs` hands that to `ImmSetCompositionWindow` and `ImmSetCandidateWindow`
when a composition starts and each time it changes, and leaves the messages to the default
window procedure, which is what turns the finished text into `WM_CHAR`.

## `src/underline.rs`

The underline styles as rectangles, for the GDI renderer, which has no shaders. `bars`
gives the rectangles for a style over a span of pixels; the rows match the GPU renderer, and
the dotted, dashed and curly patterns follow the pixel column in the window and not the
start of the run, so a line that is cut into runs by a color change still looks like one line.
`Style::of` picks the style from a cell's flags.

## `src/cwd.rs`

Which folder a shell is in, when it says so.

`Scanner` looks at the output of a pane once, in pieces of any size, and keeps
only the payload of `OSC 7` (`file://host/path`) and `OSC 9;9` (`"C:\path"`).
Everything else is skipped without being stored (an `OSC 52` clipboard
message can be megabytes), and the plain text between escape sequences is
skipped with a byte search, so the cost on `cat bigfile` is small. The
paths are converted to Windows paths (`/c/Users/x`, `/mnt/c/x` become
`C:\Users\x`); a Linux-only path gives nothing, because there is no Windows path
to read a `.git` from. `from_process` and `from_utf16_le` clean up what the window
side reads out of a process.

The same pass notices a notification (`OSC 9;text`, `OSC 777;notify;...`) and keeps one
flag, `take_notified`, never the text: `Terminal::feed` turns it into an `Action::Bell`.
`OSC 9` followed by a number is a ConEmu command (`9;4` progress, `9;9` folder, ...)
and is not a message.

## `src/keymap.rs`

Keyboard shortcuts: which key combination runs which command.

The defaults mix what WezTerm, kitty and Windows Terminal users expect.
Any of them can be changed in the `[keys]` table of the config file:

```toml
[keys]
"ctrl+shift+t" = "new_tab"
"ctrl+shift+d" = "none"          # turn a default off
```

## `src/keys.rs`

Keyboard input → the bytes a shell expects (xterm conventions).

Plain text arrives as characters (from Windows' WM_CHAR) and goes through
[`encode_char`]. Keys without a character (arrows, F-keys, ...) go through
[`encode_key`].

## `src/layout.rs`

How panes are arranged inside a tab: a tree of splits, like kitty's
"splits" layout and WezTerm's panes.

Everything is measured in terminal cells. Between two panes there is one
cell for the divider, so panes always have a whole number of columns and
rows and no pixels are wasted.

## `src/lib.rs`

mittens: a fast, kitty-like terminal for Windows.

Everything that doesn't need Windows lives here, so it can be tested on any
OS (see `tests/`). The window, the shell connection and the renderers are in
the binary (`src/win/`).

The library is the backend, the binary is the window:

- [`config`]: settings in groups, and [`keymap`]: shortcuts
- [`session`]: tabs and panes; [`layout`]: how panes are split
- [`layout_file`]: saving the tabs and splits, and opening them again
- [`term`]: the terminal emulation (VT parsing, screen, scrollback)
- [`select`], [`mouse`], [`keys`]: selection, and what to send for mouse and keys
- [`scroll`]: scrolling back by pixels
- [`dropdown`]: the key and the movement of the drop-down window
- [`theme`], [`trail`], [`chrome`], [`boxdraw`], [`cmap`]: how things look
- [`titlebar`], [`menu`]: the hidden title bar and the right-click menus
- [`options`], [`dialog`]: the Settings window, without Windows
- [`shell`], [`cli`]: which shell to start, and the command line
- [`resource`]: the program icon as a Windows resource (`build.rs` uses it too)
- [`git`], [`cwd`]: the branch of a folder, and the folder a shell reports

## `src/layout_file.rs`

The saved layout: the text format, reading a session file of either kind, finding the
`startup_session` file, choosing the shell of each restored pane and writing the file.
The window part is `win/app/saved.rs`. The file is small and read once at startup, so a
start without one costs nothing but a look at the setting. Folders on another computer
are refused both ways, for the reason in [what the git branch reads](git-branch.md#what-mittens-reads),
and a file can't ask for more than 64 panes, because each one starts a program.
With a saved layout the shells start after the window exists, not before it as the
single shell of a plain start does.

## `src/menu.rs`

The two right-click menus: of the terminal and of the title bar.

What is in them, which entries are ticked or grayed out, and which line of
`config.toml` an entry changes. The window turns this into a Windows pop-up
menu (`win/app/titlebar.rs`); keeping the list here makes it testable.

The terminal's menu starts with what you do to text and panes; the title bar's
starts with the system menu of Git Bash (mintty): Restore, Move, Size,
Minimize, Maximize. Both then offer the settings that are easy to change while
you work, **Settings…** for the rest and the config file.

## `src/options.rs`

The model of the Settings window ([user's side](settings.md)): the pages, one
`Field` for each setting on them, what a field shows for the settings in use
and what it writes. `changes` compares what the controls hold with what they
held when they were filled, so only what you touched is written, and rejects a
value that can't be used before anything is written. `options/layout.rs` says
where every control goes, in dialog units, which Windows scales with the
monitor. A setting added to the window is one entry in `FIELDS` and one arm in
`Field::current`.

## `src/dialog.rs`

Builds a `DLGTEMPLATEEX`, the form in which Windows takes a dialog, in memory.
No resource compiler and no crate, and the bytes are checked by tests on any OS.

## `src/mouse.rs`

Mouse reports for programs that ask for them (nvim, tmux, htop, less...).

A program turns the mouse on with `ESC [ ? 1000 h` (clicks), `1002`
(also drags), or `1003` (all movement) and picks how the position is
written: the old X10 way, UTF-8 (`1005`) or SGR (`1006`, the one everyone
should use). [`encode`] turns what the window saw into those bytes.

## `src/scroll.rs`

Scrolling the scrollback by pixels. alacritty's grid only knows whole lines
(`display_offset`), so a view between two lines is kept as that offset plus `cut`,
the pixels it is shifted up by: the first row is then partly hidden, and the line
under the view shows in part at the bottom (`line_below`). Keeping it this way round
means such a view is always at least one line back, so the terminal keeps it still
while new output arrives, with nothing to do here.

`Terminal::scroll_pixels` moves the view and `Terminal::cut` says how far it is
shifted; any jump (a key, a search, a resize) calls `Terminal::snap`. Everything
that turns cells into pixels has to take `cut` into account: both renderers (which
clip the rows to the pane), hit testing (`select::locate`), the margin colors
(`padding`), the link underline, the cursor trail and the input method window.
`Wheel` turns wheel movement into lines or pixels and keeps the remainder. There
is no animation and no timer: a frame is drawn when the wheel moved.

## `src/search.rs`

Searching the text of a pane, scrollback included. [`Search`] holds what was
typed and the matches found in the whole grid, as ranges of grid points. The
text is escaped before it goes to alacritty's `RegexIter`, so it is a
literal; alacritty's smart case (lower case ignores case, a capital makes it
exact) comes with it. `refresh` recomputes everything (about 18 ms for 12 000
full lines; the window asks at most about eight times a second) and keeps the
match you were on when it can. `Terminal::serial` is a counter that goes up
whenever the grid may have changed, which is how the window knows the matches
are out of date. `mark_at` is a binary search, called once per cell by the
renderers. [Search](search.md) is the user's side.

## `src/select.rs`

Selecting text with the mouse, and finding links in the text. `screen_spans` says which cells on
screen show a link, so that `underline::under_cells` can draw the line under it while Ctrl is held.
The line is worked out again for every frame, so it moves with the text when the screen scrolls;
without Ctrl this costs one look at the keyboard.

The window only converts pixels to cells (see [`locate`]); everything else
happens on the terminal grid here, so it can be tested without a window.
The selection itself is `alacritty_terminal`'s: it knows about wide
characters, wrapped lines, scrollback and moves along when the screen scrolls.

## `src/session.rs`

The terminal's backend: tabs, panes and what happens to them.

Nothing here knows about windows, pixels or Windows. The window (`src/win`)
tells the session what the user did ("split right", "go to tab 3") and gets
back what changed, then draws it. Because of that every rule about tabs and
panes is tested here, on any machine, without opening a window.

```text
  window (src/win)                         backend (this crate)
  ───────────────                         ─────────────────────
  keys, mouse, timers  ── commands ──▶  Session ── Tab ── Pane ── Terminal
  draws the screen     ◀── results ───          Layout           Selection
  starts shells (ConPTY)── Child ────▶  Pane.pty (a `Child`)
```

Each pane also has a `Place`: the folder the shell reported (`reported`), the
folder in use (`cwd`, the reported one or what `Child::cwd` reads from the
process) and the git branch there. `Pane::refresh_place` updates it, and says
whether anything changed; it keeps the place of the `.git` folder it found, so
a prompt in the same folder costs one small file read.

`Session::alert(pane)` marks a tab that is not shown when one of its panes rings the bell;
`switch_tab` and the removal of the shown tab clear the mark, and `chrome::tab_bar` draws it.

## `src/shell.rs`

Finds the shells installed on this machine and decides how to launch them.

`process_folder_follows_cd` says whether the folder stored in a shell's process
changes when the shell changes folder: yes for cmd and the MSYS2 shells, no for
PowerShell (it keeps its own location) and for the WSL launchers.

zsh, bash and fish come from MSYS2, which is also where `pacman` lives.
They are started directly (not through `msys2_shell.cmd`), which skips a
cmd.exe hop and makes startup faster.

## `src/term.rs`

The terminal state machine: bytes from the shell go in, a grid of cells
(plus replies the shell asked for) come out. Uses `alacritty_terminal`,
the same core Alacritty is built on.

## `src/titlebar.rs`

The hidden title bar, like the top bar of the Zen browser.

With `title_bar = "hover"` the window has no title bar. When the pointer
rests at the top edge for a moment, a thin bar with the title and the
window buttons slides in over the first row; when the pointer leaves, it
slides away again after a short wait.

This file is the part that doesn't need Windows: when the bar shows or
hides and how far it has slid ([`Reveal`], a critically damped spring that
is evaluated from the clock), what the pointer is on ([`spot`]), what the
bar looks like ([`bar`]) and what is in its right-click menu
([`crate::menu`]). The window itself (hit testing, dragging, the pop-up
menu, the display-timed ticks of `win/app/pacer.rs`) is in
`win/app/titlebar.rs`. [The title bar](title-bar.md) explains the timing.

## `src/trail.rs`

The cursor trail, like kitty's `cursor_trail` (see kitty/cursor_trail.c).

When the cursor jumps, a quadrilateral stretches from where it was to
where it is: its four corners chase the new cursor position, the ones at
the front of the movement quickly and the ones at the back slowly, so the
shape smears out and then catches up. This file is only the maths (no
drawing, no clock), so it can be tested anywhere; the renderers draw the
rectangles from [`fill`].

The rules are kitty's:
- a new cursor position only counts once the cursor has stayed there for
  `cursor_trail` milliseconds, so a program that jumps the cursor around
  while it redraws doesn't smear;
- jumps of at most `cursor_trail_start_threshold` cells get no trail;
- moving to another pane always gets one;
- while a trail is running, it just follows the cursor.

## `src/win/app.rs`

The window and its message loop.

Startup order is tuned for speed: the shell is launched *before* the
window is created, so both start up at the same time.

## `src/win/app/find.rs`

The search box on the window side. `App::search` is `Some` while it is open,
with the `Search` and the id of the pane it belongs to. `search_key` is asked
first by `on_keydown` (Ctrl+Shift combinations are left to the keymap, so
Ctrl+Shift+F closes it); the rest of the keys that would go to the shell are
swallowed while it is open, and `on_char` and `paste` put text into the box
instead of the shell. `search_tick` runs at the start of each frame: it closes
the box when the active pane is no longer the one it was opened on and
refreshes the matches when the terminal changed (a timer makes sure the last
change is picked up when output stops). The box itself is a one-row terminal
in `Layers::search`, drawn as an overlay at the top right of the active pane.

## `src/win/app/hints.rs`

Hints on the window side. `App::hints` is `Some` while they are up, with the pane they belong to
and the view from `Hints::view`. `hints_key` is asked first by `on_keydown`: plain letters, and
letters with Shift or Ctrl, type a label; any other key that has a shortcut closes the hints and
runs it; the rest is swallowed so nothing reaches the program. Letters are taken from the virtual
key code, not from the typed character, which is why a non-Latin layout works. A click, the
wheel, losing the focus, a config reload, or a new pane size closes them.

## `src/win/app/icon.rs`

Puts the icon on the window: the large one (`SM_CXICON`) and the small one
(`SM_CXSMICON`) at the size the window's monitor needs, loaded from the
resource with `LR_SHARED` (so nothing is freed). `startup.rs` sets it on the
window class, so the first frame already has it, and on the window; `proc.rs`
sets it again on `WM_DPICHANGED`. An exe without the resource gets Windows'
default icon and nothing else changes.

The hidden title bar is drawn by mittens, so it needs the picture too: `pixels`
draws the icon on the bar color into a bitmap once, and `titlebar::picture`
turns the pixels into the same rectangles the buttons are made of, so neither
renderer needs to know about images. The result is kept until the size or the
bar color changes.

## `src/win/app/opacity.rs`

Whole-window transparency. The window is made "layered" only when `opacity` is
below 100, so a solid window draws exactly as it did before. A layered window
can't use the flip-model swap chain, so a window that started solid and already
draws with the GPU can't change; `apply_opacity` then returns false and the user
is told that new windows will be see-through. A window that started with
transparency uses the older swap model and can change at any time.

## `src/win/app/place.rs`

Keeps each pane's folder and branch current without a polling timer. After a
batch of output `place_soon` arms a 150 ms one-shot timer (if it isn't armed);
when it fires every pane asks `Pane::refresh_place` and, if something changed,
the bar and tab labels are rebuilt. An idle window runs nothing.

## `src/win/app/quake.rs`

The drop-down window. With `--dropdown` the window is a borderless tool window that
stays above the others, the hidden title bar is off, and one system-wide key is
registered (before the window exists, to find out whether it is free: if it is not,
mittens starts as a normal window and says why). `WM_HOTKEY` shows, focuses or
hides it.

The slide moves the window in a loop paced by `DwmFlush`, so it takes no timer and
nothing runs when it is over. Three things to know:

- One row of the window stays on the screen until it is hidden. Moving it wholly
  off the screen and back hangs Wine, and on Windows would count it as part of
  another screen for a moment.
- With a screen above this one there is no slide, or the window would be seen
  moving across that screen.
- Never call into the app while `SetWindowPos` runs: it sends messages back to the
  window procedure.

## `src/win/app/settings.rs`

The Settings window: a modeless dialog made from `crate::options`, so the
terminal keeps running behind it. The message loop gives it its own messages
first (`takes`), for Tab, Enter and Esc. The common controls library is loaded
when the window is first opened, not at startup. The dialog procedure never
holds a borrow of the app across a call that can send messages back. Apply
writes with `save_keys` and then reloads the config the same way a saved file
does, so there is one path for a setting to take effect. In the drop-down
window the dialog hides and returns with it (`ShowOwnedPopups`).

## `src/win/procdir.rs`

Reads the current folder of another process: `NtQueryInformationProcess` gives
the address of its PEB, the PEB points at the process parameters, and the
parameters hold the folder as a `UNICODE_STRING`, read with `ReadProcessMemory`
(read access to a process of the same user, nothing is written). 32-bit processes
are left alone because their parameters sit in another PEB.

## `src/win/app/pointer.rs`

The mouse: selecting and copying text, clicks and drags that programs ask
for (nvim, tmux, htop...), links, and what the wheel does.

What can be decided without a window lives in `crate::select` (cells,
words, links) and `crate::mouse` (the bytes for programs, click counting),
where it is tested. This file connects those to the window's messages.

Rules, in the order they apply to a click in a pane:

1. The tab bar and the lines between panes belong to mittens.
2. A click on a pane that isn't focused only focuses it.
3. If the program turned the mouse on and Shift is not held, the click goes
   to the program. Shift always means "I want to select".
4. A right click opens the menu, when the button is released, or copies and
   pastes, as `right_click` says. With no title bar it always opens the menu,
   so there is a way back, and Alt+drag moves the window.
5. Otherwise mittens selects text: drag, double click for a word, triple
   click for a line, Ctrl+Alt drag for a rectangle, Shift+click to extend,
   Ctrl+click on a link to open it.

## `src/win/app/reload.rs`

Live config reload: save `config.toml` and the open window follows.

About once a second the file's modification time and size are looked at
(one `stat`, nothing else). When they changed, the file is read again and
compared with the settings in use (`crate::config::changes`, which is
tested without a window); only what differs is applied here.

- A file with a mistake changes nothing. The mistake, with its line, is
  printed in the focused pane a moment later, and the settings in use stay.
  (A moment, because an editor saving the file can be seen half way.)
- Settings that need a new window (`renderer`, `columns`, `rows`) are
  named once, and take effect the next time mittens starts.

## `src/win/app/titlebar.rs`

The hidden title bar: the window without its frame, the bar that shows
when the pointer rests at the top, and the pop-up menus. With
`title_bar = "none"` the window has no frame and no bar.

The timing, the look of the bar and the list of menu entries are in
`crate::titlebar` and `crate::menu`, where they are tested. This file is
the Windows part:

- **No frame.** With `title_bar = "hover"` the window keeps the normal
  overlapped style (so it still has a shadow, snaps to screen edges and
  minimizes with the usual animation), but `WM_NCCALCSIZE` says the client
  area is the whole window. Then `WM_NCHITTEST` gives back what the frame
  would have done: resize borders, and the bar as the part you drag the
  window by. Over the maximize button it answers `HTMAXBUTTON`, so Windows 11
  shows its snap layouts there; that button's mouse messages are then
  non-client ones, handled in `proc.rs` (see [The title bar](title-bar.md)).
- **The bar** is drawn like the tab bar: a one-row hidden terminal drawn
  over the first row of the window, so it's the same font and the same code.
- **The menu** is a normal Windows pop-up menu. It's shown outside of the
  app borrow (its message loop would otherwise find the app busy).

## `src/win/fonts.rs`

Fonts and cell metrics, shared by both renderers.

GDI picks the font and measures it. The GDI renderer draws with these
fonts directly, and the GPU renderer rasterizes glyphs with them into its
atlas, so text looks the same with either one.

When the main font lacks a character (a file icon, an emoji, a Chinese
character), [`Fonts::pick`] says which other font has it. It reads each
candidate's character map, so nothing is drawn just to find out.

An emoji is drawn in color when [`color_font::wants_color`] says the cell asks
for it and [`Fonts::color_face`] finds a font with color layers for it (the
`fallback_fonts`, then Segoe UI Emoji). `src/color_font.rs` reads the `COLR` and
`CPAL` tables; the rasterizer draws each layer's glyph in gray and paints it in
the layer's color into a picture with premultiplied alpha, which the GPU renderer
keeps in the same atlas as the text and the GDI renderer blends itself. Nothing is
read until an emoji is on screen, so startup is not affected.

## `src/win/gdi.rs`

Fallback renderer: draws the grid with GDI into an off-screen bitmap, then
copies it to the window in one go (no flicker).

Used when Direct3D 11 isn't available (remote desktop on some setups, very
old drivers) or when `renderer = "gdi"` is set.

## `src/win/glyph.rs`

Turns one character into pixels: the single place that knows how each kind
of character is drawn. Both renderers use it.

- Box drawing, blocks, braille, powerline: drawn by `boxdraw`, exact to the pixel.
- Characters the main font has: drawn by GDI with that font (ClearType).
- Everything else (icons, symbols, CJK): drawn by GDI with the fallback
  font that has it (see `Fonts::pick`), shrunk if it's too big for its
  cells, and lined up on the same baseline as the text.

The result is a small bitmap: per-channel coverage (white on black), one
cell tall. The GPU renderer copies it into its atlas and GDI blends it
into its back buffer.

## `src/win/gpu.rs`

Direct3D 11 renderer.

The whole screen is drawn in one draw call. Every background run, glyph,
underline and the cursor is an *instance* (a rectangle) in one buffer, and
the GPU draws them all at once. Glyphs are rasterized once with GDI
(ClearType, the same fonts the GDI renderer uses) into a texture atlas and
then reused, so a frame costs almost nothing on the CPU (`gpu/atlas.rs`).

Startup: d3d11.dll and the shader compiler are loaded on demand from a
background thread (see `Device::create` in `gpu/device.rs`), and compiled shaders are cached
in %LOCALAPPDATA%\mittens. The window opens with the GDI renderer in the
meantime and this one takes over when it's ready (see `app.rs`).

## `tests/installer.rs`

The installer script (`installer/mittens.iss`) can only be built on Windows
with Inno Setup, so these tests read it as text and check what can be
checked anywhere: that it agrees with the program and that the files it
packs exist. They do not prove it builds; `scripts/build-installer.ps1` does.

## `tests/screen.rs`

What ends up on the screen when programs print things: shells, nvim-like
full-screen apps, wide characters, scrolling regions, colors. The expected
screens are in tests/golden/.

These test the terminal model (where each character lands, with which
colors). How the characters are *drawn* is checked with the Wine
screenshots in tests/wine/.
