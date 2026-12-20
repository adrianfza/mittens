//! Which shell to start, where MSYS2 lives, and whether to show the git branch.

use std::path::PathBuf;

settings! {
    ShellSettings {
        program: String, "shell", "auto".to_string();
        args: Option<Vec<String>>, "shell_args", None;
        msys2_root: PathBuf, "msys2_root", PathBuf::from(r"C:\msys64");
        msystem: String, "msystem", "UCRT64".to_string();
        default_profile: String, "default_profile", String::new();
        git_branch: bool, "git_branch", true;
    }
}
