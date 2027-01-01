# Shells

mittens works with zsh, bash, fish, Git Bash, PowerShell (`pwsh` and Windows
PowerShell), cmd and WSL. `shell = "auto"` takes the first one installed, in the
order `zsh`, `bash`, `fish`, `gitbash`, `pwsh`, `powershell`, `cmd`, `wsl`.
`mittens --list-shells` shows which ones it found; `--shell <name|path>` picks one
for this run, `shell = ...` in the config for every run.

## MSYS2: zsh, bash, fish and pacman

zsh, bash and fish come from [MSYS2](https://www.msys2.org), which also has
`pacman`. If MSYS2 is installed but zsh isn't, open the **MSYS2 UCRT64** shell
once:

```sh
pacman -Syu        # update (it may ask you to reopen the shell; then run it again)
pacman -S zsh
```

Then `mittens --shell zsh`; `pacman` works straight in the terminal. Set
`msys2_root` if MSYS2 isn't in `C:\msys64`, and `msystem` for another
environment (`UCRT64` is recommended).

mittens starts these shells directly (not through `msys2_shell.cmd`, which
would add a `cmd.exe` step) and sets what that script would: `MSYSTEM` (from
`msystem`), `CHERE_INVOKING=1` (start in the current folder, not in `$HOME`) and
`MSYS2_PATH_TYPE=inherit` (Windows tools such as git, code and cargo stay on `PATH`).

### The git branch in the title bar

mittens shows the branch of the folder a shell is in. For cmd and the MSYS2 shells
that needs nothing; PowerShell and WSL need one line in their startup file, given in
[The git branch](git-branch.md#powershell-and-wsl-need-one-line).

### `bash: __git_ps1: command not found`

Git Bash shows the git branch in its prompt with a function called `__git_ps1`,
from the git prompt script. A prompt written for Git Bash fails in MSYS2 when
that script isn't there. Two things used to cause it; mittens handles both:

- A shell started from another Git Bash or MSYS2 window passed its exported
  `PS1` on to the new shell, which then used the other shell's prompt. mittens
  now removes `PS1`, `PWD` and `OLDPWD` from the environment before it starts an
  MSYS2 or Git Bash shell, so the shell builds its own prompt (and shows `~/...`
  instead of `C:/Users/...`).
- A `~/.bashrc` shared between Git Bash and MSYS2 calls `__git_ps1`. mittens
  defines a do-nothing `__git_ps1` for MSYS2 bash before any startup file runs
  (as an exported function, `BASH_FUNC___git_ps1%%`), so the error can't appear.
  To see the real branch name, install git inside MSYS2 once, `pacman -S git`;
  its `__git_ps1` replaces the empty one.

(`src/shell.rs`: `MSYS_SCRUB`, `GIT_PS1_FALLBACK`; tests
`msys_shells_do_not_inherit_the_parents_prompt` and
`bash_gets_a_harmless_git_prompt_function`.)

## Profiles

A profile is a named way to start a shell: which shell, in which folder, with
which extra environment variables, and in which colors. They are `[[profiles]]` in the config file
([Configuration](configuration.md#profiles) has the full example):

```toml
[[profiles]]
name  = "work"
shell = "pwsh"
cwd   = 'C:\work'
theme = "gruvbox-dark"   # only this profile's panes
```

- `mittens --profile work` starts with it; `default_profile = "work"` makes new
  panes use it; the first nine open in a new tab with `new_tab_profile_1` to
  `new_tab_profile_9`, or from the right-click menu (New Tab with Profile).
- A profile whose shell isn't installed falls back to the first one that is, and
  says so in the new tab, like `shell` does.
- `shell_args` of a profile replace the shell's own arguments; a profile does not
  inherit the top-level `shell_args`.

## Faster ConPTY

See [Getting started](getting-started.md#faster-conpty-recommended).

## For developers

`src/shell.rs` finds the installed shells (`Probe`) and decides how to start
each one (`ShellSpec`: program, arguments, environment to set and to remove,
working directory). It doesn't touch the system itself, so it is tested on any
OS with a fake `Probe`. `src/win/pty.rs` starts the process through ConPTY
(vendored `portable-pty`).
