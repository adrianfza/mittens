//! What happens when a shell writes, exits or rings the bell.

use super::*;

impl App {
    pub(super) fn feed_active(&mut self, text: &str) {
        let cell = self.cell_px();
        let tab = &mut self.session.tabs[self.session.current];
        let id = tab.active;
        let pane = tab.active_pane_mut();
        let profile = pane.profile.as_deref();
        let theme = self.theme.for_profile(&self.profile_themes, profile);
        let actions = pane.terminal.feed(text.as_bytes(), theme, cell);
        self.handle_actions(actions.into_iter().map(|a| (id, a)).collect());
    }

    pub(super) fn on_pty_output(&mut self) -> bool {
        self.shared.pending.store(false, SeqCst);
        let reply_queued = self.shared.reply_us.load(SeqCst) != 0;
        let cell = self.cell_px();
        let mut parsed = 0;
        let mut actions = Vec::new();
        while parsed < BATCH_BYTES {
            let Ok((id, chunk)) = self.rx.try_recv() else {
                break;
            };
            parsed += chunk.len();
            if let Some(p) = find_pane(&mut self.session.tabs, id) {
                let profile = p.profile.as_deref();
                let theme = self.theme.for_profile(&self.profile_themes, profile);
                let out = p.terminal.feed(&chunk, theme, cell);
                actions.extend(out.into_iter().map(|a| (id, a)));
            }
        }
        if parsed >= BATCH_BYTES && !self.shared.pending.swap(true, SeqCst) {
            self.shared.post(WM_APP_PTY, 0);
        }
        self.handle_actions(actions);
        let deadline = self
            .session
            .tabs
            .iter()
            .flat_map(|t| &t.panes)
            .filter_map(|p| p.terminal.sync_deadline())
            .min();
        if let Some(deadline) = deadline {
            let ms = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            unsafe { SetTimer(self.hwnd, TIMER_SYNC, ms.max(1), None) };
        }
        if reply_queued && self.shared.key_us.load(SeqCst) != 0 {
            self.reply_parsed = true;
        }
        if parsed > 0 {
            self.place_soon();
        }
        self.invalidate();
        self.answering_input() || self.last_paint.elapsed() >= FRAME
    }

    pub(super) fn on_sync_timer(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_SYNC) };
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        for p in self
            .session
            .tabs
            .iter_mut()
            .flat_map(|t| t.panes.iter_mut())
        {
            match p.terminal.sync_deadline() {
                Some(d) if d <= now => p.terminal.flush_sync(),
                Some(d) => next = Some(next.map_or(d, |n| n.min(d))),
                None => {}
            }
        }
        if let Some(d) = next {
            let ms = d.saturating_duration_since(now).as_millis() as u32 + 1;
            unsafe { SetTimer(self.hwnd, TIMER_SYNC, ms, None) };
        }
        self.invalidate();
    }

    pub(super) fn on_exit(&mut self, id: PaneId, code: u32) -> bool {
        self.on_pty_output();
        let Some(tab) = self.session.tabs.iter().position(|t| t.pane(id).is_some()) else {
            return false;
        };
        let early = self.session.tabs[tab]
            .pane(id)
            .is_some_and(|p| p.started.elapsed() < Duration::from_secs(3));
        if code != 0 && early {
            let msg = format!("\r\n\x1b[31m[shell exited with code {code}]\x1b[0m");
            let cell = self.cell_px();
            if let Some(p) = find_pane(&mut self.session.tabs, id) {
                let profile = p.profile.as_deref();
                let theme = self.theme.for_profile(&self.profile_themes, profile);
                p.terminal.feed(msg.as_bytes(), theme, cell);
                p.pty = None;
            }
            self.invalidate();
            return false;
        }
        self.close_pane(tab, id)
    }

    pub(super) fn ring_bell(&mut self) {
        use crate::config::BellMode;
        let now = Instant::now();
        if self
            .last_bell
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(250))
        {
            return;
        }
        self.last_bell = Some(now);
        let (flash, sound) = match self.cfg.terminal.bell {
            BellMode::None => (false, false),
            BellMode::Flash => (true, false),
            BellMode::Sound => (false, true),
            BellMode::Both => (true, true),
        };
        if flash && !self.focused {
            let info = FLASHWINFO {
                cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
                hwnd: self.hwnd,
                dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
                uCount: 0,
                dwTimeout: 0,
            };
            unsafe { FlashWindowEx(&info) };
        }
        if sound {
            unsafe { MessageBeep(MB_OK) };
        }
    }

    pub(super) fn update_window_title(&self) {
        if self.bench {
            return;
        }
        set_title(self.hwnd, &self.title_text());
    }
}
