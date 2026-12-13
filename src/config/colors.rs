//! Colors: the `[colors]` table, and what a theme is made of.

use serde::Deserialize;

/// The colors of text, background, cursor and the 16 palette entries.
/// This group is a table (`[colors]`) of its own in the file; the result of
/// a theme and the entries of that table put together.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorSettings {
    pub foreground: Hex,
    pub background: Hex,
    pub cursor: Hex,
    /// black, red, green, yellow, blue, magenta, cyan, white, then the
    /// bright versions of the same eight.
    pub palette: [Hex; 16],
}

impl Default for ColorSettings {
    fn default() -> Self {
        let p = |s: &str| Hex::parse(s).expect("built-in color");
        Self {
            foreground: p("#d8dee9"),
            background: p("#14161b"),
            cursor: p("#ffffff"),
            palette: [
                p("#1d2027"),
                p("#e06c75"),
                p("#98c379"),
                p("#e5c07b"),
                p("#61afef"),
                p("#c678dd"),
                p("#56b6c2"),
                p("#c8ccd4"),
                p("#5c6370"),
                p("#ef8189"),
                p("#a9d48a"),
                p("#f0d08f"),
                p("#7cc0f7"),
                p("#d68ef0"),
                p("#6fcbd6"),
                p("#ffffff"),
            ],
        }
    }
}

/// What the `[colors]` table of the file (or a theme file) says. Every entry
/// is optional: what is left out comes from the theme under it, or from
/// mittens' own colors.
///
/// `colorN` sets one entry of the palette (`color1` is red), like kitty.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorOverrides {
    pub foreground: Option<Hex>,
    pub background: Option<Hex>,
    pub cursor: Option<Hex>,
    pub palette: Option<[Hex; 16]>,
    pub color0: Option<Hex>,
    pub color1: Option<Hex>,
    pub color2: Option<Hex>,
    pub color3: Option<Hex>,
    pub color4: Option<Hex>,
    pub color5: Option<Hex>,
    pub color6: Option<Hex>,
    pub color7: Option<Hex>,
    pub color8: Option<Hex>,
    pub color9: Option<Hex>,
    pub color10: Option<Hex>,
    pub color11: Option<Hex>,
    pub color12: Option<Hex>,
    pub color13: Option<Hex>,
    pub color14: Option<Hex>,
    pub color15: Option<Hex>,
}

impl ColorOverrides {
    /// The single-entry overrides, in palette order.
    fn entries(&self) -> [Option<Hex>; 16] {
        [
            self.color0,
            self.color1,
            self.color2,
            self.color3,
            self.color4,
            self.color5,
            self.color6,
            self.color7,
            self.color8,
            self.color9,
            self.color10,
            self.color11,
            self.color12,
            self.color13,
            self.color14,
            self.color15,
        ]
    }

    /// `base` with these colors on top.
    ///
    /// A color that is exactly one of mittens' own defaults doesn't count as
    /// a choice: the config file that older versions wrote lists all of them,
    /// and it must not hide the theme you pick afterwards.
    pub fn apply(&self, base: ColorSettings) -> ColorSettings {
        let own = ColorSettings::default();
        let old_cursor = Hex::parse("#f2c66d").expect("built-in color");
        let pick = |wanted: Option<Hex>, default: Hex, current: Hex| match wanted {
            Some(c) if c != default && c != old_cursor => c,
            _ => current,
        };
        let mut out = base;
        out.foreground = pick(self.foreground, own.foreground, out.foreground);
        out.background = pick(self.background, own.background, out.background);
        out.cursor = pick(self.cursor, own.cursor, out.cursor);
        if let Some(all) = self.palette {
            for ((slot, wanted), default) in out.palette.iter_mut().zip(all).zip(own.palette) {
                *slot = pick(Some(wanted), default, *slot);
            }
        }
        // One entry named on its own is a deliberate choice, even if it
        // happens to be the default.
        for (i, c) in self.entries().into_iter().enumerate() {
            if let Some(c) = c {
                out.palette[i] = c;
            }
        }
        out
    }
}

/// A `#rrggbb` color from the config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Hex {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Hex {
    pub fn parse(s: &str) -> Result<Self, String> {
        let digits = s.strip_prefix('#').unwrap_or(s);
        if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("\"{s}\" is not a color like \"#1e1e2e\""));
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap();
        Ok(Self {
            r: byte(0),
            g: byte(2),
            b: byte(4),
        })
    }
}

impl TryFrom<String> for Hex {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Hex::parse(&s)
    }
}
