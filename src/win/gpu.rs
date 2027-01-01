//! Direct3D 11 renderer.

mod atlas;
mod device;
use self::atlas::*;
pub use self::device::Device;
use self::device::*;

use super::fonts::{Fonts, style_of, wide};
use super::glyph::{Rasterizer, cells_for, emoji_face};
use super::render::{PaneView, Scene, fade};
use crate::padding;
use crate::scroll;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::RenderableContent;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{CursorShape, Rgb};
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::hash::{BuildHasherDefault, Hasher};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows::Win32::Foundation::{E_INVALIDARG, HWND};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface, PCSTR, s};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

const ATLAS: u32 = 2048;

const SHADER: &str = r#"
cbuffer Globals : register(b0) {
    float2 size;   // render target size in pixels
    float2 unused;
};

// One per rectangle, from the instance vertex buffer.
struct Inst {
    float4 rect : RECT;    // x, y, width, height in pixels
    float2 param : PARAM;  // glyph: atlas position; lines: pattern sizes
    uint color : COLOR;    // 0xAABBGGRR
    uint kind : KIND;      // 0 solid, 1 glyph, 2 undercurl, 3 dotted/dashed, 4 color glyph
};

Texture2D<float4> atlas : register(t0);

struct V {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    nointerpolation float4 color : COLOR0;
    nointerpolation float4 rect : RECT0;
    nointerpolation float2 param : PARAM0;
    nointerpolation uint kind : KIND0;
};

V vs_main(uint vid : SV_VertexID, Inst i) {
    float2 corner = float2(vid & 1, vid >> 1);
    float2 px = i.rect.xy + corner * i.rect.zw;
    V o;
    o.pos = float4(px / size * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    o.uv = i.param + corner * i.rect.zw;
    o.color = float4(uint4(i.color, i.color >> 8, i.color >> 16, i.color >> 24) & 0xff) / 255.0;
    o.rect = i.rect;
    o.param = i.param;
    o.kind = i.kind;
    return o;
}

// Dual-source blending: target 0 is the color, target 1 is the per-channel
// coverage (ClearType gives a separate coverage for red, green and blue).
struct P {
    float4 color : SV_Target0;
    float4 cover : SV_Target1;
};

P ps_main(V v) {
    if (v.kind == 4) {
        // A color glyph, already multiplied by its alpha; v.color.a dims it.
        float4 texel = atlas.Load(int3(int2(v.uv), 0)) * v.color.a;
        P c;
        c.color = float4(texel.rgb, 1.0);
        c.cover = float4(texel.aaa, 1.0);
        return c;
    }
    float3 cover = v.color.aaa;
    if (v.kind == 1) {
        cover *= atlas.Load(int3(int2(v.uv), 0)).rgb;
    } else if (v.kind == 2) {
        // Undercurl: one sine wave per `param.y` pixels, `param.x` thick.
        float amp = max(0.0, (v.rect.w - v.param.x) * 0.5);
        float k = 6.2831853 / v.param.y;
        float center = v.rect.y + v.rect.w * 0.5 - amp * sin(v.pos.x * k);
        float slope = amp * k * cos(v.pos.x * k);
        float d = abs(v.pos.y - center) / sqrt(1.0 + slope * slope);
        cover *= saturate(v.param.x * 0.5 + 0.5 - d);
    } else if (v.kind == 3) {
        // Dotted or dashed: on for `param.x` pixels, off for `param.x`.
        cover *= fmod(floor(v.pos.x), 2.0 * v.param.x) < v.param.x ? 1.0 : 0.0;
    }
    P o;
    o.color = float4(v.color.rgb * cover, 1.0);
    o.cover = float4(cover, 1.0);
    return o;
}
"#;

const KIND_SOLID: u32 = 0;
const KIND_GLYPH: u32 = 1;
const KIND_UNDERCURL: u32 = 2;
const KIND_DASHED: u32 = 3;
const KIND_COLOR_GLYPH: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Instance {
    rect: [f32; 4],
    param: [f32; 2],
    color: u32,
    kind: u32,
}

fn input_layout() -> [D3D11_INPUT_ELEMENT_DESC; 4] {
    let field = |name: PCSTR, format, offset| D3D11_INPUT_ELEMENT_DESC {
        SemanticName: name,
        SemanticIndex: 0,
        Format: format,
        InputSlot: 0,
        AlignedByteOffset: offset,
        InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
        InstanceDataStepRate: 1,
    };
    [
        field(s!("RECT"), DXGI_FORMAT_R32G32B32A32_FLOAT, 0),
        field(s!("PARAM"), DXGI_FORMAT_R32G32_FLOAT, 16),
        field(s!("COLOR"), DXGI_FORMAT_R32_UINT, 24),
        field(s!("KIND"), DXGI_FORMAT_R32_UINT, 28),
    ]
}

fn rgba(c: Rgb) -> u32 {
    c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16 | 0xff << 24
}

/// The color of a color glyph's instance: only its alpha counts, fading it like dimmed text.
fn dimmed(dim: f32) -> u32 {
    (((1.0 - dim.clamp(0.0, 1.0)) * 255.0).round() as u32) << 24 | 0x00ff_ffff
}

fn solid(x: i32, y: i32, w: i32, h: i32, c: Rgb) -> Instance {
    Instance {
        rect: [x as f32, y as f32, w as f32, h as f32],
        param: [0.0; 2],
        color: rgba(c),
        kind: KIND_SOLID,
    }
}

/// Cuts what was drawn from instance `first` on to the rows of pixels between `top` and `bottom`.
fn clip_from(list: &mut Vec<Instance>, first: usize, (top, bottom): (f32, f32)) {
    let mut kept = first;
    for i in first..list.len() {
        let mut instance = list[i];
        let Some((rect, skipped)) = scroll::clip_rows(instance.rect, top, bottom) else {
            continue;
        };
        // A cut wave would change its shape, so one that does not fit is left out.
        if instance.kind == KIND_UNDERCURL && rect != instance.rect {
            continue;
        }
        if matches!(instance.kind, KIND_GLYPH | KIND_COLOR_GLYPH) {
            instance.param[1] += skipped;
        }
        instance.rect = rect;
        list[kept] = instance;
        kept += 1;
    }
    list.truncate(kept);
}

pub struct Gpu {
    dev: Device,
    swapchain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    size: (u32, u32),
    globals: ID3D11Buffer,
    instances: Option<ID3D11Buffer>,
    capacity: usize,
    atlas: Atlas,
    under: Vec<Instance>,
    glyphs: Vec<Instance>,
    over: Vec<Instance>,
    all: Vec<Instance>,
}

impl Gpu {
    pub fn new(
        dev: Device,
        hwnd: *mut c_void,
        fonts: &Fonts,
        layered: bool,
    ) -> Result<Gpu, String> {
        unsafe {
            let dxgi: IDXGIDevice1 = dev.device.cast().map_err(err("DXGI device"))?;
            // Never queue more than one frame: lowest latency.
            let _ = dxgi.SetMaximumFrameLatency(1);
            let adapter = dxgi.GetAdapter().map_err(err("graphics adapter"))?;
            let factory: IDXGIFactory2 = adapter.GetParent().map_err(err("DXGI factory"))?;
            // A see-through (layered) window only shows what reaches its redirection surface,
            // which the flip model bypasses.
            let (effect, scaling, buffers) = if layered {
                (DXGI_SWAP_EFFECT_DISCARD, DXGI_SCALING_STRETCH, 1)
            } else {
                (DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_SCALING_NONE, 2)
            };
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 0,
                Height: 0,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: buffers,
                Scaling: scaling,
                SwapEffect: effect,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            let hwnd = HWND(hwnd);
            let swapchain = factory
                .CreateSwapChainForHwnd(&dev.device, hwnd, &desc, None, None)
                .map_err(err("swap chain"))?;
            let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            let actual = swapchain.GetDesc1().map_err(err("swap chain size"))?;

            let bd = D3D11_BUFFER_DESC {
                ByteWidth: 16,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let mut globals = None;
            dev.device
                .CreateBuffer(&bd, None, Some(&mut globals))
                .map_err(err("constant buffer"))?;

            let atlas = Atlas::new(&dev.device, fonts)?;
            Ok(Gpu {
                dev,
                swapchain,
                rtv: None,
                size: (actual.Width, actual.Height),
                globals: globals.ok_or("no constant buffer")?,
                instances: None,
                capacity: 0,
                atlas,
                under: Vec::with_capacity(4096),
                glyphs: Vec::with_capacity(8192),
                over: Vec::with_capacity(256),
                all: Vec::with_capacity(16384),
            })
        }
    }

    fn fit(&mut self, w: u32, h: u32) -> Result<(), String> {
        if self.rtv.is_some() && self.size == (w, h) {
            return Ok(());
        }
        unsafe {
            let ctx = &self.dev.ctx;
            ctx.OMSetRenderTargets(None, None::<&ID3D11DepthStencilView>);
            self.rtv = None;
            ctx.ClearState();
            ctx.Flush();
            if self.size != (w, h) {
                self.swapchain
                    .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
                    .map_err(err("resize"))?;
                self.size = (w, h);
            }
            let back: ID3D11Texture2D = self.swapchain.GetBuffer(0).map_err(err("back buffer"))?;
            let mut rtv = None;
            self.dev
                .device
                .CreateRenderTargetView(&back, None, Some(&mut rtv))
                .map_err(err("render target"))?;
            self.rtv = rtv;
            let globals = [w as f32, h as f32, 0.0, 0.0];
            ctx.UpdateSubresource(
                &self.globals,
                0,
                None,
                globals.as_ptr() as *const c_void,
                0,
                0,
            );
        }
        Ok(())
    }

    fn upload(&mut self) -> Result<(), String> {
        let n = self.all.len().max(1);
        if self.instances.is_none() || n > self.capacity {
            let capacity = n.next_power_of_two().max(4096);
            let bd = D3D11_BUFFER_DESC {
                ByteWidth: (capacity * std::mem::size_of::<Instance>()) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            unsafe {
                let mut buf = None;
                self.dev
                    .device
                    .CreateBuffer(&bd, None, Some(&mut buf))
                    .map_err(err("instance buffer"))?;
                self.instances = Some(buf.ok_or("no instance buffer")?);
            }
            self.capacity = capacity;
        }
        let buf = self.instances.as_ref().unwrap();
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.dev
                .ctx
                .Map(buf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .map_err(err("map"))?;
            std::ptr::copy_nonoverlapping(
                self.all.as_ptr(),
                mapped.pData as *mut Instance,
                self.all.len(),
            );
            self.dev.ctx.Unmap(buf, 0);
        }
        Ok(())
    }

    fn build(&mut self, fonts: &Fonts, scene: &Scene) {
        self.under.clear();
        self.glyphs.clear();
        self.over.clear();
        for view in &scene.panes {
            self.build_pane(fonts, view, scene.bg);
        }
        if let Some(trail) = &scene.trail {
            for &[x, y, w, h] in &trail.rects {
                self.under.push(solid(x, y, w, h, trail.color));
            }
        }
        self.all.clear();
        self.all.extend_from_slice(&self.under);
        self.all.extend_from_slice(&self.glyphs);
        self.all.extend_from_slice(&self.over);
        self.all.extend(
            scene
                .fills
                .iter()
                .map(|f| solid(f.rect[0], f.rect[1], f.rect[2], f.rect[3], f.color)),
        );
        if !scene.overlays.is_empty() {
            self.under.clear();
            self.glyphs.clear();
            self.over.clear();
            for view in &scene.overlays {
                self.build_pane(fonts, view, scene.bg);
            }
            self.all.extend_from_slice(&self.under);
            self.all.extend_from_slice(&self.glyphs);
            self.all.extend_from_slice(&self.over);
        }
        self.all.extend(
            scene
                .top
                .iter()
                .map(|f| solid(f.rect[0], f.rect[1], f.rect[2], f.rect[3], f.color)),
        );
    }

    fn build_pane(&mut self, fonts: &Fonts, view: &PaneView, window_bg: Rgb) {
        let theme = view.theme;
        let term = view.term;
        let focused = view.focused;
        let RenderableContent {
            display_iter,
            cursor,
            display_offset,
            colors,
            selection,
            ..
        } = term.renderable_content();
        let default_bg = theme.background(colors);
        let (cw, ch) = (fonts.cell_w, fonts.cell_h);
        let (ox, oy) = view.origin;
        let cut = view.cut;
        let (cols, rows) = (
            term.grid().columns() as i32,
            term.grid().screen_lines() as i32,
        );
        if default_bg != window_bg {
            let [x, y, w, h] = view.bounds.unwrap_or([ox, oy, cols * cw, rows * ch]);
            self.under.push(solid(x, y, w, h, default_bg));
        }
        if let Some(bounds) = view.bounds {
            let edges = padding::edges(view.margin.unwrap_or(term), theme, cut);
            for f in padding::strips(bounds, view.origin, (cw, ch), &edges, default_bg) {
                self.under
                    .push(solid(f.rect[0], f.rect[1], f.rect[2], f.rect[3], f.color));
            }
        }
        let first_cell = self.under.len();
        let first = (first_cell, self.glyphs.len(), self.over.len());
        let pane = (oy as f32, (oy + rows * ch) as f32);
        let oy = oy - cut;
        let thick = fonts.line_thickness();
        let underline_y = fonts.ascent + 1;

        let cursor_row = cursor.point.line.0 + display_offset as i32;
        let cursor_col = cursor.point.column.0 as i32;
        let block_cursor = focused && cursor.shape == CursorShape::Block;

        for indexed in display_iter.chain(scroll::line_below(term, cut)) {
            let cell = indexed.cell;
            let flags = cell.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let row = indexed.point.line.0 + display_offset as i32;
            let col = indexed.point.column.0 as i32;
            let width = if flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            let (x, y, w) = (ox + col * cw, oy + row * ch, width * cw);
            let selected =
                selection.is_some_and(|s| s.contains_cell(&indexed, cursor.point, cursor.shape));
            let shown = if selected {
                flags ^ Flags::INVERSE
            } else {
                flags
            };
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, shown, colors);
            let (fg, bg) = view.marked(indexed.point, fg, bg);
            let fg = fade(fg, bg, view.dim);

            if bg != default_bg {
                let color = rgba(bg);
                let may_merge = self.under.len() > first_cell;
                match self.under.last_mut() {
                    Some(last)
                        if may_merge
                            && last.color == color
                            && last.rect[1] == y as f32
                            && last.rect[0] + last.rect[2] == x as f32 =>
                    {
                        last.rect[2] += w as f32;
                    }
                    _ => self.under.push(solid(x, y, w, ch, bg)),
                }
            }

            let extra = cell.zerowidth().unwrap_or(&[]);
            if (cell.c != ' ' && cell.c != '\0') || !extra.is_empty() {
                let c = if cell.c == '\0' { ' ' } else { cell.c };
                let emoji = emoji_face(fonts, c, width, extra);
                let cells = cells_for(term, indexed.point, c, width, emoji.is_some());
                let colored = emoji.map(|face| {
                    let ctx = &self.dev.ctx;
                    self.atlas.color_glyph(ctx, fonts, face, c, cells)
                });
                let (g, kind) = match colored {
                    Some(g) if g.w > 0 => (g, KIND_COLOR_GLYPH),
                    _ => {
                        let ctx = &self.dev.ctx;
                        let style = style_of(flags);
                        let g = self.atlas.glyph(ctx, fonts, c, extra, style, cells);
                        (g, KIND_GLYPH)
                    }
                };
                if g.w > 0 {
                    let color = if kind == KIND_COLOR_GLYPH {
                        dimmed(view.dim)
                    } else if block_cursor && row == cursor_row && col == cursor_col {
                        rgba(default_bg)
                    } else {
                        rgba(fg)
                    };
                    self.glyphs.push(Instance {
                        rect: [(x + g.x as i32) as f32, y as f32, g.w as f32, ch as f32],
                        param: [g.u as f32, g.v as f32],
                        color,
                        kind,
                    });
                }
            }

            if flags.intersects(Flags::ALL_UNDERLINES) {
                let color = cell
                    .underline_color()
                    .map(|c| fade(theme.resolve(c, colors), bg, view.dim))
                    .unwrap_or(fg);
                let uy = y + underline_y.min(ch - thick);
                if flags.contains(Flags::DOUBLE_UNDERLINE) {
                    let second = (uy + 2 * thick).min(y + ch - thick);
                    let first = second - 2 * thick;
                    self.over.push(solid(x, first, w, thick, color));
                    self.over.push(solid(x, second, w, thick, color));
                } else if flags.contains(Flags::UNDERCURL) {
                    let wave_h = (ch / 5).max(3 * thick);
                    let top = (uy + thick / 2 - wave_h / 2).min(y + ch - wave_h);
                    self.over.push(Instance {
                        rect: [x as f32, top as f32, w as f32, wave_h as f32],
                        param: [thick as f32, cw as f32 * 1.5],
                        color: rgba(color),
                        kind: KIND_UNDERCURL,
                    });
                } else if flags.intersects(Flags::DOTTED_UNDERLINE | Flags::DASHED_UNDERLINE) {
                    let on = if flags.contains(Flags::DOTTED_UNDERLINE) {
                        thick.max(2)
                    } else {
                        (cw / 2).max(3)
                    };
                    self.over.push(Instance {
                        rect: [x as f32, uy as f32, w as f32, thick as f32],
                        param: [on as f32, 0.0],
                        color: rgba(color),
                        kind: KIND_DASHED,
                    });
                } else {
                    self.over.push(solid(x, uy, w, thick, color));
                }
            }
            if flags.contains(Flags::STRIKEOUT) {
                self.over
                    .push(solid(x, y + fonts.ascent * 5 / 8, w, thick, fg));
            }
        }

        let shown = rows + i32::from(cut > 0);
        if cursor.shape != CursorShape::Hidden && (0..shown).contains(&cursor_row) {
            let cell = &term.grid()[cursor.point];
            let width = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            let (x, y, w) = (ox + cursor_col * cw, oy + cursor_row * ch, width * cw);
            let color = theme.cursor_color(colors);
            let bar = fonts.beam();
            let shape = if focused {
                cursor.shape
            } else {
                CursorShape::HollowBlock
            };
            match shape {
                CursorShape::Block => self.under.push(solid(x, y, w, ch, color)),
                CursorShape::Beam => self.over.push(solid(x, y, bar, ch, color)),
                CursorShape::Underline => self.over.push(solid(x, y + ch - bar, w, bar, color)),
                CursorShape::HollowBlock | CursorShape::Hidden => {
                    let t = fonts.scale(1.0).max(1);
                    self.over.push(solid(x, y, w, t, color));
                    self.over.push(solid(x, y + ch - t, w, t, color));
                    self.over.push(solid(x, y, t, ch, color));
                    self.over.push(solid(x + w - t, y, t, ch, color));
                }
            }
        }

        if cut > 0 {
            clip_from(&mut self.under, first.0, pane);
            clip_from(&mut self.glyphs, first.1, pane);
            clip_from(&mut self.over, first.2, pane);
        }
    }

    /// Draw a frame.
    pub fn draw(&mut self, fonts: &Fonts, w: i32, h: i32, scene: &Scene) -> Result<(), String> {
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        self.fit(w as u32, h as u32)?;
        if self.atlas.generation != fonts.generation {
            self.atlas.set_fonts(fonts)?;
        }
        let bg = scene.bg;
        self.build(fonts, scene);
        if self.atlas.full {
            self.atlas.clear();
            self.build(fonts, scene);
        }
        self.upload()?;

        let ctx = &self.dev.ctx;
        let Some(rtv) = &self.rtv else {
            return Err("no render target".into());
        };
        let instances = self.instances.clone();
        let stride = std::mem::size_of::<Instance>() as u32;
        unsafe {
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None::<&ID3D11DepthStencilView>);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.size.0 as f32,
                Height: self.size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            let clear = [
                bg.r as f32 / 255.0,
                bg.g as f32 / 255.0,
                bg.b as f32 / 255.0,
                1.0,
            ];
            ctx.ClearRenderTargetView(rtv, &clear);
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.IASetInputLayout(&self.dev.layout);
            ctx.IASetVertexBuffers(0, 1, Some(&instances), Some(&stride), Some(&0));
            ctx.VSSetShader(&self.dev.vs, None);
            ctx.PSSetShader(&self.dev.ps, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.globals.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(self.atlas.srv.clone())]));
            ctx.RSSetState(&self.dev.raster);
            ctx.OMSetBlendState(&self.dev.blend, None, 0xffff_ffff);
            if !self.all.is_empty() {
                ctx.DrawInstanced(4, self.all.len() as u32, 0, 0);
            }
            let hr = self.swapchain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(format!(
                    "present: {}",
                    windows::core::Error::from_hresult(hr)
                ));
            }
        }
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.rtv = None;
        unsafe {
            self.dev.ctx.ClearState();
            self.dev.ctx.Flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_layout_matches_shader() {
        assert_eq!(std::mem::size_of::<Instance>(), 32);
    }

    #[test]
    fn cut_glyphs_keep_their_place_in_the_atlas() {
        let glyph = |y: f32, kind| Instance {
            rect: [0.0, y, 8.0, 16.0],
            param: [4.0, 32.0],
            color: 0,
            kind,
        };
        let mut list = vec![
            glyph(-20.0, KIND_SOLID),
            glyph(-6.0, KIND_GLYPH),
            glyph(-6.0, KIND_UNDERCURL),
            glyph(40.0, KIND_GLYPH),
        ];
        clip_from(&mut list, 0, (0.0, 48.0));
        let cut: Vec<_> = list
            .iter()
            .map(|i| (i.rect[1], i.rect[3], i.param[1]))
            .collect();
        assert_eq!(cut, [(0.0, 10.0, 38.0), (40.0, 8.0, 32.0)]);
    }

    #[test]
    fn colors_are_rgba() {
        assert_eq!(rgba(Rgb { r: 1, g: 2, b: 3 }), 0xff03_0201);
    }
}
