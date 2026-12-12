//! Which shell to start and where MSYS2 lives.

use std::path::PathBuf;

settings! {
    /// The shell mittens starts in every new pane.
    ShellSettings {
        /// "auto", a shell name (zsh, bash, fish, gitbash, pwsh, powershell, cmd, wsl)
        /// or the path of an .exe.
        program: String, "shell", "auto".to_string();
        /// Arguments for the shell; `None` uses the ones that suit it.
        args: Option<Vec<String>>, "shell_args", None;
        /// Where MSYS2 is installed (zsh, bash, fish and pacman come from there).
        msys2_root: PathBuf, "msys2_root", PathBuf::from(r"C:\msys64");
        /// The MSYS2 environment: UCRT64, MINGW64, CLANG64 or MSYS.
        msystem: String, "msystem", "UCRT64".to_string();
        /// The profile new panes run (a `name` from `[[profiles]]`); empty
        /// uses `shell`.
        default_profile: String, "default_profile", String::new();
    }
}
