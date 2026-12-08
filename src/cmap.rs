//! Reads a font's character map (the TrueType/OpenType `cmap` table): which
//! characters the font has, and the glyph number for each.
//!
//! Windows can hand us the raw table (`GetFontData`), and with it mittens
//! decides which font draws a character before drawing it, the way kitty
//! and WezTerm do, instead of finding out from an empty box on screen.

/// Character to glyph lookup for one font.
#[derive(Debug, Default, Clone)]
pub struct Cmap {
    /// Sorted, non-overlapping.
    ranges: Vec<Range>,
    /// Glyph numbers for ranges that list them one by one.
    table: Vec<u16>,
}

#[derive(Debug, Clone, Copy)]
struct Range {
    start: u32,
    end: u32, // inclusive
    map: Map,
}

#[derive(Debug, Clone, Copy)]
enum Map {
    /// glyph = first + (c - start)
    Sequential(u32),
    /// glyph = table[base + (c - start)]
    Table(u32),
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

impl Cmap {
    /// Parses a whole `cmap` table. `None` if it's broken or has no Unicode
    /// subtable we can read (formats 4 and 12 cover every real font).
    pub fn parse(data: &[u8]) -> Option<Cmap> {
        let count = u16_at(data, 2)? as usize;
        // Best subtable: full Unicode (format 12) beats BMP-only (format 4).
        let mut best: Option<(u8, usize)> = None;
        for i in 0..count {
            let rec = 4 + i * 8;
            let platform = u16_at(data, rec)?;
            let encoding = u16_at(data, rec + 2)?;
            let offset = u32_at(data, rec + 4)? as usize;
            let unicode = matches!((platform, encoding), (0, _) | (3, 1) | (3, 10));
            if !unicode {
                continue;
            }
            let score = match u16_at(data, offset) {
                Some(12) => 2,
                Some(4) => 1,
                _ => continue,
            };
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, offset));
            }
        }
        let (score, offset) = best?;
        let sub = data.get(offset..)?;
        if score == 2 {
            Self::format12(sub)
        } else {
            Self::format4(sub)
        }
    }

    fn format12(sub: &[u8]) -> Option<Cmap> {
        let groups = u32_at(sub, 12)? as usize;
        let mut ranges = Vec::with_capacity(groups.min(1 << 16));
        for g in 0..groups {
            let at = 16 + g * 12;
            let start = u32_at(sub, at)?;
            let end = u32_at(sub, at + 4)?;
            let glyph = u32_at(sub, at + 8)?;
            if end >= start && end <= 0x10FFFF {
                ranges.push(Range {
                    start,
                    end,
                    map: Map::Sequential(glyph),
                });
            }
        }
        Some(Self::finish(ranges, Vec::new()))
    }

    fn format4(sub: &[u8]) -> Option<Cmap> {
        let segs = u16_at(sub, 6)? as usize / 2;
        let ends = 14;
        let starts = ends + segs * 2 + 2; // + reservedPad
        let deltas = starts + segs * 2;
        let offsets = deltas + segs * 2;
        let mut ranges = Vec::with_capacity(segs);
        let mut table = Vec::new();
        for i in 0..segs {
            let end = u16_at(sub, ends + i * 2)? as u32;
            let start = u16_at(sub, starts + i * 2)? as u32;
            let delta = u16_at(sub, deltas + i * 2)? as u32;
            let range_offset = u16_at(sub, offsets + i * 2)? as usize;
            if start > end || start == 0xFFFF {
                continue;
            }
            if range_offset == 0 {
                // glyph = (c + delta) mod 65536: store as glyph of `start`.
                // Wrapping inside a segment is legal but no real font does it,
                // so a segment that wraps is split where it wraps.
                let first = (start + delta) & 0xFFFF;
                let wrap_at = start + (0x10000 - first);
                if wrap_at <= end {
                    ranges.push(Range {
                        start,
                        end: wrap_at - 1,
                        map: Map::Sequential(first),
                    });
                    ranges.push(Range {
                        start: wrap_at,
                        end,
                        map: Map::Sequential(0),
                    });
                } else {
                    ranges.push(Range {
                        start,
                        end,
                        map: Map::Sequential(first),
                    });
                }
            } else {
                // The glyphs are listed in glyphIdArray; the offset is
                // relative to where it is stored.
                let base = table.len() as u32;
                let at = offsets + i * 2 + range_offset;
                for c in 0..=(end - start) as usize {
                    let g = u16_at(sub, at + c * 2).unwrap_or(0);
                    table.push(if g == 0 {
                        0
                    } else {
                        ((g as u32 + delta) & 0xFFFF) as u16
                    });
                }
                ranges.push(Range {
                    start,
                    end,
                    map: Map::Table(base),
                });
            }
        }
        Some(Self::finish(ranges, table))
    }

    fn finish(mut ranges: Vec<Range>, table: Vec<u16>) -> Cmap {
        ranges.sort_by_key(|r| r.start);
        // Drop overlaps (broken fonts): the first range wins.
        ranges.dedup_by(|next, prev| next.start <= prev.end);
        Cmap { ranges, table }
    }

    /// The glyph number for `c`, or `None` if the font doesn't have it.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let c = c as u32;
        let i = self.ranges.partition_point(|r| r.end < c);
        let r = self.ranges.get(i).filter(|r| r.start <= c)?;
        let g = match r.map {
            Map::Sequential(first) => first + (c - r.start),
            Map::Table(base) => *self.table.get((base + c - r.start) as usize)? as u32,
        };
        // Glyph 0 is the "missing" box; glyph numbers are 16-bit.
        (g != 0 && g <= 0xFFFF).then_some(g as u16)
    }

    pub fn has(&self, c: char) -> bool {
        self.glyph(c).is_some()
    }
}

/// The symbols font mittens embeds (see assets/fonts/LICENSE.md).
pub const SYMBOLS_FONT: &[u8] = include_bytes!("../assets/fonts/SymbolsNerdFont-Regular.ttf");
/// Its family name, for CreateFont.
pub const SYMBOLS_FAMILY: &str = "Symbols Nerd Font";

/// Finds a table in a whole font file (tests and the embedded font).
pub fn find_table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let count = u16_at(font, 4)? as usize;
    for i in 0..count {
        let rec = 12 + i * 16;
        if font.get(rec..rec + 4)? == tag {
            let offset = u32_at(font, rec + 8)? as usize;
            let len = u32_at(font, rec + 12)? as usize;
            return font.get(offset..offset + len);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn symbols() -> Cmap {
        Cmap::parse(find_table(SYMBOLS_FONT, b"cmap").unwrap()).unwrap()
    }

    #[test]
    fn reads_the_embedded_font() {
        let cmap = symbols();
        // Glyph numbers checked against fontTools.
        assert_eq!(cmap.glyph('\u{f15b}'), Some(1544)); // nf-fa-file
        assert_eq!(cmap.glyph('\u{e0b0}'), Some(32)); // powerline arrow
        assert_eq!(cmap.glyph('\u{e5fa}'), Some(464)); // nf-seti-npm folder
        assert_eq!(cmap.glyph('\u{2665}'), Some(8)); // heart
        assert_eq!(cmap.glyph('\u{23fb}'), Some(3)); // power symbol
        // Plane 15: Material Design icons need the format 12 subtable.
        assert_eq!(cmap.glyph('\u{f0001}'), Some(2265));
        assert_eq!(cmap.glyph('\u{f1af0}'), Some(9160));
        // Letters aren't in a symbols font.
        assert!(!cmap.has('A'));
        assert!(!cmap.has(' '));
        assert!(!cmap.has('\u{f1af1}'));
    }

    /// A format 4 subtable with one listed segment, one delta segment and
    /// the 0xFFFF terminator.
    fn format4_table() -> Vec<u8> {
        let mut sub: Vec<u8> = Vec::new();
        let push = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_be_bytes());
        let segs = 3u16;
        for x in [4, 0, 0, segs * 2, 0, 0, 0] {
            push(&mut sub, x); // format, length, language, segCountX2, search fields
        }
        for x in [0x42, 0x2502, 0xFFFF] {
            push(&mut sub, x); // endCode
        }
        push(&mut sub, 0); // reservedPad
        for x in [0x41, 0x2500, 0xFFFF] {
            push(&mut sub, x); // startCode
        }
        for x in [0, (10u16).wrapping_sub(0x2500), 1] {
            push(&mut sub, x); // idDelta
        }
        // idRangeOffset: segment 0 points just past the array (3 entries left).
        for x in [6, 0, 0] {
            push(&mut sub, x);
        }
        for x in [7, 0] {
            push(&mut sub, x); // glyphIdArray: 'A' -> 7, 'B' -> missing
        }
        let len = sub.len() as u16;
        sub[2..4].copy_from_slice(&len.to_be_bytes());

        let mut table = Vec::new();
        for x in [0u16, 1, 3, 1] {
            push(&mut table, x); // version, count, platform 3, encoding 1
        }
        table.extend_from_slice(&12u32.to_be_bytes());
        table.extend(sub);
        table
    }

    #[test]
    fn reads_format_4() {
        let cmap = Cmap::parse(&format4_table()).unwrap();
        assert_eq!(cmap.glyph('A'), Some(7));
        assert_eq!(cmap.glyph('B'), None);
        assert_eq!(cmap.glyph('\u{2500}'), Some(10));
        assert_eq!(cmap.glyph('\u{2502}'), Some(12));
        assert_eq!(cmap.glyph('\u{2503}'), None);
        assert_eq!(cmap.glyph('@'), None);
    }

    #[test]
    fn rejects_garbage() {
        assert!(Cmap::parse(&[]).is_none());
        assert!(Cmap::parse(&[0, 0, 0, 5, 1, 2]).is_none());
        let mut t = format4_table();
        t.truncate(30);
        // A cut-off table must not panic.
        let _ = Cmap::parse(&t);
    }
}
