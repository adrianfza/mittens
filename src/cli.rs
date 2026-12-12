//! Command-line flags.

use crate::config::RendererChoice;
use std::path::PathBuf;

pub const HELP: &str = "\
mittens - a light, instant terminal for Windows

Usage: mittens [options]

  -s, --shell <name|path>  shell to start (zsh, bash, fish, gitbash, pwsh,
                           powershell, cmd, wsl, auto, or a path to an .exe)
  -p, --profile <name>     start the profile of that name from [[profiles]] in the config
  -c, --config <path>      use this config file instead of %APPDATA%\\mittens\\config.toml
  -r, --renderer <name>    gpu, gdi or auto (overrides the config)
      --list-shells        print the shells found on this PC and exit
      --init-config        write the config file (with --shell in it) if there is
                           none yet, print where it is and exit; never changes an
                           existing file (the installer uses this)
      --bench              show startup timings in the title bar
      --log                record everything sent to/from the shell in %TEMP%\\mittens.log
      --replay <file>      show a file of raw terminal output instead of starting a
                           shell (for testing how things are drawn)
      --commands <list>    run these commands at startup, comma separated, like
                           split_right,split_down,new_tab (see [keys] in the config)
      --screenshot <file>  save a picture of the window (a .bmp file) just before
                           exiting; use with --exit-after
      --exit-after <ms>    close the window after this many milliseconds
                           (4000 if --screenshot is given without it)
  -h, --help               show this help
  -V, --version            show the version
";

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub shell: Option<String>,
    pub profile: Option<String>,
    pub config: Option<PathBuf>,
    pub renderer: Option<RendererChoice>,
    pub list_shells: bool,
    pub init_config: bool,
    pub bench: bool,
    pub log: bool,
    pub replay: Option<PathBuf>,
    pub commands: Vec<String>,
    pub screenshot: Option<PathBuf>,
    pub exit_after: Option<u64>,
    pub help: bool,
    pub version: bool,
}

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        // Support both "--shell zsh" and "--shell=zsh".
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = |name: &str| {
            inline
                .clone()
                .or_else(|| it.next())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag.as_str() {
            "-s" | "--shell" => out.shell = Some(value("--shell")?),
            "-p" | "--profile" => out.profile = Some(value("--profile")?),
            "-c" | "--config" => out.config = Some(PathBuf::from(value("--config")?)),
            "-r" | "--renderer" => out.renderer = Some(value("--renderer")?.parse()?),
            "--list-shells" => out.list_shells = true,
            "--init-config" => out.init_config = true,
            "--bench" => out.bench = true,
            "--log" => out.log = true,
            "--replay" => out.replay = Some(PathBuf::from(value("--replay")?)),
            "--commands" => {
                out.commands = value("--commands")?
                    .split(',')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect();
            }
            "--screenshot" => out.screenshot = Some(PathBuf::from(value("--screenshot")?)),
            "--exit-after" => {
                let ms = value("--exit-after")?;
                out.exit_after = Some(ms.parse().map_err(|_| {
                    format!("--exit-after needs a number of milliseconds, not {ms:?}")
                })?);
            }
            "-h" | "--help" => out.help = true,
            "-V" | "--version" => out.version = true,
            other => return Err(format!("unknown option: {other} (try --help)")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Args, String> {
        parse(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn flags() {
        assert_eq!(p(&[]).unwrap(), Args::default());
        let a = p(&["--shell", "zsh", "--bench"]).unwrap();
        assert_eq!(a.shell.as_deref(), Some("zsh"));
        assert!(a.bench);
        assert_eq!(p(&["--shell=pwsh"]).unwrap().shell.as_deref(), Some("pwsh"));
        assert_eq!(
            p(&["--profile", "work"]).unwrap().profile.as_deref(),
            Some("work")
        );
        assert_eq!(p(&["-p", "dev"]).unwrap().profile.as_deref(), Some("dev"));
        assert_eq!(
            p(&["-c", "x.toml"]).unwrap().config,
            Some(PathBuf::from("x.toml"))
        );
        assert!(p(&["--list-shells"]).unwrap().list_shells);
        assert!(p(&["--init-config"]).unwrap().init_config);
        assert!(p(&["--log"]).unwrap().log);
        assert_eq!(
            p(&["--replay", "x.ans"]).unwrap().replay,
            Some(PathBuf::from("x.ans"))
        );
        assert_eq!(
            p(&["--commands", "split_right, new_tab,"])
                .unwrap()
                .commands,
            vec!["split_right".to_string(), "new_tab".to_string()]
        );
        let a = p(&["--screenshot", "x.bmp", "--exit-after=1500"]).unwrap();
        assert_eq!(a.screenshot, Some(PathBuf::from("x.bmp")));
        assert_eq!(a.exit_after, Some(1500));
        assert!(p(&["--exit-after", "soon"]).is_err());
        assert_eq!(
            p(&["-r", "gdi"]).unwrap().renderer,
            Some(RendererChoice::Gdi)
        );
    }

    #[test]
    fn errors() {
        assert!(p(&["--shell"]).unwrap_err().contains("needs a value"));
        assert!(p(&["--wat"]).unwrap_err().contains("unknown option"));
        assert!(
            p(&["--renderer=dx9"])
                .unwrap_err()
                .contains("unknown renderer")
        );
    }
}
