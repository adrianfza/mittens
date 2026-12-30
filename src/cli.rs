//! Command-line flags.

use crate::config::RendererChoice;
use std::path::PathBuf;

pub const HELP: &str = "\
mittens - a light, instant terminal for Windows

Usage: mittens [options]

  -s, --shell <name|path>  shell to start (zsh, bash, fish, gitbash, pwsh,
                           powershell, cmd, wsl, auto, or a path to an .exe)
  -p, --profile <name>     start the profile of that name from [[profiles]] in the config
  -d, --directory <folder> start the shell in this folder
  -c, --config <path>      use this config file instead of %APPDATA%\\mittens\\config.toml
  -r, --renderer <name>    gpu, gdi or auto (overrides the config)
      --import-theme <file>  import a kitty or Alacritty theme, print
                           its name and exit
      --list-shells        print the shells found on this PC and exit
      --add-explorer-menu  put \"Open mittens here\" in the right-click menu of folders,
                           for this user, and exit
      --remove-explorer-menu
                           take that entry out again and exit
      --init-config        write the config file (with --shell in it) if there is
                           none yet, print where it is and exit; never changes an
                           existing file (the installer uses this)
      --bench              show startup timings in the title bar
      --log                record everything sent to/from the shell in %TEMP%\\mittens.log
      --replay <file>      show a file of raw terminal output instead of starting a
                           shell (for testing how things are drawn)
      --session <file>     open a saved layout (see save_layout), or run the commands
                           in this text file, one per line, at startup
      --no-startup-session  don't open the startup_session file of the config
      --dropdown           a window at the top of the screen that a key shows and hides
                           from any program (dropdown_hotkey in the config)
      --hidden             start the --dropdown window out of sight, until the key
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
    pub directory: Option<PathBuf>,
    pub add_explorer_menu: bool,
    pub remove_explorer_menu: bool,
    pub renderer: Option<RendererChoice>,
    pub list_shells: bool,
    pub init_config: bool,
    pub import_theme: Option<PathBuf>,
    pub bench: bool,
    pub log: bool,
    pub replay: Option<PathBuf>,
    pub session: Option<PathBuf>,
    pub no_startup_session: bool,
    pub dropdown: bool,
    pub hidden: bool,
    pub commands: Vec<String>,
    pub screenshot: Option<PathBuf>,
    pub exit_after: Option<u64>,
    pub help: bool,
    pub version: bool,
}

/// The commands of a session file: one per line (or several separated by commas), `#` starts a
/// comment. A name that is not a command is an error that names the line.
pub fn session_commands(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        for name in line.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match crate::keymap::parse_command(name) {
                Some(Some(_)) => out.push(name.to_string()),
                Some(None) => {}
                None => return Err(format!("line {}: {name:?} is not a command", i + 1)),
            }
        }
    }
    Ok(out)
}

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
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
            "-d" | "--directory" => out.directory = Some(PathBuf::from(value("--directory")?)),
            "--add-explorer-menu" => out.add_explorer_menu = true,
            "--remove-explorer-menu" => out.remove_explorer_menu = true,
            "-r" | "--renderer" => out.renderer = Some(value("--renderer")?.parse()?),
            "--list-shells" => out.list_shells = true,
            "--init-config" => out.init_config = true,
            "--import-theme" => out.import_theme = Some(PathBuf::from(value("--import-theme")?)),
            "--bench" => out.bench = true,
            "--log" => out.log = true,
            "--replay" => out.replay = Some(PathBuf::from(value("--replay")?)),
            "--session" => out.session = Some(PathBuf::from(value("--session")?)),
            "--no-startup-session" => out.no_startup_session = true,
            "--dropdown" => out.dropdown = true,
            "--hidden" => out.hidden = true,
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
    if out.hidden && !out.dropdown {
        return Err("--hidden only goes with --dropdown".into());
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
        assert!(p(&["--no-startup-session"]).unwrap().no_startup_session);
        let a = p(&["--dropdown", "--hidden"]).unwrap();
        assert!(a.dropdown && a.hidden);
        assert!(!p(&["--dropdown"]).unwrap().hidden);
        assert!(p(&["--hidden"]).unwrap_err().contains("--dropdown"));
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

    #[test]
    fn shell_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--shell", "pwsh"]).unwrap().shell.as_deref(),
            Some("pwsh")
        );
        assert_eq!(p(&["--shell=pwsh"]).unwrap().shell.as_deref(), Some("pwsh"));
    }

    #[test]
    fn profile_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--profile", "work"]).unwrap().profile.as_deref(),
            Some("work")
        );
        assert_eq!(
            p(&["--profile=work"]).unwrap().profile.as_deref(),
            Some("work")
        );
    }

    #[test]
    fn config_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--config", "x.toml"]).unwrap().config,
            Some(PathBuf::from("x.toml"))
        );
        assert_eq!(
            p(&["--config=x.toml"]).unwrap().config,
            Some(PathBuf::from("x.toml"))
        );
    }

    #[test]
    fn renderer_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--renderer", "gpu"]).unwrap().renderer,
            Some(RendererChoice::Gpu)
        );
        assert_eq!(
            p(&["--renderer=gpu"]).unwrap().renderer,
            Some(RendererChoice::Gpu)
        );
    }

    #[test]
    fn replay_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--replay", "x.ans"]).unwrap().replay,
            Some(PathBuf::from("x.ans"))
        );
        assert_eq!(
            p(&["--replay=x.ans"]).unwrap().replay,
            Some(PathBuf::from("x.ans"))
        );
    }

    #[test]
    fn commands_accepts_separate_and_inline_values() {
        assert_eq!(p(&["--commands", "new_tab"]).unwrap().commands, ["new_tab"]);
        assert_eq!(p(&["--commands=new_tab"]).unwrap().commands, ["new_tab"]);
    }

    #[test]
    fn screenshot_accepts_separate_and_inline_values() {
        assert_eq!(
            p(&["--screenshot", "x.bmp"]).unwrap().screenshot,
            Some(PathBuf::from("x.bmp"))
        );
        assert_eq!(
            p(&["--screenshot=x.bmp"]).unwrap().screenshot,
            Some(PathBuf::from("x.bmp"))
        );
    }

    #[test]
    fn exit_after_accepts_separate_and_inline_values() {
        assert_eq!(p(&["--exit-after", "25"]).unwrap().exit_after, Some(25));
        assert_eq!(p(&["--exit-after=25"]).unwrap().exit_after, Some(25));
    }

    #[test]
    fn short_shell_flag_takes_a_value() {
        assert_eq!(p(&["-s", "bash"]).unwrap().shell.as_deref(), Some("bash"));
    }

    #[test]
    fn short_profile_flag_takes_a_value() {
        assert_eq!(p(&["-p", "dev"]).unwrap().profile.as_deref(), Some("dev"));
    }

    #[test]
    fn short_config_flag_takes_a_value() {
        assert_eq!(
            p(&["-c", "config.toml"]).unwrap().config,
            Some(PathBuf::from("config.toml"))
        );
    }

    #[test]
    fn short_renderer_flag_takes_a_value() {
        assert_eq!(
            p(&["-r", "gdi"]).unwrap().renderer,
            Some(RendererChoice::Gdi)
        );
    }

    #[test]
    fn short_help_flag_sets_help() {
        assert!(p(&["-h"]).unwrap().help);
    }

    #[test]
    fn short_version_flag_sets_version() {
        assert!(p(&["-V"]).unwrap().version);
    }

    #[test]
    fn each_value_flag_names_it_when_missing_a_value() {
        for (flag, expected) in [
            ("--shell", "--shell needs a value"),
            ("--profile", "--profile needs a value"),
            ("--config", "--config needs a value"),
            ("--directory", "--directory needs a value"),
            ("--renderer", "--renderer needs a value"),
            ("--replay", "--replay needs a value"),
            ("--commands", "--commands needs a value"),
            ("--screenshot", "--screenshot needs a value"),
            ("--exit-after", "--exit-after needs a value"),
        ] {
            assert_eq!(p(&[flag]).unwrap_err(), expected);
        }
    }

    #[test]
    fn duplicate_shell_uses_the_last_value() {
        assert_eq!(
            p(&["--shell", "bash", "--shell", "pwsh"])
                .unwrap()
                .shell
                .as_deref(),
            Some("pwsh")
        );
    }

    #[test]
    fn bare_word_is_reported_as_an_unknown_option() {
        assert_eq!(
            p(&["word"]).unwrap_err(),
            "unknown option: word (try --help)"
        );
    }

    #[test]
    fn commands_trim_items_and_drop_empty_items() {
        assert_eq!(
            p(&["--commands", " split_right, , new_tab, "])
                .unwrap()
                .commands,
            ["split_right", "new_tab"]
        );
    }

    #[test]
    fn empty_commands_value_produces_no_commands() {
        assert!(p(&["--commands="]).unwrap().commands.is_empty());
    }

    #[test]
    fn exit_after_accepts_zero_milliseconds() {
        assert_eq!(p(&["--exit-after", "0"]).unwrap().exit_after, Some(0));
    }

    #[test]
    fn exit_after_rejects_negative_milliseconds_by_name() {
        assert_eq!(
            p(&["--exit-after", "-1"]).unwrap_err(),
            "--exit-after needs a number of milliseconds, not \"-1\""
        );
    }

    #[test]
    fn exit_after_rejects_text_by_name() {
        assert_eq!(
            p(&["--exit-after", "soon"]).unwrap_err(),
            "--exit-after needs a number of milliseconds, not \"soon\""
        );
    }

    #[test]
    fn exit_after_rejects_numbers_above_u64() {
        assert_eq!(
            p(&["--exit-after", "18446744073709551616"]).unwrap_err(),
            "--exit-after needs a number of milliseconds, not \"18446744073709551616\""
        );
    }

    #[test]
    fn renderer_accepts_each_documented_name() {
        assert_eq!(
            p(&["--renderer", "auto"]).unwrap().renderer,
            Some(RendererChoice::Auto)
        );
        assert_eq!(
            p(&["--renderer", "gpu"]).unwrap().renderer,
            Some(RendererChoice::Gpu)
        );
        assert_eq!(
            p(&["--renderer", "gdi"]).unwrap().renderer,
            Some(RendererChoice::Gdi)
        );
    }

    #[test]
    fn renderer_rejects_a_name_outside_the_documented_choices() {
        assert!(
            p(&["--renderer", "dx9"])
                .unwrap_err()
                .contains("unknown renderer \"dx9\"")
        );
    }

    #[test]
    fn unknown_option_names_it_and_points_to_help() {
        assert_eq!(
            p(&["--wat"]).unwrap_err(),
            "unknown option: --wat (try --help)"
        );
    }

    #[test]
    fn a_session_file_is_a_list_of_commands() {
        let text =
            "# my usual layout\nsplit_right\n\n  new_tab  # a second tab\nsplit_down, focus_left\n";
        assert_eq!(
            session_commands(text).unwrap(),
            ["split_right", "new_tab", "split_down", "focus_left"]
        );
    }

    #[test]
    fn a_session_file_may_be_empty_or_all_comments() {
        assert!(session_commands("").unwrap().is_empty());
        assert!(
            session_commands("# nothing\n   \n#more")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_session_file_skips_none_and_accepts_windows_line_ends() {
        assert_eq!(
            session_commands("new_tab\r\nnone\r\nsplit_right\r\n").unwrap(),
            ["new_tab", "split_right"]
        );
    }

    #[test]
    fn a_session_file_saved_with_a_byte_order_mark_still_reads() {
        assert_eq!(session_commands("\u{feff}new_tab\n").unwrap(), ["new_tab"]);
    }

    #[test]
    fn a_session_file_names_the_bad_line() {
        let e = session_commands("new_tab\n\nsplit_sideways\n").unwrap_err();
        assert!(e.contains("line 3"), "{e}");
        assert!(e.contains("split_sideways"), "{e}");
    }

    #[test]
    fn the_directory_flag_takes_a_folder() {
        for args in [
            &["--directory", r"C:\a b"][..],
            &["-d", r"C:\a b"],
            &[r"--directory=C:\a b"],
        ] {
            assert_eq!(
                p(args).unwrap().directory,
                Some(PathBuf::from(r"C:\a b")),
                "{args:?}"
            );
        }
        assert!(p(&["--add-explorer-menu"]).unwrap().add_explorer_menu);
        assert!(p(&["--remove-explorer-menu"]).unwrap().remove_explorer_menu);
    }

    #[test]
    fn the_import_theme_flag_takes_a_path() {
        assert_eq!(
            p(&["--import-theme", "Nord.conf"]).unwrap().import_theme,
            Some(PathBuf::from("Nord.conf"))
        );
        assert!(
            p(&["--import-theme"])
                .unwrap_err()
                .contains("needs a value")
        );
    }

    #[test]
    fn the_session_flag_takes_a_path() {
        assert_eq!(
            p(&["--session", "work.txt"]).unwrap().session,
            Some(PathBuf::from("work.txt"))
        );
        assert_eq!(
            p(&["--session=a b.txt"]).unwrap().session,
            Some(PathBuf::from("a b.txt"))
        );
        assert!(p(&["--session"]).unwrap_err().contains("needs a value"));
    }
}
