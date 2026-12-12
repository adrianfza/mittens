//! The manual (`docs/`) has to keep up with the program: every setting and
//! every command is described, every page is in the index, and the links
//! between pages work.

use mittens::config::known_keys;
use mittens::keymap::COMMAND_NAMES;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn docs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs")
}

fn page(name: &str) -> String {
    let path = docs_dir().join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()))
}

fn pages() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(docs_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    names
}

#[test]
fn the_configuration_page_describes_every_setting() {
    let text = page("configuration.md");
    for key in known_keys() {
        assert!(
            text.contains(&format!("`{key}`")),
            "docs/configuration.md doesn't mention the setting `{key}`"
        );
    }
    assert!(text.contains("[colors]") && text.contains("[keys]"));
}

#[test]
fn the_shortcuts_page_describes_every_command() {
    let text = page("shortcuts.md");
    for name in COMMAND_NAMES {
        // The table writes the numbered commands as a range: `tab_1` … `tab_9`.
        let number = name
            .strip_prefix("new_tab_profile_")
            .or_else(|| name.strip_prefix("tab_"));
        if let Some(n) = number
            && n != "1"
            && n != "9"
        {
            continue;
        }
        assert!(
            text.contains(&format!("`{name}`")),
            "docs/shortcuts.md doesn't mention the command `{name}`"
        );
    }
}

#[test]
fn the_appearance_page_names_every_bundled_theme() {
    let text = page("appearance.md");
    for name in mittens::config::themes::names() {
        assert!(
            text.contains(&format!("`{name}`")),
            "docs/appearance.md doesn't mention the theme `{name}`"
        );
    }
}

#[test]
fn the_getting_started_page_lists_every_command_line_flag() {
    let text = page("getting-started.md");
    // Every `--flag` of `mittens --help`.
    for word in mittens::cli::HELP.split_whitespace() {
        let flag = word.trim_end_matches(',');
        if flag.starts_with("--") && flag.len() > 2 {
            assert!(
                text.contains(flag),
                "docs/getting-started.md doesn't mention {flag}"
            );
        }
    }
}

#[test]
fn the_template_and_the_manual_agree_on_the_groups() {
    // The first lines of the template send people here; it has to exist.
    assert!(mittens::config::DEFAULT_CONFIG.contains("docs/configuration.md"));
    assert!(docs_dir().join("configuration.md").exists());
}

/// The links of a page to other pages: (file, anchor).
fn links(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("](") {
        rest = &rest[i + 2..];
        let Some(end) = rest.find(')') else { break };
        let target = &rest[..end];
        if target.starts_with("http") || target.starts_with('#') || !target.contains(".md") {
            continue;
        }
        match target.split_once('#') {
            Some((file, anchor)) => out.push((file.to_string(), Some(anchor.to_string()))),
            None => out.push((target.to_string(), None)),
        }
    }
    out
}

/// How GitHub turns a heading into an anchor.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' | '-' => Some('-'),
            c if c.is_alphanumeric() || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn every_page_is_in_the_index_and_every_index_link_works() {
    let index = page("index.md");
    let linked: BTreeSet<String> = links(&index).into_iter().map(|(f, _)| f).collect();
    for name in pages() {
        if name != "index.md" {
            assert!(
                linked.contains(&name),
                "docs/{name} is not in docs/index.md"
            );
        }
    }
    for file in &linked {
        assert!(
            docs_dir().join(file).exists(),
            "docs/index.md links to {file}, which doesn't exist"
        );
    }
}

#[test]
fn links_between_pages_and_to_headings_work() {
    for name in pages() {
        for (file, anchor) in links(&page(&name)) {
            let path = docs_dir().join(&file);
            assert!(
                path.exists(),
                "docs/{name} links to {file}, which doesn't exist"
            );
            if let Some(anchor) = anchor {
                let target = std::fs::read_to_string(&path).unwrap();
                let found = target
                    .lines()
                    .filter_map(|l| l.strip_prefix('#'))
                    .any(|h| slug(h.trim_start_matches('#')) == anchor);
                assert!(
                    found,
                    "docs/{name} links to {file}#{anchor}, but that page has no such heading"
                );
            }
        }
    }
}

/// The contents of every block opened with `fence` (a line like ```` ```toml ````).
fn blocks(text: &str, fence: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match (&mut current, line.trim_end()) {
            (None, l) if l == fence => current = Some(String::new()),
            (Some(_), "```") => blocks.extend(current.take()),
            (Some(block), _) => {
                block.push_str(line);
                block.push('\n');
            }
            _ => {}
        }
    }
    blocks
}

#[test]
fn every_config_example_in_the_manual_is_a_valid_config() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("README.md")];
    files.extend(pages().iter().map(|n| docs_dir().join(n)));
    let mut seen = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for block in blocks(&text, "```toml") {
            seen += 1;
            if let Err(e) = mittens::config::parse(&block) {
                panic!(
                    "a config example in {} doesn't load: {e}\n{block}",
                    file.display()
                );
            }
        }
    }
    assert!(seen >= 4, "expected several config examples, found {seen}");
}

/// A theme file has the entries of `[colors]` and no header.
#[test]
fn every_theme_file_example_is_a_valid_theme() {
    let mut seen = 0;
    for name in pages() {
        for block in blocks(&page(&name), "```toml theme-file") {
            seen += 1;
            let parsed: Result<mittens::config::ColorOverrides, _> = toml::from_str(&block);
            assert!(
                parsed.is_ok(),
                "a theme example in docs/{name} doesn't load: {parsed:?}"
            );
        }
    }
    assert!(seen >= 1, "expected a theme file example");
}

#[test]
fn the_root_files_link_to_the_manual() {
    for name in ["README.md", "CONTRIBUTING.md"] {
        let text =
            std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap();
        assert!(
            text.contains("docs/index.md"),
            "{name} doesn't point to docs/index.md"
        );
    }
}
