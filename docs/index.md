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
| [Mouse and clipboard](mouse.md) | Selecting, copying, pasting, links, programs that use the mouse |
| [The title bar](title-bar.md) | The hidden title bar and its right-click menu |
| [Appearance](appearance.md) | Fonts, icons, line height and letter spacing, colors, the cursor trail |
| [Shells](shells.md) | zsh, bash, fish, Git Bash, PowerShell, cmd, WSL; MSYS2 and `pacman` |
| [Architecture](architecture.md) | How the code is divided, and why |
| [Testing](testing.md) | The kinds of tests, how to run them, how to add one |
| [Workflow](workflow.md) | Issues, branches, pull requests, protected `main` |
| [Roadmap](roadmap.md) | What is done and what comes next |

## The short version

- Settings live in `%APPDATA%\mittens\config.toml`. The first start writes it
  with every option explained. Settings are grouped (shell, font, typography,
  window, cursor, mouse, terminal, renderer, colors, shortcuts).
- Shortcuts are separate from settings: the `[keys]` table of the same file.
- If the file has a mistake, mittens still starts, with defaults, and shows the
  error (with the line number) at the top of the window.
- `mittens --help` lists the command-line flags.
