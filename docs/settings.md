# The Settings window and the right-click menu

Two ways to change settings without editing a file. Both write into `config.toml`
([Configuration](configuration.md)), change only the lines of what you changed and
keep your comments.

## The right-click menu

Right-click in the terminal:

| Entry | What it does |
|---|---|
| Copy, Paste, Select All, Find… | The same as their [shortcuts](shortcuts.md). Copy is gray until text is selected |
| New Tab, Split Right, Split Down, Close Pane | Tabs and panes |
| New Tab with Profile | Only when the config has `[[profiles]]`: the first nine |
| Theme | One of the bundled color themes (`theme`) |
| Transparency | Off, Low, Medium, High (`opacity`), and Solid while typing in it (`opaque_when_focused`) |
| Cursor | Line, Block, Underline (`cursor_style`) and Trail when it jumps (`cursor_trail`) |
| Tab bar | Auto (two or more tabs), Always, Never (`tab_bar`) |
| Title bar | Hidden until hover, Windows title bar, No title bar (`title_bar`). Not in the drop-down window |
| Copy on select | `copy_on_select` |
| Settings… | The Settings window |
| Open config file | `config.toml`, written from the template if it isn't there |
| Window | Restore, Move, Size, Minimize, Maximize, Copy Title, Save Layout, Open Layout at Start |
| New Window, Close Window | |

- A program that uses the mouse (nvim with the mouse on, htop, tmux) gets your
  right clicks itself. **Shift+right-click** opens the menu there.
- Would you rather have a right click paste? Settings, Mouse, Right click
  (`right_click = "paste"`). The menu is then on **Ctrl+right-click**.
- From the keyboard: **Ctrl+Shift+M** (`menu`).

## The Settings window

Open it with **Ctrl+Shift+,** (the `settings` command), or right-click and choose
**Settings…**.

| Page | What is on it |
|---|---|
| Looks | Theme, transparency, cursor, cursor trail, fading of the other panes, dark Windows title bar |
| Text | Font (the installed fixed-width fonts, or type a name), size, line height, letter spacing, color emoji |
| Window | Title bar, tab bar, space around the text, starting size |
| Drop-down | Whether it is allowed, its key, height and slide time |
| Mouse | Right click, copy on select, smooth scrolling |
| Terminal | Shell, scrollback, bell, clipboard access for programs, renderer, git branch, kitty keyboard |
| Keys | Every command and its shortcut (to change them: `[keys]` in the config file) |
| About | Version, where the config file is, and a button that opens its folder |

**Apply** writes and keeps the window open, **Save** writes and closes, **Cancel**
(or Esc) closes without writing. **Open config file** opens `config.toml` in your
editor.

A value that can't be used (a word where a number goes) is named in a message, and
nothing is written. Most settings apply at once. The renderer and the starting size
apply to the next start, and a new shell to new panes.

## Transparency

`opacity` makes the whole window see-through, text included, like mintty (kitty
fades only the background). `opaque_when_focused = true` keeps the window solid
while you are typing in it.

A window that is already drawing with the GPU can't become see-through. mittens
then says "Transparency shows in new windows": open a new one. A window that
started with transparency can be changed at any time, and a window without it
draws exactly as fast as before.

## No title bar

`title_bar = "none"` removes the title bar completely: nothing slides in at the
top. The ways around the window, and back:

- **Right-click** in the terminal: the menu has **Title bar** and everything else.
  In nvim, htop and other programs that use the mouse, hold **Shift**.
- **Ctrl+Shift+,** opens the Settings window, **Ctrl+Shift+B** brings back the
  hidden title bar.
- **Alt+drag** moves the window; its edges still resize it.

In this mode a right click opens the menu whatever `right_click` says, so there is
always a way back.

## Speed

Nothing here is on the path from a key press to the screen, and nothing is built at
startup: the menu is made when you right-click and the window when you open it. The
drop-down window costs nothing unless mittens is started with `--dropdown`, and
while it is hidden nothing is drawn. `dropdown = false` turns it off altogether:
`--dropdown` then opens a normal window.
