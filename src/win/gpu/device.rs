//! Creating the Direct3D device, picking the adapter and compiling the shaders.

use super::*;

pub(super) fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}: {e}")
}

pub struct Device {
    /// The graphics card's name, for `--bench`.
    pub adapter: String,
    pub(super) device: ID3D11Device,
    pub(super) ctx: ID3D11DeviceContext,
    pub(super) vs: ID3D11VertexShader,
    pub(super) ps: ID3D11PixelShader,
    pub(super) layout: ID3D11InputLayout,
    pub(super) blend: ID3D11BlendState,
    pub(super) raster: ID3D11RasterizerState,
}

// SAFETY: the device is created on a helper thread and then moved to the UI
// thread, which is the only thread that uses it from then on (the helper
// thread has exited by the time the UI thread gets it, via `join`).
unsafe impl Send for Device {}

pub(super) type ProcAddr = unsafe extern "system" fn() -> isize;

pub(super) fn system_proc(dll: &str, name: &CStr) -> Option<ProcAddr> {
    let w = wide(dll);
    unsafe {
        let module = LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name.as_ptr() as *const u8)
    }
}

pub(super) type CreateDeviceFn = unsafe extern "system" fn(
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

pub(super) type CompileFn = unsafe extern "system" fn(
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

pub(super) type CreateFactoryFn = unsafe extern "system" fn(
    riid: *const windows::core::GUID,
    factory: *mut *mut c_void,
) -> HRESULT;

pub(super) fn pick_adapter(hwnd: isize) -> Option<(IDXGIAdapter1, String)> {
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
            let factory: IDXGIFactory6 = factory.cast().ok()?;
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
    /// Creates the D3D11 device, shaders and pipeline states for drawing into `hwnd`.
    pub fn create(hwnd: isize) -> Result<Device, String> {
        let (device, ctx, adapter) = create_device(hwnd)?;
        let (vs, ps, layout) = match make_shaders(&device, true) {
            Ok(s) => s,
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

pub(super) fn create_device(
    hwnd: isize,
) -> Result<(ID3D11Device, ID3D11DeviceContext, String), String> {
    let f = system_proc("d3d11.dll", c"D3D11CreateDevice").ok_or("d3d11.dll was not found")?;
    // SAFETY: D3D11CreateDevice has exactly this signature.
    let f: CreateDeviceFn = unsafe { std::mem::transmute(f) };
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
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
            hr = call(&levels[1..]);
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
    match try_create(None) {
        Ok((device, ctx)) => Ok((device, ctx, String::new())),
        Err(hr) => Err(format!(
            "no Direct3D 10/11 graphics card ({})",
            windows::core::Error::from_hresult(hr)
        )),
    }
}

pub(super) fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

pub(super) fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let key = format!("{SHADER}{VS_TARGET:?}{PS_TARGET:?}");
    let name = format!("shaders-{:016x}.bin", fnv(key.as_bytes()));
    Some(PathBuf::from(base).join("mittens").join(name))
}

pub(super) const VS_TARGET: &CStr = c"vs_4_0";
pub(super) const PS_TARGET: &CStr = c"ps_4_0";

pub(super) type Shaders = (ID3D11VertexShader, ID3D11PixelShader, ID3D11InputLayout);

pub(super) fn make_shaders(device: &ID3D11Device, use_cache: bool) -> Result<Shaders, String> {
    let path = cache_path();
    let cached = path
        .as_ref()
        .filter(|_| use_cache)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| {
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

pub(super) fn compile(entry: &CStr, target: &CStr) -> Result<Vec<u8>, String> {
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
