//! Shell profiles: named ways to start a shell.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One `[[profiles]]` entry of the config file.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    /// What the profile is called (in the menu, in `--profile`, in tabs).
    pub name: String,
    /// The same values as the `shell` setting: a name, "auto" or an .exe path.
    pub shell: String,
    /// Arguments for the shell; unset uses the ones that suit it.
    pub shell_args: Option<Vec<String>>,
    /// The folder to start in; unset starts where mittens was started.
    pub cwd: Option<PathBuf>,
    /// Extra environment variables for the shell.
    pub env: BTreeMap<String, String>,
    /// What the window title shows instead of the shell's name.
    pub title: Option<String>,
    /// A theme for the panes of this profile; unset uses the colors of the rest of the window.
    pub theme: Option<String>,
}

/// The profile called `name` (case does not matter).
pub fn find<'a>(profiles: &'a [Profile], name: &str) -> Option<&'a Profile> {
    profiles
        .iter()
        .find(|p| p.name.trim().eq_ignore_ascii_case(name.trim()))
}

fn names(profiles: &[Profile]) -> String {
    profiles
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Checks the profiles and the `default_profile` that points at one.
pub fn validate(profiles: &[Profile], default: &str) -> Result<(), String> {
    for (i, p) in profiles.iter().enumerate() {
        let n = i + 1;
        if p.name.trim().is_empty() {
            return Err(format!("profile {n} has no `name`"));
        }
        if p.shell.trim().is_empty() {
            return Err(format!("profile `{}` has no `shell`", p.name));
        }
        if profiles[..i]
            .iter()
            .any(|q| q.name.trim().eq_ignore_ascii_case(p.name.trim()))
        {
            return Err(format!("there are two profiles called `{}`", p.name));
        }
        if p.env.keys().any(|k| k.is_empty() || k.contains('=')) {
            return Err(format!(
                "profile `{}`: an environment variable name can't be empty or contain `=`",
                p.name
            ));
        }
    }
    let default = default.trim();
    if !default.is_empty() && find(profiles, default).is_none() {
        let known = if profiles.is_empty() {
            "there are no [[profiles]] in the file".to_string()
        } else {
            format!("the profiles are {}", names(profiles))
        };
        return Err(format!(
            "default_profile `{default}` is not one of the profiles ({known})"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    const TWO: &str = r#"
default_profile = "Work"

[[profiles]]
name = "work"
shell = "pwsh"
cwd = 'C:\work'
env = { EDITOR = "nvim", A = "1" }
title = "Work"

[[profiles]]
name = "zsh"
shell = "zsh"
shell_args = ["-l"]
"#;

    #[test]
    fn profiles_are_read_in_order() {
        let c = parse(TWO).unwrap();
        assert_eq!(c.profiles.len(), 2);
        assert_eq!(c.profiles[0].name, "work");
        assert_eq!(c.profiles[0].shell, "pwsh");
        assert_eq!(
            c.profiles[0].cwd.as_deref(),
            Some(std::path::Path::new(r"C:\work"))
        );
        assert_eq!(c.profiles[0].env["EDITOR"], "nvim");
        assert_eq!(c.profiles[0].title.as_deref(), Some("Work"));
        assert_eq!(
            c.profiles[1].shell_args.as_deref(),
            Some(&["-l".to_string()][..])
        );
        assert_eq!(c.shell.default_profile, "Work");
        assert!(Config::default().profiles.is_empty());
    }

    use crate::config::Config;

    #[test]
    fn lookup_ignores_case() {
        let c = parse(TWO).unwrap();
        assert_eq!(find(&c.profiles, "WORK").unwrap().shell, "pwsh");
        assert!(find(&c.profiles, "other").is_none());
    }

    #[test]
    fn a_profile_can_have_its_own_theme() {
        let with = |theme: &str| {
            format!("[[profiles]]\nname = \"a\"\nshell = \"cmd\"\ntheme = \"{theme}\"")
        };
        let c = parse(&with("dracula")).unwrap();
        let dracula = parse("theme = \"dracula\"").unwrap().colors;
        assert_eq!(c.profile_colors["a"], dracula);
        assert_ne!(c.colors, dracula, "the rest of the window is not touched");
        assert!(parse(&with("")).unwrap().profile_colors.is_empty());
        let e = parse(&with("draculla")).unwrap_err();
        assert!(e.contains("profile `a`: unknown theme"), "{e}");
    }

    #[test]
    fn a_changed_profile_theme_redoes_the_colors() {
        let old = parse(TWO).unwrap();
        let new =
            parse(&TWO.replace("name = \"zsh\"", "name = \"zsh\"\ntheme = \"nord\"")).unwrap();
        assert!(crate::config::changes(&old, &new).colors);
    }

    #[test]
    fn mistakes_are_explained() {
        let e = parse("[[profiles]]\nshell = \"zsh\"").unwrap_err();
        assert!(e.contains("no `name`"), "{e}");
        let e = parse("[[profiles]]\nname = \"a\"").unwrap_err();
        assert!(e.contains("`a` has no `shell`"), "{e}");
        let e = parse("[[profiles]]\nname = \"a\"\nshell = \"zsh\"\n[[profiles]]\nname = \"A\"\nshell = \"bash\"").unwrap_err();
        assert!(e.contains("two profiles"), "{e}");
        let e = parse("default_profile = \"x\"").unwrap_err();
        assert!(e.contains("no [[profiles]]"), "{e}");
        let e = parse("default_profile = \"x\"\n[[profiles]]\nname = \"a\"\nshell = \"zsh\"")
            .unwrap_err();
        assert!(e.contains("the profiles are a"), "{e}");
        let e = parse("[[profiles]]\nname = \"a\"\nshel = \"zsh\"").unwrap_err();
        assert!(e.contains("shel"), "{e}");
    }
}
