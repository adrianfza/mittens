//! Saved layouts: tabs, splits and folders as a small text file that `--session` can open.

use crate::config::Config;
use crate::cwd::network_server;
use crate::layout::{Axis, Layout, Node, PaneId};
use crate::shell::{Probe, ShellSpec};
use std::io;
use std::path::{Path, PathBuf};

/// The name of the file `save_layout` writes, next to the config file.
pub const FILE_NAME: &str = "layout.txt";

/// What the file held before the last save.
pub const PREVIOUS_NAME: &str = "layout.previous.txt";

/// A file asking for more panes than this is refused: each one starts a program.
pub const MAX_PANES: usize = 64;

const HEADER: &str = "\
# Saved by mittens: tabs, splits and folders. No text from the screen.
# Open it with --session, or set startup_session = \"layout.txt\" in the config.
";

/// What is remembered about one pane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedPane {
    pub profile: Option<String>,
    pub folder: Option<PathBuf>,
    pub focus: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedTab {
    pub root: Node<SavedPane>,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub tabs: Vec<SavedTab>,
}

/// A saved tab ready to be started.
#[derive(Debug)]
pub struct Built {
    pub layout: Layout,
    /// The panes in the order they are on screen.
    pub panes: Vec<(PaneId, SavedPane)>,
    pub active: PaneId,
}

/// Whether `text` is a saved layout rather than a list of commands.
pub fn is_layout(text: &str) -> bool {
    lines(text)
        .next()
        .is_some_and(|(_, line)| line == "tab" || line.starts_with("tab "))
}

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
}

fn words(line: &str) -> (&str, &str) {
    line.split_once(char::is_whitespace)
        .map_or((line, ""), |(first, rest)| (first, rest.trim()))
}

fn pane_line(number: usize, rest: &str) -> Result<SavedPane, String> {
    let mut pane = SavedPane::default();
    let mut head = rest;
    if let Some(at) = head.find("folder=") {
        let folder = head[at + "folder=".len()..].trim();
        pane.folder = (!folder.is_empty()).then(|| PathBuf::from(folder));
        head = &head[..at];
    }
    if let Some(at) = head.find("profile=") {
        let name = head[at + "profile=".len()..].trim();
        pane.profile = (!name.is_empty()).then(|| name.to_string());
        head = &head[..at];
    }
    match head.trim() {
        "" => {}
        "focus" => pane.focus = true,
        other => {
            return Err(format!(
                "line {number}: {other:?} is not focus, profile= or folder="
            ));
        }
    }
    Ok(pane)
}

struct Reader<'a, I: Iterator<Item = (usize, &'a str)>> {
    lines: std::iter::Peekable<I>,
    panes: usize,
    splits: usize,
}

impl<'a, I: Iterator<Item = (usize, &'a str)>> Reader<'a, I> {
    fn node(&mut self, from: usize) -> Result<Node<SavedPane>, String> {
        let Some((number, line)) = self.lines.next() else {
            return Err(format!(
                "line {from}: a pane, columns or rows is missing after this"
            ));
        };
        let (word, rest) = words(line);
        let axis = match word {
            "pane" => {
                self.panes += 1;
                if self.panes > MAX_PANES {
                    return Err(format!("line {number}: more than {MAX_PANES} panes"));
                }
                return Ok(Node::Leaf(pane_line(number, rest)?));
            }
            "columns" => Axis::Columns,
            "rows" => Axis::Rows,
            _ => return Err(format!("line {number}: expected pane, columns or rows")),
        };
        let percent = rest
            .parse::<f32>()
            .ok()
            .filter(|p| (1.0..=99.0).contains(p))
            .ok_or_else(|| format!("line {number}: {word} needs a percentage from 1 to 99"))?;
        self.splits += 1;
        if self.splits >= MAX_PANES {
            return Err(format!("line {number}: more than {MAX_PANES} panes"));
        }
        let a = self.node(number)?;
        let b = self.node(number)?;
        Ok(Node::Split {
            axis,
            ratio: percent / 100.0,
            a: Box::new(a),
            b: Box::new(b),
        })
    }
}

/// Reads the text of a saved layout. An error names the line.
pub fn parse(text: &str) -> Result<Saved, String> {
    let mut reader = Reader {
        lines: lines(text).peekable(),
        panes: 0,
        splits: 0,
    };
    let mut tabs = Vec::new();
    while let Some((number, line)) = reader.lines.next() {
        let current = match words(line) {
            ("tab", "") => false,
            ("tab", "current") => true,
            _ => return Err(format!("line {number}: expected tab")),
        };
        let root = reader.node(number)?;
        tabs.push(SavedTab { root, current });
    }
    if tabs.is_empty() {
        return Err("there is no tab in it".to_string());
    }
    Ok(Saved { tabs })
}

fn writable(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

fn saved_folder(folder: &Path) -> Option<&str> {
    folder
        .to_str()
        .filter(|f| writable(f) && network_server(f).is_none())
}

fn percent(ratio: f32) -> String {
    let text = format!("{:.1}", (ratio * 100.0).clamp(1.0, 99.0));
    text.strip_suffix(".0").map_or(text.clone(), str::to_string)
}

fn write_node(node: &Node<SavedPane>, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match node {
        Node::Leaf(pane) => {
            out.push_str(&indent);
            out.push_str("pane");
            if pane.focus {
                out.push_str(" focus");
            }
            if let Some(name) = pane
                .profile
                .as_deref()
                .filter(|n| writable(n) && !n.contains("folder="))
            {
                out.push_str(" profile=");
                out.push_str(name);
            }
            if let Some(folder) = pane.folder.as_deref().and_then(saved_folder) {
                out.push_str(" folder=");
                out.push_str(folder);
            }
            out.push('\n');
        }
        Node::Split { axis, ratio, a, b } => {
            let word = match axis {
                Axis::Columns => "columns",
                Axis::Rows => "rows",
            };
            out.push_str(&format!("{indent}{word} {}\n", percent(*ratio)));
            write_node(a, depth + 1, out);
            write_node(b, depth + 1, out);
        }
    }
}

impl Saved {
    /// The file's text. Network folders are left out: opening one at start would contact its
    /// server.
    pub fn to_text(&self) -> String {
        let mut out = String::from(HEADER);
        for tab in &self.tabs {
            out.push_str(if tab.current {
                "tab current\n"
            } else {
                "tab\n"
            });
            write_node(&tab.root, 1, &mut out);
        }
        out
    }

    /// The tab to show.
    pub fn current(&self) -> usize {
        self.tabs.iter().position(|t| t.current).unwrap_or(0)
    }
}

impl SavedTab {
    /// The pane that starts first: the one at the top left.
    pub fn first(&self) -> &SavedPane {
        let mut node = &self.root;
        loop {
            match node {
                Node::Leaf(pane) => return pane,
                Node::Split { a, .. } => node = a,
            }
        }
    }

    /// The layout with ids taken from `next`, in screen order.
    pub fn build(&self, mut next: impl FnMut() -> PaneId) -> Built {
        let mut panes = Vec::new();
        let root = self.root.map(&mut |pane| {
            let id = next();
            panes.push((id, pane.clone()));
            id
        });
        let active = panes
            .iter()
            .find(|(_, p)| p.focus)
            .or(panes.first())
            .map_or(0, |(id, _)| *id);
        Built {
            layout: Layout::from_root(root),
            panes,
            active,
        }
    }
}

/// The shell for a saved pane: its profile, or else `usual`, started in its folder. The second
/// value says what could not be done as saved.
pub fn shell_for(
    pane: &SavedPane,
    probe: &Probe,
    cfg: &Config,
    usual: Option<&ShellSpec>,
    is_dir: impl Fn(&Path) -> bool,
) -> (Option<ShellSpec>, Option<String>) {
    let mut note = None;
    let own = pane
        .profile
        .as_deref()
        .and_then(|name| match probe.launch(cfg, Some(name), None) {
            Ok((spec, warning)) => {
                note = warning;
                Some(spec)
            }
            Err(e) => {
                note = Some(format!("{e}; this is the usual shell"));
                None
            }
        });
    let mut spec = own.or_else(|| usual.cloned());
    if let (Some(spec), Some(folder)) = (&mut spec, &pane.folder) {
        let shown = folder.display();
        if network_server(&folder.to_string_lossy()).is_some() {
            note = Some(format!("{shown} is on another computer and was not opened"));
        } else if is_dir(folder) {
            spec.cwd = Some(folder.clone());
        } else {
            note = Some(format!("the folder {shown} is not there any more"));
        }
    }
    (spec, note)
}

#[derive(Debug, PartialEq)]
enum SessionFile {
    Commands(Vec<String>),
    Layout(Saved),
}

fn read_session(text: &str) -> Result<SessionFile, String> {
    if is_layout(text) {
        parse(text).map(SessionFile::Layout)
    } else {
        crate::cli::session_commands(text).map(SessionFile::Commands)
    }
}

/// What to open at start.
#[derive(Debug, Default, PartialEq)]
pub struct Opening {
    pub layout: Option<Saved>,
    pub commands: Vec<String>,
    /// What went wrong with the `startup_session` file, to be shown in the first pane.
    pub note: Option<String>,
}

/// Reads the `--session` file, or else the `startup_session` one. Only a bad `--session` file is
/// an error: a bad or missing startup file must not stop the terminal from opening.
pub fn opening(asked: Option<&Path>, startup: Option<&Path>) -> Result<Opening, String> {
    let mut out = Opening::default();
    let Some(path) = asked.or(startup) else {
        return Ok(out);
    };
    let read = match std::fs::read_to_string(path) {
        Ok(text) => read_session(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if asked.is_none() && e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    };
    match read {
        Ok(SessionFile::Layout(saved)) => out.layout = Some(saved),
        Ok(SessionFile::Commands(list)) => out.commands = list,
        Err(e) if asked.is_none() => out.note = Some(format!("startup_session: {e}")),
        Err(e) => return Err(e),
    }
    Ok(out)
}

/// The `startup_session` file, when the config names one and nothing on the command line asked
/// for something else. A relative name is taken from the folder of the config file.
pub fn startup_file(
    setting: &str,
    asked_otherwise: bool,
    config_path: Option<&Path>,
) -> Option<PathBuf> {
    let setting = setting.trim();
    if setting.is_empty() || asked_otherwise || network_server(setting).is_some() {
        return None;
    }
    let path = Path::new(setting);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    Some(config_path?.parent()?.join(path))
}

/// Writes a saved layout next to the config file, keeping the one that was there.
pub fn write(config_path: &Path, text: &str) -> io::Result<PathBuf> {
    let folder = config_path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let target = folder.join(FILE_NAME);
    let fresh = folder.join("layout.new.txt");
    std::fs::write(&fresh, text)?;
    if target.exists() {
        std::fs::copy(&target, folder.join(PREVIOUS_NAME))?;
    }
    std::fs::rename(&fresh, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const WORKED: &str = "\
tab
  columns 60
    pane folder=C:\\dev\\C#, more, and  spaces
    rows 33.3
      pane focus profile=my work folder=C:\\dev\\mittens
      pane
tab current
  pane profile=work
";

    fn ids() -> impl FnMut() -> PaneId {
        let mut next = 0;
        move || {
            next += 1;
            next
        }
    }

    #[test]
    fn a_layout_reads_back_as_it_was_written() {
        let saved = parse(WORKED).unwrap();
        assert_eq!(saved.to_text(), format!("{HEADER}{WORKED}"));
        assert_eq!(parse(&saved.to_text()).unwrap(), saved);
        assert_eq!(saved.current(), 1);
        let first = saved.tabs[0].first();
        assert_eq!(
            first.folder.as_deref(),
            Some(Path::new(r"C:\dev\C#, more, and  spaces"))
        );
    }

    #[test]
    fn building_gives_ids_in_screen_order_and_finds_the_focus() {
        let saved = parse(WORKED).unwrap();
        let built = saved.tabs[0].build(ids());
        assert_eq!(built.layout.leaves(), [1, 2, 3]);
        assert_eq!(
            built.panes.iter().map(|p| p.0).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(built.active, 2);
        assert_eq!(built.panes[1].1.profile.as_deref(), Some("my work"));
        assert_eq!(saved.tabs[1].build(ids()).active, 1);
    }

    #[test]
    fn indentation_and_line_ends_do_not_matter() {
        let text = "\u{feff}# note\r\n\r\ntab current\r\nrows 50\r\npane\r\n\t\tpane focus\r\n";
        let saved = parse(text).unwrap();
        assert!(saved.tabs[0].current);
        assert_eq!(saved.tabs[0].build(ids()).active, 2);
    }

    #[test]
    fn mistakes_name_the_line() {
        for (text, what) in [
            ("", "no tab"),
            ("pane\n", "line 1: expected tab"),
            ("tab\n", "line 1: a pane"),
            ("tab\n columns 50\n  pane\n", "line 2: a pane"),
            ("tab\n pane\n pane\n", "line 3: expected tab"),
            ("tab\n columns 0\n", "line 2: columns needs a percentage"),
            ("tab\n rows half\n", "line 2: rows needs a percentage"),
            ("tab\n rows NaN\n", "line 2: rows needs a percentage"),
            ("tab\n split_right\n", "line 2: expected pane"),
            ("tab\n pane run=calc.exe\n", "line 2: \"run=calc.exe\""),
            ("tab two\n pane\n", "line 1: expected tab"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(what), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn too_many_panes_are_refused() {
        let many = "tab\n pane\n".repeat(MAX_PANES);
        assert_eq!(parse(&many).unwrap().tabs.len(), MAX_PANES);
        let one_more = "tab\n pane\n".repeat(MAX_PANES + 1);
        assert!(parse(&one_more).unwrap_err().contains("panes"));
        let deep = format!("tab\n{}", "rows 50\n".repeat(100_000));
        assert!(parse(&deep).unwrap_err().contains("panes"));
    }

    #[test]
    fn a_session_file_is_one_kind_or_the_other() {
        assert!(is_layout("# mine\n\ntab current\n pane\n"));
        for text in [
            "new_tab\n",
            "tab_2\n",
            "split_right, tab_1\n",
            "",
            "# tab\n",
        ] {
            assert!(!is_layout(text), "{text:?}");
        }
        assert_eq!(
            read_session("new_tab\n").unwrap(),
            SessionFile::Commands(vec!["new_tab".into()])
        );
        assert!(matches!(
            read_session("tab\npane"),
            Ok(SessionFile::Layout(_))
        ));
        assert!(read_session("tab\nnonsense").is_err());
    }

    #[test]
    fn what_cannot_be_written_safely_is_left_out() {
        let pane = |folder: &str, profile: &str| SavedPane {
            profile: Some(profile.into()),
            folder: Some(folder.into()),
            focus: false,
        };
        for (folder, profile) in [
            ("C:\\a\n pane profile=evil", "a\nb"),
            (r"\\server\share", " "),
            (r"\\?\UNC\server\share", ""),
        ] {
            let saved = Saved {
                tabs: vec![SavedTab {
                    root: Node::Leaf(pane(folder, profile)),
                    current: false,
                }],
            };
            assert_eq!(
                saved.to_text(),
                format!("{HEADER}tab\n  pane\n"),
                "{folder:?}"
            );
        }
    }

    fn config() -> Config {
        crate::config::parse("[[profiles]]\nname = \"Work\"\nshell = \"cmd\"\n").unwrap()
    }

    fn resolve(pane: &SavedPane, folders: &[&str]) -> (Option<ShellSpec>, Option<String>) {
        let cfg = config();
        let probe = Probe {
            msys2_root: PathBuf::from(r"C:\msys64"),
            msystem: "UCRT64".into(),
            program_files: PathBuf::from(r"C:\Program Files"),
            system32: PathBuf::from(r"C:\Windows\System32"),
            path_dirs: Vec::new(),
            zsh_dir: None,
            zdotdir: None,
            exists: &|_| true,
        };
        let (usual, _) = probe.launch(&cfg, None, Some("powershell")).unwrap();
        let known: HashMap<&str, ()> = folders.iter().map(|f| (*f, ())).collect();
        shell_for(pane, &probe, &cfg, Some(&usual), |p| {
            known.contains_key(p.to_str().unwrap())
        })
    }

    #[test]
    fn a_pane_comes_back_with_its_profile_and_folder() {
        let pane = SavedPane {
            profile: Some("work".into()),
            folder: Some("here".into()),
            focus: false,
        };
        let (spec, note) = resolve(&pane, &["here"]);
        let spec = spec.unwrap();
        assert_eq!(spec.id, "cmd");
        assert_eq!(spec.profile.as_deref(), Some("Work"));
        assert_eq!(spec.cwd, Some("here".into()));
        assert_eq!(note, None);
        let (spec, note) = resolve(&SavedPane::default(), &[]);
        assert_eq!(spec.unwrap().id, "powershell");
        assert_eq!(note, None);
    }

    #[test]
    fn what_is_gone_is_said_and_the_usual_is_used() {
        let gone = SavedPane {
            folder: Some("away".into()),
            ..SavedPane::default()
        };
        let (spec, note) = resolve(&gone, &[]);
        assert_eq!(spec.unwrap().cwd, None);
        assert!(note.unwrap().contains("away is not there"));
        let unknown = SavedPane {
            profile: Some("home".into()),
            ..SavedPane::default()
        };
        let (spec, note) = resolve(&unknown, &[]);
        assert_eq!(spec.unwrap().id, "powershell");
        assert!(note.unwrap().contains("no profile called `home`"));
    }

    #[test]
    fn a_network_folder_in_a_file_is_not_opened() {
        let far = SavedPane {
            folder: Some(r"\\server\share".into()),
            ..SavedPane::default()
        };
        let cfg = config();
        let probe = Probe::from_system(&cfg);
        let usual = ShellSpec {
            id: "cmd".into(),
            label: "cmd".into(),
            program: "cmd.exe".into(),
            args: Vec::new(),
            env: Vec::new(),
            env_remove: Vec::new(),
            cwd: None,
            profile: None,
        };
        let (spec, note) = shell_for(&far, &probe, &cfg, Some(&usual), |_| {
            panic!("the folder must not even be looked at")
        });
        assert_eq!(spec.unwrap().cwd, None);
        assert!(note.unwrap().contains("another computer"));
    }

    #[test]
    fn the_startup_file_is_only_for_a_plain_start() {
        let config = Path::new("/home/a/mittens/config.toml");
        let found = startup_file("layout.txt", false, Some(config));
        assert_eq!(found, Some("/home/a/mittens/layout.txt".into()));
        assert_eq!(
            startup_file("/tmp/x.txt", false, Some(config)),
            Some("/tmp/x.txt".into())
        );
        for (setting, otherwise) in [("", false), ("  ", false), ("layout.txt", true)] {
            assert_eq!(startup_file(setting, otherwise, Some(config)), None);
        }
        assert_eq!(
            startup_file(r"\\server\share\x.txt", false, Some(config)),
            None
        );
        assert_eq!(startup_file("layout.txt", false, None), None);
    }

    #[test]
    fn a_bad_startup_file_does_not_stop_the_start() {
        let dir = std::env::temp_dir().join(format!("mittens-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.txt");
        let bad = dir.join("bad.txt");
        let commands = dir.join("commands.txt");
        let gone = dir.join("gone.txt");
        std::fs::write(&good, "tab\n  pane\n").unwrap();
        std::fs::write(&bad, "tab\n  pain\n").unwrap();
        std::fs::write(&commands, "new_tab\n").unwrap();

        assert_eq!(opening(None, None).unwrap(), Opening::default());
        assert_eq!(opening(None, Some(&gone)).unwrap(), Opening::default());
        assert!(opening(None, Some(&good)).unwrap().layout.is_some());
        assert_eq!(
            opening(Some(&commands), None).unwrap().commands,
            ["new_tab"]
        );
        let broken = opening(None, Some(&bad)).unwrap();
        assert!(broken.layout.is_none());
        assert!(broken.note.unwrap().contains("line 2"));
        assert!(opening(Some(&bad), None).unwrap_err().contains("line 2"));
        assert!(
            opening(Some(&gone), None)
                .unwrap_err()
                .contains("can't read")
        );
        assert!(opening(Some(&good), Some(&bad)).unwrap().note.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_keeps_the_one_before() {
        let dir = std::env::temp_dir().join(format!("mittens-layout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("config.toml");
        let target = write(&config, "one").unwrap();
        assert_eq!(target, dir.join(FILE_NAME));
        assert!(!dir.join(PREVIOUS_NAME).exists());
        write(&config, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "two");
        assert_eq!(
            std::fs::read_to_string(dir.join(PREVIOUS_NAME)).unwrap(),
            "one"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
