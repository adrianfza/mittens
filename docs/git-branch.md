# The git branch

When the shell in a pane is inside a git repository, mittens shows the branch:

- **In the title bar**, at the right, just left of the buttons, in the accent color.
  A long title is cut before it reaches the branch, and a narrow window drops the
  branch so the title stays.
- **On the tab**, after the title: ` 1 zsh · main `. A tab outside any repository
  shows nothing extra. When many tabs are open and their titles would get short,
  the branches are left out so the titles stay readable.

A detached HEAD shows `@` and the first seven letters of the commit (`@3fa9c1d`).
A branch name longer than 16 cells (24 in the title bar) is cut with `…`.

`git_branch = false` in `config.toml` turns the title bar and tab part off (see
[Configuration](configuration.md#shell)). The open window follows when you save.

## In the prompt

In bash (Git Bash, and the MSYS2 bash) and in zsh, mittens also shows the branch in the
shell prompt itself, with two icons in front of the name:

```text
rovij@MYPC UCRT64 ~/projects/mittens  main
$
```

(An octocat head and a branch glyph, then the name; the default is
`"\uf113 \ue725"`.) The icons come from the icon font mittens carries, so they
work with any `font_family`. Change them with `git_prompt_icons`, for example
`"\U0001F419 \U0001F33F"` for emoji (these are not drawn in color yet) or `""`
for the name alone. `git_prompt = false` leaves your prompt exactly as it is.
Outside a repository the prompt looks as it always did.

How it works, in the two kinds of bash prompt:

- **A prompt that calls `__git_ps1`** (Git Bash's does). mittens starts bash with a
  replacement for that function, so the branch appears where it always did, in the
  color the prompt already uses, now with the icons.
- **A prompt that shows the folder with `\w` and never asks for a branch** (the
  one MSYS2 comes with). mittens adds the branch right after the folder, in cyan.
  It does this by adding `${__mittens_git_text}` to `PS1` in that shell. A `\w`
  that is only in the window title is left alone.

The functions are handed over in the environment variables of the new process,
which is how bash passes functions to programs it starts. They read `.git/HEAD`
in plain bash, without starting git, so they cost no process per prompt. Nothing
is written to your `.bashrc` or anywhere else, and it only exists in shells that
mittens starts.

What to know:

- It replaces the real `__git_ps1` while you are in mittens, so the extras of
  that one (`*` and `+` for changes, `GIT_PS1_SHOWDIRTYSTATE`, upstream markers)
  are not shown. `git_prompt = false` brings them back.
- The first prompt installs it. If your `~/.bashrc` sets `PROMPT_COMMAND` with `=`
  it throws mittens' entry away and you keep the normal prompt; write
  `PROMPT_COMMAND="$PROMPT_COMMAND; your command"` (or put
  `__mittens_prompt_hook` first) to keep both.
- A prompt with neither `__git_ps1` nor `\w` (Starship, oh-my-posh, your own
  function) is left alone. A custom `PS1` can use `$(__git_ps1)` or
  `__git_ps1 "before" "after"`.
- fish and PowerShell prompts are not changed yet. The title bar and the tab show
  the branch for every shell either way.

### zsh

zsh can't be handed functions in the environment, so mittens does what kitty does: it
keeps one small script of its own, `%APPDATA%\mittens\zsh\.zshenv`, and starts zsh
with `ZDOTDIR` pointing there. The script puts `ZDOTDIR` back to what it was, loads
your `.zshenv`, and zsh then reads your other files as usual. It also adds the branch
after the folder in your prompt (`%~` and the like), before the first prompt is shown.

- A prompt that already deals with git (`git`, `vcs_info`, Starship, Powerlevel10k in
  `PROMPT` or `RPROMPT`) or that has no folder in it is left alone.
- The name is put into the prompt with `%9v` (`psvar[9]`), which zsh shows as text: nothing
  in a branch name is run or read as a color code.
- The script is written when mittens starts zsh, and again if it was changed. Your own
  files are never changed. `git_prompt = false` starts zsh without any of this.

## What mittens reads

mittens never starts git. To find the branch it does two things, both read-only
and both on your own computer:

1. **Which folder the shell is in.** If the shell says so, mittens believes it:
   the escape sequences `OSC 7` (`file://host/path`) and `OSC 9;9`
   (`"C:\path"`, the one Windows Terminal uses) are noticed in the output. When the
   shell says nothing, mittens reads the current folder out of the shell's own
   process (the same value `cd` changes). That works for cmd and for the MSYS2
   shells (zsh, bash, fish, Git Bash) without any setup.
2. **Which branch is there.** mittens walks up from the folder (at most 64
   levels) looking for `.git`, and reads the first line of `.git/HEAD`. A `.git`
   *file* (worktrees and submodules) is followed to the real folder. Nothing
   else in the repository is opened: not the index, not the config, not a
   remote.

**Network folders that are only printed are never opened.** Anything on screen
can contain those two sequences: a file you `cat`, a web page you `curl`, a
server you `ssh` into. Looking inside `\\someserver\share` would make Windows sign
in to that server with your account, so a network folder that arrives this way
gets no branch. PowerShell can only tell its folder this way, so it shows no
branch on a share. A `.git` file that points to another server is not followed
either, also by the bash prompt. WSL's `\\wsl$` and `\\wsl.localhost` stay on
your PC and work, and so does a share that mittens reads from the shell's own
process.

Nothing is written, nothing is sent anywhere, and the folder names are only kept
in memory while the window is open.

## PowerShell and WSL need one line

PowerShell keeps its own idea of the current folder, and a WSL shell lives in
another system, so reading the process says nothing useful for them. They have to
tell mittens, once, in their startup file.

PowerShell (`$PROFILE`):

```powershell
function prompt {
  $loc = $executionContext.SessionState.Path.CurrentLocation
  $out = ""
  if ($loc.Provider.Name -eq "FileSystem") {
    $out += "$([char]27)]9;9;`"$($loc.ProviderPath)`"$([char]27)\"
  }
  $out += "PS $loc$('>' * ($nestedPromptLevel + 1)) "
  return $out
}
```

WSL, bash (`~/.bashrc`; it also works for repositories inside the Linux files):

```bash
PROMPT_COMMAND=${PROMPT_COMMAND:+"$PROMPT_COMMAND; "}'printf "\e]9;9;%s\e\\" "$(wslpath -w "$PWD")"'
```

If your prompt is already customized (a theme, Starship, oh-my-posh), look for
its option to report the folder: most of them can send `OSC 7` or `OSC 9;9`
already.

## When it updates

About 150 ms after the shell last wrote something, and not at all while the
window is idle: there is no timer running in the background. So `git switch`
shows the new branch as soon as the shell prints its next prompt. If another
program changes the branch while the shell prints nothing, the label catches up
the next time the shell writes.

## What it does not do

- It shows no "dirty" mark, ahead/behind counts or remote name: that needs git
  to be started and the working tree to be scanned, which costs time on a big
  repository. Your prompt can show those.
- A shell inside `ssh` or a container shows the folder of the local `ssh`
  program, not the remote one (unless the remote shell sends `OSC 7`/`OSC 9;9`
  with a Windows path, which it cannot).
- A repository whose `.git` is on a drive that is slow to answer makes the
  refresh slow only for that pane.

## For developers

- `src/git.rs`: finding `.git` and parsing `HEAD`, as plain functions.
- `src/cwd.rs`: the scanner that picks `OSC 7` and `OSC 9;9` out of the output
  stream without storing anything else, and the path conversions.
- `src/session.rs`: `Place` (folder, branch) and `Pane::refresh_place`.
- `src/win/procdir.rs`: reading a process's folder (`NtQueryInformationProcess`,
  then `ReadProcessMemory` of the process parameters).
- `src/win/app/place.rs`: the one-shot timer that refreshes after output.
- `src/prompt.rs`: the bash functions for the prompt icons and the environment that
  carries them; `Probe::launch` in `src/shell.rs` adds it for bash.
