# Shortcuts

Shortcuts are separate from the other settings. They live in the `[keys]` table
of `config.toml`; you only write the ones you want to change:

```toml
[keys]
"ctrl+shift+n" = "new_tab"      # add a key
"ctrl+shift+d" = "none"         # turn a default off
"ctrl+b" = "split_right"
```

A key combination is modifiers and a key joined with `+`: `ctrl`, `shift`, `alt`
and a key such as `t`, `enter`, `tab`, `left`, `pageup`, `f5`, `equal`, `plus`,
`minus`, `1`. A mistake (a command that doesn't exist, a combination with no key)
is shown at the top of the window and the rest still works.

Ctrl+Alt is never used as a shortcut: many keyboard layouts produce AltGr with it.
Ctrl+V is deliberately not paste, because Neovim needs it for visual block mode.

## Defaults

| Keys | Command | Action |
|---|---|---|
| Ctrl+Shift+D, Alt+Shift+= | `split_right` | Split right |
| Ctrl+Shift+E, Alt+Shift+- | `split_down` | Split down |
| Ctrl+Shift+Enter | `split_auto` | Split across the pane's longer side |
| Ctrl+Shift+Arrows | `focus_left` `focus_right` `focus_up` `focus_down` | Focus the pane in that direction |
| Ctrl+Shift+] / [ | `next_pane` `prev_pane` | Next / previous pane |
| Ctrl+Shift+Alt+Arrows | `resize_left` `resize_right` `resize_up` `resize_down` | Resize the pane |
| Ctrl+Shift+Z | `toggle_zoom` | Zoom the pane to fill the tab (again to undo) |
| Ctrl+Shift+W | `close_pane` | Close the pane (the last pane closes the tab) |
| Ctrl+Shift+T | `new_tab` | New tab |
| Ctrl+Shift+Q | `close_tab` | Close the tab |
| Ctrl+Tab / Ctrl+Shift+Tab | `next_tab` `prev_tab` | Next / previous tab |
| Alt+1 … Alt+9, Ctrl+Shift+1 … 9 | `tab_1` … `tab_9` | Go to tab 1 … 9 (9 = the last tab) |
| (none) | `new_tab_profile_1` … `new_tab_profile_9` | New tab running the 1st … 9th profile of `[[profiles]]` (see [Configuration](configuration.md#profiles)) |
| Ctrl+Shift+PageUp / PageDown | `move_tab_left` `move_tab_right` | Move the tab left / right |
| Ctrl+Shift+C, Ctrl+Insert | `copy` | Copy the selection |
| Ctrl+Shift+V, Shift+Insert | `paste` | Paste |
| Ctrl+Shift+A | `select_all` | Select all text in the pane, scrollback included |
| Ctrl+= / Ctrl+- / Ctrl+0 | `font_bigger` `font_smaller` `font_reset` | Bigger / smaller / reset font |
| Shift+PageUp / PageDown | `scroll_page_up` `scroll_page_down` | Scroll back a page |
| Ctrl+Shift+Home / End | `scroll_top` `scroll_bottom` | Scroll to the oldest line / back to the newest |
| Ctrl+Shift+F | `search` (also `find`) | Search the text of the pane, scrollback included (see [Search](search.md)) |
| Ctrl+Shift+H | `hints` (also `open_url_with_hints`) | Label the links, paths, hashes and addresses on screen, to open, copy or type one (see [Hints](hints.md)) |
| Ctrl+Shift+S | `save_layout` | Save the tabs, splits and folders, to open them again ([Your usual layout](getting-started.md#your-usual-layout)) |
| (none) | `toggle_tab_bar` | Show or hide the tab bar |
| Ctrl+Shift+B | `toggle_title_bar` | Hidden title bar or the Windows one (saved in the config). With `title_bar = "none"` it brings the hidden one back |
| Ctrl+Shift+M | `menu` | The [right-click menu](settings.md#the-right-click-menu), at the pointer |
| Ctrl+Shift+, | `settings` (also `open_settings`) | The [Settings window](settings.md#the-settings-window) |

The mouse wheel and the touchpad scroll back ([Scrolling](mouse.md#scrolling));
in less, vim and other programs that use the alternate screen they send arrow
keys instead.

Alt+1…9 switch tabs; if a program of yours needs those keys, turn them off in `[keys]`.

New panes and tabs start in the folder mittens was started from.

The key of the [drop-down window](getting-started.md#drop-down-window) is not in
`[keys]`: it works in every program, and the setting is `dropdown_hotkey`.

## For developers

`src/keymap.rs` has the `Command` enum (what can be bound), `COMMAND_NAMES` (the
names in the file), `parse_command` (name to command, with a few aliases like
`zoom_pane`) and the default bindings. `Command::name` is the way back. A test
checks that every name in the list parses back to its command and that every
command with a default key is in the list; another test (`tests/docs.rs`) checks
that this page mentions every name. The window runs a command in
`src/win/app.rs` (`run_command`); the pane and tab logic itself is in
`src/session.rs`.
