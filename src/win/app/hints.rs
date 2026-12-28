//! Hints on the window side: the frozen pane, the keys that pick a label, and what a pick does.

use super::input::combo_for;
use super::pointer::open_url;
use super::*;
use crate::hints::{Action, Hints, Step, as_typed};

pub(super) struct HintState {
    hints: Hints,
    pub(super) pane: PaneId,
    pub(super) view: Terminal,
}

impl App {
    pub(super) fn toggle_hints(&mut self) {
        if self.close_hints() {
            return;
        }
        self.close_search();
        self.tab_mut().active_pane_mut().terminal.snap();
        let pane = self.active();
        let theme = self
            .theme
            .for_profile(&self.profile_themes, pane.profile.as_deref());
        let Some(hints) = Hints::scan(&pane.terminal.term, theme) else {
            return self.ring_bell();
        };
        let view = hints.view(&self.cfg, theme, self.cell_px());
        self.hints = Some(HintState {
            pane: self.tab().active,
            hints,
            view,
        });
        self.redraw_now();
    }

    pub(super) fn close_hints(&mut self) -> bool {
        let open = self.hints.take().is_some();
        if open {
            self.redraw_now();
        }
        open
    }

    /// The labels belong to one pane at one size.
    pub(super) fn hints_tick(&mut self) {
        let Some(state) = &self.hints else {
            return;
        };
        let tab = self.tab();
        if state.pane != tab.active || state.hints.size() != tab.active_pane().terminal.size {
            self.hints = None;
        }
    }

    pub(super) fn hints_key(&mut self, vk: VIRTUAL_KEY, mods: Mods, repeat: bool) -> bool {
        if self.hints.is_none() {
            return false;
        }
        let command = combo_for(vk, mods).and_then(|combo| self.keymap.get(combo));
        if command == Some(Command::Hints) {
            if !repeat {
                self.close_hints();
            }
            return true;
        }
        let letter = (0x41..=0x5A).contains(&vk);
        if letter && !mods.alt && !(mods.ctrl && mods.shift) {
            if !repeat {
                self.hint_letter(vk as u8 as char, mods);
            }
            return true;
        }
        match vk {
            VK_ESCAPE => {
                self.close_hints();
            }
            VK_BACK => {
                if self.hints.as_mut().is_some_and(|s| s.hints.erase()) {
                    self.redraw_hints();
                }
            }
            VK_F4 if mods.alt => return false,
            _ if command.is_some() => {
                self.close_hints();
                return false;
            }
            _ => {}
        }
        true
    }

    fn hint_letter(&mut self, letter: char, mods: Mods) {
        let Some(state) = self.hints.as_mut() else {
            return;
        };
        match state.hints.type_letter(letter) {
            Step::Ignored => {}
            Step::Narrowed => self.redraw_hints(),
            Step::Chosen { kind, text } => {
                self.close_hints();
                self.use_hint(kind.action(mods.shift, mods.ctrl), &text);
            }
        }
    }

    fn redraw_hints(&mut self) {
        let cell_px = self.cell_px();
        let hinted = self.hints.as_ref().and_then(|s| self.tab().pane(s.pane));
        let profile = hinted.and_then(|p| p.profile.clone());
        let theme = self
            .theme
            .for_profile(&self.profile_themes, profile.as_deref());
        if let Some(state) = self.hints.as_mut() {
            state.view = state.hints.view(&self.cfg, theme, cell_px);
        }
        self.redraw_now();
    }

    fn use_hint(&mut self, action: Action, text: &str) {
        match action {
            Action::Open => open_url(self.hwnd, text),
            Action::Copy => {
                set_clipboard_text(self.hwnd, text);
            }
            Action::Type => {
                let Some(typed) = as_typed(text) else {
                    set_clipboard_text(self.hwnd, text);
                    return self.ring_bell();
                };
                let mode = self.active().terminal.mode();
                let bracketed = mode.contains(TermMode::BRACKETED_PASTE);
                self.send_input(&keys::encode_paste(&typed, bracketed));
            }
        }
    }
}
