//! The terminal state machine: bytes from the shell go in, a grid of cells
//! (plus replies the shell asked for) come out. Uses `alacritty_terminal`,
//! the same core Alacritty is built on.

use crate::config::{Config, CursorStyle as CfgCursor};
use crate::theme::Theme;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor, StdSyncHandler};
use std::cell::RefCell;
use std::rc::Rc;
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

/// Something the window should do after feeding bytes.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Send these bytes back to the shell (answers to queries).
    Reply(Vec<u8>),
    Title(String),
    ResetTitle,
    Bell,
}

pub struct Terminal {
    pub term: Term<Listener>,
    parser: Processor<StdSyncHandler>,
    events: Listener,
    pub size: GridSize,
}

impl Terminal {
    pub fn new(cfg: &Config, size: GridSize) -> Self {
        let shape = match cfg.cursor_style {
            CfgCursor::Block => CursorShape::Block,
            CfgCursor::Beam => CursorShape::Beam,
            CfgCursor::Underline => CursorShape::Underline,
        };
        let term_cfg = TermConfig {
            scrolling_history: cfg.scrollback,
            default_cursor_style: CursorStyle {
                shape,
                blinking: false,
            },
            ..TermConfig::default()
        };
        let events = Listener::default();
        let term = Term::new(term_cfg, &size, events.clone());
        Self {
            term,
            parser: Processor::new(),
            events,
            size,
        }
    }

    /// Feed shell output. `cell_px` is the cell size in pixels (for size queries).
    pub fn feed(&mut self, bytes: &[u8], theme: &Theme, cell_px: (u16, u16)) -> Vec<Action> {
        self.parser.advance(&mut self.term, bytes);
        self.take_actions(theme, cell_px)
    }

    /// When a program starts a synchronized update (mode 2026), output is held
    /// back until it ends or this deadline passes.
    pub fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Flush a synchronized update whose deadline passed.
    pub fn flush_sync(&mut self) {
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
            self.term.resize(size);
        }
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_page(&mut self, up: bool) {
        self.term
            .scroll_display(if up { Scroll::PageUp } else { Scroll::PageDown });
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ColorsConfig;
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::vte::ansi::{Color, NamedColor};

    fn setup() -> (Terminal, Theme) {
        let t = Terminal::new(&Config::default(), GridSize { cols: 20, rows: 5 });
        (t, Theme::from_config(&ColorsConfig::default()))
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
