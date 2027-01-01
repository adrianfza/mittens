//! Drawing a frame: layers, the scene, and the GPU hand-over.

use super::*;
use crate::term::Listener;
use alacritty_terminal::term::Term;
use std::borrow::Cow;

fn cursor_rect(view: &PaneView, fonts: &Fonts) -> Option<PxRect> {
    let content = view.term.renderable_content();
    let cursor = content.cursor;
    if cursor.shape == CursorShape::Hidden {
        return None;
    }
    let row = cursor.point.line.0 + content.display_offset as i32;
    let rows = view.term.grid().screen_lines() as i32;
    if row < 0 || row >= rows + i32::from(view.cut > 0) {
        return None;
    }
    let wide = view.term.grid()[cursor.point]
        .flags
        .contains(Flags::WIDE_CHAR);
    let (cw, ch) = (fonts.cell_w, fonts.cell_h);
    let x = view.origin.0 + cursor.point.column.0 as i32 * cw;
    let y = view.origin.1 + row * ch - view.cut;
    let w = if wide { 2 * cw } else { cw };
    let bar = fonts.beam();
    let (x, y, w, h) = match cursor.shape {
        CursorShape::Beam => (x, y, bar, ch),
        CursorShape::Underline => (x, y + ch - bar, w, bar),
        _ => (x, y, w, ch),
    };
    let top = y.max(view.origin.1);
    let h = (y + h).min(view.origin.1 + rows * ch) - top;
    let y = top;
    if h <= 0 {
        return None;
    }
    Some(PxRect {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
    })
}

fn with_title<'a>(
    mut base: Cow<'a, [Fill]>,
    title: &'a [Fill],
    drawn: bool,
    shift: i32,
) -> Cow<'a, [Fill]> {
    if !drawn || title.is_empty() {
        return base;
    }
    if base.is_empty() && shift == 0 {
        return Cow::Borrowed(title);
    }
    base.to_mut().extend(chrome::shifted(title, shift));
    base
}

struct Lifted<'a> {
    fills: Cow<'a, [Fill]>,
    top: Cow<'a, [Fill]>,
}

fn lift_title<'a>(layers: &'a Layers, hover: &[Fill], g: &Geom) -> Lifted<'a> {
    let drawn = g.title.is_some();
    let mut fills = Cow::Borrowed(&layers.fills[..]);
    if !hover.is_empty() {
        fills.to_mut().extend_from_slice(hover);
    }
    let top = Cow::Borrowed(&[][..]);
    Lifted {
        fills: with_title(fills, &layers.title_fills, drawn, g.title_shift),
        top: with_title(top, &layers.title_top, drawn, g.title_shift),
    }
}

struct Look<'a> {
    focused: bool,
    dim: f32,
    marks: Option<(PaneId, &'a Search)>,
    hints: Option<(PaneId, &'a Term<Listener>)>,
}

fn build_scene<'a>(
    session: &'a Session,
    layers: &'a Layers,
    lifted: &'a Lifted<'a>,
    theme: &'a Theme,
    profiles: &'a ProfileThemes,
    g: &Geom,
    look: &Look<'a>,
) -> Scene<'a> {
    let tab = &session.tabs[session.current];
    let visible = tab.visible(g.area);
    let several = visible.len() > 1;
    let at = |x: i32, y: i32| (g.pad + x * g.cell_w, g.pad + y * g.cell_h);
    let metrics = Metrics {
        pad: g.pad,
        cell_w: g.cell_w,
        cell_h: g.cell_h,
        window_w: g.window.0,
        window_h: g.window.1,
        thickness: 1,
    };
    let mut panes = Vec::new();
    for (id, r) in &visible {
        let Some(p) = tab.pane(*id) else { continue };
        let active = *id == tab.active;
        let frozen = look
            .hints
            .filter(|(hinted, _)| hinted == id)
            .map(|(_, view)| view);
        panes.push(PaneView {
            term: frozen.unwrap_or(&p.terminal.term),
            origin: at(r.x, r.y),
            bounds: Some(padding::bounds(*r, g.area, &metrics)),
            focused: look.focused && active,
            dim: if several && !active { look.dim } else { 0.0 },
            trail: frozen.is_none(),
            margin: frozen.is_some().then_some(&p.terminal.term),
            marks: look
                .marks
                .filter(|(marked, _)| marked == id)
                .map(|(_, s)| s),
            cut: if frozen.is_some() {
                0
            } else {
                p.terminal.cut(g.cell_h)
            },
            theme: theme.for_profile(profiles, p.profile.as_deref()),
        });
    }
    let mut chrome = false;
    if g.bar
        && let Some(b) = &layers.bar
    {
        chrome = true;
        panes.push(PaneView {
            term: &b.term,
            origin: at(0, 0),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
            margin: None,
            marks: None,
            cut: 0,
            theme,
        });
    }
    let mut overlays = Vec::new();
    if look.marks.is_some()
        && let (Some(s), Some((_, r))) = (
            &layers.search,
            visible.iter().find(|(id, _)| *id == tab.active),
        )
    {
        let cols = s.term.columns() as i32;
        let (x, y) = at(r.x + r.w - cols, r.y);
        overlays.push(PaneView {
            term: &s.term,
            origin: (x, y.max(g.title_bottom)),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
            margin: None,
            marks: None,
            cut: 0,
            theme,
        });
    }
    if let Some(n) = &layers.notice {
        let cols = n.term.columns() as i32;
        let corner = (g.area.x + g.area.w - cols, g.area.y + g.area.h - 1);
        overlays.push(PaneView {
            term: &n.term,
            origin: at(corner.0, corner.1),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
            margin: None,
            marks: None,
            cut: 0,
            theme,
        });
    }
    // The title bar goes over everything. It doesn't count as chrome: it comes
    // and goes, and the window's background mustn't change with it.
    if let (Some(x), Some(t)) = (g.title, &layers.title) {
        overlays.push(PaneView {
            term: &t.term,
            origin: (x, g.title_top + g.title_shift),
            bounds: None,
            focused: false,
            dim: 0.0,
            trail: false,
            margin: None,
            marks: None,
            cut: 0,
            theme,
        });
    }
    let bg = if several || chrome {
        theme.bg
    } else {
        theme.background(tab.active_pane().terminal.term.colors())
    };
    Scene {
        bg,
        panes,
        fills: &lifted.fills,
        top: &lifted.top,
        overlays,
        trail: None,
    }
}

impl App {
    pub(super) fn paint(&mut self) {
        let skip = |hwnd| unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
        };
        if self.gpu_thread.is_some() {
            // Waiting for the GPU (a fraction of a second): draw nothing yet.
            // Drawing with GDI now would be pointless anyway, and on some
            // setups a window GDI has drawn on can't switch to the GPU.
            return skip(self.hwnd);
        }
        let since = self.last_paint.elapsed();
        if !self.urgent && !self.answering_input() && since < FRAME {
            if !self.frame_timer {
                self.frame_timer = true;
                let ms = (FRAME - since).as_millis() as u32 + 1;
                unsafe { SetTimer(self.hwnd, TIMER_FRAME, ms, None) };
            }
            return skip(self.hwnd);
        }
        self.urgent = false;
        self.search_tick();
        self.hints_tick();
        if self.layers.dirty {
            self.rebuild_layers();
        }
        let geom = self.geom();
        let lifted = lift_title(&self.layers, &self.link_underline(), &geom);
        let look = Look {
            focused: self.focused,
            dim: self.cfg.window.inactive_pane_dim,
            marks: self.search.as_ref().map(|s| (s.pane, &s.search)),
            hints: self.hints.as_ref().map(|h| (h.pane, &h.view.term)),
        };
        let mut scene = build_scene(
            &self.session,
            &self.layers,
            &lifted,
            &self.theme,
            &self.profile_themes,
            &geom,
            &look,
        );
        let (w, h) = client_size(self.hwnd);
        let mut animating = false;
        if let Some(trail) = &mut self.trail {
            let fonts = &self.renderer.fonts;
            let key = (self.session.current, fonts.cell_w, fonts.cell_h, w, h);
            if key != self.trail_key {
                self.trail_key = key;
                trail.snap();
            }
            let view = scene.panes.iter().find(|v| v.focused && v.trail);
            let now = self.shared.start.elapsed().as_secs_f64();
            let cell = (fonts.cell_w as f32, fonts.cell_h as f32);
            let cursor = view.and_then(|v| cursor_rect(v, fonts));
            let thickness = trail.config().thickness;
            let follow = cursor.map(|c| {
                if thickness > 0.0 {
                    c.thin(fonts.scale(thickness) as f32)
                } else {
                    c
                }
            });
            let pane = self.session.tabs[self.session.current].active as u64;
            trail.observe(follow, pane, cell, now);
            trail.step(now);
            animating = trail.animating();
            if let (Some(quad), Some(view)) = (trail.quad(), view) {
                let color = match trail.config().color {
                    Some((r, g, b)) => Rgb { r, g, b },
                    None => view.theme.cursor_color(view.term.colors()),
                };
                scene.trail = Some(TrailShape {
                    rects: trail_fill(&quad, (w, h), cursor.map(|c| c.pixels())),
                    color,
                });
            }
        }
        if animating && !self.trail_timer {
            self.trail_timer = true;
            unsafe { SetTimer(self.hwnd, TIMER_TRAIL, TRAIL_TICK, None) };
        } else if !animating && self.trail_timer {
            self.trail_timer = false;
            unsafe { KillTimer(self.hwnd, TIMER_TRAIL) };
        }
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            self.renderer.draw(hdc, w, h, &scene);
            EndPaint(self.hwnd, &ps);
        }
        self.last_paint = Instant::now();

        if self.bench {
            if self.first_frame_ms.is_none() && self.shared.first_output_us.load(SeqCst) != 0 {
                self.first_frame_ms = Some(self.shared.start.elapsed().as_secs_f64() * 1000.0);
                self.bench_title();
            }
            self.record_typing();
        }
    }

    pub(super) fn stop_trail(&mut self) {
        self.trail_timer = false;
        unsafe { KillTimer(self.hwnd, TIMER_TRAIL) };
        self.trail_key = (0, 0, 0, 0, 0);
    }

    fn rebuild_layers(&mut self) {
        self.layers.dirty = false;
        let area = self.area();
        let cell = self.cell_px();
        let mut cfg = self.cfg.clone();
        cfg.terminal.scrollback = 0;
        let theme = &self.theme;
        let tab = &self.session.tabs[self.session.current];

        self.layers.fills.clear();
        if tab.zoomed.is_none() && tab.layout.len() > 1 {
            let active = tab
                .layout
                .rects(area)
                .into_iter()
                .find(|(id, _)| *id == tab.active)
                .map(|(_, r)| r);
            let f = &self.renderer.fonts;
            let (window_w, window_h) = client_size(self.hwnd);
            let metrics = Metrics {
                pad: f.pad,
                cell_w: f.cell_w,
                cell_h: f.cell_h,
                window_w,
                window_h,
                thickness: f.scale(1.0).max(1),
            };
            self.layers.fills = chrome::divider_fills(
                area,
                &tab.layout.dividers(area),
                active,
                &metrics,
                mix(theme.fg, theme.bg, 0.55),
                theme.accent,
            );
        }

        self.layers.bar = None;
        self.layers.spans.clear();
        if self.bar_for(self.session.tabs.len()) {
            let titles: Vec<String> = self
                .session
                .tabs
                .iter()
                .map(|t| t.title().to_string())
                .collect();
            let tags: Vec<String> = self
                .session
                .tabs
                .iter()
                .map(|t| self.branch_label(t.active_pane()))
                .collect();
            let alerts: Vec<bool> = self.session.tabs.iter().map(|t| t.alert).collect();
            let colors = TabColors {
                bar: mix(theme.bg, theme.fg, 0.10),
                inactive_text: mix(theme.fg, theme.bg, 0.40),
                active: theme.accent,
                active_text: theme.bg,
                alert: Rgb {
                    r: 0xe5,
                    g: 0xc0,
                    b: 0x7b,
                },
            };
            let (bytes, spans) = chrome::tab_bar(
                &titles,
                &tags,
                &alerts,
                self.session.current,
                self.cells.0,
                &colors,
            );
            let size = GridSize {
                cols: self.cells.0.max(1) as usize,
                rows: 1,
            };
            let mut t = Terminal::new(&cfg, size);
            t.feed(&bytes, theme, cell);
            self.layers.bar = Some(t);
            self.layers.spans = spans;
        }
        self.build_title_layer();
        self.build_search_layer();
        self.build_notice_layer();
    }

    fn record_typing(&mut self) {
        let key = self.shared.key_us.load(SeqCst);
        if key == 0 {
            return;
        }
        let now = self.shared.now_us();
        if !self.reply_parsed {
            if now.saturating_sub(key) > 1_000_000 {
                self.shared.key_us.store(0, SeqCst);
            }
            return;
        }
        let reply = self.shared.reply_us.load(SeqCst).max(key);
        let ms = |us: u64| us as f64 / 1000.0;
        if self.typing.len() == TYPING_SAMPLES {
            self.typing.pop_front();
        }
        self.typing.push_back((ms(reply - key), ms(now - key)));
        self.shared.key_us.store(0, SeqCst);
        self.reply_parsed = false;
        self.bench_title();
    }

    pub(super) fn bench_title(&self) {
        let median = |pick: fn(&(f64, f64)) -> f64| {
            let mut v: Vec<f64> = self.typing.iter().map(pick).collect();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        let mut parts = Vec::new();
        if self.typing.is_empty() {
            parts.push("typing: press some keys".to_string());
        } else {
            let (reply, total) = (median(|s| s.0), median(|s| s.1));
            parts.push(format!(
                "typing {total:.1} ms (shell {reply:.1} + mittens {:.1})",
                (total - reply).max(0.0)
            ));
        }
        if let Some(ms) = self.shown_ms {
            parts.push(format!("window {ms:.0} ms"));
        }
        if let Some(ms) = self.first_frame_ms {
            parts.push(format!("shell output {ms:.0} ms"));
        }
        parts.push(self.renderer.describe());
        let gpu = self.shared.gpu_done_us.load(SeqCst);
        if gpu != 0 {
            parts.push(format!("GPU ready {:.0} ms", gpu as f64 / 1000.0));
        }
        if !self.conpty.is_empty() {
            parts.push(self.conpty.clone());
        }
        set_title(self.hwnd, &format!("mittens · {}", parts.join(" · ")));
    }

    pub(super) fn give_up_on_gpu(&mut self) {
        if self.gpu_thread.take().is_none() {
            return;
        }
        if self.renderer_choice == RendererChoice::Gpu {
            self.feed_active(
                "\x1b[33mmittens: the GPU took too long to start, drawing with GDI\x1b[0m\r\n",
            );
        }
        self.redraw_now();
        if self.bench {
            self.bench_title();
        }
    }

    pub(super) fn on_gpu_ready(&mut self) {
        let Some(thread) = self.gpu_thread.take() else {
            return;
        };
        unsafe { KillTimer(self.hwnd, TIMER_GPU_DEADLINE) };
        let device = thread
            .join()
            .unwrap_or_else(|_| Err("the GPU setup crashed".into()));
        match self.renderer.use_gpu(device) {
            Ok(()) => unsafe {
                // The wndproc draws the first frame right after this returns.
                // Some setups (seen under Wine) drop a new swap chain's first
                // frame: one more, shortly.
                self.redraw_now();
                SetTimer(self.hwnd, TIMER_REPAINT, 50, None);
            },
            Err(e) if self.renderer_choice == RendererChoice::Gpu => {
                self.feed_active(&format!(
                    "\r\n\x1b[33mmittens: can't use the GPU ({e}), drawing with GDI\x1b[0m\r\n"
                ));
                self.invalidate();
            }
            Err(_) => self.redraw_now(),
        }
        if self.bench {
            self.bench_title();
        }
    }
}
