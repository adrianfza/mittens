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
  font first with `fallback_fonts = ["Cascadia Code NF"]`. Emoji are drawn in one
  color for now (color emoji come with DirectWrite, see the [roadmap](roadmap.md)).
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

## Colors

The `[colors]` table: `foreground`, `background`, `cursor` and the 16-color
`palette`. See [Configuration](configuration.md#colors). Programs that set their
own colors (256-color and truecolor) are drawn as they ask. A program that
changes the background (OSC 11) in a window with a single pane changes the
whole window's background; with several panes the window keeps the theme's.

Text in panes you are not typing in fades toward the background by
`inactive_pane_dim`.

## The cursor

`cursor_style` is `block`, `beam` or `underline`; programs can change it while
they run. The cursor of a pane that isn't focused is a hollow block.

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
every pane runs its own shell. The lines between panes are box-drawing
characters, so they line up with the text grid exactly. The line next to the
focused pane has the cursor's color. The tab bar shows with two or more tabs
(`tab_bar`). Keys: [Shortcuts](shortcuts.md).
