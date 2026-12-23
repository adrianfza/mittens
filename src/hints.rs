//! Labels on the links, paths, commit hashes and IP addresses on the screen, so that one can be
//! picked with the keyboard.

use crate::config::Config;
use crate::select;
use crate::term::{GridSize, Terminal};
use crate::theme::{Theme, mix};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, Rgb};
use matching::find;

mod matching;

const ALPHABET: &[u8; 26] = b"asdfjklghqwertyuiopzxcvbnm";
const MAX_TARGETS: usize = ALPHABET.len() * ALPHABET.len();
const PLAIN_FADE: f32 = 0.5;
const HIT_TINT: f32 = 0.25;
const TYPED_FADE: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Url,
    Path,
    Hash,
    Address,
}

/// What to do with the text that was picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Copy,
    Type,
}

impl Kind {
    /// Ctrl types it at the prompt and Shift copies it. Otherwise a link opens and the rest is
    /// copied: a path on the screen is never opened, because opening can run a program.
    pub fn action(self, shift: bool, ctrl: bool) -> Action {
        match self {
            _ if ctrl => Action::Type,
            Kind::Url if !shift => Action::Open,
            _ => Action::Copy,
        }
    }
}

/// The text to put at the prompt for `text`, quoted so that a shell takes it as one word and runs
/// nothing in it. `None` when no quoting does that in bash, zsh, PowerShell and cmd alike.
pub fn as_typed(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let has = |set: &str| text.chars().any(|c| set.contains(c));
    let expands = text.contains("$(") || has("`!");
    let special = has(" &|;<>()[]{}^*?\\\"'“”„‘’‚‛") || text.chars().any(char::is_whitespace);
    if !expands && !special {
        Some(text)
    } else if !expands && !has("\"“”„") && !text.ends_with('\\') {
        Some(format!("\"{text}\""))
    } else if !has("'‘’‚‛&|;<>^") {
        Some(format!("'{text}'"))
    } else {
        None
    }
}

struct Target {
    label: String,
    kind: Kind,
    text: String,
    places: Vec<Vec<(usize, usize)>>,
}

/// What typing a letter did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Ignored,
    Narrowed,
    Chosen { kind: Kind, text: String },
}

/// The screen as it was when hints were asked for, with what can be picked on it.
pub struct Hints {
    size: GridSize,
    cells: Vec<Cell>,
    background: Rgb,
    targets: Vec<Target>,
    typed: String,
}

/// The visible rows as they look, each cell with the colors it is drawn in.
fn freeze<T>(term: &Term<T>, theme: &Theme) -> Vec<Cell> {
    let offset = term.grid().display_offset() as i32;
    let mut cells = Vec::with_capacity(term.screen_lines() * term.columns());
    for row in 0..term.screen_lines() as i32 {
        for col in 0..term.columns() {
            let mut cell = term.grid()[Line(row - offset)][Column(col)].clone();
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, cell.flags, term.colors());
            if cell.flags.contains(Flags::HIDDEN) {
                cell.c = ' ';
                cell.extra = None;
            }
            cell.flags
                .remove(Flags::INVERSE | Flags::DIM | Flags::HIDDEN);
            cell.fg = Color::Spec(fg);
            cell.bg = Color::Spec(bg);
            cells.push(cell);
        }
    }
    cells
}

struct Sighting {
    kind: Kind,
    text: String,
    cells: Vec<(usize, usize)>,
}

fn sightings<T>(term: &Term<T>) -> Vec<Sighting> {
    let offset = term.grid().display_offset() as i32;
    let first = Line(-offset);
    let last = Line(term.screen_lines() as i32 - 1 - offset);
    let mut seen = Vec::new();
    let mut line = select::first_row(term, first);
    while line <= last {
        let (mut chars, points, bottom) = select::logical_line(term, line);
        for (c, point) in chars.iter_mut().zip(&points) {
            if term.grid()[*point].flags.contains(Flags::HIDDEN) {
                *c = ' ';
            }
        }
        for found in find(&chars) {
            let cells: Vec<_> = points[found.start..found.end]
                .iter()
                .filter(|p| (first..=last).contains(&p.line))
                .map(|p| ((p.line.0 + offset) as usize, p.column.0))
                .collect();
            if !cells.is_empty() {
                seen.push(Sighting {
                    kind: found.kind,
                    text: chars[found.start..found.end].iter().collect(),
                    cells,
                });
            }
        }
        line = bottom + 1;
    }
    seen
}

fn label(index: usize, length: usize) -> String {
    let letter = |i: usize| ALPHABET[i % ALPHABET.len()] as char;
    if length == 1 {
        letter(index).to_string()
    } else {
        [letter(index), letter(index / ALPHABET.len())]
            .iter()
            .collect()
    }
}

/// Labels go from the bottom of the screen up, so the newest output gets the easiest ones. The
/// same text gets the same label everywhere.
fn targets(mut seen: Vec<Sighting>) -> Vec<Target> {
    seen.sort_by_key(|s| (std::cmp::Reverse(s.cells[0].0), s.cells[0].1));
    let mut targets: Vec<Target> = Vec::new();
    for s in seen {
        match targets.iter().position(|t| t.text == s.text) {
            Some(i) => targets[i].places.push(s.cells),
            None if targets.len() < MAX_TARGETS => targets.push(Target {
                label: String::new(),
                kind: s.kind,
                text: s.text,
                places: vec![s.cells],
            }),
            None => {}
        }
    }
    let length = if targets.len() > ALPHABET.len() { 2 } else { 1 };
    for (i, target) in targets.iter_mut().enumerate() {
        target.label = label(i, length);
    }
    targets
}

impl Hints {
    /// Reads the screen as it is shown. `None` when there is nothing to pick.
    pub fn scan<T>(term: &Term<T>, theme: &Theme) -> Option<Hints> {
        let targets = targets(sightings(term));
        if targets.is_empty() {
            return None;
        }
        Some(Hints {
            size: GridSize {
                cols: term.columns(),
                rows: term.screen_lines(),
            },
            cells: freeze(term, theme),
            background: theme.background(term.colors()),
            targets,
            typed: String::new(),
        })
    }

    pub fn size(&self) -> GridSize {
        self.size
    }

    /// Take a typed letter of a label.
    pub fn type_letter(&mut self, c: char) -> Step {
        let mut next = self.typed.clone();
        next.push(c.to_ascii_lowercase());
        if let Some(t) = self.targets.iter().find(|t| t.label == next) {
            return Step::Chosen {
                kind: t.kind,
                text: t.text.clone(),
            };
        }
        if self.targets.iter().any(|t| t.label.starts_with(&next)) {
            self.typed = next;
            return Step::Narrowed;
        }
        Step::Ignored
    }

    /// Take back the last letter. False if none was typed.
    pub fn erase(&mut self) -> bool {
        self.typed.pop().is_some()
    }

    fn marked_cells(&self, theme: &Theme) -> Vec<Cell> {
        let mut cells = self.cells.clone();
        let mut plain = vec![true; cells.len()];
        let mut letters = Vec::new();
        for target in &self.targets {
            if !target.label.starts_with(&self.typed) {
                continue;
            }
            for place in &target.places {
                for (i, &(row, col)) in place.iter().enumerate() {
                    let at = row * self.size.cols + col;
                    plain[at] = false;
                    match target.label.chars().nth(i) {
                        Some(c) => letters.push((at, c, i < self.typed.len())),
                        None => {
                            if let Color::Spec(bg) = cells[at].bg {
                                cells[at].bg = Color::Spec(mix(bg, theme.accent, HIT_TINT));
                            }
                        }
                    }
                }
            }
        }
        for at in 0..cells.len() {
            if cells[at].flags.contains(Flags::WIDE_CHAR_SPACER) && at > 0 {
                plain[at] = plain[at - 1];
                cells[at].bg = cells[at - 1].bg;
            }
            if plain[at]
                && let (Color::Spec(fg), Color::Spec(bg)) = (cells[at].fg, cells[at].bg)
            {
                cells[at].fg = Color::Spec(mix(fg, bg, PLAIN_FADE));
            }
        }
        for (at, c, typed) in letters {
            let fg = if typed {
                mix(theme.bg, theme.accent, TYPED_FADE)
            } else {
                theme.bg
            };
            if cells[at].flags.contains(Flags::WIDE_CHAR)
                && let Some(next) = cells.get_mut(at + 1)
            {
                next.flags.remove(Flags::WIDE_CHAR_SPACER);
                next.c = ' ';
            }
            let cell = &mut cells[at];
            cell.c = c;
            cell.extra = None;
            cell.flags = (cell.flags & Flags::WRAPLINE) | Flags::BOLD;
            cell.fg = Color::Spec(fg);
            cell.bg = Color::Spec(theme.accent);
        }
        cells
    }

    /// A terminal showing the frozen screen with its labels, to be drawn in the pane's place.
    pub fn view(&self, cfg: &Config, theme: &Theme, cell_px: (u16, u16)) -> Terminal {
        let mut cfg = cfg.clone();
        cfg.terminal.scrollback = 0;
        let mut view = Terminal::new(&cfg, self.size);
        let Rgb { r, g, b } = self.background;
        let setup = format!("\x1b[?25l\x1b]11;rgb:{r:02x}/{g:02x}/{b:02x}\x07");
        view.feed(setup.as_bytes(), theme, cell_px);
        let cells = self.marked_cells(theme);
        let grid = view.term.grid_mut();
        for (at, cell) in cells.into_iter().enumerate() {
            let (row, col) = (at / self.size.cols, at % self.size.cols);
            grid[Line(row as i32)][Column(col)] = cell;
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ColorSettings;

    fn theme() -> Theme {
        Theme::from_config(&ColorSettings::default())
    }

    fn terminal(cols: usize, rows: usize, content: &str) -> Terminal {
        let mut t = Terminal::new(&Config::default(), GridSize { cols, rows });
        t.feed(content.as_bytes(), &theme(), (8, 16));
        t
    }

    #[test]
    fn what_a_pick_does() {
        assert_eq!(Kind::Url.action(false, false), Action::Open);
        assert_eq!(Kind::Url.action(true, false), Action::Copy);
        for kind in [Kind::Path, Kind::Hash, Kind::Address] {
            assert_eq!(kind.action(false, false), Action::Copy);
        }
        for kind in [Kind::Url, Kind::Path, Kind::Hash, Kind::Address] {
            assert_eq!(kind.action(false, true), Action::Type);
            assert_eq!(kind.action(true, true), Action::Type);
        }
    }

    #[test]
    fn typed_text_is_one_word_that_runs_nothing() {
        for (text, typed) in [
            ("src/main.rs", "src/main.rs"),
            ("~/.config/x", "~/.config/x"),
            ("$HOME/x", "$HOME/x"),
            (r"C:\src\main.rs:42", r#""C:\src\main.rs:42""#),
            (r"C:\Program Files\x", r#""C:\Program Files\x""#),
            ("https://a.io/?q=1&r=2", r#""https://a.io/?q=1&r=2""#),
            ("https://a.io/$(reboot)", "'https://a.io/$(reboot)'"),
            ("./a`id`", "'./a`id`'"),
            ("./say \"hi\"", "'./say \"hi\"'"),
            (r"C:\", r"'C:\'"),
            ("Adrian's notes", "\"Adrian's notes\""),
            ("a\r\n\x1bb", "ab"),
        ] {
            assert_eq!(as_typed(text).as_deref(), Some(typed), "{text:?}");
        }
        for text in ["https://a.io/$(x)&y", "./$(x)'y", "./a\"b'c", "./!x|y"] {
            assert_eq!(as_typed(text), None, "{text:?}");
        }
    }

    fn scan(t: &Terminal) -> Hints {
        Hints::scan(&t.term, &theme()).expect("something to pick")
    }

    fn labels(h: &Hints) -> Vec<(&str, &str)> {
        h.targets
            .iter()
            .map(|t| (t.label.as_str(), t.text.as_str()))
            .collect()
    }

    fn row(t: &Terminal, line: i32) -> String {
        (0..t.term.columns())
            .map(|c| t.term.grid()[Line(line)][Column(c)].c)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    #[test]
    fn the_bottom_of_the_screen_gets_the_first_label() {
        let t = terminal(40, 4, "a.rs b.rs\r\nc.rs\r\nd.rs");
        let h = scan(&t);
        assert_eq!(
            labels(&h),
            [("a", "d.rs"), ("s", "c.rs"), ("d", "a.rs"), ("f", "b.rs")]
        );
    }

    #[test]
    fn the_same_text_gets_one_label() {
        let t = terminal(40, 4, "a.rs\r\nb.rs a.rs");
        let h = scan(&t);
        assert_eq!(labels(&h), [("a", "b.rs"), ("s", "a.rs")]);
        let view = h.view(&Config::default(), &theme(), (8, 16));
        assert_eq!(row(&view, 0), "s.rs");
        assert_eq!(row(&view, 1), "a.rs s.rs");
    }

    #[test]
    fn nothing_to_pick() {
        let t = terminal(40, 4, "hello world");
        assert!(Hints::scan(&t.term, &theme()).is_none());
    }

    #[test]
    fn many_targets_need_two_letters() {
        let content: String = (0..30).map(|i| format!("f{i}.rs ")).collect();
        let t = terminal(200, 3, &content);
        let mut h = scan(&t);
        assert_eq!(h.targets.len(), 30);
        assert!(h.targets.iter().all(|t| t.label.len() == 2));
        let mut all: Vec<_> = h.targets.iter().map(|t| t.label.clone()).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 30);
        assert_eq!(h.targets[0].label, "aa");
        assert_eq!(h.targets[26].label, "as");
        assert_eq!(h.type_letter('z'), Step::Narrowed);
        assert!(h.erase());
        assert!(!h.erase());
        assert_eq!(h.type_letter('A'), Step::Narrowed);
        assert_eq!(h.type_letter('q'), Step::Ignored);
        assert_eq!(
            h.type_letter('s'),
            Step::Chosen {
                kind: Kind::Path,
                text: h.targets[26].text.clone()
            }
        );
    }

    #[test]
    fn one_letter_picks_when_that_is_enough() {
        let t = terminal(60, 3, "go to https://example.com/x now");
        let mut h = scan(&t);
        assert_eq!(h.type_letter('s'), Step::Ignored);
        assert_eq!(
            h.type_letter('a'),
            Step::Chosen {
                kind: Kind::Url,
                text: "https://example.com/x".into()
            }
        );
    }

    #[test]
    fn a_wrapped_path_is_one_target() {
        let t = terminal(12, 5, "see src/win/app/hints.rs ok");
        let h = scan(&t);
        assert_eq!(labels(&h), [("a", "src/win/app/hints.rs")]);
        let view = h.view(&Config::default(), &theme(), (8, 16));
        assert_eq!(row(&view, 0), "see arc/win/");
    }

    #[test]
    fn only_what_is_on_screen_is_labelled() {
        let mut t = terminal(40, 3, "old.rs\r\n1\r\n2\r\n3\r\nnew.rs");
        assert_eq!(labels(&scan(&t)), [("a", "new.rs")]);
        t.scroll_to_top();
        assert_eq!(labels(&scan(&t)), [("a", "old.rs")]);
        let view = scan(&t).view(&Config::default(), &theme(), (8, 16));
        assert_eq!(row(&view, 0), "ald.rs");
        assert_eq!(row(&view, 1), "1");
    }

    #[test]
    fn a_path_that_began_above_the_screen_is_still_whole() {
        let mut t = terminal(10, 2, "src/win/app/hints.rs");
        t.feed(b"\r\nx", &theme(), (8, 16));
        let h = scan(&t);
        assert_eq!(labels(&h), [("a", "src/win/app/hints.rs")]);
        assert_eq!(h.targets[0].places[0][0], (0, 0));
    }

    #[test]
    fn hidden_text_is_never_picked_or_shown() {
        let t = terminal(40, 3, "\x1b[8m/home/a/secret.txt\x1b[0m b.rs");
        let h = scan(&t);
        assert_eq!(labels(&h), [("a", "b.rs")]);
        let view = h.view(&Config::default(), &theme(), (8, 16));
        assert_eq!(row(&view, 0).trim_start(), "a.rs");
    }

    fn colors(t: &Terminal, col: usize) -> (Rgb, Rgb) {
        let cell = &t.term.grid()[Line(0)][Column(col)];
        theme().cell_colors(cell.fg, cell.bg, cell.flags, t.term.colors())
    }

    #[test]
    fn the_view_marks_labels_and_hits_and_fades_the_rest() {
        let t = terminal(20, 2, "x a.rs \x1b[7mend\x1b[0m");
        let view = scan(&t).view(&Config::default(), &theme(), (8, 16));
        let theme = theme();
        assert_eq!(
            colors(&view, 0),
            (mix(theme.fg, theme.bg, PLAIN_FADE), theme.bg)
        );
        assert_eq!(colors(&view, 2), (theme.bg, theme.accent));
        assert_eq!(
            colors(&view, 3),
            (theme.fg, mix(theme.bg, theme.accent, HIT_TINT))
        );
        assert_eq!(
            colors(&view, 7),
            (mix(theme.bg, theme.fg, PLAIN_FADE), theme.fg)
        );
        assert!(
            !view
                .mode()
                .contains(alacritty_terminal::term::TermMode::SHOW_CURSOR)
        );
    }

    #[test]
    fn labels_the_typed_letter_no_longer_fits_go_away() {
        let content: String = (0..30).map(|i| format!("f{i}.rs ")).collect();
        let t = terminal(200, 3, &content);
        let mut h = scan(&t);
        let first = h.targets[0].places[0][0].1;
        let other = h.targets[1].places[0][0].1;
        assert_eq!(h.type_letter('a'), Step::Narrowed);
        let view = h.view(&Config::default(), &theme(), (8, 16));
        assert_eq!(colors(&view, first).1, theme().accent);
        assert_eq!(colors(&view, other).1, theme().bg);
        assert_eq!(view.term.grid()[Line(0)][Column(other)].c, 'f');
    }

    #[test]
    fn a_label_on_a_wide_character_leaves_no_half() {
        let t = terminal(30, 2, "./\u{4f60}/a \u{597d}/x.rs");
        let h = scan(&t);
        let view = h.view(&Config::default(), &theme(), (8, 16));
        let wide = &view.term.grid()[Line(0)][Column(7)];
        assert_eq!(wide.c, 's');
        assert!(!wide.flags.contains(Flags::WIDE_CHAR));
        let next = &view.term.grid()[Line(0)][Column(8)];
        assert_eq!(next.c, ' ');
        assert!(!next.flags.contains(Flags::WIDE_CHAR_SPACER));
    }

    #[test]
    fn the_view_keeps_a_background_the_program_chose() {
        let t = terminal(20, 2, "\x1b]11;rgb:10/20/30\x07a.rs");
        let view = scan(&t).view(&Config::default(), &theme(), (8, 16));
        let expected = Rgb {
            r: 0x10,
            g: 0x20,
            b: 0x30,
        };
        assert_eq!(theme().background(view.term.colors()), expected);
    }
}
