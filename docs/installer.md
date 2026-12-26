# The installer

> **Not yet tried on a real PC.** The installer script was written and checked
> against the program by tests (`tests/installer.rs`), but it has not been built
> with Inno Setup or run on Windows yet. If something is wrong, building and
> running mittens from source ([Getting started](getting-started.md)) works
> without it.

`installer/mittens.iss` is an [Inno Setup](https://jrsoftware.org/isinfo.php)
script. It makes one file, `mittens-setup-<version>.exe`, that installs mittens
for **your user only**: no administrator rights, no UAC prompt, everything in
`%LOCALAPPDATA%\Programs\mittens`.

## What it asks

1. **Tasks** (one page):
   - Add mittens to my `PATH`, so typing `mittens` works in any shell (on by default; your own `PATH`, not the system one).
   - "Open mittens here" in the right-click menu of folders and drives (on; your
     own user only). [More](getting-started.md#open-a-folder-from-explorer).
   - A desktop shortcut (off).
   - Microsoft's faster ConPTY: downloads about 1 MB from nuget.org with
     `get-conpty.ps1` ([Getting started](getting-started.md#faster-conpty-recommended)) (off).
   - zsh: installs MSYS2 with `winget` if it is missing, then updates it and
     installs zsh with `pacman` (about 100 MB) (off; only offered when zsh is
     missing and MSYS2 or `winget` exists).
2. **Which shell should mittens start?** The choices are the ones in
   [Shells](shells.md): automatic (recommended), zsh, bash, fish, Git Bash,
   PowerShell 7, Windows PowerShell, Command Prompt and WSL. Shells that aren't
   installed are greyed out (zsh and bash count as installed when you ticked the zsh task).
   Your choice becomes `shell = "..."` in the first config file. This page is
   skipped when you already have a config file, because that file is yours and
   the installer never changes it.

Then it installs the program, `get-conpty.ps1`, the manual (`docs\`) and a Start
menu shortcut (all of them, and the installer itself, wear the mittens icon), writes the config file with `mittens --init-config`, and offers to
start mittens.

## Privacy

The installer has no telemetry, no update check and no "send anonymous data"
page. The only network use is the two tasks above, which are off unless you tick
them: nuget.org for ConPTY, and `winget` (Microsoft's package manager) and the
MSYS2 mirrors for zsh. If you don't tick them, installing makes no connection at
all. See [Privacy](privacy.md).

## Silent install

```
mittens-setup-0.1.0.exe /VERYSILENT /TASKS="addtopath" /Shell=zsh
```

`/TASKS` lists the tasks to run (`addtopath`, `explorermenu`, `desktopicon`,
`conpty`, `zsh`);
`/Shell=` takes `auto`, `zsh`, `bash`, `fish`, `gitbash`, `pwsh`, `powershell`,
`cmd` or `wsl`. Add `/DIR="C:\somewhere"` to change the folder.

## Uninstall

*Settings → Apps → mittens → Uninstall.* It removes the program, the Start menu
and desktop shortcuts, mittens from your `PATH`, the "Open mittens here" entry, and
`%LOCALAPPDATA%\mittens`
(caches and the downloaded ConPTY). **Your config, `%APPDATA%\mittens`, stays.**
It never removes MSYS2 or zsh, which you may use for other things.

## `mittens --init-config`

What the installer calls to make the config file: it writes the commented
template if there is no config file yet, with `shell` set when `--shell` is
given, prints where it is (when run from a console) and exits with 0; it never
changes a file that exists and never shows a window or a message box.

## Building it

You need Rust and Inno Setup 6.3 or newer (`winget install JRSoftware.InnoSetup`):

```
powershell -ExecutionPolicy Bypass -File .\scripts\build-installer.ps1
```

It builds the release exe, reads the version from `Cargo.toml` and runs `ISCC`;
the result is `target\installer\mittens-setup-<version>.exe`. GitHub builds it the same way when a
version is tagged: see [Releasing](releasing.md).

`tests/installer.rs` runs everywhere (`cargo test`) and checks the script against
the program: its shell list is `shell::KNOWN`, it only uses flags that
`mittens --help` has, it looks for MSYS2 where `msys2_root` does by default, its
default version is the one in `Cargo.toml`, every file it packs exists, the
internet tasks are off by default, and it writes only to your own registry hive.

## What is not done yet

- It has not been built or run on a real PC (see the note at the top).
- It doesn't sign the installer, so SmartScreen may warn about an unknown publisher.
- It doesn't set the Windows default terminal, and doesn't add an "Open mittens here" menu entry.
