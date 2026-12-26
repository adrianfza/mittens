#![cfg(unix)]

use mittens::prompt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("mittens-prompt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn repo(&self, rel: &str, head: &str) -> PathBuf {
        let root = self.0.join(rel);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/HEAD"), head).unwrap();
        root
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bash(icons: &str, folder: &Path, script: &str) -> String {
    let mut command = Command::new("bash");
    command
        .args(["--noprofile", "--norc", "-c", script])
        .current_dir(folder);
    for (key, value) in prompt::bash_env(icons) {
        command.env(key, value);
    }
    let out = command.output().expect("bash is needed for this test");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const ICONS: &str = "\u{f113} \u{e725}";

fn branch_text(icons: &str, folder: &Path) -> String {
    bash(icons, folder, "__mittens_prompt_hook; __git_ps1")
}

#[test]
fn a_repository_shows_its_branch_with_the_icons() {
    let scratch = Scratch::new("branch");
    let root = scratch.repo("repo", "ref: refs/heads/feat/search\n");
    let text = branch_text(ICONS, &root);
    assert_eq!(text, " \u{f113} \u{e725} feat/search");
}

#[test]
fn awkward_characters_in_the_icons_come_out_unchanged() {
    let scratch = Scratch::new("awkward");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    for icons in [
        r"\n %s \x41 \\",
        "100% \"q\" 'a' $HOME `x`",
        "<>",
        "\u{e9}\u{4e2d}",
    ] {
        let text = branch_text(icons, &root);
        assert_eq!(text, format!(" {icons} main"), "{icons:?}");
    }
}

#[test]
fn an_emoji_followed_by_a_hex_digit_stays_whole() {
    let scratch = Scratch::new("emoji");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let icons = "\u{1F419}a \u{1F33F}9";
    let text = branch_text(icons, &root);
    assert_eq!(text, format!(" {icons} main"));
}

#[test]
fn the_icons_do_not_depend_on_the_locale() {
    let scratch = Scratch::new("locale");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    for locale in ["C", "POSIX", "C.UTF-8"] {
        let mut command = Command::new("bash");
        command
            .args([
                "--noprofile",
                "--norc",
                "-c",
                "__mittens_prompt_hook; __git_ps1",
            ])
            .current_dir(&root)
            .env("LC_ALL", locale);
        for (key, value) in prompt::bash_env(ICONS) {
            command.env(key, value);
        }
        let out = command.output().expect("bash is needed for this test");
        assert!(out.status.success());
        assert_eq!(out.stdout, " \u{f113} \u{e725} main".as_bytes(), "{locale}");
    }
}

#[test]
fn the_environment_value_is_ascii_even_when_the_icons_are_not() {
    let env = prompt::bash_env(ICONS);
    let (_, value) = env.iter().find(|(k, _)| k == prompt::ICONS).unwrap();
    assert!(value.is_ascii(), "{value}");
}

#[test]
fn a_folder_inside_the_repository_finds_it() {
    let scratch = Scratch::new("deeper");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let deep = root.join("a/b/c");
    std::fs::create_dir_all(&deep).unwrap();
    let text = branch_text(ICONS, &deep);
    assert_eq!(text, " \u{f113} \u{e725} main");
}

#[test]
fn outside_a_repository_nothing_is_shown() {
    let scratch = Scratch::new("outside");
    let text = branch_text(ICONS, scratch.path());
    assert_eq!(text, "");
}

#[test]
fn a_detached_head_shows_a_short_hash() {
    let scratch = Scratch::new("detached");
    let root = scratch.repo("repo", "3fa9c1d5b2e84a7f90c1d2e3f4a5b6c7d8e9f0a1\n");
    let text = branch_text(ICONS, &root);
    assert_eq!(text, " \u{f113} \u{e725} @3fa9c1d");
}

#[test]
fn a_head_that_is_not_a_branch_or_a_hash_shows_nothing() {
    let scratch = Scratch::new("odd");
    let root = scratch.repo("repo", "hello there\n");
    let text = branch_text(ICONS, &root);
    assert_eq!(text, "");
}

#[test]
fn no_icons_means_just_the_name() {
    let scratch = Scratch::new("plain");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let text = branch_text("", &root);
    assert_eq!(text, " main");
}

#[test]
fn a_head_without_a_final_newline_is_read() {
    let scratch = Scratch::new("nonewline");
    let root = scratch.repo("repo", "ref: refs/heads/main");
    let text = branch_text(ICONS, &root);
    assert_eq!(text, " \u{f113} \u{e725} main");
}

#[test]
fn a_worktree_file_points_at_the_real_git_folder() {
    let scratch = Scratch::new("worktree");
    let real = scratch.path().join("main/.git/worktrees/w");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("HEAD"), "ref: refs/heads/fix/wt\n").unwrap();
    let work = scratch.path().join("w");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
    let text = branch_text(ICONS, &work);
    assert_eq!(text, " \u{f113} \u{e725} fix/wt");
}

#[test]
fn a_relative_gitdir_is_taken_from_the_folder_that_holds_the_file() {
    let scratch = Scratch::new("relative");
    let git = scratch.path().join("w/real-git");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::write(git.join("HEAD"), "ref: refs/heads/rel\n").unwrap();
    std::fs::write(scratch.path().join("w/.git"), "gitdir: real-git\n").unwrap();
    let text = branch_text(ICONS, &scratch.path().join("w"));
    assert_eq!(text, " \u{f113} \u{e725} rel");
}

#[test]
fn the_prompt_does_not_follow_a_gitdir_to_another_server() {
    let scratch = Scratch::new("far");
    let real = scratch.repo("real", "ref: refs/heads/far\n");
    let work = scratch.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let pointer = format!("gitdir: /{}\n", real.join(".git").display());
    std::fs::write(work.join(".git"), pointer).unwrap();
    assert_eq!(branch_text("", &work), "");
    let script = format!(
        "cd '/{}' && __mittens_prompt_hook; __git_ps1",
        work.display()
    );
    assert_eq!(bash("", &work, &script), " far", "the same server is fine");
}

#[test]
fn a_git_file_that_is_not_a_pointer_shows_nothing() {
    let scratch = Scratch::new("badfile");
    std::fs::create_dir_all(scratch.path().join("w")).unwrap();
    std::fs::write(scratch.path().join("w/.git"), "nonsense\n").unwrap();
    let text = branch_text(ICONS, &scratch.path().join("w"));
    assert_eq!(text, "");
}

#[test]
fn a_very_long_name_is_cut() {
    let scratch = Scratch::new("long");
    let name = "x".repeat(60);
    let root = scratch.repo("repo", &format!("ref: refs/heads/{name}\n"));
    let text = branch_text("", &root);
    assert_eq!(text, format!(" {}\u{2026}", "x".repeat(47)));
}

#[test]
fn the_nearest_repository_wins() {
    let scratch = Scratch::new("nested");
    scratch.repo("outer", "ref: refs/heads/outer\n");
    let inner = scratch.repo("outer/inner", "ref: refs/heads/inner\n");
    let text = branch_text("", &inner);
    assert_eq!(text, " inner");
}

#[test]
fn a_branch_name_cannot_run_a_command_in_the_prompt() {
    let scratch = Scratch::new("hostile");
    let root = scratch.repo(
        "repo",
        "ref: refs/heads/a$(touch pwned)b`touch pwned2`c\\d\n",
    );
    let script = "__mittens_prompt_hook; __git_ps1 '[' ']'; printf '%s' \"${PS1@P}\"; ls";
    let text = bash("", &root, script);
    assert!(text.contains("a?(touch pwned)b?touch pwned2?c?d"), "{text}");
    assert!(!root.join("pwned").exists());
    assert!(!root.join("pwned2").exists());
}

#[test]
fn it_takes_the_place_of_a_git_ps1_that_was_already_defined() {
    let scratch = Scratch::new("replace");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let script = "__git_ps1() { printf ' (real)'; }; __mittens_prompt_hook; __git_ps1";
    let text = bash(ICONS, &root, script);
    assert_eq!(text, " \u{f113} \u{e725} main");
}

#[test]
fn the_two_argument_form_builds_the_prompt() {
    let scratch = Scratch::new("ps1");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let script = "__mittens_prompt_hook; __git_ps1 'pre' 'post'; printf '%s' \"$PS1\"";
    let text = bash("I", &root, script);
    assert_eq!(text, "pre I mainpost");
    let outside = scratch.path();
    let text = bash("I", outside, script);
    assert_eq!(text, "prepost");
}

#[test]
fn a_prompt_that_calls_git_ps1_in_backticks_shows_the_icons() {
    let scratch = Scratch::new("backticks");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let script = "__mittens_prompt_hook; PS1='\\W`__git_ps1`> '; printf '%s' \"${PS1@P}\"";
    let text = bash("I", &root, script);
    assert_eq!(text, "repo I main> ");
}

#[test]
fn the_hook_can_run_before_every_prompt() {
    let scratch = Scratch::new("twice");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let script = "__mittens_prompt_hook; __mittens_prompt_hook; __git_ps1";
    let text = bash("I", &root, script);
    assert_eq!(text, " I main");
}

#[test]
fn the_branch_follows_a_switch() {
    let scratch = Scratch::new("switch");
    let root = scratch.repo("repo", "ref: refs/heads/one\n");
    let script =
        "__mittens_prompt_hook; __git_ps1; echo 'ref: refs/heads/two' > .git/HEAD; __git_ps1";
    let text = bash("", &root, script);
    assert_eq!(text, " one two");
}

#[test]
fn control_characters_in_a_branch_name_cannot_reach_the_screen() {
    let scratch = Scratch::new("escape");
    let root = scratch.repo("repo", "ref: refs/heads/a\u{1b}]0;title\u{7}b\tc\u{7f}d\n");
    let text = branch_text("", &root);
    assert_eq!(text, " a?]0;title?b?c?d");
    assert!(!text.contains('\u{1b}'));
}

fn interactive(icons: &str, folder: &Path, rc: &str) -> String {
    let rc_file = folder.join(format!("rc-{}", rc.len()));
    std::fs::write(&rc_file, rc).unwrap();
    let mut command = Command::new("bash");
    command
        .args(["--noprofile", "--rcfile"])
        .arg(&rc_file)
        .arg("-i")
        .current_dir(folder)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (key, value) in prompt::bash_env(icons) {
        command.env(key, value);
    }
    let mut child = command.spawn().expect("bash is needed for this test");
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"true\nexit\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

const REAL_GIT_PROMPT: &str = "__git_ps1() { printf ' (real)'; }\nPS1='\\W`__git_ps1`> '\n";

#[test]
fn a_real_prompt_shows_the_icons_from_the_very_first_prompt() {
    let scratch = Scratch::new("first");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let shown = interactive("I", &root, REAL_GIT_PROMPT);
    assert!(shown.contains("repo I main> "), "{shown}");
    assert!(!shown.contains("(real)"), "{shown}");
}

#[test]
fn a_prompt_command_that_is_added_to_keeps_the_icons() {
    let scratch = Scratch::new("append");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let rc = format!("{REAL_GIT_PROMPT}PROMPT_COMMAND=\"$PROMPT_COMMAND; true\"\n");
    let shown = interactive("I", &root, &rc);
    assert!(shown.contains("repo I main> "), "{shown}");
}

#[test]
fn a_prompt_command_that_is_replaced_leaves_the_normal_prompt() {
    let scratch = Scratch::new("replace-pc");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let rc = format!("{REAL_GIT_PROMPT}PROMPT_COMMAND='true'\n");
    let shown = interactive("I", &root, &rc);
    assert!(shown.contains("repo (real)> "), "{shown}");
    assert!(!shown.contains(" I main"), "{shown}");
}

#[test]
fn a_real_prompt_outside_a_repository_has_no_branch_part() {
    let scratch = Scratch::new("none");
    let shown = interactive("I", scratch.path(), REAL_GIT_PROMPT);
    let folder = scratch.path().file_name().unwrap().to_string_lossy();
    assert!(shown.contains(&format!("{folder}> ")), "{shown}");
}

const MSYS2_PROMPT: &str = "PS1='\\[\\e]0;\\w\\a\\]\\[\\e[35m\\]UCRT64\\[\\e[0m\\] \\[\\e[33m\\]\\W\\[\\e[0m\\] \\w\\[\\e[0m\\]\\n> '\n";

fn visible(text: &str) -> String {
    text.replace(['\u{1}', '\u{2}', '\r'], "")
}

#[test]
fn a_prompt_that_never_asks_for_the_branch_gets_it_after_the_folder() {
    let scratch = Scratch::new("msys2");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let shown = visible(&interactive("I", &root, MSYS2_PROMPT));
    let folder = root.to_string_lossy();
    let after = format!("{folder}\u{1b}[36m I main\u{1b}[39m\u{1b}[0m\n> ");
    assert!(shown.contains(&after), "{shown:?}");
    assert!(
        shown.contains(&format!("\u{1b}]0;{folder}\u{7}")),
        "{shown:?}"
    );
    assert_eq!(shown.matches(" I main").count(), 2, "{shown:?}");
}

#[test]
fn outside_a_repository_such_a_prompt_looks_as_before() {
    let scratch = Scratch::new("msys2-outside");
    let shown = visible(&interactive("I", scratch.path(), MSYS2_PROMPT));
    let folder = scratch.path().to_string_lossy();
    assert!(
        shown.contains(&format!("{folder}\u{1b}[0m\n> ")),
        "{shown:?}"
    );
}

#[test]
fn a_prompt_that_already_has_the_branch_is_not_given_a_second_one() {
    let scratch = Scratch::new("nested");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let shown = visible(&interactive(
        "I",
        &root,
        "PS1='\\W${__mittens_git_text}> '\n",
    ));
    assert!(
        shown.contains("repo\u{1b}[36m I main\u{1b}[39m> "),
        "{shown:?}"
    );
    assert!(!shown.contains("main\u{1b}[39m\u{1b}[36m"), "{shown:?}");
}

#[test]
fn a_prompt_with_the_folder_only_in_the_window_title_is_left_alone() {
    let scratch = Scratch::new("title-only");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let rc = "PS1='\\[\\e]0;\\w\\a\\]> '\n";
    let shown = visible(&interactive("I", &root, rc));
    assert!(!shown.contains("main"), "{shown:?}");
}

#[test]
fn a_shell_that_does_not_expand_variables_in_the_prompt_is_left_alone() {
    let scratch = Scratch::new("no-promptvars");
    let root = scratch.repo("repo", "ref: refs/heads/main\n");
    let shown = visible(&interactive(
        "I",
        &root,
        "shopt -u promptvars\nPS1='\\w> '\n",
    ));
    assert!(!shown.contains("mittens_git"), "{shown:?}");
}

fn zsh(home: &Scratch, user: Option<&Path>, folder: &Path, icons: &str) -> Option<String> {
    Command::new("zsh").arg("--version").output().ok()?;
    let ours = home.path().join("mittens-zsh");
    prompt::write_zsh_script(&ours).unwrap();
    let script = r#"print -r -- "zdotdir=${ZDOTDIR-unset}"
for f in $precmd_functions; do $f; done
print -rn -- "prompt=${(%)PROMPT}""#;
    let mut command = Command::new("zsh");
    command
        .args(["-d", "-i", "-c", script])
        .current_dir(folder)
        .env("HOME", home.path())
        .env("LANG", "C.UTF-8")
        .env_remove("ZDOTDIR");
    let user = user.map(|p| p.to_str().unwrap());
    for (key, value) in prompt::zsh_env(&ours, user, icons) {
        command.env(key, value);
    }
    let out = command.output().unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && errors.is_empty(), "{errors}");
    Some(String::from_utf8(out.stdout).unwrap())
}

fn without_colors(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn rc(dir: &Path, zshrc: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(".zshenv"), "print -r -- their-zshenv\n").unwrap();
    std::fs::write(
        dir.join(".zshrc"),
        format!("print -r -- their-zshrc\n{zshrc}\n"),
    )
    .unwrap();
}

#[test]
fn zsh_loads_the_users_files_and_shows_the_branch_after_the_path() {
    let home = Scratch::new("zsh-home");
    let repo = home.repo("repo", "ref: refs/heads/feat/search\n");
    rc(home.path(), "PROMPT='[%1~] > '");
    let Some(out) = zsh(&home, None, &repo, ICONS) else {
        return;
    };
    assert_eq!(
        without_colors(&out),
        "their-zshenv\ntheir-zshrc\nzdotdir=unset\nprompt=[repo \u{f113} \u{e725} feat/search] > "
    );
    assert!(out.contains("\x1b[36m"), "{out:?}");
}

#[test]
fn zsh_gets_the_users_own_config_folder_back() {
    let home = Scratch::new("zsh-zdotdir");
    let own = home.path().join("my zsh");
    rc(&own, "PROMPT='%~ > '");
    let repo = home.repo("repo", "ref: refs/heads/main\n");
    let Some(out) = zsh(&home, Some(&own), &repo, "") else {
        return;
    };
    assert_eq!(
        without_colors(&out),
        format!(
            "their-zshenv\ntheir-zshrc\nzdotdir={}\nprompt=~/repo main > ",
            own.display()
        )
    );
}

#[test]
fn a_branch_name_is_shown_as_text_and_never_run() {
    let home = Scratch::new("zsh-literal");
    let name = "a%F{red}$(print ran)`print ran`%%!";
    let repo = home.repo("repo", &format!("ref: refs/heads/{name}\n"));
    for extra in ["", "setopt prompt_subst prompt_bang"] {
        rc(home.path(), &format!("{extra}\nPROMPT='%1~ > '"));
        let Some(out) = zsh(&home, None, &repo, "") else {
            return;
        };
        let out = without_colors(&out);
        assert!(out.ends_with(&format!("prompt=repo {name} > ")), "{out:?}");
    }
}

#[test]
fn zsh_prompts_that_cover_git_or_have_no_path_are_left_alone() {
    let home = Scratch::new("zsh-alone");
    let repo = home.repo("repo", "ref: refs/heads/main\n");
    for (prompt, shown) in [
        ("PROMPT='%m> '; PROMPT='plain> '", "plain> "),
        (
            "my_git_info() { :; }\nPROMPT='%1~ $(my_git_info)> '",
            "repo $(my_git_info)> ",
        ),
        ("PROMPT='%1~> '; RPROMPT='$vcs_info_msg_0_'", "repo> "),
    ] {
        rc(home.path(), prompt);
        let Some(out) = zsh(&home, None, &repo, ICONS) else {
            return;
        };
        let out = without_colors(&out);
        assert!(
            out.ends_with(&format!("prompt={shown}")),
            "{prompt}: {out:?}"
        );
    }
}

#[test]
fn zsh_outside_a_repository_keeps_its_prompt_and_a_detached_head_shows_the_commit() {
    let home = Scratch::new("zsh-detached");
    rc(home.path(), "PROMPT='%1~> '");
    let plain = home.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let detached = home.repo("detached", "3fa9c1d5e8b2a7f0c4d6e1b9a8f7e6d5c4b3a291\n");
    for (folder, shown) in [(&plain, "plain> "), (&detached, "detached @3fa9c1d> ")] {
        let Some(out) = zsh(&home, None, folder, "") else {
            return;
        };
        let out = without_colors(&out);
        assert!(out.ends_with(&format!("prompt={shown}")), "{out:?}");
    }
}

#[test]
fn the_zsh_script_has_unix_line_ends_and_is_written_only_when_it_changes() {
    assert!(!prompt::ZSH_SCRIPT.contains('\r'));
    let scratch = Scratch::new("zsh-script");
    let dir = scratch.path().join("a/b");
    let file = dir.join(".zshenv");
    prompt::write_zsh_script(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), prompt::ZSH_SCRIPT);
    let first = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    prompt::write_zsh_script(&dir).unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), first);
    std::fs::write(&file, "old").unwrap();
    prompt::write_zsh_script(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), prompt::ZSH_SCRIPT);
}
