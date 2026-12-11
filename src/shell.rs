//! Finds the shells installed on this machine and decides how to launch them.
//!
//! zsh, bash and fish come from MSYS2, which is also where `pacman` lives.
//! They are started directly (not through `msys2_shell.cmd`), which skips a
//! cmd.exe hop and makes startup faster.

use crate::config::Config;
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
    /// Variables inherited from whoever started mittens that must not reach
    /// the shell (see [`MSYS_SCRUB`]).
    pub env_remove: Vec<String>,
}

/// Variables an MSYS2 / Git Bash shell must not inherit.
///
/// When mittens is started from another MSYS2 or Git Bash window, that
/// shell's exported `PS1` comes along. It often calls `__git_ps1`, which only
/// exists where the git prompt script was sourced, so the new shell printed
/// `bash: __git_ps1: command not found` before every prompt. The exported
/// `PWD` is converted to a Windows path (`C:/Users/...`) on the way, which
/// stops `\w` from showing `~`. The shell works both out for itself.
pub const MSYS_SCRUB: [&str; 3] = ["PS1", "PWD", "OLDPWD"];

/// Bash imports functions from `BASH_FUNC_<name>%%` variables. This defines a
/// do-nothing `__git_ps1` before any startup file runs, so a prompt written
/// for Git Bash (a `~/.bashrc` shared between Git Bash and MSYS2) can never
/// fail where MSYS2 has no `git` package. The real one, from
/// `pacman -S git`, replaces it when the git prompt script is sourced.
pub const GIT_PS1_FALLBACK: (&str, &str) = (
    "BASH_FUNC___git_ps1%%",
    "() { if [ $# -ge 2 ]; then PS1=\"$1$2\"; fi; }",
);

/// Where to look. Built from the real system by [`Probe::from_system`];
/// tests build it by hand with a fake `exists`.
pub struct Probe<'a> {
    pub msys2_root: PathBuf,
    pub msystem: String,
    pub program_files: PathBuf,
    pub system32: PathBuf,
    pub path_dirs: Vec<PathBuf>,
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
            // Start in the current folder instead of cd'ing to $HOME.
            ("CHERE_INVOKING".into(), "1".into()),
            // Keep Windows tools (git, code, cargo...) on PATH inside MSYS2.
            ("MSYS2_PATH_TYPE".into(), "inherit".into()),
        ]
    }

    /// Look up one shell by id. `None` if it isn't installed.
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
        };

        match id {
            "zsh" => msys("zsh.exe", "zsh (MSYS2)", login()),
            "bash" => msys("bash.exe", "bash (MSYS2)", login()),
            "fish" => msys("fish.exe", "fish (MSYS2)", vec!["--login".into()]),
            "gitbash" => {
                // Git's bin\bash.exe is a launcher that sets up MINGW64 itself.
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
            // A shell inside the MSYS2 folder still needs the MSYS2 environment.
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

    fn probe_with<'a>(exists: &'a dyn Fn(&Path) -> bool) -> Probe<'a> {
        Probe {
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: "UCRT64".into(),
            program_files: PathBuf::from(r"C:\Program Files"),
            system32: PathBuf::from(r"C:\Windows\System32"),
            path_dirs: vec![PathBuf::from(r"C:\tools")],
            exists,
        }
    }

    // Paths are joined with the host separator, so compare via the probe itself.
    fn fake(installed: &[&str]) -> HashSet<PathBuf> {
        let base = Probe {
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: String::new(),
            program_files: PathBuf::from(r"C:\Program Files"),
            system32: PathBuf::from(r"C:\Windows\System32"),
            path_dirs: vec![PathBuf::from(r"C:\tools")],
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
        // Other shells are left alone.
        assert!(probe.lookup("cmd").unwrap().env_remove.is_empty());
        // A custom shell inside the MSYS2 folder counts as MSYS2.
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
        // Only bash reads exported functions.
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
            exists: &|p| p == Path::new("b").join("pwsh.exe"),
        };
        assert_eq!(
            probe_paths.lookup("pwsh").unwrap().program,
            Path::new("b").join("pwsh.exe")
        );
    }
}
