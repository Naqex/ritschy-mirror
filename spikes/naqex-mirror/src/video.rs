// Capture/colour approach derived from RitschyMirror (c) 2026 RitschyRigz, MIT.
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, PCSTR};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess,
    GraphicsCaptureAccessKind, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub bounds: RECT,
    pub name: String,
    pub stable_id: String,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub hdr: bool,
}

#[derive(Clone, PartialEq)]
pub struct VideoConfig {
    pub source: String,
    pub target: String,
    pub output_resolution: String,
    pub fps: u32,
    pub paper_white: f32,
    pub source_peak: f32,
    pub layout: String,
    pub image: crate::config::ImageSettings,
}

#[derive(Default)]
pub struct VideoStats {
    pub acquired: AtomicU64,
    pub presented: AtomicU64,
    pub output_fps_milli: AtomicU64,
    pub idle: AtomicU64,
    pub gpu_copies: AtomicU64,
    pub output_width: AtomicU64,
    pub output_height: AtomicU64,
}
impl VideoStats {
    pub fn summary(&self) -> String {
        format!(
            "Video: {} frames, {} idle checks | Output {}x{}",
            self.presented.load(Ordering::Relaxed),
            self.idle.load(Ordering::Relaxed),
            self.output_width.load(Ordering::Relaxed),
            self.output_height.load(Ordering::Relaxed)
        )
    }
}

fn display_mode(name: &str, index: ENUM_DISPLAY_SETTINGS_MODE) -> Result<DEVMODEW, String> {
    let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if !unsafe { EnumDisplaySettingsW(windows::core::PCWSTR(name.as_ptr()), index, &mut mode) }
        .as_bool()
    {
        return Err("Không đọc được chế độ màn HDMI.".into());
    }
    Ok(mode)
}
fn resolution_mode(name: &str, resolution: &str) -> Result<DEVMODEW, String> {
    let current = display_mode(name, ENUM_CURRENT_SETTINGS)?;
    let size = resolution
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .ok_or("Độ phân giải HDMI không hợp lệ")?;
    let mut selected = None;
    for index in 0..4096 {
        let Ok(mode) = display_mode(name, ENUM_DISPLAY_SETTINGS_MODE(index)) else {
            break;
        };
        if (mode.dmPelsWidth, mode.dmPelsHeight) == size
            && mode.dmBitsPerPel == current.dmBitsPerPel
            && mode.dmDisplayFrequency == current.dmDisplayFrequency
            && unsafe { mode.Anonymous2.dmDisplayFlags == current.Anonymous2.dmDisplayFlags }
        {
            selected = Some(mode);
            break;
        }
    }
    let selected =
        selected.ok_or("Màn HDMI không công bố độ phân giải này ở tần số quét hiện tại.")?;
    let mut candidate = current;
    candidate.dmFields =
        DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL | DM_DISPLAYFLAGS;
    candidate.dmPelsWidth = selected.dmPelsWidth;
    candidate.dmPelsHeight = selected.dmPelsHeight;
    candidate.dmDisplayFrequency = selected.dmDisplayFrequency;
    Ok(candidate)
}
pub fn output_resolutions(name: &str) -> Vec<String> {
    let wide: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
    ["1280x720", "1920x1080"]
        .into_iter()
        .filter(|resolution| {
            resolution_mode(name, resolution).is_ok_and(|mode| unsafe {
                ChangeDisplaySettingsExW(
                    windows::core::PCWSTR(wide.as_ptr()),
                    Some(&mode),
                    None,
                    CDS_TEST,
                    None,
                ) == DISP_CHANGE_SUCCESSFUL
            })
        })
        .map(str::to_string)
        .collect()
}
struct DisplayModeGuard {
    name: Vec<u16>,
    original: DEVMODEW,
    applied: DEVMODEW,
}
fn unchanged_output_mode(current: &DEVMODEW, applied: &DEVMODEW) -> bool {
    unsafe {
        (
            current.dmPelsWidth,
            current.dmPelsHeight,
            current.dmDisplayFrequency,
            current.dmBitsPerPel,
            current.Anonymous2.dmDisplayFlags,
            current.Anonymous1.Anonymous2.dmDisplayOrientation,
            current.Anonymous1.Anonymous2.dmDisplayFixedOutput,
        ) == (
            applied.dmPelsWidth,
            applied.dmPelsHeight,
            applied.dmDisplayFrequency,
            applied.dmBitsPerPel,
            applied.Anonymous2.dmDisplayFlags,
            applied.Anonymous1.Anonymous2.dmDisplayOrientation,
            applied.Anonymous1.Anonymous2.dmDisplayFixedOutput,
        )
    }
}
impl DisplayModeGuard {
    fn apply(name: &str, resolution: &str) -> Result<Option<Self>, String> {
        if resolution == "native" {
            return Ok(None);
        }
        let original = display_mode(name, ENUM_CURRENT_SETTINGS)?;
        let candidate = resolution_mode(name, resolution)?;
        if (candidate.dmPelsWidth, candidate.dmPelsHeight)
            == (original.dmPelsWidth, original.dmPelsHeight)
        {
            return Ok(None);
        }
        let name: Vec<_> = name.encode_utf16().chain(Some(0)).collect();
        let device = windows::core::PCWSTR(name.as_ptr());
        let test =
            unsafe { ChangeDisplaySettingsExW(device, Some(&candidate), None, CDS_TEST, None) };
        if test != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("Windows từ chối độ phân giải HDMI ({})", test.0));
        }
        // Session-only change; do not update Windows' persisted display configuration.
        let guard = Self {
            name,
            original,
            applied: candidate,
        };
        let result = unsafe {
            ChangeDisplaySettingsExW(
                windows::core::PCWSTR(guard.name.as_ptr()),
                Some(&candidate),
                None,
                CDS_TYPE(0),
                None,
            )
        };
        if result != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("Không đổi được độ phân giải HDMI ({})", result.0));
        }
        let actual = display_mode(
            &String::from_utf16_lossy(&guard.name[..guard.name.len() - 1]),
            ENUM_CURRENT_SETTINGS,
        )?;
        if (actual.dmPelsWidth, actual.dmPelsHeight)
            != (candidate.dmPelsWidth, candidate.dmPelsHeight)
        {
            return Err("Windows chưa áp dụng đúng độ phân giải HDMI.".into());
        }
        Ok(Some(guard))
    }
}
impl Drop for DisplayModeGuard {
    fn drop(&mut self) {
        let name = String::from_utf16_lossy(&self.name[..self.name.len() - 1]);
        let Ok(current) = display_mode(&name, ENUM_CURRENT_SETTINGS) else {
            return;
        };
        // Retain a later mode selected by the user or another application.
        if !unchanged_output_mode(&current, &self.applied) {
            return;
        }
        // Restore only what Mirror changed. In particular, never move this
        // display back over a layout the user edited while mirroring.
        let mut restore = current;
        restore.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        restore.dmPelsWidth = self.original.dmPelsWidth;
        restore.dmPelsHeight = self.original.dmPelsHeight;
        let result = unsafe {
            ChangeDisplaySettingsExW(
                windows::core::PCWSTR(self.name.as_ptr()),
                Some(&restore),
                None,
                CDS_TYPE(0),
                None,
            )
        };
        if result != DISP_CHANGE_SUCCESSFUL {
            eprintln!("Khôi phục độ phân giải HDMI thất bại ({})", result.0);
        }
    }
}

struct Output {
    info: DisplayInfo,
    adapter: IDXGIAdapter1,
    output: IDXGIOutput6,
    desc: DXGI_OUTPUT_DESC1,
}

fn message(error: windows::core::Error) -> String {
    format!("{} (0x{:08X})", error.message(), error.code().0 as u32)
}

fn wide(value: &[u16]) -> String {
    String::from_utf16_lossy(&value[..value.iter().position(|v| *v == 0).unwrap_or(value.len())])
}

fn hdr(space: DXGI_COLOR_SPACE_TYPE) -> bool {
    space == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
        || space == DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709
}

fn display_names() -> HashMap<String, (String, String)> {
    let mut result = HashMap::new();
    // The topology may change between size query and data query.
    for _ in 0..3 {
        let (mut paths_count, mut modes_count) = (0, 0);
        if unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_count, &mut modes_count)
        } != WIN32_ERROR(0)
        {
            break;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_count as usize];
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths_count,
                paths.as_mut_ptr(),
                &mut modes_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status != WIN32_ERROR(0) {
            break;
        }
        for path in paths.iter().take(paths_count as usize) {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0
                && unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0
            {
                result.insert(
                    wide(&source.viewGdiDeviceName),
                    (
                        wide(&target.monitorFriendlyDeviceName),
                        wide(&target.monitorDevicePath).to_lowercase(),
                    ),
                );
            }
        }
        break;
    }
    result
}

fn outputs(factory: &IDXGIFactory2) -> Result<Vec<Output>, String> {
    let names = display_names();
    let mut result = Vec::new();
    let mut adapter_index = 0;
    loop {
        let adapter = match unsafe { factory.EnumAdapters1(adapter_index) } {
            Ok(value) => value,
            Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(error) => return Err(message(error)),
        };
        adapter_index += 1;
        let mut output_index = 0;
        loop {
            let base = match unsafe { adapter.EnumOutputs(output_index) } {
                Ok(value) => value,
                Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(error) => return Err(message(error)),
            };
            output_index += 1;
            let output: IDXGIOutput6 = base.cast().map_err(message)?;
            let desc = unsafe { output.GetDesc1() }.map_err(message)?;
            if !desc.AttachedToDesktop.as_bool() {
                continue;
            }
            let name = wide(&desc.DeviceName);
            result.push(Output {
                info: DisplayInfo {
                    bounds: desc.DesktopCoordinates,
                    label: names
                        .get(&name)
                        .map(|x| x.0.clone())
                        .filter(|x| !x.is_empty())
                        .unwrap_or_else(|| "Màn hình chưa rõ tên".into()),
                    stable_id: names.get(&name).map(|x| x.1.clone()).unwrap_or_default(),
                    name,
                    width: (desc.DesktopCoordinates.right - desc.DesktopCoordinates.left) as u32,
                    height: (desc.DesktopCoordinates.bottom - desc.DesktopCoordinates.top) as u32,
                    hdr: hdr(desc.ColorSpace),
                },
                adapter: adapter.clone(),
                output,
                desc,
            });
        }
    }
    Ok(result)
}

pub fn list_displays() -> Result<Vec<DisplayInfo>, String> {
    // Match capture-worker coordinates; DPI-unaware diagnostics otherwise report scaled dimensions.
    struct RestoreDpi(DPI_AWARENESS_CONTEXT);
    impl Drop for RestoreDpi {
        fn drop(&mut self) {
            unsafe {
                let _ = SetThreadDpiAwarenessContext(self.0);
            }
        }
    }
    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if previous.0.is_null() {
        return Err("Không đọc được tọa độ màn hình theo pixel thực.".into());
    }
    let _dpi = RestoreDpi(previous);
    let factory: IDXGIFactory2 =
        unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.map_err(message)?;
    Ok(outputs(&factory)?.into_iter().map(|x| x.info).collect())
}

struct Window(HWND);
impl Window {
    fn new(bounds: RECT) -> Result<Self, String> {
        unsafe extern "system" fn procedure(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> LRESULT {
            if msg == WM_CLOSE || (msg == WM_KEYDOWN && wp.0 == 27) {
                let _ = unsafe { DestroyWindow(hwnd) };
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        let instance = unsafe { GetModuleHandleW(None) }.map_err(message)?;
        static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
        REGISTERED
            .get_or_init(|| {
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(procedure),
                    hInstance: HINSTANCE(instance.0),
                    lpszClassName: w!("NaqexMirrorOutput"),
                    ..Default::default()
                };
                if unsafe { RegisterClassExW(&class) } == 0 {
                    Err(message(windows::core::Error::from_win32()))
                } else {
                    Ok(())
                }
            })
            .clone()?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("NaqexMirrorOutput"),
                w!("Naqex Mirror - SDR output"),
                WS_POPUP | WS_VISIBLE,
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                None,
                None,
                HINSTANCE(instance.0),
                None,
            )
        }
        .map_err(message)?;
        Ok(Self(hwnd))
    }
    fn pump(&self) -> bool {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            IsWindow(self.0).as_bool()
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.0).as_bool() {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

fn device(adapter: &IDXGIAdapter1) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(message)?;
    Ok((
        device.ok_or("D3D11 device missing")?,
        context.ok_or("D3D11 context missing")?,
    ))
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let source = include_bytes!("shader.hlsl");
    let mut code = None;
    let mut errors = None;
    if let Err(error) = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            windows::core::s!("shader.hlsl"),
            None,
            None,
            entry,
            target,
            1 << 15,
            0,
            &mut code,
            Some(&mut errors),
        )
    } {
        let detail = errors
            .map(|blob: ID3DBlob| unsafe {
                String::from_utf8_lossy(std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ))
                .into_owned()
            })
            .unwrap_or_else(|| message(error));
        return Err(format!("Shader compilation: {detail}"));
    }
    let blob = code.ok_or("Shader compiler returned no code")?;
    Ok(unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
            .to_vec()
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    scale: f32,
    peak: f32,
    linear: u32,
    tonemap: u32,
    exposure: f32,
    saturation: f32,
    contrast: f32,
    gamma: f32,
    operator: u32,
    sharpness: f32,
    texel: [f32; 2],
    crop_min: [f32; 2],
    crop_max: [f32; 2],
    shoulder: [f32; 4],
}

fn shoulder(peak: f32) -> [f32; 4] {
    let knee = 0.75;
    [
        knee,
        1.0 / (1.0 - knee) - 1.0 / (peak.max(1.0) - knee),
        0.0,
        0.0,
    ]
}

fn light(is_hdr: bool, paper: f32, peak: f32) -> (f32, f32) {
    if is_hdr {
        (80.0 / paper, (peak / paper).max(1.0))
    } else {
        (1.0, 1.0)
    }
}

fn viewport(source: (u32, u32), target: (u32, u32), layout: &str) -> D3D11_VIEWPORT {
    let (sw, sh) = (source.0 as f32, source.1 as f32);
    let (tw, th) = (target.0 as f32, target.1 as f32);
    let (width, height) = if layout == "stretch" {
        (tw, th)
    } else if sw * th >= sh * tw {
        (tw, tw * sh / sw)
    } else {
        (th * sw / sh, th)
    };
    D3D11_VIEWPORT {
        TopLeftX: (tw - width) * 0.5,
        TopLeftY: if layout == "top_strip" {
            0.0
        } else {
            (th - height) * 0.5
        },
        Width: width,
        Height: height,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }
}

struct Captured {
    texture: ID3D11Texture2D,
    window_frame: Option<Direct3D11CaptureFrame>,
    duplication: Option<IDXGIOutputDuplication>,
    content_size: Option<SizeInt32>,
    changed: bool,
}
impl Drop for Captured {
    fn drop(&mut self) {
        if let Some(frame) = self.window_frame.take() {
            let _ = frame.Close();
        }
        if let Some(duplicate) = self.duplication.take() {
            let _ = unsafe { duplicate.ReleaseFrame() };
        }
    }
}
struct Wgc {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    _item: GraphicsCaptureItem,
    device: IDirect3DDevice,
    size: SizeInt32,
    hwnd: Option<HWND>,
    border_access: Option<
        windows::Foundation::IAsyncOperation<
            windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus,
        >,
    >,
}
impl Drop for Wgc {
    fn drop(&mut self) {
        if let Some(request) = &self.border_access {
            let _ = request.Cancel();
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
enum Source {
    Desktop(IDXGIOutputDuplication),
    Window(Wgc),
}
impl Source {
    fn new(
        device: &ID3D11Device,
        output: &Output,
        window: Option<HWND>,
        cursor: bool,
    ) -> Result<Self, String> {
        if window.is_some() || cursor {
            if !GraphicsCaptureSession::IsSupported().map_err(message)? {
                return Err("Windows Graphics Capture is unavailable".into());
            }
            let interop: IGraphicsCaptureItemInterop =
                windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .map_err(message)?;
            let item: GraphicsCaptureItem = if let Some(hwnd) = window {
                unsafe { interop.CreateForWindow(hwnd) }
            } else {
                unsafe { interop.CreateForMonitor(output.desc.Monitor) }
            }
            .map_err(message)?;
            let size = item.Size().map_err(message)?;
            if size.Width <= 0 || size.Height <= 0 {
                return Err("Source window has no capturable size; restore it first".into());
            }
            let dxgi: IDXGIDevice = device.cast().map_err(message)?;
            let device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
                .map_err(message)?
                .cast()
                .map_err(message)?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &device,
                DirectXPixelFormat::R16G16B16A16Float,
                2,
                size,
            )
            .map_err(message)?;
            let session = match pool.CreateCaptureSession(&item) {
                Ok(s) => s,
                Err(e) => {
                    let _ = pool.Close();
                    return Err(message(e));
                }
            };
            // Consent may await user input. Retain/poll the request without blocking capture.
            let border_access = match GraphicsCaptureAccess::RequestAccessAsync(
                GraphicsCaptureAccessKind::Borderless,
            ) {
                Ok(request) => Some(request),
                Err(error) => {
                    eprintln!("WGC borderless request: {}", message(error));
                    None
                }
            };
            eprintln!(
                "WGC borderless request pending={}, property={:?}",
                border_access.is_some(),
                session.SetIsBorderRequired(false)
            );
            session.SetIsCursorCaptureEnabled(cursor).map_err(message)?;
            let source = Wgc {
                pool,
                session,
                _item: item,
                device,
                size,
                hwnd: window,
                border_access,
            };
            source.session.StartCapture().map_err(message)?;
            Ok(Self::Window(source))
        } else {
            let duplicate=unsafe{output.output.DuplicateOutput1(device,0,&[DXGI_FORMAT_R16G16B16A16_FLOAT,DXGI_FORMAT_B8G8R8A8_UNORM])}.map_err(|e|format!("Desktop capture unavailable: {}. Unlock the desktop and check source selection.",message(e)))?;
            Ok(Self::Desktop(duplicate))
        }
    }
    fn next(&mut self) -> Result<Option<Captured>, String> {
        match self {
            Self::Desktop(duplicate) => {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource = None;
                match unsafe { duplicate.AcquireNextFrame(0, &mut info, &mut resource) } {
                    Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                    Err(error) => {
                        return Err(format!(
                            "Capture lost; stop/restart mirror: {}",
                            message(error)
                        ))
                    }
                    Ok(()) => {}
                }
                let texture = resource
                    .ok_or("Desktop capture returned no texture")
                    .and_then(|r| {
                        r.cast::<ID3D11Texture2D>()
                            .map_err(|_| "Desktop capture returned invalid texture")
                    });
                match texture {
                    Ok(texture) => Ok(Some(Captured {
                        texture,
                        window_frame: None,
                        duplication: Some(duplicate.clone()),
                        content_size: None,
                        changed: info.LastPresentTime != 0,
                    })),
                    Err(e) => {
                        let _ = unsafe { duplicate.ReleaseFrame() };
                        Err(e.into())
                    }
                }
            }
            Self::Window(window) => {
                if window.border_access.as_ref().is_some_and(|request| {
                    request.Status().ok() != Some(windows::Foundation::AsyncStatus::Started)
                }) {
                    if let Some(request) = window.border_access.take() {
                        eprintln!(
                            "WGC borderless permission={:?}, property={:?}",
                            request.GetResults(),
                            window.session.SetIsBorderRequired(false)
                        );
                    }
                }
                if window
                    .hwnd
                    .is_some_and(|hwnd| !unsafe { IsWindow(hwnd) }.as_bool())
                {
                    return Err("Source window was closed".into());
                }
                // Empty pools return null; windows-rs 0.58 maps that to Error::empty (S_OK).
                let mut frame = match window.pool.TryGetNextFrame() {
                    Ok(frame) => frame,
                    Err(e) if e.code().0 == 0 => return Ok(None),
                    Err(e) => return Err(message(e)),
                };
                // Drain at most the two-frame pool, keeping the freshest frame.
                if let Ok(newer) = window.pool.TryGetNextFrame() {
                    let _ = frame.Close();
                    frame = newer;
                }
                let texture = (|| {
                    let content_size = frame.ContentSize().map_err(message)?;
                    let surface = frame.Surface().map_err(message)?;
                    let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(message)?;
                    Ok((
                        unsafe { access.GetInterface::<ID3D11Texture2D>() }.map_err(message)?,
                        content_size,
                    ))
                })();
                match texture {
                    Ok((texture, content_size)) => Ok(Some(Captured {
                        texture,
                        window_frame: Some(frame),
                        duplication: None,
                        content_size: Some(content_size),
                        changed: true,
                    })),
                    Err(error) => {
                        let _ = frame.Close();
                        Err(error)
                    }
                }
            }
        }
    }
    fn after_frame(&mut self, size: Option<SizeInt32>) -> Result<(), String> {
        if let (Self::Window(window), Some(size)) = (self, size) {
            if size.Width > 0
                && size.Height > 0
                && (size.Width != window.size.Width || size.Height != window.size.Height)
            {
                window
                    .pool
                    .Recreate(
                        &window.device,
                        DirectXPixelFormat::R16G16B16A16Float,
                        2,
                        size,
                    )
                    .map_err(message)?;
                window.size = size;
            }
        }
        Ok(())
    }
}
struct Apartment;
impl Apartment {
    fn new() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(message)?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}
struct LatencyHandle(HANDLE);
impl Drop for LatencyHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct CaptureTexture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
}
impl CaptureTexture {
    fn new(device: &ID3D11Device, desc: D3D11_TEXTURE2D_DESC) -> Result<Self, String> {
        let copy_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
            ..desc
        };
        let mut texture = None;
        unsafe { device.CreateTexture2D(&copy_desc, None, Some(&mut texture)) }.map_err(message)?;
        let texture = texture.ok_or("Capture texture missing")?;
        let mut view = None;
        unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
            .map_err(message)?;
        Ok(Self {
            texture,
            view: view.ok_or("Capture shader view missing")?,
            width: desc.Width,
            height: desc.Height,
            format: desc.Format,
        })
    }
}

pub fn run(
    config: VideoConfig,
    stop: Arc<AtomicBool>,
    stats: Arc<VideoStats>,
    live: Arc<Mutex<VideoConfig>>,
) -> Result<(), String> {
    validate(&config)?;
    let _apartment = Apartment::new()?;
    // Physical output coordinates must not be virtualised by per-monitor DPI scaling.
    let _ = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _output_mode = DisplayModeGuard::apply(&config.target, &config.output_resolution)?;
    let factory: IDXGIFactory2 =
        unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.map_err(message)?;
    let displays = outputs(&factory)?;
    let target = displays
        .iter()
        .find(|d| d.info.name == config.target)
        .ok_or("Target display is disconnected; select it again")?;
    let source_window = if let Some(id) = config.source.strip_prefix("window:") {
        let id = id
            .parse::<usize>()
            .map_err(|_| "Invalid source window identifier")?;
        let hwnd = HWND(id as *mut c_void);
        if !unsafe { IsWindow(hwnd) }.as_bool() {
            return Err("Source window is closed".into());
        }
        Some(hwnd)
    } else {
        None
    };
    let source = if let Some(hwnd) = source_window {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        displays
            .iter()
            .find(|d| d.desc.Monitor == monitor)
            .ok_or("Source window monitor is disconnected")?
    } else {
        displays
            .iter()
            .find(|d| d.info.name == config.source)
            .ok_or("Source display is disconnected; select it again")?
    };
    stats
        .output_width
        .store(target.info.width as u64, Ordering::Relaxed);
    stats
        .output_height
        .store(target.info.height as u64, Ordering::Relaxed);
    if target.info.hdr {
        return Err("Capture-card output must be configured as SDR in Windows".into());
    }
    if source_window.is_none() && source.desc.Rotation != DXGI_MODE_ROTATION_IDENTITY {
        return Err(
            "Rotated desktop source is not supported by this prototype; choose the gaming display"
                .into(),
        );
    }
    let source_luid = unsafe { source.adapter.GetDesc1() }
        .map_err(message)?
        .AdapterLuid;
    let target_luid = unsafe { target.adapter.GetDesc1() }
        .map_err(message)?
        .AdapterLuid;
    if source_luid.HighPart != target_luid.HighPart || source_luid.LowPart != target_luid.LowPart {
        return Err("Source and target must use the same GPU in this prototype".into());
    }
    let (device, context) = device(&target.adapter)?;
    let mut cursor_mode = config.image.show_cursor;
    let mut capture = Source::new(&device, source, source_window, cursor_mode)?;
    struct ShaderCode {
        vertex: Vec<u8>,
        pixel: Vec<u8>,
    }
    static SHADERS: OnceLock<Result<ShaderCode, String>> = OnceLock::new();
    let shader_code = SHADERS
        .get_or_init(|| {
            Ok(ShaderCode {
                vertex: compile(windows::core::s!("VSMain"), windows::core::s!("vs_5_0"))?,
                pixel: compile(windows::core::s!("PSMain"), windows::core::s!("ps_5_0"))?,
            })
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let window = Window::new(target.desc.DesktopCoordinates)?;
    // This scope ensures swap-chain/RTV release precedes HWND destruction.
    let result = (|| -> Result<(), String> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: target.info.width,
            Height: target.info.height,
            Format: if config.image.bit_depth == 10 {
                DXGI_FORMAT_R10G10B10A2_UNORM
            } else {
                DXGI_FORMAT_B8G8R8A8_UNORM
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
            ..Default::default()
        };
        let swap = unsafe { factory.CreateSwapChainForHwnd(&device, window.0, &desc, None, None) }
            .map_err(message)?;
        unsafe { factory.MakeWindowAssociation(window.0, DXGI_MWA_NO_ALT_ENTER) }
            .map_err(message)?;
        let swap2: IDXGISwapChain2 = swap.cast().map_err(message)?;
        unsafe { swap2.SetMaximumFrameLatency(1) }.map_err(message)?;
        let latency = LatencyHandle(unsafe { swap2.GetFrameLatencyWaitableObject() });
        if latency.0.is_invalid() {
            return Err("Swap chain returned invalid pacing handle".into());
        }
        let swap3: IDXGISwapChain3 = swap.cast().map_err(message)?;
        unsafe { swap3.SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709) }
            .map_err(message)?;
        let back: ID3D11Texture2D = unsafe { swap.GetBuffer(0) }.map_err(message)?;
        let mut rtv = None;
        let mut vs = None;
        let mut ps = None;
        let mut buffer = None;
        let mut sampler = None;
        let mut nearest = None;
        unsafe {
            device
                .CreateRenderTargetView(&back, None, Some(&mut rtv))
                .map_err(message)?;
            device
                .CreateVertexShader(&shader_code.vertex, None, Some(&mut vs))
                .map_err(message)?;
            device
                .CreatePixelShader(&shader_code.pixel, None, Some(&mut ps))
                .map_err(message)?;
            device
                .CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: size_of::<Params>() as u32,
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut buffer),
                )
                .map_err(message)?;
            device
                .CreateSamplerState(
                    &D3D11_SAMPLER_DESC {
                        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                        ComparisonFunc: D3D11_COMPARISON_NEVER,
                        MaxLOD: f32::MAX,
                        ..Default::default()
                    },
                    Some(&mut sampler),
                )
                .map_err(message)?;
        }
        unsafe {
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut nearest),
            )
        }
        .map_err(message)?;
        let rtv = rtv.ok_or("Render target missing")?;
        let buffer = buffer.ok_or("Shader constants missing")?;
        // The first frame must observe the same DXGI pacing contract as later frames.
        loop {
            if stop.load(Ordering::Acquire) || !window.pump() {
                return Ok(());
            }
            match unsafe { WaitForSingleObject(latency.0, 50) } {
                WAIT_OBJECT_0 => break,
                WAIT_TIMEOUT => continue,
                _ => return Err("Initial swap-chain pacing wait failed".into()),
            }
        }
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(vs.as_ref(), None);
            context.PSSetShader(ps.as_ref(), None);
            context.PSSetSamplers(0, Some(&[sampler.clone()]));
            context.PSSetConstantBuffers(0, Some(&[Some(buffer.clone())]));
            context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            context.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
            swap.Present(1, DXGI_PRESENT(0)).ok().map_err(message)?;
        }
        let mut copied: Option<CaptureTexture> = None;
        let mut next = Instant::now();
        let mut refresh = Instant::now();
        let mut source_hdr = source.info.hdr;
        // A waitable swap chain signal grants one present. If capture is idle,
        // retain readiness instead of consuming a second signal without present.
        let mut present_ready = false;
        let mut last_tuning = config.clone();
        let mut fps_window_start = Instant::now();
        let mut fps_window_frames = 0u64;
        while !stop.load(Ordering::Acquire) && window.pump() {
            let now = Instant::now();
            if now < next {
                std::thread::sleep((next - now).min(Duration::from_millis(5)));
                continue;
            }
            let config = live
                .lock()
                .map_err(|_| "Cài đặt hình ảnh không còn khả dụng.")?
                .clone();
            let tuning_changed = config != last_tuning;
            if config.image.show_cursor != cursor_mode {
                cursor_mode = config.image.show_cursor;
                capture = Source::new(&device, source, source_window, cursor_mode)?;
                copied = None;
            }
            next = now + Duration::from_secs_f64(1.0 / config.fps as f64);
            if refresh.elapsed() >= Duration::from_secs(1) {
                let current = unsafe { source.output.GetDesc1() }.map_err(message)?;
                let dst = unsafe { target.output.GetDesc1() }.map_err(message)?;
                if !current.AttachedToDesktop.as_bool()
                    || !dst.AttachedToDesktop.as_bool()
                    || dst.DesktopCoordinates != target.desc.DesktopCoordinates
                    || hdr(dst.ColorSpace)
                {
                    return Err(
                        "Display topology or target HDR changed; restart after checking outputs"
                            .into(),
                    );
                }
                source_hdr = if let Some(hwnd) = source_window {
                    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                    let current_outputs = outputs(&factory)?;
                    let current_source = current_outputs
                        .iter()
                        .find(|d| d.desc.Monitor == monitor)
                        .ok_or("Source window monitor disappeared")?;
                    let current_luid = unsafe { current_source.adapter.GetDesc1() }
                        .map_err(message)?
                        .AdapterLuid;
                    if current_luid.HighPart != target_luid.HighPart
                        || current_luid.LowPart != target_luid.LowPart
                    {
                        return Err("Source window moved to another GPU; stop/restart after selecting outputs".into());
                    }
                    current_source.info.hdr
                } else {
                    hdr(current.ColorSpace)
                };
                refresh = Instant::now();
            }
            if !present_ready {
                let wait = unsafe { WaitForSingleObject(latency.0, 50) };
                if wait == WAIT_TIMEOUT {
                    continue;
                }
                if wait != WAIT_OBJECT_0 {
                    return Err("Swap-chain pacing wait failed".into());
                }
                present_ready = true;
            }
            let acquired = capture.next()?;
            if acquired.as_ref().is_none_or(|f| !f.changed) && copied.is_some() && !tuning_changed {
                stats.idle.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            if let Some(acquired) = acquired {
                let texture = &acquired.texture;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                unsafe { texture.GetDesc(&mut desc) };
                if let Some(size) = acquired.content_size {
                    if size.Width <= 0 || size.Height <= 0 {
                        stats.idle.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    desc.Width = desc.Width.min(size.Width as u32);
                    desc.Height = desc.Height.min(size.Height as u32);
                }
                if desc.Format != DXGI_FORMAT_R16G16B16A16_FLOAT
                    && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                {
                    return Err("Unsupported capture texture format".into());
                }
                if source_hdr && desc.Format != DXGI_FORMAT_R16G16B16A16_FLOAT {
                    return Err(
                        "HDR capture returned 8-bit pixels; refusing clipped HDR output".into(),
                    );
                }
                if copied.as_ref().is_none_or(|x| {
                    x.width != desc.Width || x.height != desc.Height || x.format != desc.Format
                }) {
                    copied = Some(CaptureTexture::new(&device, desc)?);
                }
                let copy = copied.as_ref().ok_or("Capture surface missing")?;
                if acquired.content_size.is_some() {
                    let region = D3D11_BOX {
                        left: 0,
                        top: 0,
                        front: 0,
                        right: desc.Width,
                        bottom: desc.Height,
                        back: 1,
                    };
                    unsafe {
                        context.CopySubresourceRegion(
                            &copy.texture,
                            0,
                            0,
                            0,
                            0,
                            texture,
                            0,
                            Some(&region),
                        )
                    };
                } else {
                    unsafe { context.CopyResource(&copy.texture, texture) };
                }
                let content_size = acquired.content_size;
                drop(acquired);
                capture.after_frame(content_size)?;
                stats.acquired.fetch_add(1, Ordering::Relaxed);
                stats.gpu_copies.fetch_add(1, Ordering::Relaxed);
            }
            let Some(copy) = copied.as_ref() else {
                continue;
            };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe {
                copy.texture.GetDesc(&mut desc);
            }
            let source_hdr = match config.image.source_color.as_str() {
                "hdr" => true,
                "sdr" => false,
                _ => source_hdr,
            };
            if source_hdr && desc.Format != DXGI_FORMAT_R16G16B16A16_FLOAT {
                return Err(
                    "Nguồn HDR cần bề mặt FP16; không dùng dữ liệu SDR 8 bit làm HDR.".into(),
                );
            }
            let (scale, peak) = light(source_hdr, config.paper_white, config.source_peak);
            let crop = if config.layout == "crop_region" {
                config.image.crop
            } else {
                [0.0, 0.0, 1.0, 1.0]
            };
            let params = Params {
                scale,
                peak,
                linear: u32::from(desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT),
                tonemap: u32::from(source_hdr && config.image.tonemap),
                exposure: config.image.exposure,
                saturation: config.image.saturation,
                contrast: config.image.contrast,
                gamma: config.image.gamma,
                operator: match config.image.operator.as_str() {
                    "reinhard" => 1,
                    "hable" => 2,
                    "aces" => 3,
                    "shoulder" => 4,
                    _ => 0,
                },
                sharpness: if config.image.filter == "sharp" {
                    config.image.sharpness
                } else {
                    0.0
                },
                texel: [1.0 / desc.Width as f32, 1.0 / desc.Height as f32],
                crop_min: [crop[0], crop[1]],
                crop_max: [crop[0] + crop[2], crop[1] + crop[3]],
                shoulder: shoulder(peak),
            };
            let viewport = viewport(
                (
                    (desc.Width as f32 * crop[2]).max(1.0) as u32,
                    (desc.Height as f32 * crop[3]).max(1.0) as u32,
                ),
                (target.info.width, target.info.height),
                &config.layout,
            );
            unsafe {
                context.UpdateSubresource(
                    &buffer,
                    0,
                    None,
                    (&params as *const Params).cast::<c_void>(),
                    0,
                    0,
                );
                context.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 1.0]);
                context.RSSetViewports(Some(&[viewport]));
                context.PSSetShaderResources(0, Some(&[Some(copy.view.clone())]));
                context.PSSetSamplers(
                    0,
                    Some(&[if config.image.filter == "point" {
                        nearest.clone()
                    } else {
                        sampler.clone()
                    }]),
                );
                // Flip-model Present unbinds the back buffer from the output merger.
                context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                context.Draw(3, 0);
                context.PSSetShaderResources(0, Some(&[None]));
                swap.Present(u32::from(config.image.vsync), DXGI_PRESENT(0))
                    .ok()
                    .map_err(|e| format!("Output device lost: {}", message(e)))?;
            }
            stats.presented.fetch_add(1, Ordering::Relaxed);
            fps_window_frames += 1;
            let fps_elapsed = fps_window_start.elapsed();
            if fps_elapsed >= Duration::from_secs(1) {
                stats.output_fps_milli.store(
                    (fps_window_frames as f64 / fps_elapsed.as_secs_f64() * 1000.0).round() as u64,
                    Ordering::Relaxed,
                );
                fps_window_frames = 0;
                fps_window_start = Instant::now();
            }
            last_tuning = config;
            present_ready = false;
        }
        unsafe {
            context.ClearState();
            context.Flush();
        }
        Ok(())
    })();
    // Clear bindings on error as well, before the window is destroyed.
    unsafe {
        context.ClearState();
        context.Flush();
    }
    result
}

fn validate(config: &VideoConfig) -> Result<(), String> {
    if !matches!(
        config.output_resolution.as_str(),
        "native" | "1280x720" | "1920x1080"
    ) {
        return Err("Độ phân giải HDMI không hợp lệ.".into());
    }
    config.image.validate()?;
    if config.source == config.target {
        return Err("Source and target must be different displays".into());
    }
    if ![30, 60, 120].contains(&config.fps) {
        return Err("Output FPS must be 30, 60 or 120".into());
    }
    if !config.paper_white.is_finite()
        || !(80.0..=500.0).contains(&config.paper_white)
        || !config.source_peak.is_finite()
        || !(80.0..=10000.0).contains(&config.source_peak)
    {
        return Err("Invalid HDR luminance parameters".into());
    }
    if !["fit", "stretch", "top_strip", "crop_region"].contains(&config.layout.as_str()) {
        return Err("Layout must be fit, stretch or top_strip".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardening_mode_restore_respects_external_format_changes() {
        let original = DEVMODEW {
            dmPelsWidth: 1280,
            dmPelsHeight: 720,
            dmDisplayFrequency: 60,
            dmBitsPerPel: 32,
            ..Default::default()
        };
        let mut current = original;
        assert!(unchanged_output_mode(&current, &original));
        current.Anonymous1.Anonymous2.dmPosition.x = 1920;
        assert!(
            unchanged_output_mode(&current, &original),
            "a layout edit can retain the new position while restoring only resolution"
        );
        current.dmBitsPerPel = 24;
        assert!(!unchanged_output_mode(&current, &original));
        current = original;
        current.Anonymous1.Anonymous2.dmDisplayOrientation = DMDO_90;
        assert!(!unchanged_output_mode(&current, &original));
    }
    #[test]
    fn sdr_preserves_linear_capture_scale() {
        assert_eq!(light(false, 200.0, 1000.0), (1.0, 1.0));
    }
    #[test]
    fn hdr_uses_scrgb_80_nit_reference() {
        assert_eq!(light(true, 200.0, 1000.0), (0.4, 5.0));
    }
    #[test]
    fn fit_preserves_ultrawide_aspect() {
        let v = viewport((3440, 1440), (1920, 1080), "fit");
        assert!((v.Width / v.Height - 3440.0 / 1440.0).abs() < 0.00001);
        assert!(v.TopLeftY > 0.0);
        assert_eq!(v.Width, 1920.0);
    }
    #[test]
    fn top_strip_places_letterbox_at_bottom() {
        let v = viewport((3440, 1440), (1920, 1080), "top_strip");
        assert_eq!(v.TopLeftY, 0.0);
        assert!(v.Height < 1080.0);
    }
    #[test]
    fn shader_compiles() {
        compile(windows::core::s!("VSMain"), windows::core::s!("vs_5_0")).unwrap();
        compile(windows::core::s!("PSMain"), windows::core::s!("ps_5_0")).unwrap();
    }
}

#[cfg(test)]
#[path = "video_fixture.rs"]
mod fixture;
