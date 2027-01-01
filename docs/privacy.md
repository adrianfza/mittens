# Privacy

mittens is a program that sits between you and your shell, so everything you
type, passwords included, passes through it. These are the rules it follows.

## What mittens does

- **No network.** mittens never connects to the internet: no update check, no
  crash reports, no analytics, no telemetry. (The only thing that may be fetched
  is what *you* ask your shell for, like `git pull`.) Text printed in the terminal
  can't make mittens contact a server either: see
  [what the git branch reads](git-branch.md#what-mittens-reads).
- **No accounts, no cloud.** Nothing is synced. Your config is one file on your PC.
- **Your files stay yours.** mittens reads the config file, your `themes` folder,
  and the fonts Windows has installed. It writes only the config file (when you
  change a setting in a menu or the Settings window), the saved layout (when you ask for it, see below)
  and, if you ask for it with `--log`, a log. When it starts zsh it also keeps a small
  script of its own in its config folder ([why](git-branch.md#zsh)). In the registry it writes one thing, only
  when you ask: the [Open mittens here](getting-started.md#open-a-folder-from-explorer)
  entry.
- **The saved layout.** "Save Layout" (Ctrl+Shift+S) writes `layout.txt` next to the
  config: the tabs, the splits, the name of each pane's folder and of its profile. No
  text from the screen, no commands, no history. It is written only when you ask.
  Folder names can say something about you, so look at the file before you share it
  ([Your usual layout](getting-started.md#your-usual-layout)).
- **Config is data, not code.** `config.toml` is TOML: it can't run anything.
  A theme or a config someone sends you can change how mittens looks, not what
  it does to your PC. (This is on purpose: see [Architecture](architecture.md).)
- **The drop-down key.** `--dropdown` asks Windows to tell mittens when one key
  combination is pressed (`RegisterHotKey`). mittens does not watch the keyboard:
  it hears about that combination and nothing else typed in other programs.
- **The git branch.** To show the branch of the folder you are in, mittens reads
  the current folder of your shell from the shell's own process (read-only, a
  program of yours, on your PC) and the first line of `.git/HEAD`. It starts
  no program, keeps the names only in memory and sends them nowhere.
  `git_branch = false` turns it off ([The git branch](git-branch.md)). The icons that
  `git_prompt` puts in a bash or zsh prompt are made by a small function that reads the
  same file without starting git. bash is handed it in its environment; zsh reads it
  from mittens' config folder. Your own files are never changed, and
  `git_prompt = false` removes it.
- **Notifications.** A program can send `OSC 9;text` or `OSC 777;notify;...` when it is
  done. mittens only marks the tab like a bell does and throws the text away: it is
  never shown, stored or sent anywhere.
- **Clipboard.** mittens copies when you ask (Ctrl+Shift+C, or copy on select if you
  turned it on) and pastes when you ask. A program inside the terminal can *put*
  text on the clipboard with OSC 52 (`osc52 = "write"`, the default), but reading
  the clipboard from a program is off unless you set `osc52 = "read_write"`.

## The installer

The installer ([The installer](installer.md)) has no telemetry or update check
either. It connects to the internet only for the two tasks you tick yourself
(faster ConPTY from nuget.org; zsh through `winget` and the MSYS2 mirrors), and
both are off by default. It installs for your user only, without administrator
rights, and uninstalling leaves your config alone.

## `--log` records your keystrokes

`mittens --log` writes everything sent to and from the shell to
`%TEMP%\mittens.log`. That includes **passwords you type**. It exists for
finding bugs in drawing and input. Turn it on only for a short test, delete the
file afterwards, and **never send that file to anyone, or paste it into an AI
assistant or a bug report**, without reading it first.

## Using AI tools on this project

The code is public, so showing it to an AI coding assistant tells it nothing
secret. What must not go into one:

- `%TEMP%\mittens.log` (see above), and screenshots of a terminal that shows
  secrets (tokens, keys, `.env` files, password prompts);
- your real `config.toml` if it has anything private in `env` values of a
  profile;
- API keys, GitHub tokens, anything from `gh auth token`.

The repository has an `AGENTS.md` that tells assistants the rules of the project
(how to build, test and format, and what not to touch). There is no AI inside
mittens, and none is planned to be on by default. If one is ever added, it will
be off until you turn it on, it will send nothing but what you select and ask
about, and it will work with a local model first.
