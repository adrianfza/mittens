//! Where the input method puts its windows: the text being composed sits on the cursor cell, and
//! the list of candidates goes below it. The input method is also told which area to stay clear
//! of, so it moves the list above the cursor when there is no room underneath.

/// A rectangle in client pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// What to tell the input method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// The top left of the text being composed.
    pub composition: (i32, i32),
    /// The cursor cell, which the candidate list has to stay clear of.
    pub cursor: Area,
    /// Where the candidate list starts if it fits.
    pub candidates: (i32, i32),
}

/// The spot for the cell `column`, `row` of a pane whose top left corner is `origin`, when the
/// window's client area is `client` pixels and a cell is `cell` pixels. The cell is kept inside
/// the client area so a cursor scrolled out of view or a window that is being resized never sends
/// the input method off screen.
pub fn spot(
    origin: (i32, i32),
    cell: (i32, i32),
    (column, row): (i32, i32),
    client: (i32, i32),
) -> Spot {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let x = (origin.0 + column * cw).clamp(0, (client.0 - cw).max(0));
    let y = (origin.1 + row * ch).clamp(0, (client.1 - ch).max(0));
    Spot {
        composition: (x, y),
        cursor: Area {
            left: x,
            top: y,
            right: x + cw,
            bottom: y + ch,
        },
        candidates: (x, y + ch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_composition_sits_on_the_cursor_cell() {
        let s = spot((6, 6), (10, 20), (3, 2), (800, 600));
        assert_eq!(s.composition, (36, 46));
        assert_eq!(
            s.cursor,
            Area {
                left: 36,
                top: 46,
                right: 46,
                bottom: 66
            }
        );
    }

    #[test]
    fn the_candidates_start_right_under_the_cursor() {
        let s = spot((6, 6), (10, 20), (3, 2), (800, 600));
        assert_eq!(s.candidates, (36, 66));
    }

    #[test]
    fn a_second_pane_counts_from_its_own_corner() {
        let left = spot((6, 6), (10, 20), (0, 0), (800, 600));
        let right = spot((406, 6), (10, 20), (0, 0), (800, 600));
        assert_eq!(right.composition.0 - left.composition.0, 400);
    }

    #[test]
    fn a_cursor_past_the_edge_is_pulled_back_in() {
        let s = spot((6, 6), (10, 20), (500, 500), (800, 600));
        assert_eq!(s.composition, (790, 580));
        assert!(s.cursor.right <= 800 && s.cursor.bottom <= 600);
    }

    #[test]
    fn a_cursor_above_the_window_is_pulled_down_to_it() {
        let s = spot((6, 6), (10, 20), (-4, -4), (800, 600));
        assert_eq!(s.composition, (0, 0));
    }

    #[test]
    fn a_window_smaller_than_a_cell_gives_zero_not_a_panic() {
        let s = spot((0, 0), (10, 20), (3, 3), (4, 4));
        assert_eq!(s.composition, (0, 0));
    }

    #[test]
    fn a_zero_sized_cell_is_treated_as_one_pixel() {
        let s = spot((0, 0), (0, 0), (5, 5), (100, 100));
        assert_eq!(s.composition, (5, 5));
        assert_eq!(s.cursor.right - s.cursor.left, 1);
    }
}
