//! The terminal state machine: bytes from the shell go in, a grid of cells (plus replies the shell
//! asked for) come out.

use crate::config::{Config, CursorStyle as CfgCursor, Osc52Mode};
use crate::cwd;
use crate::scroll;
use crate::theme::Theme;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::{Config as TermConfig, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor, StdSyncHandler};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// Collects events the terminal emits while parsing.
#[derive(Clone, Default)]
pub struct Listener(Rc<RefCell<Vec<Event>>>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        self.0.borrow_mut().push(event);
    }
}

/// Builds the answer to a program that asked to read the clipboard (OSC 52).
#[derive(Clone)]
pub struct ClipboardReply(Arc<dyn Fn(&str) -> String + Send + Sync>);

impl ClipboardReply {
    /// The bytes to send to the shell when the clipboard holds `text`.
    pub fn bytes(&self, text: &str) -> Vec<u8> {
        (self.0)(text).into_bytes()
    }
}

impl std::fmt::Debug for ClipboardReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClipboardReply")
    }
}

impl PartialEq for ClipboardReply {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Something the window should do after feeding bytes.
#[derive(Debug, PartialEq)]
pub enum Action {
    Reply(Vec<u8>),
    Title(String),
    ResetTitle,
    Bell,
    ClipboardStore(String),
    ClipboardLoad(ClipboardReply),
    Cwd(std::path::PathBuf),
}

pub struct Terminal {
    pub term: Term<Listener>,
    parser: Processor<StdSyncHandler>,
    events: Listener,
    pub size: GridSize,
    serial: u64,
    cwd_scan: cwd::Scanner,
    cut: (i32, i32),
}

impl Terminal {
    fn term_config(cfg: &Config) -> TermConfig {
        let shape = match cfg.cursor.style {
            CfgCursor::Block => CursorShape::Block,
            CfgCursor::Beam => CursorShape::Beam,
            CfgCursor::Underline => CursorShape::Underline,
        };
        TermConfig {
            scrolling_history: cfg.terminal.scrollback,
            default_cursor_style: CursorStyle {
                shape,
                blinking: false,
            },
            osc52: match cfg.terminal.osc52 {
                Osc52Mode::Off => Osc52::Disabled,
                Osc52Mode::Write => Osc52::OnlyCopy,
                Osc52Mode::ReadWrite => Osc52::CopyPaste,
            },
            kitty_keyboard: cfg.terminal.kitty_keyboard,
            ..TermConfig::default()
        }
    }

    /// Apply changed settings to a terminal that is already running (a config reload).
    pub fn apply_config(&mut self, cfg: &Config) {
        self.term.set_options(Self::term_config(cfg));
    }

    pub fn new(cfg: &Config, size: GridSize) -> Self {
        let events = Listener::default();
        let term = Term::new(Self::term_config(cfg), &size, events.clone());
        Self {
            term,
            parser: Processor::new(),
            events,
            size,
            serial: 0,
            cwd_scan: cwd::Scanner::new(),
            cut: (0, 0),
        }
    }

    /// Changes whenever the text on the grid may have changed (output, a flushed synchronized
    /// update, a resize), so a search knows when its matches are out of date.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Feed shell output.
    pub fn feed(&mut self, bytes: &[u8], theme: &Theme, cell_px: (u16, u16)) -> Vec<Action> {
        self.serial += 1;
        let folder = self.cwd_scan.scan(bytes);
        let notified = self.cwd_scan.take_notified();
        self.parser.advance(&mut self.term, bytes);
        let mut actions = self.take_actions(theme, cell_px);
        if notified {
            actions.push(Action::Bell);
        }
        if let Some(folder) = folder {
            actions.push(Action::Cwd(folder));
        }
        actions
    }

    /// When a program starts a synchronized update (mode 2026), output is held back until it ends
    /// or this deadline passes.
    pub fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Flush a synchronized update whose deadline passed.
    pub fn flush_sync(&mut self) {
        self.serial += 1;
        self.parser.stop_sync(&mut self.term);
    }

    fn take_actions(&mut self, theme: &Theme, cell_px: (u16, u16)) -> Vec<Action> {
        let events: Vec<Event> = self.events.0.borrow_mut().drain(..).collect();
        let mut out = Vec::new();
        for event in events {
            match event {
                Event::PtyWrite(s) => out.push(Action::Reply(s.into_bytes())),
                Event::Title(t) => out.push(Action::Title(t)),
                Event::ResetTitle => out.push(Action::ResetTitle),
                Event::Bell => out.push(Action::Bell),
                Event::ClipboardStore(_, text) => out.push(Action::ClipboardStore(text)),
                Event::ClipboardLoad(_, format) => {
                    out.push(Action::ClipboardLoad(ClipboardReply(format)))
                }
                Event::ColorRequest(index, format) => {
                    let color = theme.query(index, self.term.colors());
                    out.push(Action::Reply(format(color).into_bytes()));
                }
                Event::TextAreaSizeRequest(format) => {
                    let size = WindowSize {
                        num_lines: self.size.rows as u16,
                        num_cols: self.size.cols as u16,
                        cell_width: cell_px.0,
                        cell_height: cell_px.1,
                    };
                    out.push(Action::Reply(format(size).into_bytes()));
                }
                _ => {}
            }
        }
        out
    }

    pub fn resize(&mut self, size: GridSize) {
        if size != self.size && size.cols > 0 && size.rows > 0 {
            self.size = size;
            self.serial += 1;
            self.term.resize(size);
            self.snap();
        }
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn scroll(&mut self, lines: i32) {
        self.snap();
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_page(&mut self, up: bool) {
        self.snap();
        self.term
            .scroll_display(if up { Scroll::PageUp } else { Scroll::PageDown });
    }

    pub fn scroll_to_top(&mut self) {
        self.snap();
        self.term.scroll_display(Scroll::Top);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.snap();
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Move the view `pixels` towards older output (negative: newer), for cells `cell_h` high.
    pub fn scroll_pixels(&mut self, pixels: i32, cell_h: i32) {
        let lines = self.term.grid().display_offset();
        let history = self.term.history_size();
        let (to, cut) = scroll::moved(lines, self.cut(cell_h), pixels, history, cell_h);
        self.term
            .scroll_display(Scroll::Delta(to as i32 - lines as i32));
        self.cut = (cut, cell_h);
    }

    /// Pixels the view is shifted up by to sit between two lines; zero unless scrolled back.
    pub fn cut(&self, cell_h: i32) -> i32 {
        let (cut, of) = self.cut;
        if of == cell_h && self.term.grid().display_offset() > 0 {
            cut
        } else {
            0
        }
    }

    /// Put the view back on a whole line.
    pub fn snap(&mut self) {
        self.cut = (0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ColorSettings;
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::vte::ansi::{Color, NamedColor};

    fn setup() -> (Terminal, Theme) {
        let t = Terminal::new(&Config::default(), GridSize { cols: 20, rows: 5 });
        (t, Theme::from_config(&ColorSettings::default()))
    }

    fn cell(t: &Terminal, line: i32, col: usize) -> alacritty_terminal::term::cell::Cell {
        t.term.grid()[Point::new(Line(line), Column(col))].clone()
    }

    #[test]
    fn text_and_colors_land_in_the_grid() {
        let (mut t, theme) = setup();
        t.feed(b"hi\r\n\x1b[31mred\x1b[0m", &theme, (8, 16));
        assert_eq!(cell(&t, 0, 0).c, 'h');
        assert_eq!(cell(&t, 0, 1).c, 'i');
        assert_eq!(cell(&t, 1, 0).c, 'r');
        assert_eq!(cell(&t, 1, 0).fg, Color::Named(NamedColor::Red));
    }

    #[test]
    fn a_notification_from_a_program_counts_as_a_bell() {
        let (mut t, theme) = setup();
        for sent in [
            &b"\x1b]9;build finished\x07"[..],
            b"\x1b]777;notify;Build;done\x1b\\",
        ] {
            let actions = t.feed(sent, &theme, (8, 16));
            assert_eq!(actions, vec![Action::Bell]);
        }
    }

    #[test]
    fn progress_and_the_folder_do_not_ring() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"\x1b]9;4;1;50\x07\x1b]9;9;\"C:\\x\"\x07", &theme, (8, 16));
        assert!(
            actions.iter().all(|a| !matches!(a, Action::Bell)),
            "{actions:?}"
        );
    }

    #[test]
    fn a_bell_and_a_notification_in_one_piece_each_ring() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"\x07\x1b]9;x\x07", &theme, (8, 16));
        let rings = actions.iter().filter(|a| matches!(a, Action::Bell)).count();
        assert_eq!(rings, 2);
    }

    #[test]
    fn a_notification_leaves_no_text_on_the_screen() {
        let (mut t, theme) = setup();
        t.feed(b"a\x1b]9;secret text\x07b", &theme, (8, 16));
        assert_eq!(cell(&t, 0, 0).c, 'a');
        assert_eq!(cell(&t, 0, 1).c, 'b');
    }

    #[test]
    fn device_attribute_query_gets_a_reply() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"\x1b[c", &theme, (8, 16));
        assert!(matches!(&actions[..], [Action::Reply(r)] if r.starts_with(b"\x1b[?")));
    }

    #[test]
    fn cursor_position_report() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"ab\x1b[6n", &theme, (8, 16));
        assert_eq!(actions, vec![Action::Reply(b"\x1b[1;3R".to_vec())]);
    }

    #[test]
    fn title_and_color_query() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"\x1b]0;my shell\x07\x1b]11;?\x07", &theme, (8, 16));
        assert_eq!(actions[0], Action::Title("my shell".into()));
        let Action::Reply(r) = &actions[1] else {
            panic!("{actions:?}")
        };
        let r = String::from_utf8_lossy(r);
        assert!(r.starts_with("\x1b]11;rgb:1414/1616/1b1b"), "{r:?}");
    }

    #[test]
    fn programs_can_write_the_clipboard() {
        let (mut t, theme) = setup();
        let actions = t.feed(b"\x1b]52;c;aGVsbG8=\x07", &theme, (8, 16));
        assert_eq!(actions, vec![Action::ClipboardStore("hello".into())]);
        let actions = t.feed(b"\x1b]52;p;aGk=\x1b\\", &theme, (8, 16));
        assert_eq!(actions, vec![Action::ClipboardStore("hi".into())]);
    }

    #[test]
    fn reading_the_clipboard_is_off_by_default() {
        let (mut t, theme) = setup();
        assert!(t.feed(b"\x1b]52;c;?\x07", &theme, (8, 16)).is_empty());
    }

    #[test]
    fn clipboard_access_follows_the_config() {
        let theme = Theme::from_config(&ColorSettings::default());
        let size = GridSize { cols: 20, rows: 5 };
        let mut off = Config::default();
        off.terminal.osc52 = Osc52Mode::Off;
        let mut t = Terminal::new(&off, size);
        assert!(t.feed(b"\x1b]52;c;aGk=\x07", &theme, (8, 16)).is_empty());

        let mut both = Config::default();
        both.terminal.osc52 = Osc52Mode::ReadWrite;
        let mut t = Terminal::new(&both, size);
        let actions = t.feed(b"\x1b]52;c;?\x07", &theme, (8, 16));
        let [Action::ClipboardLoad(reply)] = &actions[..] else {
            panic!("{actions:?}")
        };
        assert_eq!(reply.bytes("hello"), b"\x1b]52;c;aGVsbG8=\x07");
        let actions = t.feed(b"\x1b]52;c;?\x1b\\", &theme, (8, 16));
        let [Action::ClipboardLoad(reply)] = &actions[..] else {
            panic!("{actions:?}")
        };
        assert_eq!(reply.bytes("hi"), b"\x1b]52;c;aGk=\x1b\\");
    }

    #[test]
    fn resize_and_scrollback() {
        let (mut t, theme) = setup();
        for i in 0..30 {
            t.feed(format!("line {i}\r\n").as_bytes(), &theme, (8, 16));
        }
        t.scroll(3);
        assert_eq!(t.term.grid().display_offset(), 3);
        t.scroll_to_bottom();
        assert_eq!(t.term.grid().display_offset(), 0);
        t.resize(GridSize { cols: 40, rows: 10 });
        assert_eq!(t.term.columns(), 40);
        assert_eq!(t.term.screen_lines(), 10);
    }
}
