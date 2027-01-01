# mittens documentation

mittens is a light, instant terminal for Windows, in the style of kitty. These
pages are the manual. Each one is about one thing, so you can read only the
page you need (like `:help` in nvim). Everything here is kept in the project
and changes in the same pull request as the code it describes.

| Page | What is in it |
|---|---|
| [Getting started](getting-started.md) | Build, run, the first config file, the command line |
| [Configuration](configuration.md) | Every setting, group by group, with defaults and limits |
| [Shortcuts](shortcuts.md) | Every key, every command, and how to change them |
| [Accents, flags and emoji](unicode.md) | What is drawn right, what is not joined, and the fix for a cut-off accent |
| [The kitty keyboard protocol](kitty-keyboard.md) | What programs get for Ctrl+I, Shift+Enter and key releases, and why it is off until you try it |
| [Mouse and clipboard](mouse.md) | Selecting, copying, pasting, links, programs that use the mouse |
| [Search](search.md) | Finding text on the screen and in the scrollback, and jumping to the oldest or newest line |
| [Hints](hints.md) | Opening, copying or typing a link, path, hash or address from the screen with the keyboard |
| [Settings window and menu](settings.md) | Changing settings with the mouse: the right-click menu, the Settings window, transparency, no title bar |
| [The title bar](title-bar.md) | The hidden title bar and its right-click menu |
| [What mittens has](features.md) | The list of things a good terminal has, which ones mittens has, and what is missing |
| [Notes on tmux](tmux-notes.md) | What tmux does for search, panes and status, and what mittens still lacks |
| [What you need](requirements.md) | Every program needed to run, build, test and release mittens |
| [The git branch](git-branch.md) | The branch in the title bar and on tabs: what is read, how, and the PowerShell and WSL lines |
| [Appearance](appearance.md) | Fonts, icons, line height and letter spacing, themes and colors, the cursor trail |
| [The installer](installer.md) | The setup program: what it asks, what it downloads (nothing, unless you tick it), silent install |
| [Shells](shells.md) | zsh, bash, fish, Git Bash, PowerShell, cmd, WSL; MSYS2 and `pacman` |
| [Privacy](privacy.md) | What mittens does and doesn't do with your data; `--log`; using AI tools on the project |
| [Architecture](architecture.md) | How the code is divided, and why |
| [Internals](internals.md) | The notes that used to be at the top of each source file |
| [Architecture review](architecture-review.md) | A critique of the design checked against the code, and what to do next, in order |
| [Testing](testing.md) | The kinds of tests, how to run them, how to add one |
| [Workflow](workflow.md) | Issues, branches, pull requests, protected `main` |
| [Working with Codex](codex.md) | Giving an AI assistant a task and checking what it did |
| [Releasing](releasing.md) | Tagging a version and what the release workflow builds |
| [Roadmap](roadmap.md) | What is done and what comes next |

## The short version

- Settings live in `%APPDATA%\mittens\config.toml`. The first start writes it
  with every option explained. Settings are grouped (shell, font, typography,
  window, cursor, mouse, terminal, renderer, colors, shortcuts).
- Shortcuts are separate from settings: the `[keys]` table of the same file.
- Save the file and the open window follows (colors, themes, fonts, shortcuts, profiles...).
- If the file has a mistake, mittens still starts, with defaults, and shows the
  error (with the line number) at the top of the window.
- `mittens --help` lists the command-line flags.
