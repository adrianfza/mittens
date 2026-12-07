//! Direct3D 11 renderer.
//!
//! The whole screen is drawn in one draw call. Every background run, glyph,
//! underline and the cursor is an *instance* (a rectangle) in one buffer, and
//! the GPU draws them all at once. Glyphs are rasterized once with GDI
//! (ClearType, the same fonts the GDI renderer uses) into a texture atlas and
//! then reused, so a frame costs almost nothing on the CPU.
//!
//! Startup: d3d11.dll and the shader compiler are loaded on demand from a
//! background thread (see `Device::create`), and compiled shaders are cached
//! in %LOCALAPPDATA%\mittens. The window opens with the GDI renderer in the
//! meantime and this one takes over when it's ready (see `app.rs`).

use super::fonts::{Fonts, style_of, wide};
use crate::theme::Theme;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{RenderableContent, Term};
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

/// Glyph atlas size in pixels (square). Holds thousands of glyphs at any font size.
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
    uint kind : KIND;      // 0 solid, 1 glyph, 2 undercurl, 3 dotted/dashed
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

/// One rectangle for the GPU. Must match `Inst` in the shader and `input_layout`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Instance {
    rect: [f32; 4],
    param: [f32; 2],
    color: u32,
    kind: u32,
}

/// How `Instance` fields map to the shader's `Inst` inputs.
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

fn solid(x: i32, y: i32, w: i32, h: i32, c: Rgb) -> Instance {
    Instance {
        rect: [x as f32, y as f32, w as f32, h as f32],
        param: [0.0; 2],
        color: rgba(c),
        kind: KIND_SOLID,
    }
}

fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}: {e}")
}

// ---------------------------------------------------------------------------
// Device: everything that doesn't need the window. Created on a helper thread.

pub struct Device {
    /// The graphics card's name, for `--bench`.
    pub adapter: String,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
}

// SAFETY: the device is created on a helper thread and then moved to the UI
// thread, which is the only thread that uses it from then on (the helper
// thread has exited by the time the UI thread gets it, via `join`).
unsafe impl Send for Device {}

type ProcAddr = unsafe extern "system" fn() -> isize;

/// Look up a function in a DLL from System32, loading it if needed.
fn system_proc(dll: &str, name: &CStr) -> Option<ProcAddr> {
    let w = wide(dll);
    unsafe {
        let module = LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name.as_ptr() as *const u8)
    }
}

type CreateDeviceFn = unsafe extern "system" fn(
    adapter: *mut c_void,
    driver_type: i32,
    software: *mut c_void,
    flags: u32,
    levels: *const D3D_FEATURE_LEVEL,
    num_levels: u32,
    sdk_version: u32,
    device: *mut *mut c_void,
    level: *mut D3D_FEATURE_LEVEL,
    context: *mut *mut c_void,
) -> HRESULT;

type CompileFn = unsafe extern "system" fn(
    src: *const c_void,
    len: usize,
    name: *const u8,
    defines: *const c_void,
    include: *mut c_void,
    entry: *const u8,
    target: *const u8,
    flags1: u32,
    flags2: u32,
    code: *mut *mut c_void,
    errors: *mut *mut c_void,
) -> HRESULT;

type CreateFactoryFn = unsafe extern "system" fn(
    riid: *const windows::core::GUID,
    factory: *mut *mut c_void,
) -> HRESULT;

/// Which graphics card to draw with, and its name.
///
/// On laptops with two GPUs, Direct3D's default can be the gaming GPU, which
/// is usually powered off and can take up to a second to wake up. Instead:
/// 1. the GPU the window's monitor is plugged into, so finished frames never
///    have to be copied from one GPU to the other, or else
/// 2. the most power-efficient GPU (the integrated one, which is always on).
///
/// `None` lets Direct3D choose.
fn pick_adapter(hwnd: isize) -> Option<(IDXGIAdapter1, String)> {
    let create = system_proc("dxgi.dll", c"CreateDXGIFactory1")?;
    // SAFETY: CreateDXGIFactory1 has exactly this signature.
    let create: CreateFactoryFn = unsafe { std::mem::transmute(create) };
    // SAFETY: on success the factory pointer is an owned reference.
    let factory = unsafe {
        let mut raw = null_mut();
        create(&IDXGIFactory1::IID, &mut raw).ok().ok()?;
        IDXGIFactory1::from_raw(raw)
    };
    let monitor = unsafe { gdi::MonitorFromWindow(hwnd as _, gdi::MONITOR_DEFAULTTONEAREST) };
    let hardware = |a: &IDXGIAdapter1| unsafe {
        a.GetDesc1()
            .is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
    };
    let shows_window = |a: &IDXGIAdapter1| {
        (0u32..)
            .map_while(|i| unsafe { a.EnumOutputs(i).ok() })
            .any(|o| unsafe { o.GetDesc() }.is_ok_and(|d| d.Monitor.0 == monitor))
    };
    let chosen = (0u32..)
        .map_while(|i| unsafe { factory.EnumAdapters1(i).ok() })
        .find(|a| hardware(a) && shows_window(a))
        .or_else(|| {
            let factory: IDXGIFactory6 = factory.cast().ok()?; // Windows 10 1803+
            (0u32..)
                .map_while(|i| unsafe {
                    factory
                        .EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                            i,
                            DXGI_GPU_PREFERENCE_MINIMUM_POWER,
                        )
                        .ok()
                })
                .find(hardware)
        })?;
    let name = unsafe { chosen.GetDesc1() }
        .map(|d| {
            let len = d.Description.iter().position(|&c| c == 0).unwrap_or(128);
            String::from_utf16_lossy(&d.Description[..len])
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    Some((chosen, name))
}

impl Device {
    /// Creates the D3D11 device, shaders and pipeline states for drawing into
    /// `hwnd`. Slow-ish (tens of ms on some laptops), so `app` runs it on a
    /// helper thread.
    pub fn create(hwnd: isize) -> Result<Device, String> {
        let (device, ctx, adapter) = create_device(hwnd)?;
        let (vs, ps, layout) = match make_shaders(&device, true) {
            Ok(s) => s,
            // A broken cache file: compile again and overwrite it.
            Err(_) => make_shaders(&device, false)?,
        };
        unsafe {
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC1_COLOR,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC1_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device
                .CreateBlendState(&bd, Some(&mut blend))
                .map_err(err("blend state"))?;

            let rd = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut raster = None;
            device
                .CreateRasterizerState(&rd, Some(&mut raster))
                .map_err(err("rasterizer state"))?;

            Ok(Device {
                adapter,
                device,
                ctx,
                vs,
                ps,
                layout,
                blend: blend.ok_or("no blend state")?,
                raster: raster.ok_or("no rasterizer state")?,
            })
        }
    }
}

fn create_device(hwnd: isize) -> Result<(ID3D11Device, ID3D11DeviceContext, String), String> {
    let f = system_proc("d3d11.dll", c"D3D11CreateDevice").ok_or("d3d11.dll was not found")?;
    // SAFETY: D3D11CreateDevice has exactly this signature.
    let f: CreateDeviceFn = unsafe { std::mem::transmute(f) };
    // Shader model 4 is all we need, so Direct3D 10-class GPUs work too.
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    // No SINGLETHREADED flag: the device is created on a helper thread and then
    // used on the UI thread, and the flag's rules don't allow that.
    let flags = 0;
    let try_create = |adapter: Option<&IDXGIAdapter1>| {
        let mut device = null_mut();
        let mut ctx = null_mut();
        let mut call = |levels: &[D3D_FEATURE_LEVEL]| unsafe {
            f(
                adapter.map_or(null_mut(), |a| a.as_raw()),
                // With an explicit adapter the driver type must be UNKNOWN.
                if adapter.is_some() {
                    D3D_DRIVER_TYPE_UNKNOWN.0
                } else {
                    D3D_DRIVER_TYPE_HARDWARE.0
                },
                null_mut(),
                flags,
                levels.as_ptr(),
                levels.len() as u32,
                D3D11_SDK_VERSION,
                &mut device,
                null_mut(),
                &mut ctx,
            )
        };
        let mut hr = call(&levels);
        if hr == E_INVALIDARG {
            hr = call(&levels[1..]); // older runtimes don't know 11_1
        }
        if hr.is_err() || device.is_null() || ctx.is_null() {
            return Err(hr);
        }
        // SAFETY: both pointers are owned references returned by D3D11CreateDevice.
        unsafe {
            Ok((
                ID3D11Device::from_raw(device),
                ID3D11DeviceContext::from_raw(ctx),
            ))
        }
    };
    if let Some((adapter, name)) = pick_adapter(hwnd)
        && let Ok((device, ctx)) = try_create(Some(&adapter))
    {
        return Ok((device, ctx, name));
    }
    // Let Direct3D pick (also covers Windows versions without IDXGIFactory6).
    match try_create(None) {
        Ok((device, ctx)) => Ok((device, ctx, String::new())),
        Err(hr) => Err(format!(
            "no Direct3D 10/11 graphics card ({})",
            windows::core::Error::from_hresult(hr)
        )),
    }
}

/// FNV-1a: a stable hash for the shader cache file name.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let key = format!("{SHADER}{VS_TARGET:?}{PS_TARGET:?}");
    let name = format!("shaders-{:016x}.bin", fnv(key.as_bytes()));
    Some(PathBuf::from(base).join("mittens").join(name))
}

const VS_TARGET: &CStr = c"vs_4_0";
const PS_TARGET: &CStr = c"ps_4_0";

type Shaders = (ID3D11VertexShader, ID3D11PixelShader, ID3D11InputLayout);

fn make_shaders(device: &ID3D11Device, use_cache: bool) -> Result<Shaders, String> {
    let path = cache_path();
    let cached = path
        .as_ref()
        .filter(|_| use_cache)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| {
            // File layout: vertex shader length (u32 LE), vertex shader, pixel shader.
            let n = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
            let vs = bytes.get(4..4 + n)?.to_vec();
            let ps = bytes.get(4 + n..)?.to_vec();
            Some((vs, ps))
        });
    let (vs_code, ps_code) = match cached {
        Some(pair) => pair,
        None => {
            let vs = compile(c"vs_main", VS_TARGET)?;
            let ps = compile(c"ps_main", PS_TARGET)?;
            if let Some(p) = &path {
                let mut file = (vs.len() as u32).to_le_bytes().to_vec();
                file.extend_from_slice(&vs);
                file.extend_from_slice(&ps);
                if let Some(dir) = p.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                // Write to a temporary file and rename, so another mittens
                // starting at the same moment never reads a half-written cache.
                let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
                if std::fs::write(&tmp, file).is_ok() && std::fs::rename(&tmp, p).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
            (vs, ps)
        }
    };
    unsafe {
        let (mut vs, mut ps, mut layout) = (None, None, None);
        device
            .CreateVertexShader(&vs_code, None, Some(&mut vs))
            .map_err(err("vertex shader"))?;
        device
            .CreatePixelShader(&ps_code, None, Some(&mut ps))
            .map_err(err("pixel shader"))?;
        device
            .CreateInputLayout(&input_layout(), &vs_code, Some(&mut layout))
            .map_err(err("input layout"))?;
        Ok((
            vs.ok_or("no vertex shader")?,
            ps.ok_or("no pixel shader")?,
            layout.ok_or("no input layout")?,
        ))
    }
}

fn compile(entry: &CStr, target: &CStr) -> Result<Vec<u8>, String> {
    const OPTIMIZATION_LEVEL3: u32 = 1 << 15;
    let f = system_proc("d3dcompiler_47.dll", c"D3DCompile")
        .ok_or("d3dcompiler_47.dll was not found")?;
    // SAFETY: D3DCompile has exactly this signature.
    let f: CompileFn = unsafe { std::mem::transmute(f) };
    let mut code = null_mut();
    let mut errors = null_mut();
    let hr = unsafe {
        f(
            SHADER.as_ptr() as *const c_void,
            SHADER.len(),
            c"mittens.hlsl".as_ptr() as *const u8,
            null(),
            null_mut(),
            entry.as_ptr() as *const u8,
            target.as_ptr() as *const u8,
            OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            &mut errors,
        )
    };
    // SAFETY: non-null out-pointers are owned ID3DBlob references.
    let blob_bytes = |p: *mut c_void| unsafe {
        let blob = ID3DBlob::from_raw(p);
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
            .to_vec()
    };
    let messages = (!errors.is_null()).then(|| blob_bytes(errors));
    if hr.is_err() || code.is_null() {
        let text = messages
            .map(|m| String::from_utf8_lossy(&m).trim().to_string())
            .unwrap_or_default();
        return Err(format!("shader didn't compile: {text}"));
    }
    Ok(blob_bytes(code))
}

// ---------------------------------------------------------------------------
// Glyph atlas.

/// Where a glyph lives in the atlas and where it goes relative to its cell.
#[derive(Clone, Copy, Debug)]
struct Glyph {
    /// Offset from the cell's left edge (negative when it overhangs to the left).
    x: i16,
    /// Width in pixels; 0 means the glyph has no ink (a space).
    w: u16,
    u: u16,
    v: u16,
}

const NO_INK: Glyph = Glyph {
    x: 0,
    w: 0,
    u: 0,
    v: 0,
};

/// Hasher for the glyph keys, which are already well-spread integers.
#[derive(Default)]
struct KeyHasher(u64);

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

/// A GDI bitmap that glyphs are drawn into before they're copied to the atlas.
struct Raster {
    dc: gdi::HDC,
    bitmap: gdi::HBITMAP,
    old: gdi::HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
    /// Room on the left for glyphs that overhang their cell (italics, some icons).
    margin: i32,
}

impl Raster {
    fn new(fonts: &Fonts) -> Result<Raster, String> {
        let margin = fonts.cell_w;
        // Room for a double-width glyph plus overhang on both sides.
        let (w, h) = (fonts.cell_w * 2 + margin * 2, fonts.cell_h);
        unsafe {
            let dc = gdi::CreateCompatibleDC(null_mut());
            let mut info: gdi::BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = gdi::BITMAPINFOHEADER {
                biSize: std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: gdi::BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let bitmap =
                gdi::CreateDIBSection(dc, &info, gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                gdi::DeleteDC(dc);
                return Err("could not create the glyph bitmap".into());
            }
            let old = gdi::SelectObject(dc, bitmap);
            gdi::SetTextColor(dc, 0x00ff_ffff);
            gdi::SetBkMode(dc, gdi::TRANSPARENT as i32);
            Ok(Raster {
                dc,
                bitmap,
                old,
                bits: bits as *mut u32,
                w,
                h,
                margin,
            })
        }
    }

    /// Draw `text` white on black. Returns the columns that got ink, if any.
    fn draw(&mut self, text: &[u16], dx: &[i32], font: gdi::HFONT) -> Option<(i32, i32)> {
        let n = (self.w * self.h) as usize;
        unsafe {
            std::ptr::write_bytes(self.bits, 0, n);
            gdi::SelectObject(self.dc, font);
            gdi::ExtTextOutW(
                self.dc,
                self.margin,
                0,
                0,
                null(),
                text.as_ptr(),
                text.len() as u32,
                dx.as_ptr(),
            );
            // Let go of the font so `Fonts` can delete it later.
            gdi::SelectObject(self.dc, gdi::GetStockObject(gdi::SYSTEM_FONT));
            gdi::GdiFlush();
        }
        // SAFETY: the DIB section is w*h pixels and lives as long as self.
        let px = unsafe { std::slice::from_raw_parts(self.bits, n) };
        let (mut left, mut right) = (i32::MAX, -1);
        for row in px.chunks_exact(self.w as usize) {
            for (x, &p) in row.iter().enumerate() {
                if p & 0x00ff_ffff != 0 {
                    left = left.min(x as i32);
                    right = right.max(x as i32);
                }
            }
        }
        (right >= 0).then_some((left, right + 1))
    }
}

impl Drop for Raster {
    fn drop(&mut self) {
        unsafe {
            gdi::SelectObject(self.dc, self.old);
            gdi::DeleteObject(self.bitmap);
            gdi::DeleteDC(self.dc);
        }
    }
}

struct Atlas {
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    /// Next free spot (shelf packing: rows of cell height).
    x: u32,
    y: u32,
    chars: HashMap<u64, Glyph, BuildHasherDefault<KeyHasher>>,
    /// Characters with combining marks attached.
    clusters: HashMap<(String, u8), Glyph>,
    /// `Fonts::generation` the glyphs were made with.
    generation: u32,
    raster: Raster,
    cell_h: u32,
    /// Ran out of room during this frame.
    full: bool,
    text: Vec<u16>,
    dx: Vec<i32>,
}

impl Atlas {
    fn new(device: &ID3D11Device, fonts: &Fonts) -> Result<Atlas, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: ATLAS,
            Height: ATLAS,
            MipLevels: 1,
            ArraySize: 1,
            // Same byte order as the GDI bitmap, so glyphs are copied as-is.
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
                raster: Raster::new(fonts)?,
                cell_h: fonts.cell_h as u32,
                full: false,
                text: Vec::with_capacity(8),
                dx: Vec::with_capacity(8),
            })
        }
    }

    /// Forget every glyph (the texture is reused).
    fn clear(&mut self) {
        self.x = 0;
        self.y = 0;
        self.chars.clear();
        self.clusters.clear();
        self.full = false;
    }

    /// New fonts (zoom or DPI change): start over with the new cell size.
    fn set_fonts(&mut self, fonts: &Fonts) -> Result<(), String> {
        self.clear();
        self.raster = Raster::new(fonts)?;
        self.cell_h = fonts.cell_h as u32;
        self.generation = fonts.generation;
        Ok(())
    }

    fn glyph(
        &mut self,
        ctx: &ID3D11DeviceContext,
        fonts: &Fonts,
        c: char,
        extra: &[char],
        style: usize,
        width: i32,
    ) -> Glyph {
        if extra.is_empty() {
            let key = c as u64 | (style as u64) << 32 | ((width == 2) as u64) << 34;
            if let Some(g) = self.chars.get(&key) {
                return *g;
            }
            match self.make(ctx, fonts, std::iter::once(c), style, width) {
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
            let key = (s, (style as u8) | ((width == 2) as u8) << 2);
            if let Some(g) = self.clusters.get(&key) {
                return *g;
            }
            let chars = std::iter::once(c).chain(extra.iter().copied());
            match self.make(ctx, fonts, chars, style, width) {
                Some(g) => {
                    self.clusters.insert(key, g);
                    g
                }
                None => NO_INK,
            }
        }
    }

    /// Rasterize and upload a glyph. `None` if the atlas is full.
    fn make(
        &mut self,
        ctx: &ID3D11DeviceContext,
        fonts: &Fonts,
        chars: impl Iterator<Item = char>,
        style: usize,
        width: i32,
    ) -> Option<Glyph> {
        self.text.clear();
        self.dx.clear();
        for (i, c) in chars.enumerate() {
            let mut units = [0u16; 2];
            for (j, u) in c.encode_utf16(&mut units).iter().enumerate() {
                self.text.push(*u);
                // The first character takes the cell's width; combining marks take none.
                self.dx.push(if i == 0 && j == 0 {
                    width * fonts.cell_w
                } else {
                    0
                });
            }
        }
        let Some((left, right)) = self.raster.draw(&self.text, &self.dx, fonts.fonts[style]) else {
            return Some(NO_INK);
        };
        let w = (right - left) as u32;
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
            // SAFETY: the source starts `left` pixels into each row of the DIB
            // and `w` pixels fit within the row.
            ctx.UpdateSubresource(
                &self.texture,
                0,
                Some(&dst),
                self.raster.bits.add(left as usize) as *const c_void,
                self.raster.w as u32 * 4,
                0,
            );
        }
        Some(Glyph {
            x: (left - self.raster.margin) as i16,
            w: w as u16,
            u: u as u16,
            v: v as u16,
        })
    }
}

// ---------------------------------------------------------------------------
// The renderer.

pub struct Gpu {
    dev: Device,
    swapchain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    size: (u32, u32),
    globals: ID3D11Buffer,
    instances: Option<ID3D11Buffer>,
    capacity: usize,
    atlas: Atlas,
    // Per-frame lists, kept to reuse their memory.
    under: Vec<Instance>,
    glyphs: Vec<Instance>,
    over: Vec<Instance>,
    all: Vec<Instance>,
}

impl Gpu {
    pub fn new(dev: Device, hwnd: *mut c_void, fonts: &Fonts) -> Result<Gpu, String> {
        unsafe {
            let dxgi: IDXGIDevice1 = dev.device.cast().map_err(err("DXGI device"))?;
            // Never queue more than one frame: lowest latency.
            let _ = dxgi.SetMaximumFrameLatency(1);
            let adapter = dxgi.GetAdapter().map_err(err("graphics adapter"))?;
            let factory: IDXGIFactory2 = adapter.GetParent().map_err(err("DXGI factory"))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 0, // 0 = the window's current size
                Height: 0,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                // Keep the image pinned to the top-left while resizing instead of stretching it.
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            let hwnd = HWND(hwnd);
            let swapchain = factory
                .CreateSwapChainForHwnd(&dev.device, hwnd, &desc, None, None)
                .map_err(err("swap chain"))?;
            // Alt+Enter is ours (or the shell's), not DXGI's fullscreen toggle.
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

    /// Match the swap chain to the window size and (re)create the render target view.
    fn fit(&mut self, w: u32, h: u32) -> Result<(), String> {
        if self.rtv.is_some() && self.size == (w, h) {
            return Ok(());
        }
        unsafe {
            let ctx = &self.dev.ctx;
            // Nothing may still point at the old buffers when they're resized.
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

    /// Upload `self.all`, growing the buffer if needed.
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

    /// Turn the visible screen into instances (`self.all`). Returns the background color.
    fn build<T: EventListener>(
        &mut self,
        fonts: &Fonts,
        term: &Term<T>,
        theme: &Theme,
        focused: bool,
    ) -> Rgb {
        self.under.clear();
        self.glyphs.clear();
        self.over.clear();
        let RenderableContent {
            display_iter,
            cursor,
            display_offset,
            colors,
            ..
        } = term.renderable_content();
        let default_bg = theme.background(colors);
        let (cw, ch, pad) = (fonts.cell_w, fonts.cell_h, fonts.pad);
        let thick = fonts.line_thickness();
        let underline_y = fonts.ascent + 1;

        let cursor_row = cursor.point.line.0 + display_offset as i32;
        let cursor_col = cursor.point.column.0 as i32;
        let block_cursor = focused && cursor.shape == CursorShape::Block;

        for indexed in display_iter {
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
            let (x, y, w) = (pad + col * cw, pad + row * ch, width * cw);
            let (fg, bg) = theme.cell_colors(cell.fg, cell.bg, flags, colors);

            // Background: extend the previous rectangle when it's the same color.
            if bg != default_bg {
                let color = rgba(bg);
                match self.under.last_mut() {
                    Some(last)
                        if last.color == color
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
                let g = self
                    .atlas
                    .glyph(&self.dev.ctx, fonts, c, extra, style_of(flags), width);
                if g.w > 0 {
                    // Text under a block cursor takes the background color.
                    let color = if block_cursor && row == cursor_row && col == cursor_col {
                        default_bg
                    } else {
                        fg
                    };
                    self.glyphs.push(Instance {
                        rect: [(x + g.x as i32) as f32, y as f32, g.w as f32, ch as f32],
                        param: [g.u as f32, g.v as f32],
                        color: rgba(color),
                        kind: KIND_GLYPH,
                    });
                }
            }

            if flags.intersects(Flags::ALL_UNDERLINES) {
                let color = cell
                    .underline_color()
                    .map(|c| theme.resolve(c, colors))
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

        // The cursor.
        let screen_lines = term.grid().screen_lines() as i32;
        if cursor.shape != CursorShape::Hidden && (0..screen_lines).contains(&cursor_row) {
            let cell = &term.grid()[cursor.point];
            let width = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            let (x, y, w) = (pad + cursor_col * cw, pad + cursor_row * ch, width * cw);
            let color = theme.cursor_color(colors);
            let bar = fonts.scale(2.0).max(1);
            let shape = if focused {
                cursor.shape
            } else {
                CursorShape::HollowBlock
            };
            match shape {
                // Under the text, which is drawn in the background color on top.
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

        self.all.clear();
        self.all.extend_from_slice(&self.under);
        self.all.extend_from_slice(&self.glyphs);
        self.all.extend_from_slice(&self.over);
        default_bg
    }

    /// Draw a frame. An error means the GPU was lost (driver update, reset)
    /// and the renderer should be recreated.
    pub fn draw<T: EventListener>(
        &mut self,
        fonts: &Fonts,
        w: i32,
        h: i32,
        term: &Term<T>,
        theme: &Theme,
        focused: bool,
    ) -> Result<(), String> {
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        self.fit(w as u32, h as u32)?;
        if self.atlas.generation != fonts.generation {
            self.atlas.set_fonts(fonts)?;
        }
        let mut bg = self.build(fonts, term, theme, focused);
        if self.atlas.full {
            // More different glyphs than fit: start the atlas over with just this screen's.
            self.atlas.clear();
            bg = self.build(fonts, term, theme, focused);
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
            // Sync interval 0: hand the frame over right away instead of
            // blocking until the next screen refresh. In a window this never
            // tears: Windows' compositor shows the newest frame at its next
            // refresh and drops any frame replaced before then. So a keypress
            // makes the very next refresh, and the UI thread is never stuck
            // here. `App` limits how often output that isn't answering a
            // keypress gets drawn, so floods of output don't draw thousands
            // of frames a second.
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
        // D3D11 destroys objects lazily; make sure the swap chain really lets go
        // of the window now, so a new one (or GDI) can take over.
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
        // float4 + float2 + uint + uint, tightly packed.
        assert_eq!(std::mem::size_of::<Instance>(), 32);
    }

    #[test]
    fn colors_are_rgba() {
        assert_eq!(rgba(Rgb { r: 1, g: 2, b: 3 }), 0xff03_0201);
    }
}
