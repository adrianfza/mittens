//! Which shell to start and where MSYS2 lives.

use std::path::PathBuf;

settings! {
    ShellSettings {
        program: String, "shell", "auto".to_string();
        args: Option<Vec<String>>, "shell_args", None;
        msys2_root: PathBuf, "msys2_root", PathBuf::from(r"C:\msys64");
        msystem: String, "msystem", "UCRT64".to_string();
        default_profile: String, "default_profile", String::new();
    }
}
