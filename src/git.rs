//! Which git branch a folder is on, read from the repository's `HEAD` file. No program is started
//! and nothing but that one small file is read.

use crate::cwd::network_server;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 64;
const MAX_HEAD: u64 = 1024;
const MAX_NAME: usize = 48;
const SHORT_HASH: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub detached: bool,
}

impl Branch {
    pub fn label(&self) -> String {
        if self.detached {
            format!("@{}", self.name)
        } else {
            self.name.clone()
        }
    }
}

/// The branch of the repository that contains `dir`, if there is one.
pub fn branch(dir: &Path) -> Option<Branch> {
    head(&git_dir(dir)?)
}

/// The `.git` folder of the repository that contains `dir`. A `.git` file (a worktree or a
/// submodule) points at the real one.
pub fn git_dir(dir: &Path) -> Option<PathBuf> {
    for folder in dir.ancestors().take(MAX_DEPTH) {
        let dot = folder.join(".git");
        let Ok(meta) = std::fs::metadata(&dot) else {
            continue;
        };
        if meta.is_dir() {
            return Some(dot);
        }
        if meta.is_file() {
            return pointed_at(&dot, folder);
        }
    }
    None
}

fn pointed_at(file: &Path, folder: &Path) -> Option<PathBuf> {
    let text = read_small(file)?;
    let target = text.lines().next()?.strip_prefix("gitdir:")?.trim();
    if target.is_empty() || leaves_for_another_server(target, folder) {
        return None;
    }
    let target = Path::new(target);
    let full = if target.is_absolute() {
        target.to_path_buf()
    } else {
        folder.join(target)
    };
    full.is_dir().then_some(full)
}

fn leaves_for_another_server(target: &str, folder: &Path) -> bool {
    let own = folder.to_string_lossy();
    network_server(target).is_some_and(|server| {
        !network_server(&own).is_some_and(|own| own.eq_ignore_ascii_case(server))
    })
}

/// The branch a `.git` folder says is checked out.
pub fn head(git_dir: &Path) -> Option<Branch> {
    parse_head(&read_small(&git_dir.join("HEAD"))?)
}

fn read_small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_HEAD)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

pub fn parse_head(text: &str) -> Option<Branch> {
    let line = text.lines().next()?.trim();
    if let Some(reference) = line.strip_prefix("ref:") {
        let reference = reference.trim();
        let name = reference
            .strip_prefix("refs/heads/")
            .or_else(|| reference.strip_prefix("refs/"))
            .unwrap_or(reference);
        let name = tidy(name);
        return (!name.is_empty()).then_some(Branch {
            name,
            detached: false,
        });
    }
    let is_hash = matches!(line.len(), 40 | 64) && line.bytes().all(|b| b.is_ascii_hexdigit());
    is_hash.then(|| Branch {
        name: line[..SHORT_HASH].to_string(),
        detached: true,
    })
}

fn tidy(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    if clean.chars().count() <= MAX_NAME {
        return clean;
    }
    let mut short: String = clean.chars().take(MAX_NAME - 1).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mittens-git-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repo(root: &Path, head: &str) -> PathBuf {
        let git = root.join(".git");
        fs::create_dir_all(&git).unwrap();
        fs::write(git.join("HEAD"), head).unwrap();
        git
    }

    fn named(name: &str) -> Branch {
        Branch {
            name: name.to_string(),
            detached: false,
        }
    }

    #[test]
    fn a_branch_is_read_from_head() {
        assert_eq!(parse_head("ref: refs/heads/main\n"), Some(named("main")));
    }

    #[test]
    fn a_branch_name_keeps_its_slashes() {
        assert_eq!(
            parse_head("ref: refs/heads/feat/search\n"),
            Some(named("feat/search"))
        );
    }

    #[test]
    fn head_without_a_newline_is_read() {
        assert_eq!(parse_head("ref: refs/heads/dev"), Some(named("dev")));
    }

    #[test]
    fn head_with_windows_line_ends_is_read() {
        assert_eq!(parse_head("ref: refs/heads/main\r\n"), Some(named("main")));
    }

    #[test]
    fn a_ref_outside_heads_keeps_its_place_without_refs() {
        assert_eq!(
            parse_head("ref: refs/remotes/origin/main\n"),
            Some(named("remotes/origin/main"))
        );
    }

    #[test]
    fn a_detached_head_shows_a_short_hash() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let branch = parse_head(&format!("{hash}\n")).unwrap();
        assert_eq!(branch.name, "0123456");
        assert!(branch.detached);
        assert_eq!(branch.label(), "@0123456");
    }

    #[test]
    fn a_sha256_hash_is_detached_too() {
        let hash = "a".repeat(64);
        assert!(parse_head(&hash).unwrap().detached);
    }

    #[test]
    fn a_hash_of_the_wrong_length_is_not_a_branch() {
        assert_eq!(parse_head(&"a".repeat(39)), None);
        assert_eq!(parse_head(&"a".repeat(41)), None);
    }

    #[test]
    fn a_hash_with_other_characters_is_not_a_branch() {
        assert_eq!(parse_head(&format!("{}g", "a".repeat(39))), None);
    }

    #[test]
    fn nothing_useful_in_head_gives_nothing() {
        assert_eq!(parse_head(""), None);
        assert_eq!(parse_head("\n"), None);
        assert_eq!(parse_head("ref:"), None);
        assert_eq!(parse_head("ref: refs/heads/"), None);
        assert_eq!(parse_head("garbage"), None);
    }

    #[test]
    fn control_characters_in_a_name_are_dropped() {
        let branch = parse_head("ref: refs/heads/ma\x1b]0;x\x07in\n").unwrap();
        assert_eq!(branch.name, "ma]0;xin");
        assert!(!branch.name.chars().any(char::is_control));
    }

    #[test]
    fn a_very_long_name_is_cut_with_an_ellipsis() {
        let long = "x".repeat(200);
        let branch = parse_head(&format!("ref: refs/heads/{long}\n")).unwrap();
        assert_eq!(branch.name.chars().count(), MAX_NAME);
        assert!(branch.name.ends_with('…'));
    }

    #[test]
    fn a_name_of_exactly_the_limit_is_kept_whole() {
        let name = "y".repeat(MAX_NAME);
        let branch = parse_head(&format!("ref: refs/heads/{name}\n")).unwrap();
        assert_eq!(branch.name, name);
    }

    #[test]
    fn a_folder_inside_a_repository_finds_it() {
        let root = scratch("inside");
        repo(&root, "ref: refs/heads/topic\n");
        let deep = root.join("a").join("b").join("c");
        fs::create_dir_all(&deep).unwrap();
        assert_eq!(branch(&deep), Some(named("topic")));
        assert_eq!(branch(&root), Some(named("topic")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_git_folder_without_head_gives_nothing() {
        let root = scratch("nohead");
        fs::create_dir_all(root.join(".git")).unwrap();
        assert_eq!(head(&root.join(".git")), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_nearest_repository_wins() {
        let outer = scratch("nested");
        repo(&outer, "ref: refs/heads/outer\n");
        let inner = outer.join("vendor").join("lib");
        fs::create_dir_all(&inner).unwrap();
        repo(&inner, "ref: refs/heads/inner\n");
        assert_eq!(branch(&inner), Some(named("inner")));
        assert_eq!(branch(&outer), Some(named("outer")));
        let _ = fs::remove_dir_all(&outer);
    }

    #[test]
    fn a_worktree_file_points_at_the_real_git_folder() {
        let root = scratch("worktree");
        let real = root
            .join("main-repo")
            .join(".git")
            .join("worktrees")
            .join("wt");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        let work = root.join("wt");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
        assert_eq!(branch(&work), Some(named("wt-branch")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_relative_gitdir_is_taken_from_the_folder_that_holds_the_file() {
        let root = scratch("relative");
        let real = root.join("store");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("HEAD"), "ref: refs/heads/rel\n").unwrap();
        let work = root.join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join(".git"), "gitdir: ../store\n").unwrap();
        assert_eq!(branch(&work), Some(named("rel")));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_gitdir_on_another_server_is_not_followed() {
        let root = scratch("far-gitdir");
        let real = root.join("real");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("HEAD"), "ref: refs/heads/far\n").unwrap();
        let work = root.join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join(".git"), format!("gitdir: /{}\n", real.display())).unwrap();
        assert_eq!(git_dir(&work), None);
        let shared = PathBuf::from(format!("/{}", work.display()));
        assert!(git_dir(&shared).is_some(), "the same server is fine");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_gitdir_file_that_points_nowhere_gives_nothing() {
        let root = scratch("dangling");
        fs::write(root.join(".git"), "gitdir: /no/such/place\n").unwrap();
        assert_eq!(branch(&root), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_git_file_without_gitdir_gives_nothing() {
        let root = scratch("notgitdir");
        fs::write(root.join(".git"), "hello\n").unwrap();
        assert_eq!(branch(&root), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_huge_head_file_is_only_read_in_part() {
        let root = scratch("huge");
        let git = repo(&root, "");
        let mut text = String::from("ref: refs/heads/big\n");
        text.push_str(&"z".repeat(100_000));
        fs::write(git.join("HEAD"), text).unwrap();
        assert_eq!(branch(&root), Some(named("big")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_branch_follows_a_switch() {
        let root = scratch("switch");
        let git = repo(&root, "ref: refs/heads/one\n");
        assert_eq!(branch(&root), Some(named("one")));
        fs::write(git.join("HEAD"), "ref: refs/heads/two\n").unwrap();
        assert_eq!(branch(&root), Some(named("two")));
        let _ = fs::remove_dir_all(&root);
    }
}
