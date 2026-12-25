//! Which shell to start, where MSYS2 lives, and whether to show the git branch.

use crate::prompt::MAX_ICONS;
use std::path::PathBuf;

settings! {
    ShellSettings {
        program: String, "shell", "auto".to_string();
        args: Option<Vec<String>>, "shell_args", None;
        msys2_root: PathBuf, "msys2_root", PathBuf::from(r"C:\msys64");
        msystem: String, "msystem", "UCRT64".to_string();
        default_profile: String, "default_profile", String::new();
        startup_session: String, "startup_session", String::new();
        git_branch: bool, "git_branch", true;
        git_prompt: bool, "git_prompt", true;
        git_prompt_icons: String, "git_prompt_icons", "\u{f113} \u{e725}".to_string();
    }
}

impl ShellSettings {
    pub fn validate(&self) -> Result<(), String> {
        let icons = &self.git_prompt_icons;
        if icons.chars().count() > MAX_ICONS {
            return Err(format!(
                "git_prompt_icons is longer than {MAX_ICONS} characters"
            ));
        }
        if icons.chars().any(char::is_control) {
            return Err("git_prompt_icons cannot hold control characters".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_icons(icons: &str) -> ShellSettings {
        ShellSettings {
            git_prompt_icons: icons.to_string(),
            ..ShellSettings::default()
        }
    }

    #[test]
    fn the_default_icons_are_the_octocat_and_the_branch_glyph() {
        let defaults = ShellSettings::default();
        assert!(defaults.git_prompt);
        assert_eq!(defaults.git_prompt_icons, "\u{f113} \u{e725}");
        assert!(defaults.validate().is_ok());
    }

    #[test]
    fn emoji_text_and_nothing_at_all_are_fine() {
        for icons in ["", "\u{1f419} \u{1f33f}", "on", "\u{e0a0}"] {
            assert!(with_icons(icons).validate().is_ok(), "{icons:?}");
        }
    }

    #[test]
    fn sixteen_characters_fit_and_seventeen_do_not() {
        assert!(with_icons(&"x".repeat(MAX_ICONS)).validate().is_ok());
        let err = with_icons(&"x".repeat(MAX_ICONS + 1))
            .validate()
            .unwrap_err();
        assert!(err.contains("git_prompt_icons"), "{err}");
    }

    #[test]
    fn control_characters_are_refused() {
        for icons in ["a\nb", "\x1b[31m", "a\tb", "\u{7f}"] {
            let err = with_icons(icons).validate().unwrap_err();
            assert!(err.contains("control"), "{icons:?}: {err}");
        }
    }

    #[test]
    fn a_config_with_bad_icons_does_not_load() {
        let e = crate::config::parse("git_prompt_icons = \"\\u001b[31m\"").unwrap_err();
        assert!(e.contains("git_prompt_icons"), "{e}");
    }

    #[test]
    fn both_keys_are_read_from_the_file() {
        let cfg = crate::config::parse("git_prompt = false\ngit_prompt_icons = \"ab\"").unwrap();
        assert!(!cfg.shell.git_prompt);
        assert_eq!(cfg.shell.git_prompt_icons, "ab");
    }
}
