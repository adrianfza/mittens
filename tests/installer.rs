//! The installer script (`installer/mittens.iss`) can only be built on Windows with Inno Setup, so
//! these tests read it as text and check what can be checked anywhere: that it agrees with the
//! program and that the files it packs exist.

use mittens::{cli, config, explorer, shell};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script() -> String {
    let path = root().join("installer").join("mittens.iss");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()))
}

fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut out = vec![];
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') && !t.contains(' ') {
            inside = t == header;
        } else if inside && !t.is_empty() && !t.starts_with(';') {
            out.push(t);
        }
    }
    out
}

#[test]
fn the_shell_picker_offers_auto_and_every_shell_mittens_knows() {
    let text = script();
    let offered: Vec<&str> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("AddShell('"))
        .filter_map(|l| l.split('\'').next())
        .collect();
    let mut expected = vec!["auto"];
    expected.extend(shell::KNOWN);
    assert_eq!(
        offered, expected,
        "the installer's picker and shell::KNOWN differ"
    );
}

#[test]
fn the_installer_only_uses_flags_the_program_has() {
    let text = script();
    for flag in ["--init-config", "--shell"] {
        assert!(text.contains(flag), "the installer doesn't use {flag}");
        assert!(cli::HELP.contains(flag), "{flag} is not in mittens --help");
    }
}

#[test]
fn the_installer_looks_for_msys2_where_mittens_does() {
    let default = config::Config::default().shell.msys2_root;
    let expected = default.to_string_lossy().into_owned();
    assert!(
        script().contains(&format!("Msys2Root = '{expected}'")),
        "the installer's MSYS2 folder is not the default msys2_root ({expected})"
    );
    // The [Run] lines can't use a constant, so they spell it out too.
    for line in section(&script(), "Run") {
        if line.contains("bash.exe") {
            assert!(
                line.contains(&format!("{expected}\\usr\\bin\\bash.exe")),
                "{line}"
            );
        }
    }
}

#[test]
fn the_version_defaults_to_the_one_in_cargo_toml() {
    let want = format!("#define AppVersion \"{}\"", env!("CARGO_PKG_VERSION"));
    assert!(
        script().contains(&want),
        "installer/mittens.iss should have {want}"
    );
}

#[test]
fn every_file_the_installer_packs_exists() {
    let text = script();
    for line in section(&text, "Files") {
        let source = line
            .split("Source: \"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap_or_else(|| panic!("no Source in: {line}"));
        if source.starts_with('{') {
            continue;
        }
        let path = root()
            .join("installer")
            .join(source.replace('\\', "/").trim_end_matches("/*"));
        assert!(
            path.exists(),
            "the installer packs {source}, which doesn't exist"
        );
    }
    assert!(text.contains("get-conpty.ps1"));
}

#[test]
fn the_installer_wears_the_program_icon() {
    let text = script();
    let setup = section(&text, "Setup");
    let value = setup
        .iter()
        .find_map(|line| line.strip_prefix("SetupIconFile="))
        .expect("the [Setup] section has no SetupIconFile");
    assert_eq!(value, "..\\assets\\icon\\mittens.ico");
    let icon = root().join("installer").join(value.replace('\\', "/"));
    assert!(icon.exists(), "{} doesn't exist", icon.display());
    assert!(
        setup
            .iter()
            .any(|line| line.strip_prefix("UninstallDisplayIcon=") == Some("{app}\\mittens.exe")),
        "the uninstall entry should show the program's icon"
    );
}

#[test]
fn every_task_that_is_used_is_declared() {
    let text = script();
    let declared: BTreeSet<&str> = section(&text, "Tasks")
        .iter()
        .filter_map(|l| l.strip_prefix("Name: \""))
        .filter_map(|l| l.split('"').next())
        .collect();
    for sec in ["Icons", "Registry", "Run"] {
        for line in section(&text, sec) {
            if let Some(rest) = line.split("Tasks: ").nth(1) {
                let name = rest.split([';', ' ']).next().unwrap();
                assert!(
                    declared.contains(name),
                    "[{sec}] uses an undeclared task: {name}"
                );
            }
        }
    }
    for name in ["conpty", "zsh"] {
        let line = section(&text, "Tasks")
            .into_iter()
            .find(|l| l.starts_with(&format!("Name: \"{name}\"")))
            .unwrap();
        assert!(line.contains("unchecked"), "{name} must be off by default");
    }
}

#[test]
fn it_installs_for_the_current_user_without_admin() {
    let text = script();
    assert!(text.contains("PrivilegesRequired=lowest"));
    assert!(!text.contains("PrivilegesRequired=admin"));
    for line in section(&text, "Registry") {
        assert!(line.contains("Root: HKCU"), "{line}");
    }
}

#[test]
fn the_explorer_menu_task_writes_what_the_program_writes() {
    let text = script();
    let registry = section(&text, "Registry");
    let quoted = |value: &str| format!("\"{}\"", value.replace('"', "\"\""));
    for (key, name, value) in explorer::values(r"{app}\mittens.exe") {
        let name = match name {
            "" => String::new(),
            name => format!(" ValueName: {};", quoted(name)),
        };
        let want = format!(
            "Root: HKCU; Subkey: \"{key}\"; ValueType: string;{name} ValueData: {};",
            quoted(&value)
        );
        assert!(
            registry
                .iter()
                .any(|l| l.starts_with(&want) && l.ends_with("Tasks: explorermenu")),
            "the installer has no line: {want}"
        );
    }
    for key in explorer::KEYS {
        let want = format!("Root: HKCU; Subkey: \"{key}\"; Flags: dontcreatekey uninsdeletekey");
        assert!(registry.contains(&want.as_str()), "uninstall keeps {key}");
    }
}
