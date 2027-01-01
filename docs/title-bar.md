# The title bar

By default (`title_bar = "hover"`) mittens has **no title bar**: the terminal
fills the whole window, like the Zen browser hides its toolbar. When you want
the bar, rest the pointer at the very top of the window. After a short wait
(`title_bar_delay`, 100 ms) a thin bar slides down over the top of the window
(`title_bar_animation`, 160 ms) with the title and the minimize, maximize and
close buttons. When the pointer leaves it, the bar waits (`title_bar_hide_delay`,
250 ms) and slides away again. Coming back before that keeps it.

## How it moves

The bar is a spring: it starts quickly and settles into place without
overshooting. It is never "restarted": if you leave while it is still sliding in,
it turns around from where it is, and if you point at it while it slides away it
turns around too, so nothing jumps or flickers. Each frame is drawn from the
clock, not from a count of frames, so a late frame makes a bigger step instead
of making the bar slower. While it moves, frames are timed by the display
(`DwmFlush`, the same thing the compositor waits for), and the bar does not
use the CPU when it is still. `title_bar_animation = 0` turns the slide off and
shows and hides the bar at once.

So that it isn't annoying:

- Moving the pointer *across* the top edge doesn't show it; the pointer has to
  rest there for the whole delay.
- A few pixels below the bar count as the bar (so the pointer slipping off its
  lower edge doesn't start the hide), but not more: the text under it is yours.
- While a mouse button is held (selecting text, dragging a divider) the bar
  doesn't start to show.
- The bar covers the first line of text while it is shown, but it doesn't move
  the text: the terminal is not resized when the bar comes and goes.

## What you can do with the bar

- **The icon** at the left is mittens' own ([The program icon](appearance.md#the-program-icon)).
  It is part of the bar, so you can drag by it too.
- **Drag** the bar to move the window. Dragging it to a screen edge snaps it
  like any window. **Double click** it to maximize or restore.
- The **buttons** minimize, maximize (restore, when maximized) and close. The
  one under the pointer lights up, close in red. The bar is 32 pixels tall (at
  100% scale) and each button is as tall as the bar, like in Windows. Their
  pictures are drawn as lines, so they sit exactly in the middle of the button.
- **Snap layouts (Windows 11).** Rest the pointer on the maximize button for a
  moment and Windows shows its snap layouts; pick a place and the window
  goes there. The bar stays while you choose. It is Windows' own flyout, not
  drawn by mittens, and it only appears while the bar is up. If it never shows,
  check *Settings, System, Multitasking, Snap windows, Show snap layouts when I
  hover over a window's maximize button*. `Win+Z` opens the same layouts from
  the keyboard. Clicking the button still maximizes and restores.
- **The git branch.** When the shell is in a git repository, its branch is shown
  at the right of the bar, in the accent color, left of the buttons ([The git
  branch](git-branch.md)). A long title is cut before it reaches it, and a
  narrow window leaves it out.
- The edges of the window resize it, as usual, even though there is no frame
  to see.
- **Right click** the bar for the menu.

## The menu

A right click on the bar opens the same settings as a
[right click in the terminal](settings.md#the-right-click-menu), with the window
first. The first group is the system menu of Git Bash (mintty): Restore, Move,
Size, Minimize, Maximize. Then:

| Entry | What it does |
|---|---|
| Copy Title | Copies the title to the clipboard |
| Theme, Transparency, Cursor | Looks (`theme`, `opacity`, `cursor_style`, `cursor_trail`) |
| Tab bar | Auto (two or more tabs), Always, Never (`tab_bar`) |
| Title bar | Hidden until hover, the Windows title bar, or none (`title_bar`) |
| Copy on select | On or off (`copy_on_select`) |
| Settings… | The [Settings window](settings.md#the-settings-window) |
| Open config file | Opens `config.toml` (written from the template if it isn't there) |
| New Tab with Profile | Only when the config has `[[profiles]]`: the first nine, each in a new tab |
| Save Layout | Saves the tabs, splits and folders ([Your usual layout](getting-started.md#your-usual-layout)) |
| Open Layout at Start | Opens the saved layout when mittens starts (`startup_session`); saves one first if there is none |
| New Window | Starts another mittens with the same config file, without the saved layout |
| Close | Closes the window (Alt+F4) |

The settings in the menu apply at once **and are saved** into `config.toml`:
only that one line changes; your other lines, comments and their order stay.
If the file can't be changed (it has a mistake, or is read-only) the setting
still applies to the open window and you hear a beep. Switching the title bar
mode while running resizes the terminal a little, because the native bar takes
room that the hidden one doesn't.

`title_bar = "none"` takes the bar away completely: [No title
bar](settings.md#no-title-bar).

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

## If the bar still feels slow

The delays and the slide are in `config.toml` (they apply when you save the file):

```toml
title_bar_delay = 100        # 0 shows the bar the moment the pointer touches the top edge
title_bar_hide_delay = 250
title_bar_animation = 160    # 0 = no slide
```

A `config.toml` that was written by an older version has the old values
(`title_bar_delay = 350`, `title_bar_hide_delay = 600`) as real lines, and they
win over the new defaults: change them or delete the two lines.

## Compared with Zen

The idea comes from the Zen browser's compact mode, which shows its toolbar when
the pointer touches the edge. Zen's manual doesn't give numbers, but its
preferences do (as listed by DeepWiki's summary of the Zen source): the reveal
delay `zen.view.compact.hover-hack-delay` is 0 by default, the pointer may go 250 px
sideways and 150 px up or down past the window's edge before what is shown
collapses, sidebar changes are animated (`zen.view.compact.animate-sidebar`), and
its pop-ups move with springs. A user in a Zen discussion reports a hide-after-hover
time of 1000 ms.

mittens takes the idea, not the numbers: a short rest, a small tolerance zone and a
slide. It hides faster (250 ms) and its tolerance is small (10 px at 100% scale),
because the bar covers text. Zen's spring values and curves were not found, so the
spring here is a standard critically damped one, chosen by eye.

## For developers

- `src/titlebar.rs`: `Reveal`, the state machine that decides when the bar is
  shown, together with the spring that says how far it has slid (fed with the
  pointer position and the time, so it is tested without a window), `spot()`,
  which says what the pointer is on (`Away`, `Edge`, `Near`, `Bar`), and `bar()`,
  which builds the bar as terminal output. The bar is a hidden terminal drawn like
  the tab bar, so it uses the same fonts and icons.
- The slide is only a vertical offset when the frame is put together
  (`Geom.title_shift`): the bar is built once when it shows, and the frames of
  the slide don't rebuild it. Its rectangles are kept apart from the dividers
  (`title_fills`, `title_top`) so they can be moved.
- `src/win/app/pacer.rs`: a thread that is started the first time the bar moves.
  It waits for the compositor (`DwmFlush`) and posts one message per frame while
  the bar slides, and sleeps otherwise. If it can't start, or its ticks stop, the
  timer that polls the pointer draws the frames instead.
- `src/menu.rs`: the list of menu entries, which are ticked or grayed out, and
  which line of the config each one writes. Tested.
- `src/config/edit.rs`: `set_key` changes one line of the user's text.
- `src/win/app/titlebar.rs`: the Windows part. The window keeps the usual
  overlapped style, which gives it its shadow, snapping and animations, but
  `WM_NCCALCSIZE` says the whole window is client area. `WM_NCHITTEST` then
  answers for the frame: borders resize, the bar moves the window. The menu is
  a normal Windows pop-up menu, shown while the app is *not* borrowed (its
  message loop would otherwise find the app busy).
- Snap layouts: over the maximize button (only while the bar is up) `WM_NCHITTEST`
  answers `HTMAXBUTTON`, which is what makes Windows 11 show its flyout. From then
  on the mouse over that button arrives as non-client messages: `WM_NCMOUSEMOVE`
  lights the button up, `WM_NCLBUTTONDOWN` (and `WM_NCLBUTTONDBLCLK`) is taken
  and remembered as a press, `WM_NCLBUTTONUP` turns it into `SC_MAXIMIZE` or
  `SC_RESTORE` through the same `click()` the other buttons use. Right click on
  it opens the menu like on the rest of the bar. Minimize and close stay
  ordinary client area. The flyout is a window of its own, so while the pointer
  is in it the window under the pointer is not ours; `bar_pointer()` counts a
  pointer that went from the maximize button into the flyout, and is still inside
  the frame of the window, as still on that button, so the bar does not slide
  away under the flyout.
- The bar is an *overlay* in the scene: drawn after everything else, so the
  text of the first line can't show through (the GPU renderer draws all
  backgrounds before all text, so a plain pane on top wasn't enough).

The screenshot scenarios `titlebar-*` check that passing the edge shows
nothing, resting shows the bar, the close button lights up, the menu opens,
the bar goes away, and that picking menu entries saves the config.
`titlebar-slide` films the top of the window at 60 frames a second (needs
`ffmpeg`) and checks that the bar grows and shrinks over several frames,
evenly and without a jump. `titlebar-maximize` lights the maximize button and
clicks it, then reads Wine's message trace: the hit test answered `HTMAXBUTTON`,
the press and release arrived as non-client messages and became `SC_MAXIMIZE`,
and the window got `SIZE_MAXIMIZED`. They run
under Wine, which has no window manager, so snapping and the Windows 11
snap-layout flyout itself were not tried there: that needs a real Windows 11 PC.
