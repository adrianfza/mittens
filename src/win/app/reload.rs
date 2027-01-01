//! Live config reload: save `config.toml` and the open window follows.

use super::*;
use crate::config::{self, Changes};
use std::time::SystemTime;

pub(super) const RELOAD_TICK: u32 = 1000;

type Stamp = (SystemTime, u64);

fn crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn stamp_of(path: &std::path::Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

#[derive(Default)]
pub(super) struct Reload {
    stamp: Option<Stamp>,
    pending: Option<String>,
    announced: Option<String>,
    restart_noted: Vec<&'static str>,
}

impl Reload {
    pub(super) fn new(path: Option<&std::path::Path>) -> Reload {
        Reload {
            stamp: path.and_then(stamp_of),
            ..Reload::default()
        }
    }
}

impl App {
    pub(super) fn reload_check(&mut self) {
        let Some(path) = self.config_file() else {
            return;
        };
        let stamp = stamp_of(&path);
        if stamp == self.reload.stamp {
            if let Some(e) = self.reload.pending.take() {
                self.announce_config_error(e);
            }
            return;
        }
        self.reload.stamp = stamp;
        if stamp.is_some() {
            self.reload_config(false);
        }
    }

    pub(super) fn reload_config(&mut self, now: bool) {
        let Some(path) = self.config_file() else {
            return;
        };
        self.reload.stamp = stamp_of(&path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        match config::parse_in(&text, path.parent()) {
            Ok(new) => {
                self.reload.pending = None;
                self.reload.announced = None;
                self.apply_config(new);
            }
            Err(e) if now => self.announce_config_error(e),
            Err(e) => self.reload.pending = Some(e),
        }
    }

    fn announce_config_error(&mut self, e: String) {
        if self.reload.announced.as_ref() == Some(&e) {
            return;
        }
        let text = format!(
            "\r\n\x1b[31mmittens: {e}\x1b[0m\r\n\x1b[2m  The settings in use stay as they were. \
             Fix the file and save it again.\x1b[0m\r\n"
        );
        self.reload.announced = Some(e);
        self.feed_active(&crlf(&text));
        self.redraw_now();
    }

    fn apply_config(&mut self, new: Config) {
        let ch = config::changes(&self.cfg, &new);
        self.cfg = new;
        if ch.none() {
            return;
        }
        self.apply_changes(&ch);
    }

    fn apply_changes(&mut self, ch: &Changes) {
        let mut notes = String::new();
        self.close_hints();

        if ch.colors {
            self.theme = Theme::from_config(&self.cfg.colors);
            self.profile_themes = Theme::of_profiles(&self.cfg.profile_colors);
        }

        let mut regrid = false;
        if ch.font {
            let c = &self.cfg;
            let fonts = &mut self.renderer.fonts;
            fonts.configure(
                &c.font.family,
                c.font.size,
                c.window.padding,
                (c.typography.line_height, c.typography.letter_spacing),
            );
            fonts.set_fallbacks(&c.font.fallback);
            fonts.set_color_emoji(c.font.color_emoji);
            self.base_font_size = c.font.size;
            regrid = true;
        }

        if ch.cursor {
            self.renderer.fonts.set_beam(self.cfg.cursor.thickness);
            self.trail = TrailConfig::from_config(&self.cfg).map(CursorTrail::new);
            self.trail_key = (0, 0, 0, 0, 0);
        }

        if ch.terminal || ch.cursor {
            for tab in &mut self.session.tabs {
                for pane in &mut tab.panes {
                    pane.terminal.apply_config(&self.cfg);
                }
            }
        }

        if ch.keys {
            let mut keymap = Keymap::defaults();
            for problem in keymap.apply(&self.cfg.shortcuts.keys) {
                notes += &format!("\x1b[33mmittens: {problem}\x1b[0m\r\n");
            }
            self.keymap = keymap;
        }

        if ch.shell {
            self.place_soon();
        }

        if ch.shell && self.replay.is_none() {
            let probe = Probe::from_system(&self.cfg);
            match probe.launch(
                &self.cfg,
                self.cli_profile.as_deref(),
                self.cli_shell.as_deref(),
            ) {
                Ok((mut spec, note)) => {
                    if let Some(note) = note {
                        notes += &format!("\x1b[33mmittens: {note}\x1b[0m\r\n");
                    }
                    spec.cwd = self.cli_directory.clone().or(spec.cwd);
                    self.spec = Some(spec);
                }
                Err(e) => notes += &format!("\x1b[33mmittens: {e}\x1b[0m\r\n"),
            }
        }

        if ch.window {
            let on = self.cfg.window.dark_title_bar as i32;
            unsafe {
                DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &on as *const i32 as _,
                    4,
                );
            }
            self.title.set_timing(&self.cfg.window);
            self.apply_opacity_or_say();
            if !self.cfg.window.dropdown {
                self.quake_off();
            }
            if let Some(problem) = self.quake_rebind() {
                notes += &format!("\x1b[33mmittens: {problem}\x1b[0m\r\n");
            }
        }

        if ch.frame {
            let mode = self.cfg.window.title_bar;
            self.set_title_mode(mode);
        }

        if !ch.restart.is_empty() && ch.restart != self.reload.restart_noted {
            notes += &format!(
                "\x1b[33mmittens: {} will change the next time mittens starts.\x1b[0m\r\n",
                ch.restart.join(", ")
            );
            self.reload.restart_noted = ch.restart.clone();
        }

        if regrid {
            self.on_resize();
        } else {
            self.relayout();
        }
        if !notes.is_empty() {
            self.feed_active(&crlf(&notes));
            self.redraw_now();
        }
        self.update_window_title();
    }
}
