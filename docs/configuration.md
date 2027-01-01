# Configuration

Everything is in one file, `%APPDATA%\mittens\config.toml` (or the file given
with `--config`). The first start writes it with a comment on every option.
You only need to keep the lines you change; anything missing uses its default.

The settings are in **groups**, the same groups as the code (`src/config/`, one
file per group). In the file they are flat keys at the top, plus the `[colors]`
and `[keys]` tables and the `[[profiles]]` list:

```toml
font_family = "Cascadia Mono"
font_size = 13
cursor_trail = 3

[colors]
background = "#14161b"

[keys]
"ctrl+shift+n" = "new_tab"
```

If the file can't be loaded, mittens starts with the defaults and shows the
reason in the window, with the line number. A setting name with a typo is
caught and corrected for you: ``unknown setting `fnot_size`, did you mean `font_size`?``

## Changes apply while mittens runs

Save the file and the open window follows, usually within a second: colors,
themes, fonts, line height, padding, the cursor and its trail, the tab bar, the
title bar, shortcuts, scrollback, and the shell that new panes start. Text on
the screen and in the scrollback stays. A few settings need a new window
(`renderer`, `columns`, `rows`); mittens names them in the window and they take
effect the next time it starts.

If the saved file has a mistake, **nothing changes**: the settings in use stay,
and the mistake is printed in the window with its line number. Fix it and save
again. (`--shell` and `--profile` from the command line keep winning over the
file.)

The [Settings window and the right-click menu](settings.md) change settings while
it runs and save the change into this file, keeping your comments and the order
of your lines.

## Shell

| Key | Default | |
|---|---|---|
| `shell` | `"auto"` | `"auto"`, `"zsh"`, `"bash"`, `"fish"`, `"gitbash"`, `"pwsh"`, `"powershell"`, `"cmd"`, `"wsl"`, or a full path to an `.exe`. `auto` picks the first one installed, in that order. |
| `shell_args` | (sensible defaults) | Extra arguments for the shell, e.g. `["--login", "-i"]`. |
| `msys2_root` | `'C:\msys64'` | Where MSYS2 is installed. zsh, bash, fish and `pacman` come from there. |
| `msystem` | `"UCRT64"` | The MSYS2 environment: `UCRT64` (recommended), `MINGW64`, `CLANG64` or `MSYS`. |
| `default_profile` | `""` | The `name` of a profile (below) that new panes run. Empty: use `shell`. |
| `startup_session` | `""` | A file opened when mittens starts: `"layout.txt"` is what `save_layout` wrote ([Your usual layout](getting-started.md#your-usual-layout)). A name without a folder is looked for next to the config file. |
| `git_branch` | `true` | Show the git branch of the folder a shell is in, in the title bar and on its tab ([how it works](git-branch.md)). `false` turns it off. |
| `git_prompt` | `true` | bash, Git Bash and zsh: show the branch, with icons in front of its name, in the shell prompt ([how](git-branch.md#in-the-prompt)). `false` leaves your prompt alone. |
| `git_prompt_icons` | `"\uf113 \ue725"` | The icons for `git_prompt`: up to 16 characters, no control characters. `""` shows just the branch name. |

More in [Shells](shells.md), which also explains profiles.

### Profiles

Named ways to start a shell, as a list of `[[profiles]]` tables at the end of the
file:

```toml
default_profile = "work"

[[profiles]]
name  = "work"
shell = "pwsh"                 # the same values as `shell`
cwd   = 'C:\work'              # the folder to start in
env   = { EDITOR = "nvim" }    # extra environment variables
title = "Work"                 # shown instead of the shell's name
shell_args = ["-NoLogo"]       # unset: the arguments that suit the shell
theme = "dracula"              # the colors of this profile's panes

[[profiles]]
name  = "zsh"
shell = "zsh"
```

Only `name` and `shell` are needed. The first nine profiles open in a new tab with
`new_tab_profile_1` to `new_tab_profile_9` (see [Shortcuts](shortcuts.md)) or from
the right-click menu, and `mittens --profile work` starts one. Which one wins: a
profile named on the command line, then `--shell`, then `default_profile`, then
`shell`.

`theme` takes the same values as the [`theme` setting](appearance.md#themes) and colors
only the panes started from the profile, so a shell on a server can look
different from a local one. `[colors]` does not apply on top of it; the title
bar and the lines between panes keep the window's colors.

## Font

| Key | Default | |
|---|---|---|
| `font_family` | `"Cascadia Mono"` | The font. Must be monospaced. |
| `fallback_fonts` | `[]` | Fonts tried, in order, for characters `font_family` lacks. Icons already work without it. |
| `font_size` | `12.0` | In points, 4 to 96. Ctrl+= / Ctrl+- change it while running. |
| `color_emoji` | `true` | Emoji in color. `false` draws them in the color of the text. |

## Typography

| Key | Default | |
|---|---|---|
| `line_height` | `1.0` | The height of a line as a multiple of what the font asks for, 0.8 to 2.5. The text stays in the middle of the taller line. |
| `letter_spacing` | `0.0` | Extra pixels between letters, -4 to 20 (negative squeezes). |

## Window

| Key | Default | |
|---|---|---|
| `padding` | `6` | Pixels around the text. A program that paints its own background (nvim) keeps it there: the margin takes the color of the cells next to it. Above and below, the blocks of a status line or tab line are not stretched: there the margin takes the line's most common color. |
| `columns`, `rows` | `110`, `30` | The size the window starts with, in cells. |
| `dark_title_bar` | `true` | Dark Windows title bar (when `title_bar = "native"`). |
| `title_bar` | `"hover"` | `"hover"`: no title bar until the pointer rests at the top edge. `"native"`: the usual Windows one. `"none"`: no title bar at all ([the ways back](settings.md#no-title-bar)). |
| `title_bar_delay` | `100` | Milliseconds the pointer must rest at the top edge before the bar slides in (0 to 5000). |
| `title_bar_hide_delay` | `250` | Milliseconds after the pointer leaves before the bar slides away (0 to 5000). |
| `title_bar_animation` | `160` | Milliseconds the bar takes to slide in or out; `0` shows and hides it at once (0 to 2000). |
| `opacity` | `100` | How solid the window is, in percent (20 to 100). Below 100 it is see-through, text included ([Transparency](settings.md#transparency)). |
| `opaque_when_focused` | `false` | Keep a see-through window solid while you are typing in it. |
| `dropdown` | `true` | `false`: no drop-down window; `--dropdown` then opens a normal one. |
| `dropdown_hotkey` | ``"win+`"`` | The key of the [drop-down window](getting-started.md#drop-down-window) (`--dropdown`). It needs `ctrl`, `alt` or `win`, or is an F key, like `"ctrl+alt+space"` or `"f9"`. |
| `dropdown_height` | `50` | How much of the screen's height the drop-down window takes, in percent (20 to 100). |
| `dropdown_animation` | `150` | Milliseconds it takes to slide; `0` shows and hides it at once (0 to 2000). |
| `tab_bar` | `"auto"` | `"auto"` shows the tab bar with two or more tabs; `"always"`, `"never"`. |
| `inactive_pane_dim` | `0.25` | How much the text of panes you are not typing in fades, 0 (not at all) to 1 (invisible). |

## Cursor

| Key | Default | |
|---|---|---|
| `cursor_style` | `"beam"` | `"block"`, `"beam"` (a thin line) or `"underline"`. A program can change it while it runs. |
| `cursor_thickness` | `0` | Width of the beam in pixels. `0` makes it half a cell wide. |
| `cursor_trail` | `3` | The cursor trail (kitty's smear). Milliseconds the cursor must stay at its new place before the trail follows it. `0` turns the trail off. 0 to 10000. |
| `cursor_trail_decay` | `[0.1, 0.4]` | Seconds the front and the back of the trail take to catch up. The second number must not be smaller than the first. |
| `cursor_trail_start_threshold` | `2` | Jumps of up to this many cells get no trail. |
| `cursor_trail_thickness` | `2` | Pixels. `0` makes it as big as the cursor, like kitty's. |
| `cursor_trail_color` | `"#ffffff"` | `"#rrggbb"`, or `"cursor"` for the cursor's color. |

See [Appearance](appearance.md) for how the trail behaves.

## Mouse

| Key | Default | |
|---|---|---|
| `copy_on_select` | `false` | Copy to the clipboard as soon as the mouse button is let go. |
| `right_click` | `"menu"` | `"menu"`: a right click opens [the menu](settings.md#the-right-click-menu). `"paste"`: it copies the selection if there is one, otherwise pastes. `"none"`: does nothing. With `"paste"` or `"none"`, Ctrl+right-click still opens the menu. |
| `smooth_scroll` | `true` | A touchpad or a fine wheel moves the scrollback by pixels. `false`: by whole lines. See [Scrolling](mouse.md#scrolling). |

See [Mouse and clipboard](mouse.md).

## Terminal

| Key | Default | |
|---|---|---|
| `scrollback` | `10000` | Lines kept above the screen. |
| `osc52` | `"write"` | Programs may put text on the clipboard with an escape code (OSC 52). `"write"` allows that, `"read-write"` lets them read it too, `"off"` neither. |
| `bell` | `"flash"` | `"flash"` (the taskbar button while mittens isn't in front, and a `!` in the tab of a pane in the background that rang it or sent a notification such as `OSC 9;done`, until you go to that tab), `"sound"`, `"both"` (flash and sound), `"none"`. |
| `kitty_keyboard` | `false` | Lets programs ask for the kitty keyboard protocol: Ctrl+I apart from Tab, Shift+Enter, key releases. See [The kitty keyboard protocol](kitty-keyboard.md). |

## Renderer

| Key | Default | |
|---|---|---|
| `renderer` | `"auto"` | `"auto"`: the GPU (Direct3D 11), falling back to GDI. `"gpu"` or `"gdi"` forces one. |

## Colors

`theme` picks a color theme by name; the `[colors]` table puts colors on top of
it. See [Appearance](appearance.md#themes) for the themes.

| Key | Default | |
|---|---|---|
| `theme` | `""` | A bundled theme, one of your own in the `themes` folder, or a path to a theme file. Empty: mittens' own colors. |

The `[colors]` table. Colors are `"#rrggbb"`. An unknown key here is an error.
Everything is optional: what you leave out comes from the theme (or from
mittens). `color0` to `color15` set one palette entry, like kitty (`color1` is
red).

```toml
[colors]
foreground = "#d8dee9"
background = "#14161b"
cursor     = "#ffffff"
# black, red, green, yellow, blue, magenta, cyan, white, then the bright ones
palette = [
  "#1d2027", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#c8ccd4",
  "#5c6370", "#ef8189", "#a9d48a", "#f0d08f", "#7cc0f7", "#d68ef0", "#6fcbd6", "#ffffff",
]
# or one entry:
color1 = "#ff5555"
```

A color that is exactly one of mittens' own defaults doesn't count as a choice
when a theme is set. The first config file mittens wrote listed all of them, and
that must not hide the theme you pick later.

## Shortcuts

The `[keys]` table maps a key combination to a command. See [Shortcuts](shortcuts.md).

## For developers

Each group is a struct in its own file under `src/config/`, written with the
`settings!` macro (`group.rs`): one line per setting gives the field, its TOML
key and its default, and the macro makes the struct, `Default` and the list of
keys. `template.rs` is the commented file written on first start; tests check
that it loads to exactly the defaults, that it mentions every key, and that no
key is in two groups. `edit.rs` changes one line of a user's file in place.
To add a setting: add the line to its group, document it in `template.rs` and
here (a test fails if this page doesn't mention it), and use it from
`cfg.<group>.<field>`.
