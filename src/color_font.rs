//! Color emoji: reads a font's layered color glyphs (the `COLR` and `CPAL` tables) and paints the
//! layers on top of each other.

const FOREGROUND: u16 = 0xFFFF;

/// One layer of a color glyph: a glyph of the same font, painted in one color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    pub glyph: u16,
    /// Red, green, blue, alpha.
    pub color: [u8; 4],
}

/// The color glyphs of one font, in its first palette.
#[derive(Debug, Clone)]
pub struct ColorFont {
    bases: Vec<Base>,
    layers: Vec<(u16, u16)>,
    palette: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, Copy)]
struct Base {
    glyph: u16,
    first: u16,
    count: u16,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

impl ColorFont {
    /// Parses a whole `COLR` table (its version 0 layers) and `CPAL` table.
    pub fn parse(colr: &[u8], cpal: &[u8]) -> Option<ColorFont> {
        let base_count = u16_at(colr, 2)? as usize;
        let base_at = u32_at(colr, 4)? as usize;
        let layer_at = u32_at(colr, 8)? as usize;
        let layer_count = u16_at(colr, 12)? as usize;
        let mut bases = (0..base_count)
            .map(|i| {
                let at = base_at + i * 6;
                Some(Base {
                    glyph: u16_at(colr, at)?,
                    first: u16_at(colr, at + 2)?,
                    count: u16_at(colr, at + 4)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        bases.sort_by_key(|b| b.glyph);
        let layers = (0..layer_count)
            .map(|i| {
                let at = layer_at + i * 4;
                Some((u16_at(colr, at)?, u16_at(colr, at + 2)?))
            })
            .collect::<Option<Vec<_>>>()?;

        let entries = u16_at(cpal, 2)? as usize;
        let records_at = u32_at(cpal, 8)? as usize;
        let first_record = u16_at(cpal, 12)? as usize;
        let palette = (0..entries)
            .map(|i| {
                let at = records_at + (first_record + i) * 4;
                let [b, g, r, a] = cpal.get(at..at + 4)?.try_into().ok()?;
                Some([r, g, b, a])
            })
            .collect::<Option<Vec<_>>>()?;

        (!bases.is_empty()).then_some(ColorFont {
            bases,
            layers,
            palette,
        })
    }

    /// The layers that make up `glyph`, bottom one first. `None` if it has no color version here,
    /// or if part of it is meant to take the text's color.
    pub fn layers(&self, glyph: u16) -> Option<Vec<Layer>> {
        let i = self.bases.binary_search_by_key(&glyph, |b| b.glyph).ok()?;
        let Base { first, count, .. } = self.bases[i];
        let range = first as usize..first as usize + count as usize;
        let layers = self.layers.get(range)?;
        if layers.is_empty() {
            return None;
        }
        layers
            .iter()
            .map(|&(glyph, entry)| {
                if entry == FOREGROUND {
                    return None;
                }
                let color = *self.palette.get(entry as usize)?;
                Some(Layer { glyph, color })
            })
            .collect()
    }
}

/// Whether `c` is in one of the blocks emoji come from.
pub fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF)
}

/// Whether a cell is shown as a color picture: an emoji two cells wide, or a symbol followed by
/// the emoji selector (U+FE0F). Symbols such as `✔` alone, or followed by the text selector
/// (U+FE0E), keep the text's color.
pub fn wants_color(c: char, wide: bool, extra: &[char]) -> bool {
    match extra.first() {
        Some('\u{fe0e}') => false,
        Some('\u{fe0f}') => c >= '\u{a9}',
        _ => wide && is_emoji(c),
    }
}

fn div255(x: u32) -> u32 {
    (x + 127) / 255
}

/// Paints `color` over `canvas` where `coverage` (white text drawn on black) says. Canvas pixels
/// are `0xAARRGGBB` with the colors already multiplied by alpha.
pub fn paint(canvas: &mut [u32], coverage: &[u32], color: [u8; 4]) {
    let [r, g, b, a] = color.map(u32::from);
    for (dst, src) in canvas.iter_mut().zip(coverage) {
        let alpha = div255(((src >> 8) & 0xff) * a);
        if alpha == 0 {
            continue;
        }
        let below = *dst;
        let keep = 255 - alpha;
        let mix = |shift: u32, top: u32| {
            (top + div255(((below >> shift) & 0xff) * keep)).min(255) << shift
        };
        *dst = mix(24, alpha)
            | mix(16, div255(r * alpha))
            | mix(8, div255(g * alpha))
            | mix(0, div255(b * alpha));
    }
}

/// A canvas pixel shown on an opaque `0x00RRGGBB` background at `opacity` (0 to 255).
pub fn over(background: u32, pixel: u32, opacity: u32) -> u32 {
    let keep = 255 - div255((pixel >> 24) * opacity);
    let mix = |shift: u32| {
        let top = div255(((pixel >> shift) & 0xff) * opacity);
        (top + div255(((background >> shift) & 0xff) * keep)).min(255) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// The smallest box holding all the paint of a canvas `width` pixels wide, as left, top, right,
/// bottom (the last two one past the edge).
pub fn bounds(canvas: &[u32], width: usize) -> Option<(usize, usize, usize, usize)> {
    let mut found: Option<(usize, usize, usize, usize)> = None;
    for (y, row) in canvas.chunks(width.max(1)).enumerate() {
        for (x, _) in row.iter().enumerate().filter(|(_, p)| **p >> 24 != 0) {
            let (l, t, r, b) = found.unwrap_or((x, y, x + 1, y + 1));
            found = Some((l.min(x), t, r.max(x + 1), b.max(y + 1)));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn be(words: &[u16]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    fn colr() -> Vec<u8> {
        be(&[
            0, 3, 0, 14, 0, 32, 4, // header
            9, 2, 1, // glyph 9: one layer in the text's color
            5, 0, 2, // glyph 5: two layers
            12, 3, 1, // glyph 12: a palette entry that doesn't exist
            20, 0, 21, 1, // layers 0 and 1
            22, 0xFFFF, // layer 2
            23, 7, // layer 3
        ])
    }

    fn cpal() -> Vec<u8> {
        let mut t = be(&[0, 2, 2, 4, 0, 16, 0, 2]);
        t.extend([0, 0, 255, 255]);
        t.extend([0, 255, 0, 128]);
        t.extend([1, 1, 1, 1]);
        t.extend([2, 2, 2, 2]);
        t
    }

    #[test]
    fn layers_come_bottom_first_in_the_first_palette() {
        let font = ColorFont::parse(&colr(), &cpal()).unwrap();
        assert_eq!(
            font.layers(5).unwrap(),
            [
                Layer {
                    glyph: 20,
                    color: [255, 0, 0, 255]
                },
                Layer {
                    glyph: 21,
                    color: [0, 255, 0, 128]
                },
            ]
        );
    }

    #[test]
    fn glyphs_without_a_usable_color_version_have_no_layers() {
        let font = ColorFont::parse(&colr(), &cpal()).unwrap();
        assert_eq!(font.layers(6), None);
        assert_eq!(font.layers(9), None, "takes the text's color");
        assert_eq!(font.layers(12), None, "bad palette entry");
    }

    #[test]
    fn cut_off_tables_are_refused_not_read_past() {
        let (colr, cpal) = (colr(), cpal());
        for n in 0..colr.len() {
            assert!(ColorFont::parse(&colr[..n], &cpal).is_none(), "COLR {n}");
        }
        for n in 0..24 {
            assert!(ColorFont::parse(&colr, &cpal[..n]).is_none(), "CPAL {n}");
        }
    }

    #[test]
    fn a_table_with_only_newer_paint_data_has_nothing_to_draw() {
        let colr = be(&[1, 0, 0, 14, 0, 14, 0]);
        assert!(ColorFont::parse(&colr, &cpal()).is_none());
    }

    #[test]
    fn reads_a_font_made_by_a_font_tool() {
        use crate::cmap::{Cmap, find_table};
        let font: &[u8] = include_bytes!("../tests/fixtures/color-emoji.ttf");
        let table = |tag| find_table(font, tag).unwrap();
        let glyph = Cmap::parse(table(b"cmap")).unwrap().glyph('😀').unwrap();
        let colors: Vec<_> = ColorFont::parse(table(b"COLR"), table(b"CPAL"))
            .unwrap()
            .layers(glyph)
            .unwrap()
            .iter()
            .map(|l| l.color)
            .collect();
        assert_eq!(
            colors,
            [[255, 204, 0, 255], [51, 51, 51, 255], [229, 32, 46, 255]]
        );
    }

    #[test]
    fn wide_emoji_are_colored_and_plain_symbols_are_not() {
        assert!(wants_color('😀', true, &[]));
        assert!(wants_color('✅', true, &[]));
        assert!(!wants_color('✔', false, &[]), "tools color this themselves");
        assert!(wants_color('✔', false, &['\u{fe0f}']));
        assert!(!wants_color('😀', true, &['\u{fe0e}']));
        assert!(!wants_color('漢', true, &[]));
        assert!(!wants_color('a', false, &[]));
        assert!(!wants_color('1', false, &['\u{fe0f}']));
        assert!(wants_color('©', false, &['\u{fe0f}']));
        assert!(wants_color('👨', true, &['\u{200d}']));
    }

    #[test]
    fn paint_lays_colors_over_each_other() {
        let mut canvas = [0; 3];
        paint(&mut canvas, &[0xffffff, 0x808080, 0], [255, 0, 0, 255]);
        assert_eq!(canvas, [0xffff0000, 0x80800000, 0]);
        paint(&mut canvas, &[0xffffff, 0, 0xffffff], [0, 0, 255, 255]);
        assert_eq!(canvas, [0xff0000ff, 0x80800000, 0xff0000ff]);
    }

    #[test]
    fn half_see_through_paint_keeps_what_is_under_it() {
        let mut canvas = [0xffff0000];
        paint(&mut canvas, &[0xffffff], [0, 255, 0, 128]);
        assert_eq!(canvas, [0xff7f8000]);
    }

    #[test]
    fn over_mixes_with_the_background() {
        assert_eq!(over(0x102030, 0, 255), 0x102030);
        assert_eq!(over(0x102030, 0xff00ff00, 255), 0x00ff00);
        assert_eq!(over(0x000000, 0xffffffff, 128), 0x808080);
        assert_eq!(over(0x102030, 0xff00ff00, 0), 0x102030);
    }

    #[test]
    fn bounds_hold_all_the_paint() {
        let mut canvas = vec![0u32; 5 * 4];
        assert_eq!(bounds(&canvas, 5), None);
        canvas[5 + 3] = 0xff000000;
        canvas[2 * 5 + 1] = 0x01000000;
        assert_eq!(bounds(&canvas, 5), Some((1, 1, 4, 3)));
    }
}
