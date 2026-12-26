//! Finds the shells installed on this machine and decides how to launch them.

use crate::config::{self, Config, profiles};
use crate::prompt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct ShellSpec {
    /// Short name used in the config and on the command line ("zsh", "pwsh").
    pub id: String,
    /// Human-friendly name for lists and the window title.
    pub label: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Variables inherited from whoever started mittens that must not reach the shell (see
    /// [`MSYS_SCRUB`]).
    pub env_remove: Vec<String>,
    /// The folder to start in (`None`: where mittens was started).
    pub cwd: Option<PathBuf>,
    /// The `[[profiles]]` entry it was made from.
    pub profile: Option<String>,
}

/// Whether the folder in a shell's own process follows its `cd`. PowerShell keeps its location
/// apart from the process's, and a WSL launcher only starts a Linux shell.
pub fn process_folder_follows_cd(program: &Path) -> bool {
    let lower = program
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    let name = lower.rsplit('/').next().unwrap_or_default();
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    match stem {
        "pwsh" | "powershell" | "wsl" | "ubuntu" | "debian" | "kali" => false,
        "bash" => !lower.contains("/system32/"),
        _ => true,
    }
}

/// Variables an MSYS2 / Git Bash shell must not inherit.
pub const MSYS_SCRUB: [&str; 3] = ["PS1", "PWD", "OLDPWD"];

/// Bash imports functions from `BASH_FUNC_<name>%%` variables.
pub const GIT_PS1_FALLBACK: (&str, &str) = (
    "BASH_FUNC___git_ps1%%",
    "() { if [ $# -ge 2 ]; then PS1=\"$1$2\"; fi; }",
);

/// Where to look.
pub struct Probe<'a> {
    pub msys2_root: PathBuf,
    pub msystem: String,
    pub program_files: PathBuf,
    pub system32: PathBuf,
    pub path_dirs: Vec<PathBuf>,
    /// Where the script for zsh goes; zsh is left alone when there is none.
    pub zsh_dir: Option<PathBuf>,
    pub zdotdir: Option<String>,
    pub exists: &'a dyn Fn(&Path) -> bool,
}

/// The order "auto" tries shells in.
pub const KNOWN: [&str; 8] = [
    "zsh",
    "bash",
    "fish",
    "gitbash",
    "pwsh",
    "powershell",
    "cmd",
    "wsl",
];

fn is_file(p: &Path) -> bool {
    p.is_file()
}

impl Probe<'static> {
    pub fn from_system(cfg: &Config) -> Self {
        let env_path = |k: &str, fallback: &str| {
            std::env::var_os(k)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(fallback))
        };
        let system_root = env_path("SystemRoot", r"C:\Windows");
        Probe {
            msys2_root: cfg.shell.msys2_root.clone(),
            msystem: cfg.shell.msystem.clone(),
            program_files: env_path("ProgramFiles", r"C:\Program Files"),
            system32: system_root.join("System32"),
            path_dirs: std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
            zsh_dir: config::default_path().and_then(|p| p.parent().map(|d| d.join("zsh"))),
            zdotdir: std::env::var(prompt::ZDOTDIR).ok(),
            exists: &is_file,
        }
    }
}

impl Probe<'_> {
    fn find_in_path(&self, exe: &str) -> Option<PathBuf> {
        self.path_dirs
            .iter()
            .map(|d| d.join(exe))
            .find(|p| (self.exists)(p))
    }

    fn msys_scrub() -> Vec<String> {
        MSYS_SCRUB.iter().map(|s| s.to_string()).collect()
    }

    fn msys_env(&self) -> Vec<(String, String)> {
        vec![
            ("MSYSTEM".into(), self.msystem.clone()),
            ("CHERE_INVOKING".into(), "1".into()),
            ("MSYS2_PATH_TYPE".into(), "inherit".into()),
        ]
    }

    /// Look up one shell by id.
    pub fn lookup(&self, id: &str) -> Option<ShellSpec> {
        let login = || vec!["--login".to_string(), "-i".to_string()];
        let msys = |exe: &str, label: &str, args: Vec<String>| {
            let program = self.msys2_root.join("usr").join("bin").join(exe);
            (self.exists)(&program).then(|| {
                let mut env = self.msys_env();
                if exe == "bash.exe" {
                    env.push((GIT_PS1_FALLBACK.0.into(), GIT_PS1_FALLBACK.1.into()));
                }
                ShellSpec {
                    id: id.into(),
                    label: label.into(),
                    program,
                    args,
                    env,
                    env_remove: Self::msys_scrub(),
                    cwd: None,
                    profile: None,
                }
            })
        };
        let plain = |program: PathBuf, label: &str, args: &[&str]| ShellSpec {
            id: id.into(),
            label: label.into(),
            program,
            args: args.iter().map(|s| s.to_string()).collect(),
            env: vec![],
            env_remove: vec![],
            cwd: None,
            profile: None,
        };

        match id {
            "zsh" => msys("zsh.exe", "zsh (MSYS2)", login()),
            "bash" => msys("bash.exe", "bash (MSYS2)", login()),
            "fish" => msys("fish.exe", "fish (MSYS2)", vec!["--login".into()]),
            "gitbash" => {
                let p = self.program_files.join("Git").join("bin").join("bash.exe");
                (self.exists)(&p).then(|| ShellSpec {
                    env: vec![("CHERE_INVOKING".into(), "1".into())],
                    env_remove: Self::msys_scrub(),
                    ..plain(p, "Git Bash", &["--login", "-i"])
                })
            }
            "pwsh" => self
                .find_in_path("pwsh.exe")
                .or_else(|| {
                    let p = self
                        .program_files
                        .join("PowerShell")
                        .join("7")
                        .join("pwsh.exe");
                    (self.exists)(&p).then_some(p)
                })
                .map(|p| plain(p, "PowerShell 7", &["-NoLogo"])),
            "powershell" => {
                let p = self.system32.join(r"WindowsPowerShell\v1.0\powershell.exe");
                (self.exists)(&p).then(|| plain(p, "Windows PowerShell", &["-NoLogo"]))
            }
            "cmd" => {
                let p = self.system32.join("cmd.exe");
                (self.exists)(&p).then(|| plain(p, "Command Prompt", &[]))
            }
            "wsl" => {
                let p = self.system32.join("wsl.exe");
                (self.exists)(&p).then(|| plain(p, "WSL", &["~"]))
            }
            _ => None,
        }
    }

    /// Every known shell that is installed, in "auto" order.
    pub fn detect(&self) -> Vec<ShellSpec> {
        KNOWN.iter().filter_map(|id| self.lookup(id)).collect()
    }

    /// Turn a config/CLI choice into something to launch.
    pub fn resolve(
        &self,
        choice: &str,
        extra_args: Option<&[String]>,
    ) -> Result<ShellSpec, String> {
        let choice = choice.trim();
        let mut spec = if choice.is_empty() || choice.eq_ignore_ascii_case("auto") {
            self.detect()
                .into_iter()
                .next()
                .ok_or("no shell found on this system")?
        } else if KNOWN.contains(&choice.to_ascii_lowercase().as_str()) {
            let id = choice.to_ascii_lowercase();
            self.lookup(&id)
                .ok_or_else(|| self.not_installed_message(&id))?
        } else if choice.contains(['\\', '/']) || choice.to_ascii_lowercase().ends_with(".exe") {
            let program = PathBuf::from(choice);
            if !(self.exists)(&program) {
                return Err(format!("{choice} does not exist"));
            }
            let (env, env_remove) = if program.starts_with(&self.msys2_root) {
                (self.msys_env(), Self::msys_scrub())
            } else {
                (vec![], vec![])
            };
            let name = program
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            ShellSpec {
                id: name.clone(),
                label: name,
                program,
                args: vec![],
                env,
                env_remove,
                cwd: None,
                profile: None,
            }
        } else {
            return Err(format!(
                "unknown shell \"{choice}\" (use one of: auto, {}, or a full path)",
                KNOWN.join(", ")
            ));
        };
        if let Some(args) = extra_args {
            spec.args = args.to_vec();
        }
        Ok(spec)
    }

    /// `resolve`, but when the shell you chose isn't installed the first one that is takes its
    /// place (and the note says so).
    pub fn resolve_or_auto(
        &self,
        choice: &str,
        args: Option<&[String]>,
    ) -> Result<(ShellSpec, Option<String>), String> {
        match self.resolve(choice, args) {
            Ok(spec) => Ok((spec, None)),
            Err(e) if !choice.trim().eq_ignore_ascii_case("auto") => {
                match self.resolve("auto", None) {
                    Ok(found) => {
                        let note = format!("{e}\n     starting {} instead.", found.label);
                        Ok((found, Some(note)))
                    }
                    Err(_) => Err(e),
                }
            }
            Err(e) => Err(e),
        }
    }

    /// What to run for a new pane.
    pub fn launch(
        &self,
        cfg: &Config,
        profile: Option<&str>,
        shell: Option<&str>,
    ) -> Result<(ShellSpec, Option<String>), String> {
        let (mut spec, note) = self.launch_plain(cfg, profile, shell)?;
        if cfg.shell.git_prompt {
            let icons = &cfg.shell.git_prompt_icons;
            if prompt::wants_icons(&spec.program) {
                spec.env.splice(0..0, prompt::bash_env(icons));
            } else if prompt::wants_zsh_icons(&spec.program)
                && let Some(dir) = &self.zsh_dir
                && prompt::write_zsh_script(dir).is_ok()
            {
                let user = self.zdotdir.as_deref();
                spec.env.splice(0..0, prompt::zsh_env(dir, user, icons));
            }
        }
        Ok((spec, note))
    }

    fn launch_plain(
        &self,
        cfg: &Config,
        profile: Option<&str>,
        shell: Option<&str>,
    ) -> Result<(ShellSpec, Option<String>), String> {
        let named = match (profile, shell) {
            (Some(name), _) => Some(name),
            (None, Some(_)) => None,
            (None, None) => {
                Some(cfg.shell.default_profile.as_str()).filter(|n| !n.trim().is_empty())
            }
        };
        let Some(name) = named else {
            let choice = shell.unwrap_or(&cfg.shell.program);
            return self.resolve_or_auto(choice, cfg.shell.args.as_deref());
        };
        let p = profiles::find(&cfg.profiles, name).ok_or_else(|| {
            let known: Vec<&str> = cfg.profiles.iter().map(|p| p.name.as_str()).collect();
            if known.is_empty() {
                format!("there is no profile called `{name}` (the config has no [[profiles]])")
            } else {
                format!(
                    "there is no profile called `{name}` (the profiles are {})",
                    known.join(", ")
                )
            }
        })?;
        let (mut spec, note) = self.resolve_or_auto(&p.shell, p.shell_args.as_deref())?;
        spec.env
            .extend(p.env.iter().map(|(k, v)| (k.clone(), v.clone())));
        spec.cwd = p.cwd.clone();
        spec.profile = Some(p.name.clone());
        if let Some(title) = p.title.as_deref().filter(|t| !t.trim().is_empty()) {
            spec.label = title.to_string();
        }
        Ok((spec, note))
    }

    fn not_installed_message(&self, id: &str) -> String {
        let hint = match id {
            "zsh" | "fish" => format!(
                "install it from an MSYS2 shell with: pacman -S {id}  (MSYS2 folder: {})",
                self.msys2_root.display()
            ),
            "bash" => format!(
                "install MSYS2 from https://www.msys2.org (looked in {})",
                self.msys2_root.display()
            ),
            "gitbash" => "install Git for Windows from https://git-scm.com".into(),
            "pwsh" => "install PowerShell 7 with: winget install Microsoft.PowerShell".into(),
            _ => "it was not found on this system".into(),
        };
        format!("{id} is not installed: {hint}")
    }
}

/// Variables every shell gets, so programs know what they're talking to.
pub fn common_env() -> [(&'static str, &'static str); 4] {
    [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "mittens"),
        ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn follows(program: &str) -> bool {
        process_folder_follows_cd(Path::new(program))
    }

    #[test]
    fn powershell_and_wsl_do_not_move_their_process_folder() {
        assert!(!follows(r"C:\Program Files\PowerShell\7\pwsh.exe"));
        assert!(!follows(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
        ));
        assert!(!follows(r"C:\Windows\System32\wsl.exe"));
        assert!(!follows("PWSH"));
        assert!(!follows("ubuntu.exe"));
    }

    #[test]
    fn cmd_and_the_msys2_shells_do_move_it() {
        assert!(follows(r"C:\Windows\System32\cmd.exe"));
        assert!(follows(r"C:\msys64\usr\bin\zsh.exe"));
        assert!(follows(r"C:\msys64\usr\bin\bash.exe"));
        assert!(follows(r"C:\msys64\usr\bin\fish.exe"));
        assert!(follows(r"C:\Program Files\Git\bin\bash.exe"));
    }

    #[test]
    fn the_bash_that_starts_wsl_does_not() {
        assert!(!follows(r"C:\Windows\System32\bash.exe"));
        assert!(!follows(r"c:\windows\SYSTEM32\BASH.EXE"));
    }

    #[test]
    fn a_program_nobody_knows_is_trusted() {
        assert!(follows(r"D:\tools\nu.exe"));
        assert!(follows(""));
    }

    fn probe_with<'a>(exists: &'a dyn Fn(&Path) -> bool) -> Probe<'a> {
        Probe {
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: "UCRT64".into(),
            program_files: PathBuf::from(r"C:\Program Files"),
            system32: PathBuf::from(r"C:\Windows\System32"),
            path_dirs: vec![PathBuf::from(r"C:\tools")],
            zsh_dir: None,
            zdotdir: None,
            exists,
        }
    }

    fn fake(installed: &[&str]) -> HashSet<PathBuf> {
        let base = Probe {
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: String::new(),
            program_files: PathBuf::from(r"C:\Program Files"),
            system32: PathBuf::from(r"C:\Windows\System32"),
            path_dirs: vec![PathBuf::from(r"C:\tools")],
            zsh_dir: None,
            zdotdir: None,
            exists: &|_| true,
        };
        installed
            .iter()
            .map(|id| base.lookup(id).unwrap().program)
            .collect()
    }

    #[test]
    fn auto_prefers_zsh_then_falls_back() {
        let set = fake(&["zsh", "bash", "cmd"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let s = probe.resolve("auto", None).unwrap();
        assert_eq!(s.id, "zsh");
        assert_eq!(s.args, vec!["--login", "-i"]);
        assert!(s.env.contains(&("MSYSTEM".into(), "UCRT64".into())));
        assert!(s.env.contains(&("CHERE_INVOKING".into(), "1".into())));

        let set = fake(&["powershell", "cmd"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        assert_eq!(probe.resolve("", None).unwrap().id, "powershell");
    }

    #[test]
    fn detect_lists_only_installed() {
        let set = fake(&["gitbash", "cmd", "wsl"]);
        let ex = |p: &Path| set.contains(p);
        let ids: Vec<String> = probe_with(&ex).detect().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, vec!["gitbash", "cmd", "wsl"]);
    }

    #[test]
    fn missing_shell_explains_how_to_install() {
        let set = fake(&["bash"]);
        let ex = |p: &Path| set.contains(p);
        let err = probe_with(&ex).resolve("zsh", None).unwrap_err();
        assert!(err.contains("pacman -S zsh"), "{err}");
        assert!(
            probe_with(&ex)
                .resolve("nushell", None)
                .unwrap_err()
                .contains("unknown shell")
        );
    }

    #[test]
    fn custom_path_and_args() {
        let nu = Path::new("D:").join("shells").join("nu.exe");
        let ex = |p: &Path| p == nu;
        let probe = probe_with(&ex);
        let args = vec!["-l".to_string()];
        let s = probe.resolve(nu.to_str().unwrap(), Some(&args)).unwrap();
        assert_eq!(s.id, "nu");
        assert_eq!(s.args, args);
        assert!(s.env.is_empty());
        assert!(
            probe
                .resolve(r"D:\nope.exe", None)
                .unwrap_err()
                .contains("does not exist")
        );
    }

    #[test]
    fn msys_shells_do_not_inherit_the_parents_prompt() {
        let set = fake(&["bash", "zsh", "gitbash", "cmd"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        for id in ["bash", "zsh", "gitbash"] {
            let s = probe.lookup(id).unwrap();
            for var in ["PS1", "PWD", "OLDPWD"] {
                assert!(s.env_remove.iter().any(|v| v == var), "{id} keeps {var}");
            }
        }
        assert!(probe.lookup("cmd").unwrap().env_remove.is_empty());
        let custom = Path::new(r"C:\msys64")
            .join("usr")
            .join("bin")
            .join("dash.exe");
        let ex = |p: &Path| p == custom;
        let s = probe_with(&ex)
            .resolve(custom.to_str().unwrap(), None)
            .unwrap();
        assert_eq!(s.env_remove, ["PS1", "PWD", "OLDPWD"]);
    }

    #[test]
    fn bash_gets_a_harmless_git_prompt_function() {
        let set = fake(&["bash", "zsh"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let has = |s: &ShellSpec| s.env.iter().any(|(k, _)| k == GIT_PS1_FALLBACK.0);
        assert!(has(&probe.lookup("bash").unwrap()));
        assert!(!has(&probe.lookup("zsh").unwrap()));
        // The variable name bash looks for, and a body that never prints.
        assert_eq!(GIT_PS1_FALLBACK.0, "BASH_FUNC___git_ps1%%");
        assert!(GIT_PS1_FALLBACK.1.starts_with("() {"));
        assert!(!GIT_PS1_FALLBACK.1.contains("echo"));
        assert!(!GIT_PS1_FALLBACK.1.contains("printf"));
    }

    #[test]
    fn pwsh_found_on_path() {
        let probe_paths = Probe {
            msys2_root: PathBuf::new(),
            msystem: String::new(),
            program_files: PathBuf::from("pf"),
            system32: PathBuf::from("s32"),
            path_dirs: vec![PathBuf::from("a"), PathBuf::from("b")],
            zsh_dir: None,
            zdotdir: None,
            exists: &|p| p == Path::new("b").join("pwsh.exe"),
        };
        assert_eq!(
            probe_paths.lookup("pwsh").unwrap().program,
            Path::new("b").join("pwsh.exe")
        );
    }

    fn config_with_profiles() -> Config {
        crate::config::parse(
            r#"
shell = "bash"
[[profiles]]
name = "work"
shell = "pwsh"
cwd = 'C:\work'
env = { EDITOR = "nvim" }
title = "Work shell"
[[profiles]]
name = "z"
shell = "zsh"
shell_args = ["-l"]
[[profiles]]
name = "ghost"
shell = "fish"
"#,
        )
        .unwrap()
    }

    #[test]
    fn a_profile_adds_its_folder_variables_and_title() {
        let set = fake(&["pwsh", "zsh", "bash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let cfg = config_with_profiles();
        let (spec, note) = probe.launch(&cfg, Some("WORK"), None).unwrap();
        assert!(note.is_none());
        assert_eq!(spec.id, "pwsh");
        assert_eq!(spec.label, "Work shell");
        assert_eq!(spec.cwd.as_deref(), Some(Path::new(r"C:\work")));
        assert!(spec.env.contains(&("EDITOR".into(), "nvim".into())));
        let (spec, _) = probe.launch(&cfg, Some("z"), None).unwrap();
        assert_eq!(spec.args, vec!["-l"]);
        assert_eq!(spec.cwd, None);
        let (spec, note) = probe.launch(&cfg, Some("ghost"), None).unwrap();
        assert_eq!(spec.id, "zsh");
        assert!(note.unwrap().contains("fish is not installed"));
        let e = probe.launch(&cfg, Some("nope"), None).unwrap_err();
        assert!(e.contains("work, z, ghost"), "{e}");
    }

    fn has_prompt_env(spec: &ShellSpec) -> bool {
        spec.env.iter().any(|(k, _)| k == prompt::HOOK)
    }

    #[test]
    fn bash_gets_the_prompt_icons_and_other_shells_do_not() {
        let set = fake(&["bash", "zsh", "pwsh", "cmd", "gitbash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let cfg = config_with_profiles();
        for (shell, expected) in [
            ("bash", true),
            ("gitbash", true),
            ("zsh", false),
            ("pwsh", false),
            ("cmd", false),
        ] {
            let (spec, _) = probe.launch(&cfg, None, Some(shell)).unwrap();
            assert_eq!(has_prompt_env(&spec), expected, "{shell}");
        }
    }

    #[test]
    fn zsh_is_pointed_at_our_script_when_there_is_a_place_for_it() {
        let set = fake(&["zsh"]);
        let ex = |p: &Path| set.contains(p);
        let dir = std::env::temp_dir().join(format!("mittens-shell-zsh-{}", std::process::id()));
        let mut probe = probe_with(&ex);
        probe.zsh_dir = Some(dir.clone());
        probe.zdotdir = Some("C:/me/zsh".into());
        let mut cfg = config_with_profiles();
        let value = |spec: &ShellSpec, key: &str| {
            let found = spec.env.iter().find(|(k, _)| k == key);
            found.map(|(_, v)| v.clone())
        };

        let (spec, _) = probe.launch(&cfg, None, Some("zsh")).unwrap();
        let ours = dir.to_string_lossy().replace('\\', "/");
        assert_eq!(value(&spec, prompt::ZDOTDIR), Some(ours));
        assert_eq!(value(&spec, prompt::USER_ZDOTDIR), Some("C:/me/zsh".into()));
        assert!(value(&spec, prompt::ICONS).is_some());
        assert!(dir.join(".zshenv").is_file());

        cfg.shell.git_prompt = false;
        let (spec, _) = probe.launch(&cfg, None, Some("zsh")).unwrap();
        assert_eq!(value(&spec, prompt::ZDOTDIR), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_icons_setting_reaches_the_shell() {
        let set = fake(&["bash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let mut cfg = config_with_profiles();
        cfg.shell.git_prompt_icons = "<>".into();
        let (spec, _) = probe.launch(&cfg, None, None).unwrap();
        assert!(spec.env.contains(&(prompt::ICONS.into(), "<>".into())));
    }

    #[test]
    fn the_icons_reach_the_shell_as_plain_ascii() {
        let set = fake(&["bash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let mut cfg = config_with_profiles();
        cfg.shell.git_prompt_icons = "\u{f113} \u{e725}".into();
        let (spec, _) = probe.launch(&cfg, None, None).unwrap();
        let sent = spec
            .env
            .iter()
            .find(|(k, _)| k == prompt::ICONS)
            .map(|(_, v)| v.as_str());
        assert_eq!(sent, Some(r"\xef\x84\x93 \xee\x9c\xa5"));
    }

    #[test]
    fn git_prompt_false_leaves_the_shell_alone() {
        let set = fake(&["bash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let mut cfg = config_with_profiles();
        cfg.shell.git_prompt = false;
        let (spec, _) = probe.launch(&cfg, None, None).unwrap();
        assert!(!has_prompt_env(&spec));
        assert!(spec.env.iter().all(|(k, _)| k != prompt::PROMPT_COMMAND));
    }

    #[test]
    fn a_profile_can_take_the_prompt_command_back() {
        let set = fake(&["bash"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let cfg = crate::config::parse(
            "[[profiles]]\nname = \"mine\"\nshell = \"bash\"\nenv = { PROMPT_COMMAND = \"true\" }\n",
        )
        .unwrap();
        let (spec, _) = probe.launch(&cfg, Some("mine"), None).unwrap();
        let last = spec
            .env
            .iter()
            .rfind(|(k, _)| k == prompt::PROMPT_COMMAND)
            .unwrap();
        assert_eq!(last.1, "true");
    }

    #[test]
    fn which_one_wins() {
        let set = fake(&["pwsh", "zsh", "bash", "cmd"]);
        let ex = |p: &Path| set.contains(p);
        let probe = probe_with(&ex);
        let mut cfg = config_with_profiles();
        assert_eq!(probe.launch(&cfg, None, None).unwrap().0.id, "bash");
        cfg.shell.default_profile = "z".into();
        assert_eq!(probe.launch(&cfg, None, None).unwrap().0.id, "zsh");
        assert_eq!(probe.launch(&cfg, None, Some("cmd")).unwrap().0.id, "cmd");
        assert_eq!(
            probe.launch(&cfg, Some("work"), Some("cmd")).unwrap().0.id,
            "pwsh"
        );
        cfg.shell.args = Some(vec!["--top".into()]);
        assert_eq!(
            probe.launch(&cfg, Some("work"), None).unwrap().0.args,
            vec!["-NoLogo"]
        );
        assert_eq!(
            probe.launch(&cfg, None, Some("cmd")).unwrap().0.args,
            vec!["--top"]
        );
    }
}
