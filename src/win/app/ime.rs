//! Telling the input method where the cursor is, so its windows open there.

use super::*;

impl App {
    pub(super) fn place_ime(&self) {
        let g = self.geom();
        let tab = &self.session.tabs[self.session.current];
        let Some((_, rect)) = tab
            .visible(g.area)
            .into_iter()
            .find(|(id, _)| *id == tab.active)
        else {
            return;
        };
        let Some(pane) = tab.pane(tab.active) else {
            return;
        };
        let content = pane.terminal.term.renderable_content();
        let cell = (
            content.cursor.point.column.0 as i32,
            content.cursor.point.line.0 + content.display_offset as i32,
        );
        let cut = pane.terminal.cut(g.cell_h);
        let origin = (g.pad + rect.x * g.cell_w, g.pad + rect.y * g.cell_h - cut);
        let spot = crate::ime::spot(origin, (g.cell_w, g.cell_h), cell, g.window);
        unsafe {
            let context = ImmGetContext(self.hwnd);
            if context.is_null() {
                return;
            }
            let composition = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: POINT {
                    x: spot.composition.0,
                    y: spot.composition.1,
                },
                rcArea: std::mem::zeroed(),
            };
            ImmSetCompositionWindow(context, &composition);
            let candidates = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: POINT {
                    x: spot.candidates.0,
                    y: spot.candidates.1,
                },
                rcArea: RECT {
                    left: spot.cursor.left,
                    top: spot.cursor.top,
                    right: spot.cursor.right,
                    bottom: spot.cursor.bottom,
                },
            };
            ImmSetCandidateWindow(context, &candidates);
            ImmReleaseContext(self.hwnd, context);
        }
    }
}
