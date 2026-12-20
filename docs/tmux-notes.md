# Notes on tmux

What tmux does in the areas mittens touches, what mittens does about each, and what is
left. tmux is a terminal multiplexer that runs inside a terminal; mittens is a terminal. Many
tmux features exist because a terminal could not do them (sessions that survive closing the
window, panes inside a plain console). mittens does the same jobs in the window itself, so
only some of them carry over.

The search and copy-mode facts below were read from the tmux manual
(<https://man.openbsd.org/tmux>) in December 2026. The rest of tmux is well known and was not
re-read for this page.

## How tmux searches

In copy mode (`prefix [`) you move around the scrollback with the keyboard and search it.

| tmux | What it does | mittens |
|---|---|---|
| `search-forward`, `search-backward` (vi keys `/` and `?`) | Look for a **regular expression** | `Alt+R` in the search box |
| `search-forward-text`, `search-backward-text` | Look for plain text | The default of the box |
| `search-forward-incremental`, `search-backward-incremental` (emacs `C-s`, `C-r`) | Matches update as you type; pressing the key again with an empty box reuses the last text | Matches always update as you type; the box starts empty, or with the selection |
| `search-again`, `search-reverse` (`n`, `N`) | Repeat the last search, forwards or backwards | Enter / Shift+Enter, F3 / Shift+F3 while the box is open |
| `wrap-search` option (default on) | Searches wrap around the end of the pane | Always wraps |
| The `[3/120]` indicator in the corner | Where you are among the matches | "3/17" in the box, "10000+" when capped |
| `search-reset` | The next incremental search starts at the cursor | No equivalent: the box searches the whole scrollback at once |

What tmux does that mittens does not (yet): the last search survives leaving the box and
`n`/`N` keep working in copy mode; a history of earlier searches.

## Other copy-mode ideas

| tmux | What it does | mittens |
|---|---|---|
| `next-prompt`, `previous-prompt` | Jump between shell prompts. They need the shell to mark prompts with `OSC 133`. `-o` jumps to the start of the command's output instead | **Missing.** The best candidate to add next: see below |
| `copy-pipe-output` | Copy the output of the last command (also by `OSC 133`) | **Missing**, same reason |
| `set-mark`, `jump-to-mark` | Mark a line and return to it | Missing, low value |
| `copy-pipe` and friends | Copy a selection and pipe it to a program | Missing on purpose: mittens does not start programs with what you copied. Copy goes to the clipboard |
| `capture-pane`, `pipe-pane` | Save or stream a pane's text to a file or program | Missing on purpose: a pane's text is not written anywhere unless you pass `--log`, and the log is documented as sensitive ([Privacy](privacy.md)) |

## Panes, windows and layout

| tmux | mittens |
|---|---|
| Split (`split-window`), close, select by direction, resize | Yes: `split_right`, `split_down`, `split_auto`, `close_pane`, `focus_*`, `resize_*` |
| Zoom a pane (`resize-pane -Z`) | Yes: `toggle_zoom` |
| Windows (tabs) with names, move, next/previous, jump by number | Yes: tabs, `move_tab_left` / `move_tab_right`, Alt+1 … Alt+9 |
| `swap-pane`, `rotate-window`, `break-pane`, `join-pane` | Missing: move panes around inside a tab or between tabs |
| `select-layout` presets (even, main-vertical, tiled) | Missing: mittens keeps the tree of splits you made, like kitty's `splits` layout |
| `choose-tree`, `find-window`, `display-panes` (number overlay to pick a pane) | Missing: pick with the mouse or Alt+number |
| `display-popup` (a floating terminal over a pane) | Missing: kitty has overlays; a quake-style window would cover the same use |
| `synchronize-panes` (type into all panes at once) | Missing on purpose for now: it types a password into every shell. If it is added it must be an explicit toggle with a visible marker |

## What the status line shows

| tmux | mittens |
|---|---|
| `monitor-bell`: the window with a bell is marked in the status line | Yes since batch 15: a `!` in the tab, until you go there; since batch 16 a notification (`OSC 9`, `OSC 777;notify`) marks it too |
| `monitor-activity`, `monitor-silence` | Missing. Activity marks are noisy for tabs that print all the time (a build log, a spinner), so they would have to be opt-in |
| Current folder of the pane (`#{pane_current_path}`) in the status line | The git branch of that folder, in the title bar and tab ([The git branch](git-branch.md)); the folder itself is not shown |
| A configurable format language for the status line | No, deliberately: no language to run in the title bar |

## Sessions

tmux's biggest feature, sessions that keep running when the terminal closes and that you
attach to from anywhere, needs a server process outside the window. mittens has no server
and will not get one: a background process that holds your shells and their output is
against the privacy rule and would cost startup time. What can come instead:
**saving and restoring the layout** (tabs, splits, folders and commands, not the output) in a plain
file you can read, see [the feature list](features.md).

## What to add, in order

1. **Prompt marks (`OSC 133`) with `previous_prompt` and `next_prompt`, and "copy the last
   command's output".** A small scanner like the one for the folder
   ([`src/cwd.rs`](internals.md)) can note where each prompt and each output starts. The part
   that needs care is keeping those line positions right when the scrollback is full and old
   lines are dropped. Needs one line of setup per shell, like the folder report.
2. **Swap and rotate panes** (`swap_pane`, `rotate_panes`): a small change to the layout tree.
3. **An opt-in activity mark** for background tabs, next to the bell mark.
4. **Search memory**: remember the last text for the next time the box is opened, in memory only
   (never saved to disk, because what you search for can be a password you just saw).
