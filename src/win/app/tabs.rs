//! Tabs and panes: creating, splitting, focusing, closing.

use super::*;

pub(super) fn spawn_shell(
    spec: &ShellSpec,
    id: PaneId,
    (cols, rows): (u16, u16),
    tx: Sender<(PaneId, Vec<u8>)>,
    shared: &Arc<Shared>,
) -> Result<Pty, String> {
    let out_shared = shared.clone();
    let exit_shared = shared.clone();
    Pty::spawn(
        spec,
        cols,
        rows,
        move |bytes| {
            out_shared.log("<-shell", &bytes);
            let us = out_shared.now_us();
            let _ = out_shared
                .first_output_us
                .compare_exchange(0, us, SeqCst, SeqCst);
            let queued = tx.send((id, bytes)).is_ok();
            if out_shared.key_us.load(SeqCst) != 0 {
                let _ = out_shared.reply_us.compare_exchange(0, us, SeqCst, SeqCst);
            }
            if queued && !out_shared.pending.swap(true, SeqCst) {
                out_shared.post(WM_APP_PTY, 0);
            }
        },
        move |code| {
            for _ in 0..500 {
                if exit_shared.hwnd.load(SeqCst) != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            exit_shared.post_with(WM_APP_EXIT, id as usize, code as isize);
        },
    )
}

impl App {
    pub(super) fn relayout(&mut self) {
        let area = self.area();
        for tab in &mut self.session.tabs {
            for (id, r) in tab.visible(area) {
                let Some(p) = tab.pane_mut(id) else { continue };
                let size = GridSize {
                    cols: r.w.max(1) as usize,
                    rows: r.h.max(1) as usize,
                };
                if size != p.terminal.size {
                    p.terminal.resize(size);
                    if let Some(pty) = &p.pty {
                        pty.resize(size.cols as u16, size.rows as u16);
                    }
                }
            }
        }
        self.layers.dirty = true;
        self.redraw_now();
    }

    pub(super) fn on_resize(&mut self) {
        let (w, h) = client_size(self.hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let (cols, rows) = self.renderer.fonts.grid_for(w, h);
        self.cells = (cols as i32, rows as i32);
        self.relayout();
    }

    pub(super) fn zoom(&mut self, size: f32) {
        self.renderer.fonts.set_font_size(size);
        self.on_resize();
    }

    fn new_pane(&mut self, cols: i32, rows: i32) -> Pane {
        let spec = self.spec.clone();
        self.new_pane_with(spec.as_ref(), cols, rows)
    }

    fn new_pane_with(&mut self, spec: Option<&ShellSpec>, cols: i32, rows: i32) -> Pane {
        let id = self.session.alloc_id();
        self.new_pane_as(id, spec, cols, rows)
    }

    pub(super) fn new_pane_as(
        &mut self,
        id: PaneId,
        spec: Option<&ShellSpec>,
        cols: i32,
        rows: i32,
    ) -> Pane {
        let size = GridSize {
            cols: cols.max(1) as usize,
            rows: rows.max(1) as usize,
        };
        let cell = self.cell_px();
        let mut terminal = Terminal::new(&self.cfg, size);
        let mut pty = None;
        let mut label = String::from(if self.replay.is_some() {
            "replay"
        } else {
            "mittens"
        });
        let mut place = Place::default();
        let profile = spec.and_then(|s| s.profile.clone());
        let theme = self
            .theme
            .for_profile(&self.profile_themes, profile.as_deref());
        if let Some(bytes) = &self.replay {
            place.reported = reported_folder(terminal.feed(bytes, theme, cell));
        } else if let Some(spec) = spec {
            label = spec.label.clone();
            place.cwd = spec.cwd.clone();
            let shell_size = (size.cols as u16, size.rows as u16);
            match spawn_shell(spec, id, shell_size, self.tx.clone(), &self.shared) {
                Ok(p) => pty = Some(p),
                Err(e) => {
                    let msg = format!("\x1b[31mmittens: {e}\x1b[0m\r\n");
                    terminal.feed(msg.as_bytes(), theme, cell);
                }
            }
        }
        self.place_soon();
        Pane {
            id,
            terminal,
            pty,
            title: None,
            label,
            profile,
            started: Instant::now(),
            place,
        }
    }

    pub(super) fn new_tab(&mut self) {
        let area = self.area_for(self.session.tabs.len() + 1);
        let pane = self.new_pane(area.w, area.h);
        self.session.push_tab(pane);
        self.relayout();
        self.update_window_title();
    }

    pub(super) fn new_tab_profile(&mut self, n: u8) {
        let Some(name) = self
            .cfg
            .profiles
            .get(n as usize - 1)
            .map(|p| p.name.clone())
        else {
            let text = format!(
                "\r\n\x1b[33mmittens: there is no profile number {n} ([[profiles]] in the config has {}).\x1b[0m\r\n",
                self.cfg.profiles.len()
            );
            self.feed_active(&text);
            self.redraw_now();
            return;
        };
        let probe = Probe::from_system(&self.cfg);
        match probe.launch(&self.cfg, Some(&name), None) {
            Ok((spec, note)) => {
                let area = self.area_for(self.session.tabs.len() + 1);
                let mut pane = self.new_pane_with(Some(&spec), area.w, area.h);
                if let Some(note) = note {
                    let text =
                        format!("\x1b[33mmittens: {}\x1b[0m\r\n", note.replace('\n', "\r\n"));
                    let cell = self.cell_px();
                    let profile = pane.profile.as_deref();
                    let theme = self.theme.for_profile(&self.profile_themes, profile);
                    pane.terminal.feed(text.as_bytes(), theme, cell);
                }
                self.session.push_tab(pane);
                self.relayout();
                self.update_window_title();
            }
            Err(e) => {
                let e = e.replace('\n', "\r\n");
                self.feed_active(&format!("\r\n\x1b[31mmittens: {e}\x1b[0m\r\n"));
                self.redraw_now();
            }
        }
    }

    pub(super) fn split(&mut self, axis: Option<Axis>) {
        if self.session.unzoom() {
            self.relayout();
        }
        let cell = (self.renderer.fonts.cell_w, self.renderer.fonts.cell_h);
        let Some(plan) = self.session.plan_split(axis, self.area(), cell) else {
            return;
        };
        let pane = self.new_pane(plan.size.w, plan.size.h);
        if !self.session.commit_split(plan, pane) {
            return;
        }
        self.relayout();
        self.update_window_title();
    }

    pub(super) fn focus(&mut self, id: PaneId) {
        let Some(Focused { old, zoomed }) = self.session.focus(id) else {
            return;
        };
        if zoomed {
            self.relayout();
        } else {
            self.layers.dirty = true;
            self.redraw_now();
        }
        if self.focused {
            self.report_focus(old, false);
            self.report_focus(id, true);
        }
        self.update_window_title();
    }

    pub(super) fn switch_tab(&mut self, i: usize) {
        let Some((before, after)) = self.session.switch_tab(i) else {
            return;
        };
        if self.focused {
            self.report_focus(before, false);
            self.report_focus(after, true);
        }
        self.layers.dirty = true;
        self.update_window_title();
        self.redraw_now();
    }

    pub(super) fn move_tab(&mut self, left: bool) {
        if self.session.move_tab(left) {
            self.layers.dirty = true;
            self.redraw_now();
        }
    }

    pub(super) fn remove_tab(&mut self, i: usize) -> bool {
        if self.session.remove_tab(i) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    pub(super) fn close_pane(&mut self, tab_index: usize, id: PaneId) -> bool {
        if self.session.close_pane(tab_index, id) == Closed::Window {
            return true;
        }
        self.relayout();
        self.update_window_title();
        false
    }

    pub(super) fn request_close(&self) {
        unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
    }

    pub(super) fn kill_all(&mut self) {
        self.session.kill_all();
    }
}
