//! The cursor and its trail.

use super::colors::Hex;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    Block,
    Beam,
    Underline,
}

/// The color of the cursor trail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum TrailColor {
    /// The same as the cursor.
    Cursor,
    Rgb(Hex),
}

impl TryFrom<String> for TrailColor {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        if s.trim().eq_ignore_ascii_case("cursor") {
            Ok(TrailColor::Cursor)
        } else {
            Hex::parse(&s)
                .map(TrailColor::Rgb)
                .map_err(|e| format!("{e} (or \"cursor\")"))
        }
    }
}

settings! {
    /// The cursor's shape and the smear kitty draws behind it when it jumps.
    CursorSettings {
        style: CursorStyle, "cursor_style", CursorStyle::Beam;
        /// Width of the beam in pixels; 0 is half a cell.
        thickness: u32, "cursor_thickness", 0;
        /// Milliseconds the cursor must stay put before the trail follows it.
        /// 0 turns the trail off.
        trail: u32, "cursor_trail", 3;
        /// Seconds the front and the back of the trail take to catch up.
        trail_decay: [f32; 2], "cursor_trail_decay", [0.1, 0.4];
        /// Jumps of up to this many cells get no trail.
        trail_start_threshold: u32, "cursor_trail_start_threshold", 2;
        /// Thickness in pixels; 0 is as big as the cursor.
        trail_thickness: u32, "cursor_trail_thickness", 2;
        trail_color: TrailColor, "cursor_trail_color", TrailColor::Rgb(Hex { r: 255, g: 255, b: 255 });
    }
}

impl CursorSettings {
    pub fn validate(&self) -> Result<(), String> {
        let [fast, slow] = self.trail_decay;
        if !(fast > 0.0 && slow >= fast && slow <= 10.0) {
            return Err(format!(
                "cursor_trail_decay [{fast}, {slow}] needs two times in seconds, \
                 the second at least as long as the first (like [0.1, 0.4])"
            ));
        }
        if self.trail > 10_000 {
            return Err(format!(
                "cursor_trail {} is out of range (0 to 10000 milliseconds)",
                self.trail
            ));
        }
        Ok(())
    }
}
