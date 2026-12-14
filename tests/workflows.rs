//! The GitHub workflows are read as text: what they must keep true can be checked anywhere.

use std::path::PathBuf;

fn workflow(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".github/workflows")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn rust_version(text: &str) -> &str {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("RUST_VERSION:"))
        .map(str::trim)
        .unwrap()
}

#[test]
fn ci_and_releases_build_with_the_same_rust() {
    assert_eq!(
        rust_version(&workflow("ci.yml")),
        rust_version(&workflow("release.yml"))
    );
}

#[test]
fn only_the_publishing_job_may_write() {
    let text = workflow("release.yml");
    assert!(text.contains("\npermissions:\n  contents: read\n"));
    assert_eq!(text.matches("contents: write").count(), 1);
    let publish = text.split("\n  publish:").nth(1).unwrap();
    assert!(publish.contains("contents: write"));
    assert!(publish.contains("if: github.ref_type == 'tag'"));
}

#[test]
fn a_release_is_a_draft_until_the_owner_publishes_it() {
    assert!(workflow("release.yml").contains("--draft"));
}

#[test]
fn the_release_checks_that_the_tag_is_the_version() {
    let text = workflow("release.yml");
    assert!(text.contains("does not match version"));
    assert!(text.contains("git merge-base --is-ancestor"));
}
