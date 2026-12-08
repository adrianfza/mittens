//! Tabs and the panes inside them.

use super::pty::Pty;
use crate::layout::{Layout, PaneId, Rect};
use crate::term::Terminal;
use std::time::Instant;

/// One shell (or replayed file) with its screen.
pub struct Pane {
    pub id: PaneId,
    pub terminal: Terminal,
    pub pty: Option<Pty>,
    /// Set by the program with an escape sequence (OSC 0/2).
    pub title: Option<String>,
    /// Shown when the program hasn't set a title: the shell's name.
    pub label: String,
    pub started: Instant,
}

impl Pane {
    pub fn display_title(&self) -> &str {
        self.title
            .as_deref()
            .filter(|t| !t.is_empty())
            .unwrap_or(&self.label)
    }

    pub fn kill(&mut self) {
        if let Some(pty) = &mut self.pty {
            pty.kill();
        }
    }
}

pub struct Tab {
    pub layout: Layout,
    pub panes: Vec<Pane>,
    pub active: PaneId,
    /// The pane shown alone, filling the tab.
    pub zoomed: Option<PaneId>,
}

impl Tab {
    pub fn new(pane: Pane) -> Tab {
        Tab {
            layout: Layout::new(pane.id),
            active: pane.id,
            zoomed: None,
            panes: vec![pane],
        }
    }

    pub fn pane(&self, id: PaneId) -> Option<&Pane> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    pub fn active_pane(&self) -> &Pane {
        self.pane(self.active).unwrap_or(&self.panes[0])
    }

    pub fn active_pane_mut(&mut self) -> &mut Pane {
        let id = self.active;
        let i = self.panes.iter().position(|p| p.id == id).unwrap_or(0);
        &mut self.panes[i]
    }

    /// The panes on screen and where they are, in cells, inside `area`.
    pub fn visible(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match self.zoomed {
            Some(z) if self.layout.contains(z) => vec![(z, area)],
            _ => self.layout.rects(area),
        }
    }

    pub fn title(&self) -> &str {
        self.active_pane().display_title()
    }
}

/// The pane with this id, in whichever tab it is.
pub fn find_pane(tabs: &mut [Tab], id: PaneId) -> Option<&mut Pane> {
    tabs.iter_mut().find_map(|t| t.pane_mut(id))
}
