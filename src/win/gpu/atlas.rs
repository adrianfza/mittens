//! The glyph atlas: characters drawn once, kept in one texture.

use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Glyph {
    pub(super) x: i16,
    pub(super) w: u16,
    pub(super) u: u16,
    pub(super) v: u16,
}

pub(super) const NO_INK: Glyph = Glyph {
    x: 0,
    w: 0,
    u: 0,
    v: 0,
};

#[derive(Default)]
pub(super) struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n.wrapping_mul(0x9e3779b97f4a7c15);
    }
}

pub(super) struct Atlas {
    pub(super) texture: ID3D11Texture2D,
    pub(super) srv: ID3D11ShaderResourceView,
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) chars: HashMap<u64, Glyph, BuildHasherDefault<KeyHasher>>,
    pub(super) clusters: HashMap<(String, u8), Glyph>,
    pub(super) generation: u32,
    pub(super) raster: Rasterizer,
    pub(super) cell_h: u32,
    pub(super) full: bool,
}

impl Atlas {
    pub(super) fn new(device: &ID3D11Device, fonts: &Fonts) -> Result<Atlas, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ATLAS,
            Height: ATLAS,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        unsafe {
            let mut texture = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .map_err(err("glyph atlas"))?;
            let texture = texture.ok_or("no glyph atlas")?;
            let mut srv = None;
            device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
                .map_err(err("glyph atlas view"))?;
            Ok(Atlas {
                texture,
                srv: srv.ok_or("no glyph atlas view")?,
                x: 0,
                y: 0,
                chars: HashMap::default(),
                clusters: HashMap::new(),
                generation: fonts.generation,
                raster: Rasterizer::new(fonts)?,
                cell_h: fonts.cell_h as u32,
                full: false,
            })
        }
    }

    pub(super) fn clear(&mut self) {
        self.x = 0;
        self.y = 0;
        self.chars.clear();
        self.clusters.clear();
        self.full = false;
    }

    pub(super) fn set_fonts(&mut self, fonts: &Fonts) -> Result<(), String> {
        self.clear();
        self.raster = Rasterizer::new(fonts)?;
        self.cell_h = fonts.cell_h as u32;
        self.generation = fonts.generation;
        Ok(())
    }

    pub(super) fn glyph(
        &mut self,
        ctx: &ID3D11DeviceContext,
        fonts: &Fonts,
        c: char,
        extra: &[char],
        style: usize,
        cells: i32,
    ) -> Glyph {
        if extra.is_empty() {
            let key = c as u64 | (style as u64) << 32 | ((cells == 2) as u64) << 34;
            if let Some(g) = self.chars.get(&key) {
                return *g;
            }
            match self.make(ctx, fonts, c, extra, style, cells) {
                Some(g) => {
                    self.chars.insert(key, g);
                    g
                }
                None => NO_INK,
            }
        } else {
            let mut s = String::with_capacity(8);
            s.push(c);
            s.extend(extra);
            let key = (s, (style as u8) | ((cells == 2) as u8) << 2);
            if let Some(g) = self.clusters.get(&key) {
                return *g;
            }
            match self.make(ctx, fonts, c, extra, style, cells) {
                Some(g) => {
                    self.clusters.insert(key, g);
                    g
                }
                None => NO_INK,
            }
        }
    }

    /// The color glyph of `c` in fallback font number `face`; no ink if it can't be painted.
    pub(super) fn color_glyph(
        &mut self,
        ctx: &ID3D11DeviceContext,
        fonts: &Fonts,
        face: usize,
        c: char,
        cells: i32,
    ) -> Glyph {
        let key = c as u64 | ((cells == 2) as u64) << 34 | 1 << 35;
        if let Some(g) = self.chars.get(&key) {
            return *g;
        }
        let ink = fonts
            .color_layers(face, c)
            .and_then(|layers| self.raster.render_color(fonts, face, &layers, cells));
        let glyph = match ink {
            Some(ink) => {
                let stride = ink.width as u32 * 4;
                let pixels = ink.pixels.as_ptr();
                match self.put(ctx, ink.x, ink.width as u32, pixels, stride) {
                    Some(g) => g,
                    None => return NO_INK,
                }
            }
            None => NO_INK,
        };
        self.chars.insert(key, glyph);
        glyph
    }

    pub(super) fn make(
        &mut self,
        ctx: &ID3D11DeviceContext,
        fonts: &Fonts,
        c: char,
        extra: &[char],
        style: usize,
        cells: i32,
    ) -> Option<Glyph> {
        let Some(ink) = self.raster.render(fonts, c, extra, style, cells) else {
            return Some(NO_INK);
        };
        let pixels = self.raster.pixels(&ink);
        let stride = self.raster.stride();
        self.put(ctx, ink.x, ink.width as u32, pixels, stride)
    }

    /// Copies a `w` x cell height picture whose rows are `stride` bytes apart into the atlas.
    /// `None` if it is full.
    fn put(
        &mut self,
        ctx: &ID3D11DeviceContext,
        x: i32,
        w: u32,
        pixels: *const u32,
        stride: u32,
    ) -> Option<Glyph> {
        if self.x + w > ATLAS {
            self.x = 0;
            self.y += self.cell_h;
        }
        if self.y + self.cell_h > ATLAS {
            self.full = true;
            return None;
        }
        let (u, v) = (self.x, self.y);
        self.x += w;
        let dst = D3D11_BOX {
            left: u,
            top: v,
            front: 0,
            right: u + w,
            bottom: v + self.cell_h,
            back: 1,
        };
        unsafe {
            // SAFETY: the callers pass `w` pixels by `cell_h` rows, `stride` bytes apart.
            ctx.UpdateSubresource(
                &self.texture,
                0,
                Some(&dst),
                pixels as *const c_void,
                stride,
                0,
            );
        }
        Some(Glyph {
            x: x as i16,
            w: w as u16,
            u: u as u16,
            v: v as u16,
        })
    }
}
