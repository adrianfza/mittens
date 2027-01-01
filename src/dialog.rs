//! A Windows dialog template (`DLGTEMPLATEEX`) built in memory, so no resource file is needed.

/// The window classes a template can name by number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Button,
    Edit,
    Static,
    ListBox,
    ComboBox,
}

impl Class {
    fn atom(self) -> u16 {
        match self {
            Class::Button => 0x0080,
            Class::Edit => 0x0081,
            Class::Static => 0x0082,
            Class::ListBox => 0x0083,
            Class::ComboBox => 0x0085,
        }
    }
}

/// One control, placed in dialog units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub class: Class,
    pub id: u16,
    pub style: u32,
    pub x: i16,
    pub y: i16,
    pub width: i16,
    pub height: i16,
    pub text: String,
}

/// The dialog around the controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame<'a> {
    pub title: &'a str,
    pub style: u32,
    pub width: i16,
    pub height: i16,
    pub font: &'a str,
    pub point_size: u16,
}

const SET_FONT: u32 = 0x40;
const DEFAULT_CHARSET: u8 = 1;
const NORMAL_WEIGHT: u16 = 400;

struct Words(Vec<u16>);

impl Words {
    fn word(&mut self, w: u16) {
        self.0.push(w);
    }

    fn long(&mut self, l: u32) {
        self.word(l as u16);
        self.word((l >> 16) as u16);
    }

    fn short(&mut self, s: i16) {
        self.word(s as u16);
    }

    fn text(&mut self, s: &str) {
        self.0.extend(s.encode_utf16().filter(|&u| u != 0));
        self.word(0);
    }

    fn align(&mut self) {
        if !self.0.len().is_multiple_of(2) {
            self.word(0);
        }
    }
}

/// The template's bytes, in the four-byte alignment Windows asks for.
pub fn template(frame: &Frame, controls: &[Control]) -> Vec<u32> {
    let mut out = Words(Vec::new());
    out.word(1);
    out.word(0xffff);
    out.long(0);
    out.long(0);
    out.long(frame.style | SET_FONT);
    out.word(controls.len() as u16);
    out.short(0);
    out.short(0);
    out.short(frame.width);
    out.short(frame.height);
    out.word(0);
    out.word(0);
    out.text(frame.title);
    out.word(frame.point_size);
    out.word(NORMAL_WEIGHT);
    out.word(u16::from_le_bytes([0, DEFAULT_CHARSET]));
    out.text(frame.font);
    for c in controls {
        out.align();
        out.long(0);
        out.long(0);
        out.long(c.style);
        out.short(c.x);
        out.short(c.y);
        out.short(c.width);
        out.short(c.height);
        out.long(u32::from(c.id));
        out.word(0xffff);
        out.word(c.class.atom());
        out.text(&c.text);
        out.word(0);
    }
    out.align();
    out.0
        .chunks(2)
        .map(|pair| u32::from(pair[0]) | u32::from(pair[1]) << 16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(template: &[u32]) -> Vec<u16> {
        template
            .iter()
            .flat_map(|l| [*l as u16, (*l >> 16) as u16])
            .collect()
    }

    fn frame() -> Frame<'static> {
        Frame {
            title: "ab",
            style: 0x80c0_0000,
            width: 300,
            height: 200,
            font: "F",
            point_size: 9,
        }
    }

    fn control(text: &str) -> Control {
        Control {
            class: Class::Button,
            id: 7,
            style: 0x5000_0000,
            x: 1,
            y: -2,
            width: 3,
            height: 4,
            text: text.into(),
        }
    }

    #[test]
    fn the_header_says_what_windows_expects() {
        let w = words(&template(&frame(), &[]));
        assert_eq!(&w[..2], [1, 0xffff]);
        assert_eq!(u32::from(w[6]) | u32::from(w[7]) << 16, 0x80c0_0040);
        assert_eq!(&w[8..13], [0, 0, 0, 300, 200]);
        assert_eq!(&w[13..18], [0, 0, u16::from(b'a'), u16::from(b'b'), 0]);
        assert_eq!(&w[18..23], [9, 400, 0x0100, u16::from(b'F'), 0]);
    }

    #[test]
    fn every_control_starts_on_a_four_byte_boundary() {
        for first in ["", "x", "xy", "xyz"] {
            let w = words(&template(&frame(), &[control(first), control("z")]));
            assert_eq!(w[8], 2);
            let starts: Vec<usize> = (0..w.len() - 1)
                .filter(|&i| w[i] == 0xffff && w[i + 1] == 0x0080)
                .map(|i| i - 12)
                .collect();
            assert_eq!(starts.len(), 2);
            for start in starts {
                assert_eq!(start % 2, 0, "{first:?}");
                assert_eq!(&w[start + 6..start + 12], [1, 0xfffe, 3, 4, 7, 0]);
            }
        }
    }
}
