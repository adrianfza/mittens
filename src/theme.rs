//! Turns terminal colors (named, 256-index, truecolor) into real RGB values.

use crate::config::{ColorSettings, Hex};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use std::collections::{BTreeMap, HashMap};

/// The themes of the profiles that have their own, by profile name.
pub type ProfileThemes = HashMap<String, Theme>;

#[derive(Clone)]
pub struct Theme {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    /// What marks "this one" in mittens' own drawing: the active split lines and the active tab.
    pub accent: Rgb,
    pub palette: [Rgb; 256],
}

fn rgb(h: Hex) -> Rgb {
    Rgb {
        r: h.r,
        g: h.g,
        b: h.b,
    }
}

/// Blend `a` toward `b`.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Rgb {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
    }
}

impl Theme {
    /// The themes of the profiles that have their own colors.
    pub fn of_profiles(colors: &BTreeMap<String, ColorSettings>) -> ProfileThemes {
        colors
            .iter()
            .map(|(name, c)| (name.clone(), Theme::from_config(c)))
            .collect()
    }

    /// The theme of a pane started from `profile`: that profile's own, or else this one.
    pub fn for_profile<'a>(&'a self, own: &'a ProfileThemes, profile: Option<&str>) -> &'a Theme {
        profile.and_then(|p| own.get(p)).unwrap_or(self)
    }

    pub fn from_config(c: &ColorSettings) -> Self {
        let mut palette = [Rgb { r: 0, g: 0, b: 0 }; 256];
        for (slot, hex) in palette.iter_mut().zip(c.palette.iter()) {
            *slot = rgb(*hex);
        }
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        for i in 0..216 {
            palette[16 + i] = Rgb {
                r: LEVELS[i / 36],
                g: LEVELS[(i / 6) % 6],
                b: LEVELS[i % 6],
            };
        }
        for i in 0..24 {
            let v = 8 + 10 * i as u8;
            palette[232 + i] = Rgb { r: v, g: v, b: v };
        }
        Self {
            fg: rgb(c.foreground),
            bg: rgb(c.background),
            cursor: rgb(c.cursor),
            accent: rgb(c.palette[12]),
            palette,
        }
    }

    fn dim(&self, c: Rgb) -> Rgb {
        mix(c, self.bg, 0.34)
    }

    /// Resolve one color.
    pub fn resolve(&self, color: Color, overrides: &Colors) -> Rgb {
        match color {
            Color::Spec(c) => c,
            Color::Indexed(i) => overrides[i as usize].unwrap_or(self.palette[i as usize]),
            Color::Named(n) => {
                let idx = n as usize;
                if let Some(c) = overrides[idx] {
                    return c;
                }
                match n {
                    NamedColor::Foreground | NamedColor::BrightForeground => self.fg,
                    NamedColor::Background => self.bg,
                    NamedColor::Cursor => self.cursor,
                    NamedColor::DimForeground => self.dim(self.fg),
                    _ if idx < 16 => self.palette[idx],
                    _ => {
                        let base = idx - NamedColor::DimBlack as usize;
                        self.dim(overrides[base].unwrap_or(self.palette[base]))
                    }
                }
            }
        }
    }

    /// Final (foreground, background) for a cell, after bold/dim/inverse/hidden.
    pub fn cell_colors(
        &self,
        fg: Color,
        bg: Color,
        flags: Flags,
        overrides: &Colors,
    ) -> (Rgb, Rgb) {
        let mut fg = self.resolve(fg, overrides);
        let mut bg = self.resolve(bg, overrides);
        if flags.contains(Flags::DIM) {
            fg = mix(fg, bg, 0.34);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::HIDDEN) {
            fg = bg;
        }
        (fg, bg)
    }

    /// Default background, honoring a program's OSC 11 override.
    pub fn background(&self, overrides: &Colors) -> Rgb {
        overrides[NamedColor::Background].unwrap_or(self.bg)
    }

    /// Cursor color, honoring a program's OSC 12 override.
    pub fn cursor_color(&self, overrides: &Colors) -> Rgb {
        overrides[NamedColor::Cursor].unwrap_or(self.cursor)
    }

    /// Answer for an OSC color query (`ESC ] 4 ; n ; ?
    pub fn query(&self, index: usize, overrides: &Colors) -> Rgb {
        if let Some(c) = overrides[index] {
            return c;
        }
        match index {
            0..=255 => self.palette[index],
            i if i == NamedColor::Background as usize => self.bg,
            i if i == NamedColor::Cursor as usize => self.cursor,
            _ => self.fg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        Theme::from_config(&ColorSettings::default())
    }

    #[test]
    fn a_profile_with_a_theme_uses_it_and_the_others_do_not() {
        let cfg = crate::config::parse(
            "[[profiles]]\nname = \"a\"\nshell = \"cmd\"\ntheme = \"dracula\"",
        )
        .unwrap();
        let base = Theme::from_config(&cfg.colors);
        let own = Theme::of_profiles(&cfg.profile_colors);
        assert_ne!(base.for_profile(&own, Some("a")).bg, base.bg);
        assert_eq!(base.for_profile(&own, Some("b")).bg, base.bg);
        assert_eq!(base.for_profile(&own, None).bg, base.bg);
    }

    #[test]
    fn named_colors_come_from_config() {
        let t = theme();
        let none = Colors::default();
        let red = ColorSettings::default().palette[1];
        assert_eq!(
            t.resolve(Color::Named(NamedColor::Red), &none),
            Rgb {
                r: red.r,
                g: red.g,
                b: red.b
            }
        );
        assert_eq!(t.resolve(Color::Named(NamedColor::Foreground), &none), t.fg);
        assert_eq!(t.resolve(Color::Named(NamedColor::Background), &none), t.bg);
    }

    #[test]
    fn cube_and_grays() {
        let t = theme();
        let none = Colors::default();
        assert_eq!(
            t.resolve(Color::Indexed(16), &none),
            Rgb { r: 0, g: 0, b: 0 }
        );
        assert_eq!(
            t.resolve(Color::Indexed(196), &none),
            Rgb { r: 255, g: 0, b: 0 }
        );
        assert_eq!(
            t.resolve(Color::Indexed(231), &none),
            Rgb {
                r: 255,
                g: 255,
                b: 255
            }
        );
        assert_eq!(
            t.resolve(Color::Indexed(232), &none),
            Rgb { r: 8, g: 8, b: 8 }
        );
        assert_eq!(
            t.resolve(Color::Indexed(255), &none),
            Rgb {
                r: 238,
                g: 238,
                b: 238
            }
        );
    }

    #[test]
    fn overrides_win() {
        let t = theme();
        let mut o = Colors::default();
        let pink = Rgb {
            r: 255,
            g: 0,
            b: 128,
        };
        o[NamedColor::Background] = Some(pink);
        o[1] = Some(pink);
        assert_eq!(t.background(&o), pink);
        assert_eq!(t.resolve(Color::Indexed(1), &o), pink);
        assert_eq!(
            t.resolve(Color::Named(NamedColor::DimRed), &o),
            mix(pink, t.bg, 0.34)
        );
    }

    #[test]
    fn inverse_and_hidden() {
        let t = theme();
        let none = Colors::default();
        let fg = Color::Named(NamedColor::Foreground);
        let bg = Color::Named(NamedColor::Background);
        assert_eq!(t.cell_colors(fg, bg, Flags::INVERSE, &none), (t.bg, t.fg));
        assert_eq!(t.cell_colors(fg, bg, Flags::HIDDEN, &none), (t.bg, t.bg));
        let spec = Rgb { r: 1, g: 2, b: 3 };
        assert_eq!(
            t.cell_colors(Color::Spec(spec), bg, Flags::empty(), &none)
                .0,
            spec
        );
    }
}
