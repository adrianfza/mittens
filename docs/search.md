# Search

Ctrl+Shift+F opens a small box at the top right of the pane. Type what you
are looking for: every match on the screen and in the scrollback is marked, and
the box says which one you are on ("3/17").

| Key | What happens |
|---|---|
| Ctrl+Shift+F | Open the box (again to close it). If text is selected, the first line of it is filled in. |
| Typing | Changes the text; the matches follow at once |
| Enter, Up, F3 | The next older match (it wraps around) |
| Shift+Enter, Down, Shift+F3 | The next newer match |
| Alt+R | Switch between plain text and a [regular expression](#regular-expressions) (the box then says "Regex:") |
| Page Up, Page Down | Scroll the pane a page |
| Backspace | Delete the last character |
| Ctrl+Backspace, Ctrl+W | Delete the last word |
| Ctrl+U | Empty the box |
| Ctrl+Shift+V, Shift+Insert | Paste into the box (the first line of the clipboard) |
| Escape | Close the box; the marks go away |

The box sits at the top right of the pane. When the hidden title bar slides
down over the top of the window, the box slides down with it, under the bar
(same speed, no overlap), and comes back up when the bar goes.

The match you are on is drawn in the accent color; the others have a tinted
background. The pane scrolls to put the match in view, in the middle of the
screen when it had to move.

Ctrl+Shift+Home and Ctrl+Shift+End scroll to the oldest line and back to the
newest one (`scroll_top` and `scroll_bottom`). In programs that use the
alternate screen (less, vim) those keys go to the program instead.

## What it matches

- The text is **literal** (until you press Alt+R): `.`, `*`, `(` and the rest have no special meaning.
- **Smart case**: a text in lower case ignores the case ("cargo" finds
  "Cargo"); one capital letter makes it exact ("Cargo" does not find "cargo").
- A line that wrapped at the edge of the window is searched as one line, so a
  word cut by the wrap is still found.
- At most 10 000 matches are marked (the box shows "10000+") and the text can
  be 200 characters long.
- When the pane has an alternate screen (less, vim), only that screen is
  searched: it has no scrollback.

While the box is open, **nothing you type goes to the shell**, and the box
closes when you change tab or pane. New output makes the matches update (at
most about eight times a second, so a program that prints a lot is not slowed
down).

## Regular expressions

Alt+R turns the text in the box into a regular expression, the way `/` does in tmux's copy
mode (tmux's `search-forward-text` is the plain one). The syntax is the one of Rust's
`regex` library: classes (`[0-9]`, `\d`, `\w`), repeats (`+`, `*`, `{2,4}`), groups and `|`,
and flags such as `(?i)`; no look-around and no back-references.

- A pattern that does not parse (`(`, `[a`) shows "bad pattern" in the box and marks
  nothing. Keep typing: it is checked again with every character.
- Smart case still applies, and it looks at the whole pattern, so `\S+` (a capital) is
  exact-case. Write `(?i)` to ask for the other way.
- The screen is searched cell by cell, not line by line: use `(?m)^` for "start of a line".
  `$` does not mark the end of a line.
- A pattern that is too big to build (`(\w{500}){500}`) is called bad instead of being tried.
- Switching back to plain text keeps what you typed.

## Privacy

What you type in the box stays in memory for as long as the box is open: it is
not saved, not put in the clipboard and not written to the `--log` file. (The
log records what is sent to the shell, and the box sends nothing.)

## For developers

`src/search.rs` is the part that needs no window: [`Search`] holds the text and
the matches of the grid, recomputed from the whole grid with alacritty's
`RegexIter` (the text is escaped, so it is a literal, unless regex mode is on). It works out which
match you are on and answers `mark_at(point)` with a binary search, which is
what the renderers ask for each cell. `reveal` scrolls a line into view.
`chrome::search_bar` draws the box as one row of text, like the tab bar.

The window side is `win/app/find.rs`: it owns the open box, routes keys, typed
characters and paste into it (`input.rs`), keeps the matches fresh when the
terminal changes (`Terminal::serial` counts the changes) and builds the box as
an overlay (`paint.rs`). Both renderers call `PaneView::marked` for the colors
of each cell.

The screenshot scenario `search` opens the box, types, steps to the next match,
closes it and checks that nothing is left of the box.
