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

`git_branch = false` in `config.toml` turns all of this off (see
[Configuration](configuration.md#shell)). The open window follows when you save.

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
