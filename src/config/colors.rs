//! Colors: the `[colors]` table.

use serde::Deserialize;

/// The colors of text, background, cursor and the 16 palette entries.
/// This group is a table (`[colors]`) of its own in the file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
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
            cursor: p("#f2c66d"),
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
