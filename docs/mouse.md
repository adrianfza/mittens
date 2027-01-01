# Mouse and clipboard

## Selecting and copying

| Action | What happens |
|---|---|
| Drag with the left button | Select text (reverse colors). Dragging past the top or bottom edge scrolls. |
| Double click | Select a word |
| Triple click | Select the line |
| Ctrl+Alt + drag | Select a rectangle |
| Shift + click | Extend the selection to the pointer |
| Click | Clears the selection |
| Typing | Clears the selection |
| Ctrl+Shift+C or Ctrl+Insert | Copy the selection |
| Ctrl+Shift+A | Select all, scrollback included |

With `copy_on_select = true` the selection is copied as soon as you let go of
the button.

## Scrolling

The wheel and the touchpad scroll back through the pane under the pointer, three
lines for each notch of a wheel. A touchpad sends many movements smaller than a
notch, and the text moves with them pixel by pixel, so it can stop between two
lines; the first and the last row then show in part. Typing, a page scroll, a
search or a resize puts the view back on whole lines.

A wheel with notches moves three lines at once, without an animation: nothing
here adds a delay between the wheel and the screen. `smooth_scroll = false` moves
by whole lines for the touchpad too.

In less, vim and other programs on the alternate screen, and in programs that use
the mouse, the wheel is sent to the program as before.

## Pasting

Ctrl+Shift+V, Shift+Insert and the middle button paste. Programs that asked for
bracketed paste get it (so an editor doesn't auto-indent pasted text).

A **right click** opens [the menu](settings.md#the-right-click-menu), where Copy
and Paste are at the top. With `right_click = "paste"` it follows the Windows
Terminal habit instead: with a selection it copies it (and clears the selection),
without one it pastes; `"none"` does nothing. In a program that uses the mouse,
Shift+right-click is yours.

## Links

Hold **Ctrl** with the pointer on a web address (`http://`, `https://`, `ftp://`):
the address is underlined and the pointer turns into a hand. Ctrl+click opens it in
your browser (or use [Hints](hints.md) and leave the mouse alone). Other kinds of
address are never opened, and pointing at one looks nothing up, on disk or on the
network. In a program that has taken the mouse, hold Ctrl+Shift.

## Programs that use the mouse

nvim, tmux, htop, less and others ask the terminal for mouse events. While a
program has asked, clicks, drags and the wheel go to the program (as the
terminal's mouse reports: normal, button-drag and any-motion modes, in the
old X10 format, UTF-8 or SGR) and not to the selection. Hold **Shift** to select
text anyway.

Clicking a pane that doesn't have focus only focuses it; the click is not
sent to its program. Focus changes are reported to programs that asked for
them (nvim's `FocusGained`).

## Splits and tabs

Click a pane to focus it, drag a line between panes to resize, click a tab to
switch to it, middle-click a tab to close it. The wheel scrolls the pane under
the pointer, focused or not.

## Programs and the clipboard (OSC 52)

A program can put text on your clipboard with an escape code, which is how
copying works over ssh and inside tmux. `osc52 = "write"` allows that (the
default), `"read-write"` also lets programs read the clipboard, `"off"` allows
neither.

## For developers

- `src/mouse.rs` has the click counter (`Clicks`) and the encoding of mouse
  reports for the program.
- `src/select.rs` has the selection: finding the word or line under a cell,
  starting and extending, the text of a selection, links under a cell.
- `src/win/app/pointer.rs` is the window side: which button does what, the
  capture of the pointer during a drag, the timer that scrolls while you hold
  a selection past the edge, the right click and the cursor shape.

The first two are platform-independent and unit-tested. The window side is
covered by the `mouse-*` and `select-*` screenshot scenarios.
