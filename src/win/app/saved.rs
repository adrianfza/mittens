//! Saving the tabs and splits, opening them again, and saying so.

use super::*;
use crate::layout_file::{self, Saved};

const NOTICE_MS: u32 = 2500;

impl App {
    pub(super) fn save_layout(&mut self) {
        self.refresh_places();
        let text = self.session.snapshot().to_text();
        let written = self
            .config_file()
            .ok_or_else(|| "no place for the config file".to_string())
            .and_then(|path| layout_file::write(&path, &text).map_err(|e| e.to_string()));
        match written {
            Ok(_) => self.notify("Layout saved"),
            Err(e) => {
                unsafe { MessageBeep(MB_ICONERROR) };
                self.notify(&format!("Layout not saved: {e}"));
            }
        }
    }

    pub(super) fn restore(&mut self, saved: &Saved, notes: &str) {
        let probe = Probe::from_system(&self.cfg);
        let usual = self.spec.clone();
        for tab in &saved.tabs {
            let built = tab.build(|| self.session.alloc_id());
            let rects = built.layout.rects(self.area_for(saved.tabs.len()));
            let cell = self.cell_px();
            let mut panes = Vec::new();
            for (id, pane) in &built.panes {
                let (spec, note) = if self.replay.is_some() {
                    (None, None)
                } else {
                    layout_file::shell_for(pane, &probe, &self.cfg, usual.as_ref(), |p| p.is_dir())
                };
                let (w, h) = rects
                    .iter()
                    .find(|(placed, _)| placed == id)
                    .map_or((self.cells.0, self.cells.1), |(_, r)| (r.w, r.h));
                let mut made = self.new_pane_as(*id, spec.as_ref(), w, h);
                if let Some(note) = note {
                    let text =
                        format!("\x1b[33mmittens: {}\x1b[0m\r\n", note.replace('\n', "\r\n"));
                    let profile = made.profile.as_deref();
                    let theme = self.theme.for_profile(&self.profile_themes, profile);
                    made.terminal.feed(text.as_bytes(), theme, cell);
                }
                panes.push(made);
            }
            self.session.push_layout(built.layout, panes, built.active);
        }
        self.session.current = saved.current();
        if !notes.is_empty() {
            self.feed_active(notes);
        }
        self.update_window_title();
    }

    fn notify(&mut self, text: &str) {
        self.notify_for(text, NOTICE_MS);
    }

    pub(super) fn notify_for(&mut self, text: &str, ms: u32) {
        self.notice = Some(text.to_string());
        unsafe { SetTimer(self.hwnd, TIMER_NOTICE, ms, None) };
        self.layers.dirty = true;
        self.redraw_now();
    }

    pub(super) fn end_notice(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_NOTICE) };
        self.notice = None;
        self.layers.dirty = true;
        self.redraw_now();
    }

    pub(super) fn build_notice_layer(&mut self) {
        self.layers.notice = None;
        let Some(text) = &self.notice else {
            return;
        };
        let theme = &self.theme;
        let (cols, bytes) =
            chrome::notice(text, self.cells.0, mix(theme.bg, theme.fg, 0.14), theme.fg);
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let size = GridSize {
            cols: cols as usize,
            rows: 1,
        };
        let cell = self.cell_px();
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, &self.theme, cell);
        self.layers.notice = Some(t);
    }
}
