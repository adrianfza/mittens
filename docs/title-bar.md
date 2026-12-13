# The title bar

By default (`title_bar = "hover"`) mittens has **no title bar**: the terminal
fills the whole window, like the Zen browser hides its toolbar. When you want
the bar, rest the pointer at the very top of the window. After a short wait
(`title_bar_delay`, 350 ms) a thin bar shows over the top of the window with
the title and the minimize, maximize and close buttons. When the pointer leaves
it, the bar waits (`title_bar_hide_delay`, 600 ms) and hides again. Coming back
before that keeps it.

So that it isn't annoying:

- Moving the pointer *across* the top edge doesn't show it; the pointer has to
  rest there for the whole delay.
- While a mouse button is held (selecting text, dragging a divider) the bar
  doesn't start to show.
- The bar covers the first line of text while it is shown, but it doesn't move
  the text: the terminal is not resized when the bar comes and goes.

## What you can do with the bar

- **Drag** the bar to move the window. Dragging it to a screen edge snaps it
  like any window. **Double click** it to maximize or restore.
- The **buttons** minimize, maximize (restore, when maximized) and close. The
  one under the pointer lights up, close in red. The bar is 32 pixels tall (at
  100% scale) and each button is as tall as the bar, like in Windows. Their
  pictures are drawn as lines, so they sit exactly in the middle of the button.
- The edges of the window resize it, as usual, even though there is no frame
  to see.
- **Right click** the bar for the menu.

## The menu

The first group is the system menu of Git Bash (mintty): Restore, Move, Size,
Minimize, Maximize. Then:

| Entry | What it does |
|---|---|
| Copy Title | Copies the title to the clipboard |
| Tab bar | Auto (two or more tabs), Always, Never (`tab_bar`) |
| Title bar | Hidden until hover, or the Windows title bar (`title_bar`) |
| Cursor trail | On or off (`cursor_trail`; on means `3`) |
| Copy on select | On or off (`copy_on_select`) |
| Theme | One of the bundled color themes, or mittens' own colors (`theme`) |
| Options… | Opens `config.toml` (written from the template if it isn't there) |
| New Tab with Profile | Only when the config has `[[profiles]]`: the first nine, each in a new tab |
| New Window | Starts another mittens with the same config file |
| Close | Closes the window (Alt+F4) |

The settings in the menu apply at once **and are saved** into `config.toml`:
only that one line changes; your other lines, comments and their order stay.
If the file can't be changed (it has a mistake, or is read-only) the setting
still applies to the open window and you hear a beep. Switching the title bar
mode while running resizes the terminal a little, because the native bar takes
room that the hidden one doesn't.

## The Windows title bar

`title_bar = "native"` gives the ordinary Windows title bar all the time (dark
when `dark_title_bar = true`). Use it if you prefer it, or if something about
the frameless window doesn't work on your setup, and tell me what it was.

### Getting back to the hidden title bar

The Windows title bar has no mittens menu, so there are three ways back (the
setting is saved, so it is the same the next time you start):

- **Ctrl+Shift+B** switches between the hidden and the Windows title bar
  (`toggle_title_bar`).
- Right-click the Windows title bar (or press Alt+Space): the system menu has
  two entries at the bottom, **Hidden title bar on / off** and **mittens menu...**,
  which opens the same menu as the hidden bar's, with all the settings.
- **Ctrl+Shift+M** opens that menu from the keyboard (`menu`) in either mode.

You can also set `title_bar = "hover"` in `config.toml`; the open window follows
when you save the file.

## For developers

- `src/titlebar.rs`: `Reveal`, the state machine that decides when the bar is
  shown (fed with the pointer position and the time, so it is tested without a
  window), and `bar()`, which builds the bar as terminal output. The bar is a
  hidden terminal drawn like the tab bar, so it uses the same fonts and icons.
- `src/menu.rs`: the list of menu entries, which are ticked or grayed out, and
  which line of the config each one writes. Tested.
- `src/config/edit.rs`: `set_key` changes one line of the user's text.
- `src/win/app/titlebar.rs`: the Windows part. The window keeps the usual
  overlapped style, which gives it its shadow, snapping and animations, but
  `WM_NCCALCSIZE` says the whole window is client area. `WM_NCHITTEST` then
  answers for the frame: borders resize, the bar moves the window. The menu is
  a normal Windows pop-up menu, shown while the app is *not* borrowed (its
  message loop would otherwise find the app busy).
- The bar is an *overlay* in the scene: drawn after everything else, so the
  text of the first line can't show through (the GPU renderer draws all
  backgrounds before all text, so a plain pane on top wasn't enough).

The screenshot scenarios `titlebar-*` check that passing the edge shows
nothing, resting shows the bar, the close button lights up, the menu opens,
the bar goes away, and that picking menu entries saves the config. They run
under Wine, which has no window manager, so snapping and the Windows 11
snap-layout flyout were not tried there.
