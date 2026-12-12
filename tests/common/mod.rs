//! Helpers shared by the integration tests: a terminal screen you can feed
//! bytes and read back as text, fixture files and golden-file checks.
#![allow(dead_code)]

use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::Color;
use mittens::config::Config;
use mittens::term::{Action, GridSize, Terminal};
use mittens::theme::Theme;
use std::path::PathBuf;

/// A terminal plus what the shell would see coming back from it.
pub struct Screen {
    pub term: Terminal,
    pub cols: usize,
    pub rows: usize,
    theme: Theme,
    /// Everything the terminal asked the window to do so far.
    pub actions: Vec<Action>,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Screen {
        Screen::with_config(&Config::default(), cols, rows)
    }

    pub fn with_config(cfg: &Config, cols: usize, rows: usize) -> Screen {
        Screen {
            term: Terminal::new(cfg, GridSize { cols, rows }),
            cols,
            rows,
            theme: Theme::from_config(&cfg.colors),
            actions: Vec::new(),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> &mut Screen {
        let actions = self.term.feed(bytes, &self.theme, (10, 20));
        self.actions.extend(actions);
        self
    }

    pub fn feed_str(&mut self, text: &str) -> &mut Screen {
        self.feed(text.as_bytes())
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols;
        self.rows = rows;
        self.term.resize(GridSize { cols, rows });
    }

    /// The cell at column `x` of screen row `y` (as shown: scrolled back
    /// into the history if the user scrolled).
    pub fn cell(&self, x: usize, y: i32) -> &Cell {
        let grid = self.term.term.grid();
        let line = y - grid.display_offset() as i32;
        &grid[Point::new(Line(line), Column(x))]
    }

    /// Visible line `y` as text: wide characters once, no trailing spaces.
    pub fn line(&self, y: i32) -> String {
        let mut out = String::new();
        for x in 0..self.cols {
            let cell = self.cell(x, y);
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            out.push(if cell.c == '\t' { ' ' } else { cell.c });
            if let Some(extra) = cell.zerowidth() {
                out.extend(extra);
            }
        }
        out.trim_end().to_string()
    }

    /// The whole screen as text, without the empty lines at the bottom.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = (0..self.rows as i32).map(|y| self.line(y)).collect();
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines.join("\n") + "\n"
    }

    /// (column, row) of the cursor on screen.
    pub fn cursor(&self) -> (usize, i32) {
        let p = self.term.term.grid().cursor.point;
        (p.column.0, p.line.0)
    }

    /// Every run of cells with a non-default look, e.g. `1:0-4 fg=#ff0000 bold`.
    pub fn styles(&self) -> String {
        let mut out = String::new();
        for y in 0..self.rows as i32 {
            let mut x = 0;
            while x < self.cols {
                let look = self.look(x, y);
                let mut end = x + 1;
                while end < self.cols && self.look(end, y) == look {
                    end += 1;
                }
                if !look.is_empty() && !self.cell(x, y).c.is_whitespace() | (look.contains("bg=")) {
                    out += &format!("{y}:{x}-{} {look}\n", end - 1);
                }
                x = end;
            }
        }
        out
    }

    fn look(&self, x: usize, y: i32) -> String {
        let cell = self.cell(x, y);
        let mut parts = Vec::new();
        let color = |c: Color| match c {
            Color::Named(n) => format!("{n:?}"),
            Color::Indexed(i) => format!("idx{i}"),
            Color::Spec(c) => format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b),
        };
        if cell.fg != Color::Named(alacritty_terminal::vte::ansi::NamedColor::Foreground) {
            parts.push(format!("fg={}", color(cell.fg)));
        }
        if cell.bg != Color::Named(alacritty_terminal::vte::ansi::NamedColor::Background) {
            parts.push(format!("bg={}", color(cell.bg)));
        }
        for (flag, name) in [
            (Flags::BOLD, "bold"),
            (Flags::DIM, "dim"),
            (Flags::ITALIC, "italic"),
            (Flags::UNDERLINE, "underline"),
            (Flags::DOUBLE_UNDERLINE, "double-underline"),
            (Flags::UNDERCURL, "undercurl"),
            (Flags::DOTTED_UNDERLINE, "dotted-underline"),
            (Flags::DASHED_UNDERLINE, "dashed-underline"),
            (Flags::STRIKEOUT, "strike"),
            (Flags::INVERSE, "reverse"),
            (Flags::HIDDEN, "hidden"),
        ] {
            if cell.flags.contains(flag) {
                parts.push(name.to_string());
            }
        }
        parts.join(" ")
    }
}

pub fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The bytes of `tests/fixtures/<name>`.
///
/// A fixture is raw terminal output, so its lines end in CR LF. When Git
/// converts line endings (`core.autocrlf` on Windows) the CRs disappear and
/// every screen test fails in a confusing way; `.gitattributes` keeps Git from
/// touching these files, and this check says so if it happens anyway.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = tests_dir().join("fixtures").join(name);
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()));
    assert!(
        !(bytes.contains(&b'\n') && !bytes.contains(&b'\r')),
        "{} has lines but no carriage returns: Git converted its line endings. \
         Restore the file (`git checkout -- tests/fixtures`) with the .gitattributes \
         of the repository in place; the fixtures must keep their CR LF.",
        path.display()
    );
    bytes
}

/// Compare `actual` with `tests/golden/<name>`. Run the tests with
/// `UPDATE_GOLDEN=1` to write the file instead (then look at the diff!).
pub fn golden(name: &str, actual: &str) {
    let path = tests_dir().join("golden").join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} doesn't exist yet. Run `UPDATE_GOLDEN=1 cargo test` to create it, then check it.",
            path.display()
        )
    });
    // Git on Windows may turn \n into \r\n in checked-out files.
    let expected = expected.replace("\r\n", "\n");
    assert!(
        expected == actual,
        "\n--- {name}: expected\n{expected}--- actual\n{actual}---\n(UPDATE_GOLDEN=1 cargo test  updates the file)\n"
    );
}
