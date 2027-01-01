//! Where each control of the Settings window goes, in dialog units.

use super::{FIELDS, Field, Kind, NOTES, PAGES, Page};
use crate::dialog::{Class, Control};

pub const WIDTH: i16 = 372;
pub const HEIGHT: i16 = 236;

pub const SAVE: u16 = 1;
pub const CANCEL: u16 = 2;
pub const APPLY: u16 = 3;
pub const OPEN_FILE: u16 = 4;
pub const OPEN_FOLDER: u16 = 5;
pub const PAGE_LIST: u16 = 100;
pub const KEY_LIST: u16 = 101;
pub const CONFIG_PATH: u16 = 102;

const FIRST_FIELD: u16 = 1000;
const PER_FIELD: u16 = 16;
const FIRST_LABEL: u16 = 5000;

const CHILD: u32 = 0x4000_0000;
const VISIBLE: u32 = 0x1000_0000;
const BORDER: u32 = 0x0080_0000;
const SCROLLS: u32 = 0x0020_0000;
const GROUP: u32 = 0x0002_0000;
const TAB_STOP: u32 = 0x0001_0000;
const DEFAULT_BUTTON: u32 = 0x1;
const CHECK_BOX: u32 = 0x3;
const ROUND_BUTTON: u32 = 0x9;
const PLAIN_TEXT: u32 = 0x80;
const SHORTEN_PATH: u32 = 0x8000;
const SCROLL_TEXT: u32 = 0x80;
const TELLS_SELECTION: u32 = 0x1;
const TAB_STOPS: u32 = 0x80;
const ANY_HEIGHT: u32 = 0x100;
const NO_SELECTION: u32 = 0x4000;
const TYPE_OR_PICK: u32 = 0x2 | 0x40;
const PICK_ONLY: u32 = 0x3;

const LEFT: i16 = 82;
const RIGHT: i16 = 366;
const TOP: i16 = 8;
const LINE: i16 = 9;
const LABEL_WIDTH: i16 = 104;
const INPUT_WIDTH: i16 = 150;
const DROPPED_HEIGHT: i16 = 120;
const BOTTOM_ROW: i16 = 216;

/// The control ID of a field; a row of round buttons uses one for each choice.
pub fn field_id(field: usize, choice: usize) -> u16 {
    FIRST_FIELD + field as u16 * PER_FIELD + choice as u16
}

/// A control and the page it belongs to (`None`: shown on every page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub page: Option<Page>,
    pub control: Control,
}

struct Builder {
    out: Vec<Placed>,
    labels: u16,
}

impl Builder {
    fn add(
        &mut self,
        page: Option<Page>,
        class: Class,
        id: u16,
        style: u32,
        [x, y, width, height]: [i16; 4],
        text: &str,
    ) {
        let shown = page.is_none_or(|p| p == PAGES[0].0);
        let style = style | CHILD | if shown { VISIBLE } else { 0 };
        let text = text.to_string();
        self.out.push(Placed {
            page,
            control: Control {
                class,
                id,
                style,
                x,
                y,
                width,
                height,
                text,
            },
        });
    }

    fn label(&mut self, page: Page, rect: [i16; 4], text: &str) {
        let id = FIRST_LABEL + self.labels;
        self.labels += 1;
        let style = PLAIN_TEXT | GROUP;
        self.add(Some(page), Class::Static, id, style, rect, text);
    }

    fn button(&mut self, page: Option<Page>, id: u16, rect: [i16; 4], text: &str) {
        let style = GROUP | TAB_STOP | if id == SAVE { DEFAULT_BUTTON } else { 0 };
        self.add(page, Class::Button, id, style, rect, text);
    }

    fn field(&mut self, i: usize, f: &Field, y: i16) -> i16 {
        let page = Some(f.page);
        let full = RIGHT - LEFT;
        let stop = GROUP | TAB_STOP;
        match f.kind {
            Kind::Check => {
                let style = CHECK_BOX | stop;
                let rect = [LEFT, y, full, 10];
                self.add(page, Class::Button, field_id(i, 0), style, rect, f.label);
                y + 14
            }
            Kind::Radio(pairs) => {
                self.label(f.page, [LEFT, y, full, LINE], f.label);
                let widths: Vec<i16> = pairs
                    .iter()
                    .map(|(label, _)| 18 + 4 * label.len() as i16)
                    .collect();
                let across = widths.iter().sum::<i16>() <= full;
                let (mut x, mut row) = (LEFT, y + 11);
                for (choice, ((label, _), width)) in pairs.iter().zip(widths).enumerate() {
                    let first = if choice == 0 { stop } else { 0 };
                    let style = ROUND_BUTTON | first;
                    let id = field_id(i, choice);
                    let width = if across { width } else { full };
                    self.add(page, Class::Button, id, style, [x, row, width, 10], label);
                    if across {
                        x += width;
                    } else if choice + 1 < pairs.len() {
                        row += 11;
                    }
                }
                row + 15
            }
            Kind::List(_) | Kind::Themes | Kind::Open(_) | Kind::Fonts | Kind::Line => {
                self.label(f.page, [LEFT, y + 2, LABEL_WIDTH, LINE], f.label);
                let x = LEFT + LABEL_WIDTH + 4;
                let (class, style, height) = match f.kind {
                    Kind::Line => (Class::Edit, BORDER | SCROLL_TEXT, 12),
                    Kind::Open(_) | Kind::Fonts => {
                        (Class::ComboBox, TYPE_OR_PICK | SCROLLS, DROPPED_HEIGHT)
                    }
                    _ => (Class::ComboBox, PICK_ONLY | SCROLLS, DROPPED_HEIGHT),
                };
                let rect = [x, y, INPUT_WIDTH, height];
                self.add(page, class, field_id(i, 0), style | stop, rect, "");
                y + 17
            }
        }
    }
}

/// Every control of the window.
pub fn controls(version: &str) -> Vec<Placed> {
    let mut b = Builder {
        out: Vec::new(),
        labels: 0,
    };
    let style = TELLS_SELECTION | ANY_HEIGHT | BORDER | SCROLLS | GROUP | TAB_STOP;
    let rect = [6, 6, 68, 204];
    b.add(None, Class::ListBox, PAGE_LIST, style, rect, "");

    for (page, _) in PAGES {
        let mut y = TOP;
        for (i, f) in FIELDS.iter().enumerate().filter(|(_, f)| f.page == page) {
            y = b.field(i, f, y);
        }
        for (_, note) in NOTES.iter().filter(|(p, _)| *p == page) {
            let height = LINE * note.lines().count() as i16;
            b.label(page, [LEFT, y + 2, RIGHT - LEFT, height], note);
        }
    }

    let full = RIGHT - LEFT;
    let style = TAB_STOPS | NO_SELECTION | ANY_HEIGHT | BORDER | SCROLLS | GROUP | TAB_STOP;
    let keys = Some(Page::Keys);
    let rect = [LEFT, TOP, full, 186];
    b.add(keys, Class::ListBox, KEY_LIST, style, rect, "");
    let how = "Change them under [keys] in the config file.";
    b.label(Page::Keys, [LEFT, TOP + 190, full, LINE], how);

    let about = Page::About;
    let name = format!("mittens {version}");
    b.label(about, [LEFT, TOP, full, LINE], &name);
    let promise = "Fast and private: no network, no telemetry, no update checks.";
    b.label(about, [LEFT, TOP + 14, full, LINE], promise);
    b.label(about, [LEFT, TOP + 34, full, LINE], "Your settings are in:");
    let style = PLAIN_TEXT | SHORTEN_PATH | GROUP;
    let rect = [LEFT, TOP + 45, full, LINE];
    b.add(Some(about), Class::Static, CONFIG_PATH, style, rect, "");
    let rect = [LEFT, TOP + 60, 80, 14];
    b.button(Some(about), OPEN_FOLDER, rect, "Open the folder");

    b.button(None, OPEN_FILE, [6, BOTTOM_ROW, 68, 14], "Open config file");
    b.button(None, SAVE, [208, BOTTOM_ROW, 50, 14], "Save");
    b.button(None, APPLY, [262, BOTTOM_ROW, 50, 14], "Apply");
    b.button(None, CANCEL, [316, BOTTOM_ROW, 50, 14], "Cancel");
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(c: &Control) -> (i16, i16, i16, i16) {
        let height = if c.class == Class::ComboBox {
            14
        } else {
            c.height
        };
        (c.x, c.y, c.x + c.width, c.y + height)
    }

    #[test]
    fn everything_is_inside_the_window_and_nothing_overlaps() {
        let all = controls("1.0.0");
        for (page, name) in PAGES {
            let shown: Vec<&Control> = all
                .iter()
                .filter(|p| p.page.is_none_or(|p| p == page))
                .map(|p| &p.control)
                .collect();
            for (i, a) in shown.iter().enumerate() {
                let (x0, y0, x1, y1) = area(a);
                assert!(x0 >= 0 && y0 >= 0, "{name}: {a:?}");
                assert!(x1 <= WIDTH && y1 <= HEIGHT, "{name}: {a:?}");
                for b in &shown[i + 1..] {
                    let (u0, v0, u1, v1) = area(b);
                    let apart = x1 <= u0 || u1 <= x0 || y1 <= v0 || v1 <= y0;
                    assert!(apart, "{name}: {a:?} covers {b:?}");
                }
            }
        }
    }

    #[test]
    fn every_control_has_its_own_id() {
        let all = controls("1.0.0");
        let mut ids: Vec<u16> = all.iter().map(|p| p.control.id).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn every_field_has_a_control_and_only_the_first_page_starts_visible() {
        let all = controls("1.0.0");
        for (i, f) in FIELDS.iter().enumerate() {
            let choices = match f.kind {
                Kind::Radio(pairs) => pairs.len(),
                _ => 1,
            };
            assert!(choices <= usize::from(PER_FIELD));
            for choice in 0..choices {
                let found = all.iter().find(|p| p.control.id == field_id(i, choice));
                assert_eq!(found.unwrap().page, Some(f.page), "{}", f.key);
            }
        }
        for p in &all {
            let first = p.page.is_none_or(|page| page == Page::Looks);
            assert_eq!(p.control.style & VISIBLE != 0, first, "{:?}", p.control);
        }
    }

    #[test]
    fn labels_fit_their_control() {
        for p in controls("1.0.0") {
            let c = p.control;
            let longest = c.text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
            let room = c.width / 4 + 8;
            assert!(longest as i16 <= room, "{:?} in {}", c.text, c.width);
        }
    }
}
