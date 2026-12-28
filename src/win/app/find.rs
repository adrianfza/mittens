//! The search box: opening it, typing in it, and keeping its matches up to date.

use super::*;

pub(super) struct SearchState {
    pub(super) search: Search,
    pub(super) pane: PaneId,
    refreshed: Instant,
}

const WIDEST_BOX: i32 = 42;
const REFRESH_EVERY: Duration = Duration::from_millis(120);

impl App {
    pub(super) fn toggle_search(&mut self) {
        if self.search.is_some() {
            return self.close_search();
        }
        let mut search = Search::new();
        if let Some(text) = select::text(&self.active().terminal.term) {
            search.insert(&text);
        }
        self.search = Some(SearchState {
            search,
            pane: self.tab().active,
            refreshed: Instant::now(),
        });
        self.refresh_search(true);
        self.redraw_now();
    }

    pub(super) fn close_search(&mut self) {
        if self.search.take().is_some() {
            self.layers.dirty = true;
            self.redraw_now();
        }
    }

    pub(super) fn search_cells(&self) -> i32 {
        let tab = self.tab();
        let width = tab
            .visible(self.area())
            .into_iter()
            .find(|(id, _)| *id == tab.active)
            .map_or(WIDEST_BOX, |(_, r)| r.w);
        width.clamp(1, WIDEST_BOX)
    }

    pub(super) fn build_search_layer(&mut self) {
        self.layers.search = None;
        let Some(state) = &self.search else {
            return;
        };
        let theme = &self.theme;
        let colors = SearchColors {
            bar: mix(theme.bg, theme.fg, 0.14),
            label: mix(theme.fg, theme.bg, 0.40),
            text: theme.fg,
            caret: theme.accent,
            warning: Rgb {
                r: 0xe0,
                g: 0x6c,
                b: 0x75,
            },
        };
        let cols = self.search_cells();
        let bytes = chrome::search_bar(
            cols,
            state.search.query(),
            &state.search.status(),
            state.search.is_regex(),
            &colors,
        );
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let size = GridSize {
            cols: cols as usize,
            rows: 1,
        };
        let mut t = Terminal::new(&cfg, size);
        t.feed(&bytes, theme, self.cell_px());
        self.layers.search = Some(t);
    }

    fn refresh_search(&mut self, reveal: bool) {
        let Some(state) = self.search.as_mut() else {
            return;
        };
        let Some(pane) = find_pane(&mut self.session.tabs, state.pane) else {
            self.search = None;
            return;
        };
        let serial = pane.terminal.serial();
        state.search.refresh(&pane.terminal.term, serial);
        state.refreshed = Instant::now();
        if reveal && let Some(line) = state.search.current_match().map(|m| m.start().line) {
            pane.terminal.snap();
            search::reveal(&mut pane.terminal.term, line);
        }
        self.layers.dirty = true;
    }

    pub(super) fn search_tick(&mut self) {
        let Some(state) = &self.search else {
            return;
        };
        if state.pane != self.tab().active {
            self.search = None;
            self.layers.dirty = true;
            return;
        }
        if !state.search.is_stale(self.active().terminal.serial()) {
            return;
        }
        let wait = REFRESH_EVERY.saturating_sub(state.refreshed.elapsed());
        if wait.is_zero() {
            self.refresh_search(false);
        } else {
            unsafe { SetTimer(self.hwnd, TIMER_REPAINT, wait.as_millis() as u32 + 1, None) };
        }
    }

    fn search_step(&mut self, older: bool) {
        self.search_tick();
        let Some(state) = self.search.as_mut() else {
            return;
        };
        let place = if older {
            state.search.older()
        } else {
            state.search.newer()
        };
        if let Some(place) = place
            && let Some(pane) = find_pane(&mut self.session.tabs, state.pane)
        {
            pane.terminal.snap();
            search::reveal(&mut pane.terminal.term, place.line);
        }
        self.layers.dirty = true;
        self.redraw_now();
    }

    fn edit_search(&mut self, edit: impl FnOnce(&mut Search) -> bool) {
        let Some(state) = self.search.as_mut() else {
            return;
        };
        if edit(&mut state.search) {
            self.refresh_search(true);
            self.redraw_now();
        }
    }

    pub(super) fn search_char(&mut self, c: char) {
        self.edit_search(|s| s.push(c));
    }

    pub(super) fn search_paste(&mut self, text: &str) {
        self.edit_search(|s| s.insert(text));
    }

    pub(super) fn search_key(&mut self, vk: VIRTUAL_KEY, mods: Mods) -> bool {
        if self.search.is_none() {
            return false;
        }
        if vk == 0x52 && mods.alt && !mods.ctrl && !mods.shift {
            self.edit_search(Search::toggle_regex);
            return true;
        }
        if mods.alt || (mods.ctrl && mods.shift) {
            return false;
        }
        match vk {
            VK_ESCAPE => self.close_search(),
            VK_RETURN | VK_F3 => self.search_step(!mods.shift),
            VK_UP => self.search_step(true),
            VK_DOWN => self.search_step(false),
            VK_BACK if mods.ctrl => self.edit_search(Search::delete_word),
            VK_BACK => self.edit_search(Search::pop),
            0x57 if mods.ctrl => self.edit_search(Search::delete_word),
            0x55 if mods.ctrl => self.edit_search(Search::clear),
            VK_PRIOR | VK_NEXT => {
                self.tab_mut()
                    .active_pane_mut()
                    .terminal
                    .scroll_page(vk == VK_PRIOR);
                self.redraw_now();
            }
            _ => return false,
        }
        true
    }
}
