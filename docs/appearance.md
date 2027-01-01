# Appearance

## Fonts, icons and symbols

`font_family` and `font_size` pick the main font. Icons, symbols and borders
work without installing anything:

- **Icons (Nerd Font).** mittens carries Symbols Nerd Font inside the exe (see
  `assets/fonts/LICENSE.md`), so file icons, git symbols and powerline glyphs
  show with any font. Like kitty, an icon followed by a space gets two cells (the
  "icon, space, name" layout of nvim-tree); an icon with no space after it is
  shrunk to fit its cell.
- **Other symbols.** Characters the font doesn't have (checkmarks, emoji,
  Chinese, Japanese, Korean) come from Segoe UI Symbol, Segoe UI Emoji and the
  CJK fonts of Windows, found by reading each font's character map. Put your own
  font first with `fallback_fonts = ["Cascadia Code NF"]`.
- **Color emoji.** Emoji are drawn in color from Windows' own emoji font; see
  [Accents, flags and emoji](unicode.md). `color_emoji = false` draws them in the
  color of the text.
- **Lines and blocks.** Box drawing, blocks, braille, sextants and the powerline
  arrows and half circles are drawn by mittens to fill the cell exactly, so
  borders, tree guides and statusline arrows meet pixel for pixel.

## Line height and letter spacing

```toml
line_height = 1.2       # 1.0 is what the font asks for; 0.8 to 2.5
letter_spacing = 1.0    # extra pixels between letters; -4 to 20
```

Both make the cells bigger (or smaller) and keep the text in the middle of
its cell, so cursors, selections and backgrounds fill the whole cell and the
text doesn't stick to the top. Box drawing and powerline symbols are drawn to
the bigger cell, so lines still touch. The GPU and GDI renderers produce the
same picture.

## Themes

`theme = "nord"` in the config, Theme in the right-click menu or the Looks page of
the [Settings window](settings.md) picks a color theme. The bundled ones (colors as
each project publishes them for terminals):

- Dark: `catppuccin-mocha`, `dracula`, `gruvbox-dark`, `kanagawa`, `nord`,
  `one-dark`, `rose-pine`, `solarized-dark`, `tokyo-night`
- Light: `catppuccin-latte`, `gruvbox-light`, `one-light`, `solarized-light`

Names ignore case, and `_` or a space counts as `-`. A theme sets the foreground,
background, cursor and the 16 palette colors; the `[colors]` table goes on top,
so you can take a theme and change one color:

```toml
theme = "nord"

[colors]
color1 = "#ff5555"      # a brighter red than Nord's
```

**Your own theme** is a file in a `themes` folder next to the config file:
`%APPDATA%\mittens\themes\mine.toml` is `theme = "mine"`. It has the entries of
the `[colors]` table, with no header:

```toml theme-file
foreground = "#e6e1cf"
background = "#0f1419"
color1 = "#f07178"
```

**A kitty theme** can be brought in with one command. kitty has hundreds of them
([kitty-themes](https://github.com/kovidgoyal/kitty-themes) on GitHub, one `.conf` file each):
download the file you like, then run

```text
mittens --import-theme Downloads\Tokyo-Night.conf
```

It reads the `foreground`, `background`, `cursor` and `color0` to `color15` lines, writes
`themes\tokyo-night.toml` next to the config file (the name comes from the file name),
prints the line to put in the config (`theme = "tokyo-night"`) and exits. It never replaces a
theme that is already there, and it never goes online: the file is one you downloaded.
Selection and link colors in the file are not used. Colors written as names (`red`) are
refused with the line number; use `#rrggbb`.

**An Alacritty theme** can be imported the same way from a TOML file.
A file with a `.toml` extension is read as an Alacritty theme.

```text
mittens --import-theme Downloads\Nord.toml
```

The importer reads `colors.primary` foreground and background, `colors.cursor.cursor`,
and the eight named colors in each of `colors.normal` and `colors.bright`.
Use `#rrggbb` or `0xrrggbb` strings. `CellForeground` and `CellBackground` leave
the cursor color unset. Other settings are ignored. Invalid colors are reported
with their key name.

A file of yours with the name of a bundled theme wins over it. `theme` can also
be a path (relative paths start in the config folder). Themes are read when the
config is, so saving the file or the theme applies it to the open window.

## Colors

The `[colors]` table: `foreground`, `background`, `cursor` and the 16-color
`palette`. See [Configuration](configuration.md#colors). Programs that set their
own colors (256-color and truecolor) are drawn as they ask. A program that
changes the background (OSC 11) in a window with a single pane changes the
whole window's background; with several panes the window keeps the theme's.

Text in panes you are not typing in fades toward the background by
`inactive_pane_dim`.

## The cursor

`cursor_style` is `beam` (a thin line, the default), `block` or `underline`;
programs can change it while they run. `cursor_thickness` is the width of the
beam in pixels; the default, `0`, is half a cell. The cursor's color is `cursor`
in `[colors]`, white by default. The cursor of a pane that isn't focused is a
hollow block.

## The cursor trail

Like kitty's `cursor_trail`: when the cursor jumps (pressing Enter, nvim moving
by a page, clicking another pane), a thin white line stretches from where it
was to where it is. The front of it arrives quickly and the back drags behind
and catches up. The rules are kitty's own (read from its source):

- A new cursor position only counts once the cursor has stayed there for
  `cursor_trail` ms, so a program that moves the cursor around while redrawing
  doesn't smear.
- Jumps of up to `cursor_trail_start_threshold` cells get no trail.
- Moving to another pane always gets one.
- The cursor itself is never covered.
- A tab switch or a resize shows no streak.

```toml
cursor_trail = 3                      # ms the cursor must stay put; 0 = off
cursor_trail_decay = [0.1, 0.4]       # seconds for the front and the back to catch up
cursor_trail_start_threshold = 2      # jumps of up to this many cells get no trail
cursor_trail_thickness = 2            # pixels; 0 = as big as the cursor, like kitty's
cursor_trail_color = "#ffffff"        # or "cursor" to use the cursor color
```

It is drawn over the backgrounds and under the text, the same way by both
renderers. The maths is in `src/trail.rs`; the renderers only draw rectangles.

## Splits and tabs

Split a window into panes like kitty's `splits` layout, and keep several tabs;
every pane runs its own shell. The lines between panes are one pixel thick and
reach the edges of the window. The part next to the focused pane, and the
active tab, use the theme's bright blue (`color12`, light blue by default); the
other lines are gray. The tab bar shows with two or more tabs
(`tab_bar`). Each tab shows its git branch after the title when the
tabs have room ([The git branch](git-branch.md)), and a `!` in a yellow color when a pane in
it rang the bell or sent a notification (`bell`; `OSC 9;text` and `OSC 777;notify;...`, whose text is never shown), until you go there. Keys: [Shortcuts](shortcuts.md).

## Transparency

`opacity = 88` makes the window see-through, and `opaque_when_focused = true` keeps
it solid while you type. What to expect: [Transparency](settings.md#transparency).

## The program icon

mittens has an icon: a white mitten with a glowing `>_` prompt on a dark rounded
square. `mittens.exe` carries it, so Explorer, the taskbar, Alt+Tab, the left end of
the [title bar](title-bar.md) and the installer's shortcuts all show it. It holds 16, 24, 32, 48, 64,
128 and 256 pixel pictures, so it is sharp at every Windows scale from 100% to
300%. The window asks for the size that fits its monitor and asks again when you
drag it to a monitor with another scale.

To use your own, replace `assets/icon/mittens.ico` (an `.ico` file whose pictures
are PNG or bitmaps) and build again. Nothing but Cargo is needed. How it gets into
the exe: [Internals](internals.md).

The files in `assets/icon/`:

| File | What it is |
|---|---|
| `mittens.ico` | The icon the build puts in the exe and the installer wears |
| `mittens.png` | The same picture at 256 pixels, for the README |
| `social-preview.png` | 1280 by 640 pixels, the picture GitHub shows when the repository link is shared. GitHub has no way to set it from a script: upload it by hand under *Settings, Social preview* |
