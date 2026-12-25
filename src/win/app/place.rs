//! Keeps each shell's folder and git branch current without polling.

use super::*;

const PLACE_DELAY: u32 = 150;

pub(super) fn reported_folder(actions: Vec<Action>) -> Option<std::path::PathBuf> {
    actions.into_iter().rev().find_map(|a| match a {
        Action::Cwd(folder) => Some(folder),
        _ => None,
    })
}

impl App {
    pub(super) fn branch_label(&self, pane: &Pane) -> String {
        pane.place
            .branch
            .as_ref()
            .map(|b| b.label())
            .unwrap_or_default()
    }

    pub(super) fn place_soon(&mut self) {
        if self.place_armed {
            return;
        }
        self.place_armed = true;
        unsafe { SetTimer(self.hwnd, TIMER_PLACE, PLACE_DELAY, None) };
    }

    pub(super) fn on_place_timer(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_PLACE) };
        self.place_armed = false;
        if self.refresh_places() {
            self.layers.dirty = true;
            self.invalidate();
        }
    }

    pub(super) fn refresh_places(&mut self) -> bool {
        let git = self.cfg.shell.git_branch;
        let mut changed = false;
        for pane in self
            .session
            .tabs
            .iter_mut()
            .flat_map(|t| t.panes.iter_mut())
        {
            changed |= pane.refresh_place(git);
        }
        changed
    }
}
