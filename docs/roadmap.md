# Roadmap

- [x] **M0**: window + ConPTY + shell, VT emulation, colors, scrollback, paste, zoom
- [x] **M1**: Direct3D 11 renderer (GPU glyph atlas, one draw call per frame, undercurl)
- [x] **M1.5a**: font fallback (Nerd Font icons built in, symbols, CJK), pixel-exact box drawing and powerline
- [x] **M1.5b** (not yet tried on Windows): color emoji
- [ ] **M1.5c**: DirectWrite text shaping (flags, joined emoji, ligatures)
- [x] **M2a**: cursor trail (kitty's smear)
- [x] **M2b** (mostly): mouse selection and copy, mouse reporting for nvim, focus events, OSC 52, links, right-click menu, scrolling by pixels (`smooth_scroll`, not yet tried on Windows).
- [x] **M3**: splits and tabs (kitty-style `splits` layout), shortcuts you can change
- [x] **M3.5**: structure and docs: settings in groups, a separate shortcuts class, typography, the backend (`session.rs`) apart from the window, this manual, the GitHub workflow
- [x] **M4a**: the hidden title bar with its menu, sliding in and out like Zen's toolbar
- [x] **M4b**: themes, live config reload, shell profiles
- [x] **M4c** (not yet tried on Windows 11): snap layouts over the maximize button of the hidden title bar
- [x] **M4d** (not yet tried on Windows): search in the scrollback (Ctrl+Shift+F) and scroll to the top or bottom, see [Search](search.md)
- [x] **M4e** (not yet tried on Windows): the git branch in the title bar and on tabs (`git_branch`), and the search box that slides down with the title bar, see [The git branch](git-branch.md)
- [ ] **M5**: installer (Inno Setup) with a shell picker that sets up MSYS2 and zsh. *The script is written and checked against the program by tests; it still has to be built and tried on a real PC, then an icon and signing.* See [The installer](installer.md).
- [ ] **M6**: kitty keyboard and graphics protocols. *The keyboard protocol is written and tested, and off by default (`kitty_keyboard`) until it has been tried on a real PC. See [The kitty keyboard protocol](kitty-keyboard.md). Graphics are not started.*

- [x] **M4f** (not yet tried on Windows): `--session` (a file of commands to open your usual layout), `--import-theme` (a kitty theme as a mittens theme), regular expressions in search (Alt+R) and the `!` on a tab that rang the bell
- [x] **M4g** (not yet tried on Windows): save the tabs, splits and folders (Ctrl+Shift+S) and open them again at start
- [x] **M4h** (not yet tried on Windows): a drop-down window on a global key (`--dropdown`)
- [ ] **M7**: the rest of the things a good terminal has: hints, IME placement, notifications, transparency (whole window done), graphics. What is done and what is not, row by row: [What mittens has](features.md).

Releases are built by a tag: see [Releasing](releasing.md).

The next steps and why they come in that order: [Architecture review](architecture-review.md).
Issues and milestones for these are on GitHub; see [Workflow](workflow.md).
