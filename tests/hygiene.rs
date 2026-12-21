#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("mittens-hygiene-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let repo = Repo(dir);
        repo.git(&["init", "-q"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "user.name", "test"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(&self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("MITTENS_MAX_FILE_KB")
            .env_remove("MITTENS_MAX_DELETED")
            .env_remove("MITTENS_ALLOW_DELETE");
        command
    }

    fn git(&self, args: &[&str]) -> Output {
        let out = self
            .command("git")
            .args(args)
            .output()
            .expect("git is needed for this test");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn add(&self, rel: &str, bytes: &[u8]) {
        self.write(rel, bytes);
        self.git(&["add", "-f", rel]);
    }

    fn commit_all(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "x"]);
    }

    fn check(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let mut command = self.command("sh");
        command
            .arg(manifest().join("scripts/check-tracked.sh"))
            .args(args);
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("sh is needed for this test")
    }

    fn tracked_passes(&self) -> bool {
        self.check(&[], &[]).status.success()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn a_clean_repository_passes() {
    let repo = Repo::new("clean");
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("src/main.rs", b"fn main() {}\n");
    repo.add("docs/index.md", b"# docs\n");
    let out = repo.check(&[], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn an_empty_repository_passes() {
    let repo = Repo::new("empty");
    assert!(repo.tracked_passes());
    assert!(repo.check(&["--staged"], &[]).status.success());
}

#[test]
fn build_output_at_the_top_is_refused_and_named() {
    let repo = Repo::new("target");
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("target/debug/mittens", b"x");
    let out = repo.check(&[], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("build output: target/debug/mittens"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn build_output_of_a_nested_crate_is_refused() {
    let repo = Repo::new("nested");
    repo.add("vendor/dep/Cargo.toml", b"[package]\n");
    repo.add("vendor/dep/target/release/dep", b"x");
    let out = repo.check(&[], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("vendor/dep/target/release/dep"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_folder_called_target_that_is_not_cargo_output_is_fine() {
    let repo = Repo::new("module");
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("src/target/mod.rs", b"pub fn f() {}\n");
    repo.add("src/target_dir.rs", b"\n");
    repo.add("docs/targets.md", b"\n");
    repo.add("retarget/a.txt", b"\n");
    assert!(repo.tracked_passes());
}

#[test]
fn programs_archives_logs_and_secrets_are_refused() {
    for path in [
        "mittens.exe",
        "tools/helper.pdb",
        "dist/release.zip",
        "old.7z",
        "mittens.log",
        "logs/session.log",
        ".env",
        "config/.env",
        ".env.local",
        "config/.env.production",
    ] {
        let repo = Repo::new("forbidden");
        repo.add("Cargo.toml", b"[package]\n");
        repo.add(path, b"x");
        let out = repo.check(&[], &[]);
        assert_eq!(out.status.code(), Some(1), "{path}");
        assert!(stderr(&out).contains(path), "{path}: {}", stderr(&out));
    }
}

#[test]
fn files_that_only_look_similar_are_fine() {
    let repo = Repo::new("similar");
    for path in [
        "src/exe.rs",
        "docs/log.md",
        "docs/environment.md",
        "src/env.rs",
        "scripts/zip.sh",
        "assets/logo.png",
        "notes.envelope",
        "catalog.log.md",
    ] {
        repo.add(path, b"x");
    }
    let out = repo.check(&[], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_size_limit_is_exact() {
    let repo = Repo::new("size");
    repo.add("at-the-limit.bin", &vec![0u8; 1024]);
    let out = repo.check(&[], &[("MITTENS_MAX_FILE_KB", "1")]);
    assert!(out.status.success(), "{}", stderr(&out));
    repo.add("one-over.bin", &vec![0u8; 1025]);
    let out = repo.check(&[], &[("MITTENS_MAX_FILE_KB", "1")]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        text.contains("one-over.bin") && !text.contains("at-the-limit.bin"),
        "{text}"
    );
}

#[test]
fn the_default_limit_lets_the_icon_font_through_and_stops_a_huge_file() {
    let repo = Repo::new("default-size");
    repo.add("font.ttf", &vec![0u8; 1_900_000]);
    assert!(repo.tracked_passes());
    repo.add("video.bin", &vec![0u8; 2_100_000]);
    let out = repo.check(&[], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("video.bin"));
}

#[test]
fn every_problem_is_listed_not_just_the_first() {
    let repo = Repo::new("all");
    repo.add("target/a", b"x");
    repo.add("b.exe", b"x");
    repo.add("c.log", b"x");
    let text = stderr(&repo.check(&[], &[]));
    for needle in ["target/a", "b.exe", "c.log"] {
        assert!(text.contains(needle), "{needle}: {text}");
    }
}

#[test]
fn the_message_says_how_to_take_a_file_out_of_git() {
    let repo = Repo::new("hint");
    repo.add("target/a", b"x");
    let text = stderr(&repo.check(&[], &[]));
    assert!(text.contains("git rm -r --cached"), "{text}");
    assert!(text.contains("--no-verify"), "{text}");
}

#[test]
fn a_file_with_spaces_and_accents_is_checked_too() {
    let repo = Repo::new("names");
    repo.add("my notes/é copy.log", b"x");
    let out = repo.check(&[], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("my notes/é copy.log"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn an_unknown_option_is_an_error() {
    let repo = Repo::new("usage");
    let out = repo.check(&["--everything"], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("usage"));
}

#[test]
fn staged_mode_looks_only_at_what_the_commit_adds() {
    let repo = Repo::new("staged");
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("target/old", b"x");
    repo.git(&["commit", "-q", "-m", "x"]);
    repo.write("Cargo.toml", b"[package]\nname = \"a\"\n");
    repo.git(&["add", "Cargo.toml"]);
    let out = repo.check(&["--staged"], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!repo.tracked_passes());
    repo.add("target/new", b"x");
    let out = repo.check(&["--staged"], &[]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        text.contains("target/new") && !text.contains("target/old"),
        "{text}"
    );
}

#[test]
fn staged_mode_sees_a_modified_file_that_became_too_big() {
    let repo = Repo::new("grown");
    repo.add("data.bin", b"small");
    repo.git(&["commit", "-q", "-m", "x"]);
    repo.write("data.bin", &vec![1u8; 3000]);
    repo.git(&["add", "data.bin"]);
    let out = repo.check(&["--staged"], &[("MITTENS_MAX_FILE_KB", "2")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("data.bin"));
}

fn thirty_files(repo: &Repo) {
    for i in 0..30 {
        repo.write(&format!("src/f{i}.rs"), format!("// {i}\n").as_bytes());
    }
    repo.commit_all();
}

fn remove(repo: &Repo, count: usize) {
    for i in 0..count {
        repo.git(&["rm", "-q", &format!("src/f{i}.rs")]);
    }
}

#[test]
fn a_commit_that_deletes_a_lot_is_refused() {
    let repo = Repo::new("delete");
    thirty_files(&repo);
    remove(&repo, 26);
    let out = repo.check(&["--staged"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("deletes 26 files"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn deleting_up_to_the_limit_is_allowed() {
    let repo = Repo::new("delete-limit");
    thirty_files(&repo);
    remove(&repo, 25);
    let out = repo.check(&["--staged"], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn a_big_delete_can_be_allowed_on_purpose() {
    let repo = Repo::new("delete-on-purpose");
    thirty_files(&repo);
    remove(&repo, 30);
    assert!(!repo.check(&["--staged"], &[]).status.success());
    assert!(
        repo.check(&["--staged"], &[("MITTENS_ALLOW_DELETE", "1")])
            .status
            .success()
    );
    assert!(
        repo.check(&["--staged"], &[("MITTENS_MAX_DELETED", "40")])
            .status
            .success()
    );
}

#[test]
fn moving_files_is_not_deleting_them() {
    let repo = Repo::new("rename");
    thirty_files(&repo);
    repo.git(&["mv", "src", "lib"]);
    let out = repo.check(&["--staged"], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn deleting_does_not_matter_when_checking_everything() {
    let repo = Repo::new("delete-tracked");
    thirty_files(&repo);
    remove(&repo, 30);
    assert!(repo.tracked_passes());
}

fn with_hook(repo: &Repo) {
    for rel in ["scripts/check-tracked.sh", "scripts/hooks/pre-commit"] {
        let to = repo.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(manifest().join(rel), &to).unwrap();
        std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    repo.git(&["config", "core.hooksPath", "scripts/hooks"]);
}

fn commit(repo: &Repo, extra: &[&str]) -> Output {
    let mut args = vec!["commit", "-q", "-m", "x"];
    args.extend_from_slice(extra);
    repo.command("git").args(args).output().unwrap()
}

#[test]
fn the_hook_stops_a_commit_with_build_output() {
    let repo = Repo::new("hook-target");
    with_hook(&repo);
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("target/debug/mittens", b"x");
    let out = commit(&repo, &[]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("build output: target/debug/mittens"),
        "{}",
        stderr(&out)
    );
    let log = repo
        .command("git")
        .args(["log", "--oneline"])
        .output()
        .unwrap();
    assert!(!log.status.success() || log.stdout.is_empty());
}

#[test]
fn the_hook_lets_a_normal_commit_through() {
    let repo = Repo::new("hook-normal");
    with_hook(&repo);
    repo.add("Cargo.toml", b"[package]\n");
    repo.add("src/main.rs", b"fn main() {}\n");
    let out = commit(&repo, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_hook_stops_the_accident_where_the_project_is_gone() {
    let repo = Repo::new("hook-accident");
    thirty_files(&repo);
    with_hook(&repo);
    remove(&repo, 30);
    repo.add("target/debug/mittens", b"x");
    let out = commit(&repo, &[]);
    assert!(!out.status.success());
    let text = stderr(&out);
    assert!(
        text.contains("deletes 30 files") && text.contains("target/debug/mittens"),
        "{text}"
    );
}

#[test]
fn no_verify_skips_the_hook() {
    let repo = Repo::new("hook-skip");
    with_hook(&repo);
    repo.add("target/a", b"x");
    let out = commit(&repo, &["--no-verify"]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_hook_works_from_a_folder_inside_the_repository() {
    let repo = Repo::new("hook-subfolder");
    with_hook(&repo);
    repo.add("target/a", b"x");
    std::fs::create_dir_all(repo.path().join("docs")).unwrap();
    let out = repo
        .command("git")
        .current_dir(repo.path().join("docs"))
        .args(["commit", "-q", "-m", "x"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn the_files_of_this_repository_pass_their_own_check() {
    if !manifest().join(".git").exists() {
        return;
    }
    let out = Command::new("sh")
        .arg(manifest().join("scripts/check-tracked.sh"))
        .current_dir(manifest())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_script_and_the_hook_are_executable_in_git() {
    if !manifest().join(".git").exists() {
        return;
    }
    let out = Command::new("git")
        .args([
            "ls-files",
            "-s",
            "scripts/check-tracked.sh",
            "scripts/hooks/pre-commit",
        ])
        .current_dir(manifest())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.lines().count(), 2, "{text}");
    for line in text.lines() {
        assert!(
            line.starts_with("100755"),
            "not executable in git: {line}\nfix: git update-index --chmod=+x scripts/check-tracked.sh scripts/hooks/pre-commit"
        );
    }
}

#[test]
fn the_ci_runs_the_check() {
    let ci = std::fs::read_to_string(manifest().join(".github/workflows/ci.yml")).unwrap();
    assert!(ci.contains("sh scripts/check-tracked.sh"));
}

#[test]
fn the_gitignore_keeps_the_usual_mistakes_out() {
    let text = std::fs::read_to_string(manifest().join(".gitignore")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    for pattern in [
        "target/", "*.exe", "*.pdb", "*.log", "*.zip", "*.7z", ".env", ".env.*",
    ] {
        assert!(lines.contains(&pattern), "{pattern}");
    }
}
