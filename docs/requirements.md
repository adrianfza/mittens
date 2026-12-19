# What you need

Everything that is used to run, build, test and release mittens, in one place.
Each part says what needs it and whether it is optional. If something is not
listed here, mittens does not need it.

## To run mittens

| What | Needed | Notes |
|---|---|---|
| **Windows 10 (1809 or newer) or Windows 11, 64-bit** | yes | ConPTY, the Windows layer between a terminal and a shell, came with 1809. |
| `mittens.exe` | yes | One file. Copy it anywhere. The Microsoft C++ runtime is linked in, so nothing else has to be installed. |
| A shell | yes, one | `cmd` and Windows PowerShell are always there. See [Shells](shells.md) for the others. |
| A graphics card with Direct3D 11 | no | Used when there is one. Without it mittens draws with GDI, which is slower but looks the same. |
| The **Cascadia Mono** font | no | The default `font_family`. If it is missing mittens tries Cascadia Code and then Consolas. The icons of prompts and nvim are built into the exe ([Appearance](appearance.md)), no Nerd Font is needed. |
| `conpty.dll` and `OpenConsole.exe` | no | Microsoft's newer ConPTY, faster than the one inside Windows. `scripts\get-conpty.ps1` downloads them once; the installer can do it too. |

The shells, and where mittens looks for each one (`mittens --list-shells` shows what
it found on your PC):

| Shell | What to install | Where mittens looks |
|---|---|---|
| `cmd` | nothing | `System32\cmd.exe` |
| `powershell` | nothing | `System32\WindowsPowerShell\v1.0\powershell.exe` |
| `pwsh` (PowerShell 7) | `winget install Microsoft.PowerShell` | `PATH`, then `Program Files\PowerShell\7` |
| `gitbash` | [Git for Windows](https://git-scm.com) | `Program Files\Git\bin\bash.exe` |
| `zsh`, `bash`, `fish`, `pacman` | [MSYS2](https://www.msys2.org) (`winget install MSYS2.MSYS2`), then `pacman -S zsh` in its UCRT64 shell. The installer can do all of it. | `msys2_root` (default `C:\msys64`) |
| `wsl` | `wsl --install` (a Windows feature) | `System32\wsl.exe` |

mittens never needs the internet. The only things that use it are two things you
choose in the installer (ConPTY from nuget.org, zsh through `winget` and the MSYS2
mirrors) and anything you run in your shell. See [Privacy](privacy.md).

## To build it

| What | Version | Why |
|---|---|---|
| **Rust** with `cargo` | the version in `RUST_VERSION` of `.github/workflows/ci.yml` (edition 2024 needs 1.85 or newer) | The language. Install it with [rustup](https://rustup.rs). |
| A linker for the Windows target | one of the two below | `cargo build` needs one. |
| &nbsp;&nbsp;Visual Studio **Build Tools** (C++ workload) | any recent | For the `x86_64-pc-windows-msvc` target, the default. rustup offers to install it. |
| &nbsp;&nbsp;or the GNU target | `rustup default stable-x86_64-pc-windows-gnu` | Lighter: no Visual Studio. From Linux it needs `x86_64-w64-mingw32-gcc` (the `mingw-w64` package) and `rustup target add x86_64-pc-windows-gnu`. |
| **git** | any | To get the code and for the workflow ([Workflow](workflow.md)). |

That is all: the Rust libraries mittens uses (`alacritty_terminal`, `vte`,
`windows-sys`, `windows`, `serde`, `toml`, and a copy of `portable-pty` in `vendor/`)
are downloaded by `cargo` from crates.io. `cargo build --release` makes `target\release\mittens.exe`.
`Cargo.lock` is committed and the builds use `--locked`, so everyone gets the same versions.

## To test it

| What | Used by | Notes |
|---|---|---|
| Rust | `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked` | `rustfmt` and `clippy` are rustup components (`rustup component add rustfmt clippy`). They run on any OS. |
| **cargo-deny** | the `deny` job of CI, locally `cargo deny check` | Checks licenses, known security advisories and the ban on network crates (`deny.toml`). `cargo install cargo-deny`. Optional locally. |
| **Wine**, **Xvfb**, **xdotool**, **ImageMagick** (`import`), **Python 3 with Pillow** | `tests/wine/run.sh` | The screenshot tests, on Linux. `ffmpeg` too for the title bar slide test (it is skipped without it). See [Testing](testing.md). |
| **PowerShell** | `tests\windows\smoke.ps1` | The smoke test on a real Windows PC. It also needs Rust. |
| **actionlint** | when you change `.github/workflows/` | Optional; `tests/workflows.rs` checks the important rules by itself. |

## To release it

| What | Used by | Notes |
|---|---|---|
| **Inno Setup 6.3 or newer** | `scripts\build-installer.ps1`, the Release workflow | Builds `mittens-setup-<version>.exe`. `winget install JRSoftware.InnoSetup`. The workflow installs 6.5.4 itself. |
| **GitHub CLI** (`gh`) | `scripts/github-setup.sh` | Sets up labels, milestones, issues and the protection of `main`, once. `winget install GitHub.cli`, then `gh auth login`. |
| A GitHub account with the repository | tags and pull requests | A release is a pushed tag ([Releasing](releasing.md)). CI runs on GitHub's own runners, nothing to install. |

## Working on it with AI tools

Optional. [Working with Codex](codex.md) says how to use the free Codex account
on this project, and what must never be sent to it (`%TEMP%\mittens.log` in
particular).
