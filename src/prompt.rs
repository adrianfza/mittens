//! Icons and the git branch in a bash or zsh prompt. bash gets three small functions through
//! the environment. zsh can't, so it is pointed at a script of ours in the mittens config folder
//! that goes on to the user's own files. The user's files are never changed.

use std::path::Path;

pub const HOOK: &str = "BASH_FUNC___mittens_prompt_hook%%";
pub const BRANCH: &str = "BASH_FUNC___mittens_git_branch%%";
pub const GIT_PS1: &str = "BASH_FUNC___mittens_git_ps1%%";
pub const ICONS: &str = "MITTENS_GIT_ICONS";
pub const PROMPT_COMMAND: &str = "PROMPT_COMMAND";

pub const ZDOTDIR: &str = "ZDOTDIR";
pub const USER_ZDOTDIR: &str = "MITTENS_ZDOTDIR";
pub const ZSH_SCRIPT: &str = include_str!("prompt.zsh");

pub const MAX_ICONS: usize = 16;

const HOOK_BODY: &str = r#"() {
  if [ -z "$__mittens_prompt_ready" ]; then
    __mittens_prompt_ready=1
    __git_ps1() { __mittens_git_ps1 "$@"; }
    if shopt -q promptvars && [[ $PS1 != *__git_ps1* && $PS1 != *__mittens_git_text* && $PS1 == *'\w'* ]]; then
      local head=${PS1%'\w'*}
      local tail=${PS1#"$head"'\w'}
      case $tail in
        '\a'*|'\007'*) ;;
        *) PS1=$head'\w${__mittens_git_text}'$tail ;;
      esac
    fi
  fi
  [[ $PS1 == *__mittens_git_text* ]] || return 0
  local icons
  __mittens_git_text=
  __mittens_git_branch
  [ -n "$__mittens_branch" ] || return 0
  printf -v icons %b "$MITTENS_GIT_ICONS"
  __mittens_git_text=$'\001\e[36m\002'" ${icons:+$icons }$__mittens_branch"$'\001\e[39m\002'
}"#;

const BRANCH_BODY: &str = r#"() {
  local d=$PWD g line name server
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
        g=${g//\\//}
        case $g in
          //*)
            server=${g#//}
            case $d/ in "//${server%%/*}/"*) ;; *) return 0 ;; esac ;;
          /*|[A-Za-z]:*) ;;
          *) g=$d/$g ;;
        esac ;;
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
  local name icons
  printf -v icons %b "$MITTENS_GIT_ICONS"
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

fn is_shell(program: &Path, wanted: &str) -> bool {
    let lower = program
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    let name = lower.rsplit('/').next().unwrap_or_default();
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    stem == wanted && !lower.contains("/system32/")
}

/// Whether a shell gets [`bash_env`]: bash that is not the WSL launcher.
pub fn wants_icons(program: &Path) -> bool {
    is_shell(program, "bash")
}

/// Whether a shell gets [`zsh_env`].
pub fn wants_zsh_icons(program: &Path) -> bool {
    is_shell(program, "zsh")
}

/// Puts the script zsh is pointed at into `dir`, unless it is there already.
pub fn write_zsh_script(dir: &Path) -> std::io::Result<()> {
    let file = dir.join(".zshenv");
    if std::fs::read(&file).is_ok_and(|now| now == ZSH_SCRIPT.as_bytes()) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(file, ZSH_SCRIPT)
}

/// The environment that makes zsh start with the script in `dir`; `user` is the `ZDOTDIR`
/// that was set already, which the script puts back.
pub fn zsh_env(dir: &Path, user: Option<&str>, icons: &str) -> Vec<(String, String)> {
    let dir = dir.to_string_lossy().replace('\\', "/");
    let mut env = vec![(ZDOTDIR.into(), dir), (ICONS.into(), escape_icons(icons))];
    if let Some(user) = user {
        env.push((USER_ZDOTDIR.into(), user.into()));
    }
    env
}

/// `icons` as plain ASCII that bash's `printf %b` turns back into the same bytes, so the text
/// survives any conversion the environment goes through on the way into the shell.
pub fn escape_icons(icons: &str) -> String {
    let mut out = String::with_capacity(icons.len() * 2);
    for byte in icons.bytes() {
        match byte {
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out
}

/// The environment that puts `icons` in front of the branch name in the prompt.
pub fn bash_env(icons: &str) -> Vec<(String, String)> {
    vec![
        (HOOK.into(), HOOK_BODY.into()),
        (BRANCH.into(), BRANCH_BODY.into()),
        (GIT_PS1.into(), GIT_PS1_BODY.into()),
        (ICONS.into(), escape_icons(icons)),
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

    fn unescape(text: &str) -> Vec<u8> {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] != b'\\' {
                out.push(bytes[i]);
                i += 1;
            } else if bytes[i + 1] == b'\\' {
                out.push(b'\\');
                i += 2;
            } else {
                assert_eq!(bytes[i + 1], b'x', "{text}");
                let hex = std::str::from_utf8(&bytes[i + 2..i + 4]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 4;
            }
        }
        out
    }

    #[test]
    fn plain_ascii_icons_are_left_alone() {
        assert_eq!(escape_icons("<> [x] (y) 100%"), "<> [x] (y) 100%");
        assert_eq!(escape_icons(""), "");
    }

    #[test]
    fn a_backslash_is_doubled() {
        assert_eq!(escape_icons(r"a\b"), r"a\\b");
        assert_eq!(escape_icons(r"\x41"), r"\\x41");
    }

    #[test]
    fn every_byte_of_a_wide_character_becomes_a_two_digit_escape() {
        assert_eq!(escape_icons("\u{f113}"), r"\xef\x84\x93");
        assert_eq!(escape_icons("\u{e725}"), r"\xee\x9c\xa5");
        assert_eq!(escape_icons("\u{1F419}"), r"\xf0\x9f\x90\x99");
        assert_eq!(escape_icons("\u{e9}a"), r"\xc3\xa9a");
    }

    #[test]
    fn what_goes_into_the_environment_is_printable_ascii_only() {
        for icons in [
            "\u{f113} \u{e725}",
            "\u{1F419}\\\u{1F33F}",
            "\u{e9}\u{4e2d}\u{6587}",
            "a\\b",
        ] {
            let escaped = escape_icons(icons);
            assert!(
                escaped.bytes().all(|b| (0x20..=0x7e).contains(&b)),
                "{escaped}"
            );
        }
    }

    #[test]
    fn the_escape_can_be_undone_exactly() {
        for icons in [
            "",
            " ",
            "\u{f113} \u{e725}",
            "\u{1F419} \u{1F33F}",
            r"\x41 \n \\ \0",
            "100% \"q\" 'a' `b` $c",
            "\u{7f}",
        ] {
            let escaped = escape_icons(icons);
            assert_eq!(unescape(&escaped), icons.as_bytes(), "{icons:?}");
        }
    }

    #[test]
    fn the_prompt_function_expands_the_icons_once_per_call_without_a_process() {
        assert!(GIT_PS1_BODY.contains("printf -v icons %b \"$MITTENS_GIT_ICONS\""));
        assert!(!GIT_PS1_BODY.contains("$("));
        assert!(!GIT_PS1_BODY.contains('`'));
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
