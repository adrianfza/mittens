//! Icons in front of the git branch in a bash prompt. mittens hands the shell three small
//! functions and one setting through the environment; nothing is written to the user's files.

use std::path::Path;

pub const HOOK: &str = "BASH_FUNC___mittens_prompt_hook%%";
pub const BRANCH: &str = "BASH_FUNC___mittens_git_branch%%";
pub const GIT_PS1: &str = "BASH_FUNC___mittens_git_ps1%%";
pub const ICONS: &str = "MITTENS_GIT_ICONS";
pub const PROMPT_COMMAND: &str = "PROMPT_COMMAND";

pub const MAX_ICONS: usize = 16;

const HOOK_BODY: &str = r#"() {
  [ -n "$__mittens_prompt_ready" ] && return 0
  __mittens_prompt_ready=1
  __git_ps1() { __mittens_git_ps1 "$@"; }
}"#;

const BRANCH_BODY: &str = r#"() {
  local d=$PWD g line name
  __mittens_branch=
  while [ -n "$d" ]; do
    [ -e "$d/.git" ] && break
    d=${d%/*}
  done
  [ -n "$d" ] || return 0
  g=$d/.git
  if [ -f "$g" ]; then
    IFS= read -r line < "$g" || [ -n "$line" ] || return 0
    case $line in
      "gitdir: "*)
        g=${line#gitdir: }
        case $g in /*|[A-Za-z]:*) ;; *) g=$d/$g ;; esac ;;
      *) return 0 ;;
    esac
  fi
  IFS= read -r line < "$g/HEAD" 2>/dev/null || [ -n "$line" ] || return 0
  case $line in
    "ref: refs/heads/"*) name=${line#ref: refs/heads/} ;;
    "ref: "*) name=${line#ref: } ;;
    *) [[ $line =~ ^[0-9a-f]{40}([0-9a-f]{24})?$ ]] || return 0; name=@${line:0:7} ;;
  esac
  name=${name//\\/?}
  name=${name//\`/?}
  name=${name//\$/?}
  name=${name//[[:cntrl:]]/?}
  [ ${#name} -gt 48 ] && name=${name:0:47}$'\xe2\x80\xa6'
  __mittens_branch=$name
}"#;

const GIT_PS1_BODY: &str = r#"() {
  local name icons=$MITTENS_GIT_ICONS
  __mittens_git_branch
  name=
  if [ -n "$__mittens_branch" ]; then
    name=" ${icons:+$icons }$__mittens_branch"
  fi
  if [ $# -ge 2 ]; then
    if [ -n "$name" ]; then PS1=$1$name$2; else PS1=$1$2; fi
  else
    printf '%s' "$name"
  fi
}"#;

/// Whether a shell is one this works for: bash that is not the WSL launcher.
pub fn wants_icons(program: &Path) -> bool {
    let lower = program
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    let name = lower.rsplit('/').next().unwrap_or_default();
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    stem == "bash" && !lower.contains("/system32/")
}

/// The environment that puts `icons` in front of the branch name in the prompt.
pub fn bash_env(icons: &str) -> Vec<(String, String)> {
    vec![
        (HOOK.into(), HOOK_BODY.into()),
        (BRANCH.into(), BRANCH_BODY.into()),
        (GIT_PS1.into(), GIT_PS1_BODY.into()),
        (ICONS.into(), icons.into()),
        (PROMPT_COMMAND.into(), "__mittens_prompt_hook".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
        env.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    #[test]
    fn bash_that_is_not_the_wsl_launcher_gets_the_icons() {
        let yes = [
            r"C:\msys64\usr\bin\bash.exe",
            r"C:\Program Files\Git\bin\bash.exe",
            "/usr/bin/bash",
            r"C:\Tools\BASH.EXE",
        ];
        for p in yes {
            assert!(wants_icons(Path::new(p)), "{p}");
        }
        let no = [
            r"C:\Windows\System32\bash.exe",
            r"C:\msys64\usr\bin\zsh.exe",
            r"C:\Windows\System32\wsl.exe",
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"C:\msys64\usr\bin\bashbug.exe",
            "",
        ];
        for p in no {
            assert!(!wants_icons(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn the_environment_names_what_bash_looks_for() {
        let env = bash_env("x");
        for key in [HOOK, BRANCH, GIT_PS1] {
            assert!(
                key.starts_with("BASH_FUNC_") && key.ends_with("%%"),
                "{key}"
            );
            assert!(value(&env, key).unwrap().starts_with("() {"), "{key}");
        }
        assert_eq!(value(&env, PROMPT_COMMAND), Some("__mittens_prompt_hook"));
        assert_eq!(env.len(), 5);
    }

    #[test]
    fn the_icons_travel_as_a_variable_not_inside_the_script() {
        let env = bash_env("a b c");
        assert_eq!(value(&env, ICONS), Some("a b c"));
        for key in [HOOK, BRANCH, GIT_PS1] {
            assert!(!value(&env, key).unwrap().contains("a b c"));
        }
    }

    #[test]
    fn the_hook_installs_once_and_the_functions_never_run_git() {
        assert!(HOOK_BODY.contains("__mittens_prompt_ready"));
        for body in [HOOK_BODY, BRANCH_BODY, GIT_PS1_BODY] {
            assert!(!body.contains("git "), "{body}");
            assert!(!body.contains("eval"), "{body}");
        }
    }
}
