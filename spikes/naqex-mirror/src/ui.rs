use crate::{
    audio,
    config::{self, AudioSource, CaptureMode, Config, Role},
    display_profiles, edges, input_share, obs, startup,
    supervisor::Job,
    usage, video,
};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::core::{s, w, PCWSTR};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        ApplicationInstallationAndServicing::*,
        LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
        Threading::WaitForSingleObject,
    },
    UI::{
        Controls::*,
        HiDpi::*,
        Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus},
        Shell::*,
        WindowsAndMessaging::*,
    },
};

const PANE: usize = 100;
const ROLE: usize = 101;
const MODE: usize = 102;
const DISPLAY: usize = 103;
const WINDOW: usize = 104;
const TARGET: usize = 105;
const HDMI: usize = 106;
const LISTEN: usize = 107;
const APP: usize = 108;
const BIND: usize = 109;
const PEER: usize = 110;
const GAME_GAIN: usize = 111;
const RETURN_GAIN: usize = 112;
const FPS: usize = 113;
const LAYOUT: usize = 114;
const JITTER: usize = 115;
const STARTUP: usize = 116;
const HIDDEN: usize = 117;
const CLOSE: usize = 118;
const VIDEO: usize = 201;
const BRIDGE: usize = 202;
const NETWORK: usize = 203;
const RESTORE: usize = 119;
const PRESET: usize = 120;
const SOURCE_COLOR: usize = 121;
const TONEMAP: usize = 122;
const OPERATOR: usize = 123;
const PAPER: usize = 124;
const PEAK: usize = 125;
const EXPOSURE: usize = 126;
const SATURATION: usize = 127;
const CONTRAST: usize = 128;
const GAMMA: usize = 129;
const FILTER: usize = 130;
const SHARPNESS: usize = 131;
const DEPTH: usize = 132;
const VSYNC: usize = 133;
const CROP_X: usize = 134;
const CROP_Y: usize = 135;
const CROP_W: usize = 136;
const CROP_H: usize = 137;
const AUDIO_MODE: usize = 138;
const APP_MULTI: usize = 139;
const EXCLUDE_OBS: usize = 140;
const OBS_SOURCE: usize = 141;
const OBS_QUALITY: usize = 143;
const OBS_BUFFERING: usize = 144;
const CURSOR: usize = 145;
const EDGE_ON: usize = 146;
const EDGE_BELOW: usize = 147;
const EDGE_RIGHT: usize = 148;
const APP_SEARCH: usize = 149;
const APP_COUNT: usize = 150;
const MUTE_LOCAL: usize = 151;
const AUDIO_STATS: usize = 152;
const VIDEO_DETAILS: usize = 153;
const OBS_DETAILS: usize = 154;
const OUTPUT_RESOLUTION: usize = 155;
const PROFILE: usize = 156;
const PROFILE_NAME: usize = 157;
const OBS_METRICS: usize = 158;
const PROFILE_SAVE: usize = 220;
const PROFILE_APPLY: usize = 221;
const PROFILE_DELETE: usize = 222;
const DISPLAY_SETTINGS: usize = 223;
const PROFILE_KEEP: usize = 224;
const PROFILE_REVERT: usize = 225;
const TASKBAR_SETTINGS: usize = 226;
const PROFILE_DETAILS: usize = 317;
const PROFILE_CONFIRM: usize = 318;
const MENU_PROFILE_FIRST: usize = 600;
const EDGE_HOME: usize = 210;
const EDGE_STATUS: usize = 311;
const PREVIEW_HOST: usize = 310;
const PREVIEW: usize = 209;
const REFRESH: usize = 205;
const HIDE: usize = 206;
const INPUT: usize = 207;
const ERROR_DETAILS: usize = 208;
const STATUS: usize = 301;
const VIDEO_STATE: usize = 302;
const HDMI_STATE: usize = 303;
const LAN_STATE: usize = 304;
const GAME_PERCENT: usize = 305;
const RETURN_PERCENT: usize = 306;
const WINDOW_LABEL: usize = 307;
const TITLE: usize = 308;
const COPYRIGHT: usize = 309;
const USAGE: usize = 312;
const USAGE_DETAILS: usize = 313;
const OBS_SOURCE_LABEL: usize = 314;
const OBS_QUALITY_LABEL: usize = 315;
const OBS_BUFFERING_LABEL: usize = 316;
const TAB_FIRST: usize = 400;
const MENU_SHOW: usize = 501;
const MENU_STOP: usize = 502;
const MENU_QUIT: usize = 503;
const TRAY_MESSAGE: u32 = WM_APP + 10;
const QUIT_MESSAGE: u32 = WM_APP + 11;
const LAYOUT_MESSAGE: u32 = WM_APP + 12;
const AUDIO_STATS_MESSAGE: u32 = WM_APP + 13;
const TBM_GETPOS: u32 = WM_USER;

struct AppIcons {
    large: HICON,
    small: HICON,
}
impl AppIcons {
    fn load(dpi: u32) -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
        let mut icons = Self {
            large: HICON::default(),
            small: HICON::default(),
        };
        for (icon, width, height) in [
            (&mut icons.large, SM_CXICON, SM_CYICON),
            (&mut icons.small, SM_CXSMICON, SM_CYSMICON),
        ] {
            *icon = HICON(
                unsafe {
                    LoadImageW(
                        HINSTANCE(instance.0),
                        PCWSTR(101usize as *const u16),
                        IMAGE_ICON,
                        GetSystemMetricsForDpi(width, dpi),
                        GetSystemMetricsForDpi(height, dpi),
                        IMAGE_FLAGS(0),
                    )
                }
                .map_err(|e| format!("Không tải được icon ứng dụng: {e}"))?
                .0,
            );
        }
        Ok(icons)
    }
    fn apply(&self, hwnd: HWND) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(self.large.0 as isize),
            );
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(self.small.0 as isize),
            );
        }
    }
}
impl Drop for AppIcons {
    fn drop(&mut self) {
        for icon in [self.large, self.small] {
            if !icon.0.is_null() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

struct ThemeContext {
    handle: HANDLE,
    cookie: usize,
    controls: HMODULE,
}
impl ThemeContext {
    fn activate() -> Result<Self, String> {
        let folder = config::default_path().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&folder)
            .map_err(|e| format!("Không tạo được bộ nhớ giao diện: {e}"))?;
        let path = folder.join("controls-v6.manifest");
        let manifest = include_bytes!("../controls.manifest");
        if std::fs::read(&path).ok().as_deref() != Some(manifest.as_slice()) {
            std::fs::write(&path, manifest)
                .map_err(|e| format!("Không lưu được giao diện Windows: {e}"))?;
        }
        let source = wide(&path.to_string_lossy());
        let context = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            lpSource: PCWSTR(source.as_ptr()),
            ..Default::default()
        };
        let handle = unsafe { CreateActCtxW(&context) }
            .map_err(|e| format!("Không tải được giao diện Windows: {e}"))?;
        let mut cookie = 0;
        if let Err(error) = unsafe { ActivateActCtx(handle, &mut cookie) } {
            unsafe {
                ReleaseActCtx(handle);
            }
            return Err(error.to_string());
        }
        let mut theme = Self {
            handle,
            cookie,
            controls: HMODULE::default(),
        };
        // Load after activation: a static import can remain bound to comctl32 v5.
        theme.controls = unsafe { LoadLibraryW(w!("comctl32.dll")) }.map_err(|e| e.to_string())?;
        let init = unsafe { GetProcAddress(theme.controls, s!("InitCommonControlsEx")) }
            .ok_or("Không tải được điều khiển Windows.")?;
        let init: unsafe extern "system" fn(*const INITCOMMONCONTROLSEX) -> BOOL =
            unsafe { std::mem::transmute(init) };
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
        };
        if !unsafe { init(&classes) }.as_bool() {
            return Err(format!(
                "Không khởi tạo được điều khiển Windows: {}",
                unsafe { GetLastError() }.0
            ));
        }
        Ok(theme)
    }
}
impl Drop for ThemeContext {
    fn drop(&mut self) {
        unsafe {
            if !self.controls.is_invalid() {
                let _ = FreeLibrary(self.controls);
            }
            let _ = DeactivateActCtx(0, self.cookie);
            ReleaseActCtx(self.handle);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Video,
    Audio,
    Connection,
    Settings,
    Monitors,
}
impl Page {
    const ALL: [Self; 5] = [
        Self::Video,
        Self::Audio,
        Self::Connection,
        Self::Settings,
        Self::Monitors,
    ];
    fn title(self) -> &'static str {
        match self {
            Self::Video => "Hình ảnh",
            Self::Audio => "Âm thanh",
            Self::Connection => "Kết nối",
            Self::Settings => "Cài đặt",
            Self::Monitors => "Màn hình",
        }
    }
}
#[derive(Clone, Copy)]
enum Visibility {
    All,
    Main,
    Secondary,
    Apps,
    SingleApp,
    MultipleApps,
    SystemAudio,
    Display,
    Window,
}
#[derive(Clone, Copy)]
enum Font {
    Body,
    Heading,
    Title,
}
struct Item {
    hwnd: HWND,
    id: usize,
    page: Option<Page>,
    visibility: Visibility,
    bounds: [i32; 4],
    stretch: bool,
    font: Font,
}
thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TASKBAR_MESSAGE: Cell<u32> = const { Cell::new(0) };
}
struct State {
    hwnd: HWND,
    pane: HWND,
    config: Config,
    path: PathBuf,
    items: Vec<Item>,
    fonts: [HFONT; 3],
    dpi: u32,
    page: Page,
    scroll: i32,
    displays: Vec<video::DisplayInfo>,
    output_resolutions: Vec<String>,
    windows: Vec<(u32, String, String)>,
    window_values: Vec<String>,
    devices: Vec<audio::AudioDevice>,
    hdmi_rows: Vec<usize>,
    apps: Vec<(u32, String)>,
    video: Option<Job>,
    bridge: Option<Job>,
    network: Option<Job>,
    note: String,
    error: Option<String>,
    closing: bool,
    tray: NOTIFYICONDATAW,
    tray_added: bool,
    icons: AppIcons,
    show_event: HANDLE,
    smoke: bool,
    smoke_step: usize,
    next_label: usize,
    app_images: Vec<String>,
    app_rows: Vec<usize>,
    obs_sources: Vec<String>,
    pending_save: Option<Instant>,
    display_refresh_due: Option<Instant>,
    last_saved: Vec<u8>,
    startup_synced: bool,
    restore_attempted: [bool; 3],
    restore_check: Instant,
    obs_task: Option<std::thread::JoinHandle<Result<obs::PreviewResult, String>>>,
    preview: Option<obs::EmbeddedPreview>,
    obs_metrics: Option<obs::MetricsSampler>,
    obs_metrics_snapshot: obs::RuntimeStats,
    edges: Option<edges::Job>,
    edge_attempted: String,
    usage: Option<usage::Sampler>,
    usage_snapshot: usage::Snapshot,
    queued_profile: Option<display_profiles::Profile>,
    profile_guard: Option<display_profiles::Guard>,
    profile_resume: [bool; 2],
}
fn refreshed_audio_choice(
    previous: &[audio::AudioDevice],
    current: &[audio::AudioDevice],
    selected: &str,
    display_audio_only: bool,
) -> String {
    if selected.is_empty() {
        return String::new();
    }
    if let Some(device) = current
        .iter()
        .find(|device| device.id == selected && (!display_audio_only || device.is_display_audio))
    {
        return device.id.clone();
    }
    let Some(previous) = previous
        .iter()
        .find(|device| device.id == selected && (!display_audio_only || device.is_display_audio))
    else {
        return selected.to_string();
    };
    let mut matches = current
        .iter()
        .filter(|device| device.name == previous.name)
        .filter(|device| !display_audio_only || device.is_display_audio);
    let Some(device) = matches.next() else {
        return selected.to_string();
    };
    if matches.next().is_some() {
        selected.to_string()
    } else {
        device.id.clone()
    }
}
fn hdmi_prompt(selected: &str, selected_available: bool, has_options: bool) -> &'static str {
    if !selected.is_empty() && !selected_available {
        "Đầu ra HDMI đã lưu chưa xuất hiện trong Windows"
    } else if has_options {
        "Chọn đầu ra capture HDMI / DisplayPort"
    } else {
        "Windows chưa nhận đầu ra HDMI / DisplayPort"
    }
}
#[cfg(test)]
mod audio_choice_tests {
    use super::*;

    fn device(id: &str, name: &str, is_display_audio: bool) -> audio::AudioDevice {
        audio::AudioDevice {
            id: id.into(),
            name: name.into(),
            is_default: false,
            is_display_audio,
        }
    }

    #[test]
    fn refresh_rebinds_only_unique_names_and_preserves_unavailable_selection() {
        let old = [device("old-hdmi", "Capture Audio", true)];
        let current = [
            device("new-hdmi", "Capture Audio", true),
            device("usb", "USB speakers", false),
        ];

        assert_eq!(
            refreshed_audio_choice(&old, &current, "old-hdmi", true),
            "new-hdmi"
        );
        assert_eq!(refreshed_audio_choice(&old, &current, "usb", false), "usb");
        assert_eq!(
            refreshed_audio_choice(&old, &current, "missing", true),
            "missing"
        );
        assert_eq!(refreshed_audio_choice(&old, &current, "usb", true), "usb");

        let ambiguous = [
            device("capture-a", "Capture Audio", true),
            device("capture-b", "Capture Audio", true),
        ];
        assert_eq!(
            refreshed_audio_choice(&old, &ambiguous, "old-hdmi", true),
            "old-hdmi"
        );
    }
}
fn secondary_video_bounds(id: usize, width: i32, height: i32, wide: bool) -> Option<[i32; 4]> {
    let (source_width, quality_x, quality_width, buffer_x, buffer_width, row_y) = if wide {
        let source = (width - 24) * 42 / 100;
        let quality = (width - 24) * 34 / 100;
        (
            source,
            source + 12,
            quality,
            source + quality + 24,
            width - source - quality - 24,
            0,
        )
    } else {
        let quality = (width - 12) * 60 / 100;
        (width, 0, quality, quality + 12, width - quality - 12, 54)
    };
    let toolbar = if wide { 64 } else { 116 };
    let top = if wide { 144 } else { 232 };
    Some(match id {
        OBS_SOURCE_LABEL => [0, 0, source_width, 22],
        OBS_SOURCE => [0, 24, source_width, 30],
        OBS_QUALITY_LABEL => [quality_x, row_y, quality_width, 22],
        OBS_QUALITY => [quality_x, row_y + 24, quality_width, 30],
        OBS_BUFFERING_LABEL => [buffer_x, row_y, buffer_width, 22],
        OBS_BUFFERING => [buffer_x, row_y + 24, buffer_width, 30],
        PREVIEW => [0, toolbar, 164, 36],
        OBS_DETAILS if wide => [176, toolbar + 7, (width - 176).max(90), 26],
        OBS_DETAILS => [0, toolbar + 44, width, 26],
        OBS_METRICS if wide => [0, toolbar + 34, width, 42],
        OBS_METRICS => [0, toolbar + 70, width, 42],
        PREVIEW_HOST => [0, top, width, (height - top).max(96)],
        _ => return None,
    })
}
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn control(hwnd: HWND, id: usize) -> HWND {
    unsafe {
        GetDlgItem(hwnd, id as i32).unwrap_or_else(|_| {
            let pane = GetDlgItem(hwnd, PANE as i32).unwrap_or_default();
            GetDlgItem(pane, id as i32).unwrap_or_default()
        })
    }
}
fn set_text(hwnd: HWND, id: usize, value: &str) {
    if text(hwnd, id) == value {
        return;
    }
    unsafe {
        let _ = SetWindowTextW(control(hwnd, id), PCWSTR(wide(value).as_ptr()));
    }
}
fn text(hwnd: HWND, id: usize) -> String {
    let mut buffer = [0u16; 4096];
    let length = unsafe { GetWindowTextW(control(hwnd, id), &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}
fn index(hwnd: HWND, id: usize) -> Option<usize> {
    let value = unsafe { SendMessageW(control(hwnd, id), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
    (value >= 0).then_some(value as usize)
}
fn picked(hwnd: HWND, id: usize) -> Option<usize> {
    index(hwnd, id)?.checked_sub(1)
}
fn select(hwnd: HWND, id: usize, value: usize) {
    unsafe {
        SendMessageW(control(hwnd, id), CB_SETCURSEL, WPARAM(value), LPARAM(0));
    }
}
fn fill(hwnd: HWND, id: usize, labels: &[String]) {
    unsafe {
        let child = control(hwnd, id);
        SendMessageW(child, WM_SETREDRAW, WPARAM(0), LPARAM(0));
        SendMessageW(child, CB_RESETCONTENT, WPARAM(0), LPARAM(0));
        for label in labels {
            SendMessageW(
                child,
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(wide(label).as_ptr() as isize),
            );
        }
        SendMessageW(child, WM_SETREDRAW, WPARAM(1), LPARAM(0));
        let _ = InvalidateRect(child, None, true);
    }
}
fn choices(hwnd: HWND, id: usize, prompt: &str, labels: &[String], selected: Option<usize>) {
    let mut list = Vec::with_capacity(labels.len() + 1);
    list.push(prompt.into());
    list.extend_from_slice(labels);
    fill(hwnd, id, &list);
    select(hwnd, id, selected.map_or(0, |v| v + 1));
}
fn checked(hwnd: HWND, id: usize) -> bool {
    unsafe {
        SendMessageW(control(hwnd, id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0
            == BST_CHECKED.0 as isize
    }
}
fn check(hwnd: HWND, id: usize, value: bool) {
    unsafe {
        SendMessageW(
            control(hwnd, id),
            BM_SETCHECK,
            WPARAM(if value {
                BST_CHECKED.0
            } else {
                BST_UNCHECKED.0
            } as usize),
            LPARAM(0),
        );
    }
}
fn gain(hwnd: HWND, id: usize) -> f32 {
    unsafe {
        SendMessageW(control(hwnd, id), TBM_GETPOS, WPARAM(0), LPARAM(0))
            .0
            .clamp(0, (config::MAX_AUDIO_GAIN * 100.0) as isize) as f32
            / 100.0
    }
}
pub fn application_windows() -> Vec<(u32, String, String)> {
    unsafe extern "system" fn callback(hwnd: HWND, param: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        let mut title = [0u16; 512];
        let mut pid = 0;
        let count = GetWindowTextW(hwnd, &mut title);
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if count > 0 && pid != std::process::id() {
            let items = &mut *(param.0 as *mut Vec<(u32, String, String)>);
            items.push((
                pid,
                String::from_utf16_lossy(&title[..count as usize]),
                format!("window:{}", hwnd.0 as usize),
            ));
        }
        true.into()
    }
    let mut items = Vec::<(u32, String, String)>::new();
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut items as *mut _ as isize));
    }
    items
}
fn fullscreen_window(key: &str) -> bool {
    let Some(raw) = key
        .strip_prefix("window:")
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return false;
    };
    unsafe {
        let hwnd = HWND(raw as *mut _);
        let mut rect = RECT::default();
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetWindowRect(hwnd, &mut rect).is_err()
            || !GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .as_bool()
        {
            return false;
        }
        let screen = monitor.rcMonitor;
        rect.left <= screen.left + 2
            && rect.top <= screen.top + 2
            && rect.right >= screen.right - 2
            && rect.bottom >= screen.bottom - 2
    }
}
impl State {
    fn scale(&self, value: i32) -> i32 {
        ((value as i64 * self.dpi as i64 + 48) / 96) as i32
    }
    fn unscale(&self, value: i32) -> i32 {
        (value as i64 * 96 / self.dpi as i64) as i32
    }
    fn busy(&self) -> bool {
        self.video.is_some()
            || self.bridge.is_some()
            || self.network.is_some()
            || self.obs_task.is_some()
            || self.edges.is_some()
    }
    fn visible(&self, item: &Item) -> bool {
        if matches!(item.id, PROFILE_KEEP | PROFILE_REVERT) && self.profile_guard.is_none() {
            return false;
        }
        if !edges::AVAILABLE
            && matches!(
                item.id,
                EDGE_ON | EDGE_BELOW | EDGE_RIGHT | EDGE_STATUS | EDGE_HOME
            )
        {
            return false;
        }
        if item.page.is_some_and(|page| page != self.page) {
            return false;
        }
        match item.visibility {
            Visibility::All => true,
            Visibility::Main => self.config.role == Role::Gaming,
            Visibility::Secondary => self.config.role == Role::Secondary,
            Visibility::Apps => {
                self.config.role == Role::Secondary
                    && self.config.audio_source != AudioSource::System
            }
            Visibility::SingleApp => {
                self.config.role == Role::Secondary
                    && self.config.audio_source == AudioSource::Single
            }
            Visibility::MultipleApps => {
                self.config.role == Role::Secondary
                    && self.config.audio_source == AudioSource::Multiple
            }
            Visibility::SystemAudio => {
                self.config.role == Role::Secondary
                    && self.config.audio_source == AudioSource::System
            }
            Visibility::Display => {
                self.config.role == Role::Gaming && self.config.capture_mode == CaptureMode::Display
            }
            Visibility::Window => {
                self.config.role == Role::Gaming && self.config.capture_mode != CaptureMode::Display
            }
        }
    }
    fn make_fonts(&mut self) {
        let old = self.fonts;
        self.fonts = [15, 18, 23].map(|height| unsafe {
            CreateFontW(
                -self.scale(height),
                0,
                0,
                0,
                if height == 15 { 400 } else { 600 },
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32,
                w!("Segoe UI"),
            )
        });
        for item in &self.items {
            unsafe {
                SendMessageW(
                    item.hwnd,
                    WM_SETFONT,
                    WPARAM(self.fonts[item.font as usize].0 as usize),
                    LPARAM(1),
                );
            }
        }
        for font in old {
            if !font.is_invalid() {
                unsafe {
                    let _ = DeleteObject(font);
                }
            }
        }
    }
    fn item(
        &mut self,
        id: usize,
        page: Option<Page>,
        visibility: Visibility,
        class: PCWSTR,
        title: &str,
        style: WINDOW_STYLE,
        bounds: [i32; 4],
        stretch: bool,
        font: Font,
    ) -> Result<(), String> {
        let parent = if page.is_some() { self.pane } else { self.hwnd };
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(wide(title).as_ptr()),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                parent,
                HMENU(id as *mut _),
                HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0),
                None,
            )
        }
        .map_err(|e| format!("Không tạo được giao diện: {e}"))?;
        unsafe {
            if id != APP_MULTI && id != PREVIEW_HOST {
                let combo = class
                    .to_string()
                    .unwrap_or_default()
                    .eq_ignore_ascii_case("COMBOBOX");
                if !SetWindowSubclass(
                    hwnd,
                    Some(wheel_control),
                    usize::from(combo),
                    self.hwnd.0 as usize,
                )
                .as_bool()
                {
                    let _ = DestroyWindow(hwnd);
                    return Err("Không thiết lập được cuộn trang cho ô điều khiển.".into());
                }
            }
            let _ = SetWindowTheme(hwnd, w!("Explorer"), None);
        }
        self.items.push(Item {
            hwnd,
            id,
            page,
            visibility,
            bounds,
            stretch,
            font,
        });
        Ok(())
    }
    fn label(
        &mut self,
        page: Page,
        visibility: Visibility,
        text: &str,
        y: i32,
        font: Font,
    ) -> Result<(), String> {
        self.next_label += 1;
        self.item(
            self.next_label,
            Some(page),
            visibility,
            w!("STATIC"),
            text,
            WINDOW_STYLE(0),
            [0, y, 760, 28],
            true,
            font,
        )
    }
    fn row(
        &mut self,
        page: Page,
        visibility: Visibility,
        id: usize,
        title: &str,
        y: i32,
        class: PCWSTR,
        style: WINDOW_STYLE,
    ) -> Result<(), String> {
        self.next_label += 1;
        let label_id = match id {
            OBS_SOURCE => OBS_SOURCE_LABEL,
            OBS_QUALITY => OBS_QUALITY_LABEL,
            OBS_BUFFERING => OBS_BUFFERING_LABEL,
            _ => self.next_label,
        };
        self.item(
            label_id,
            Some(page),
            visibility,
            w!("STATIC"),
            title,
            WINDOW_STYLE(0),
            [0, y + 5, 164, 24],
            false,
            Font::Body,
        )?;
        self.item(
            id,
            Some(page),
            visibility,
            class,
            "",
            WS_TABSTOP | style,
            [176, y, 616, 30],
            true,
            Font::Body,
        )
    }
    fn combo(
        &mut self,
        page: Page,
        visibility: Visibility,
        id: usize,
        title: &str,
        y: i32,
    ) -> Result<(), String> {
        self.row(
            page,
            visibility,
            id,
            title,
            y,
            w!("COMBOBOX"),
            WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
        )
    }
    fn button(
        &mut self,
        page: Page,
        visibility: Visibility,
        id: usize,
        title: &str,
        y: i32,
        width: i32,
    ) -> Result<(), String> {
        self.item(
            id,
            Some(page),
            visibility,
            w!("BUTTON"),
            title,
            WS_TABSTOP,
            [176, y, width, 36],
            false,
            Font::Body,
        )
    }
    fn slider(
        &mut self,
        id: usize,
        percentage: usize,
        title: &str,
        y: i32,
        value: f32,
    ) -> Result<(), String> {
        self.row(
            Page::Audio,
            Visibility::Main,
            id,
            title,
            y,
            w!("msctls_trackbar32"),
            WINDOW_STYLE(TBS_NOTICKS),
        )?;
        self.items.last_mut().unwrap().bounds[2] -= 72;
        self.item(
            percentage,
            Some(Page::Audio),
            Visibility::Main,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            [736, y + 5, 56, 24],
            false,
            Font::Body,
        )?;
        unsafe {
            SendMessageW(
                control(self.hwnd, id),
                TBM_SETRANGE,
                WPARAM(0),
                LPARAM(((config::MAX_AUDIO_GAIN * 100.0) as isize) << 16),
            );
            SendMessageW(
                control(self.hwnd, id),
                TBM_SETPOS,
                WPARAM(1),
                LPARAM((value * 100.0).round() as isize),
            );
        }
        Ok(())
    }
    fn build(&mut self) -> Result<(), String> {
        self.item(
            TITLE,
            None,
            Visibility::All,
            w!("STATIC"),
            "Naqex Mirror",
            WINDOW_STYLE(0),
            [24, 18, 300, 34],
            false,
            Font::Title,
        )?;
        self.item(
            ROLE,
            None,
            Visibility::All,
            w!("COMBOBOX"),
            "",
            WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
            [532, 20, 176, 30],
            false,
            Font::Body,
        )?;
        self.item(
            REFRESH,
            None,
            Visibility::All,
            w!("BUTTON"),
            "Làm mới",
            WS_TABSTOP,
            [724, 20, 112, 34],
            false,
            Font::Body,
        )?;
        for (i, page) in Page::ALL.iter().enumerate() {
            self.item(
                TAB_FIRST + i,
                None,
                Visibility::All,
                w!("BUTTON"),
                page.title(),
                WS_TABSTOP | WINDOW_STYLE((BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32),
                [24 + i as i32 * 206, 76, 194, 36],
                false,
                Font::Body,
            )?;
        }
        self.item(
            STATUS,
            None,
            Visibility::All,
            w!("STATIC"),
            "Sẵn sàng",
            WINDOW_STYLE(0),
            [24, 0, 470, 40],
            true,
            Font::Body,
        )?;
        self.item(
            USAGE,
            None,
            Visibility::All,
            w!("STATIC"),
            "Mirror · Đang đọc tài nguyên…",
            WINDOW_STYLE(0),
            [24, 0, 800, 24],
            true,
            Font::Body,
        )?;
        self.item(
            ERROR_DETAILS,
            None,
            Visibility::All,
            w!("BUTTON"),
            "Xem lỗi",
            WS_TABSTOP,
            [0, 0, 92, 34],
            false,
            Font::Body,
        )?;
        self.item(
            HIDE,
            None,
            Visibility::All,
            w!("BUTTON"),
            "Thu xuống khay",
            WS_TABSTOP,
            [0, 0, 156, 34],
            false,
            Font::Body,
        )?;
        self.label(
            Page::Video,
            Visibility::Main,
            "Nguồn và đầu ra",
            0,
            Font::Heading,
        )?;
        self.combo(Page::Video, Visibility::Main, MODE, "Nguồn ghi", 48)?;
        self.combo(
            Page::Video,
            Visibility::Display,
            DISPLAY,
            "Màn hình nguồn",
            100,
        )?;
        self.item(
            WINDOW_LABEL,
            Some(Page::Video),
            Visibility::Window,
            w!("STATIC"),
            "Cửa sổ nguồn",
            WINDOW_STYLE(0),
            [0, 105, 164, 24],
            false,
            Font::Body,
        )?;
        self.item(
            WINDOW,
            Some(Page::Video),
            Visibility::Window,
            w!("COMBOBOX"),
            "",
            WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
            [176, 100, 616, 30],
            true,
            Font::Body,
        )?;
        self.combo(Page::Video, Visibility::Main, TARGET, "Màn hình xuất", 152)?;
        self.combo(Page::Video, Visibility::Main, LAYOUT, "Cách hiển thị", 204)?;
        self.combo(
            Page::Video,
            Visibility::Main,
            OUTPUT_RESOLUTION,
            "Độ phân giải HDMI",
            256,
        )?;
        self.combo(Page::Video, Visibility::Main, FPS, "FPS xuất HDMI", 308)?;
        self.item(
            VIDEO_DETAILS,
            Some(Page::Video),
            Visibility::Main,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            [0, 348, 792, 28],
            true,
            Font::Body,
        )?;
        self.button(
            Page::Video,
            Visibility::Main,
            VIDEO,
            "Bắt đầu truyền hình",
            312,
            190,
        )?;
        self.item(
            VIDEO_STATE,
            Some(Page::Video),
            Visibility::Main,
            w!("STATIC"),
            "Đã dừng",
            WINDOW_STYLE(0),
            [386, 320, 310, 24],
            true,
            Font::Body,
        )?;
        self.label(
            Page::Audio,
            Visibility::Main,
            "Âm thanh HDMI",
            0,
            Font::Heading,
        )?;
        self.combo(Page::Audio, Visibility::Main, HDMI, "Đầu ra HDMI", 48)?;
        self.slider(
            GAME_GAIN,
            GAME_PERCENT,
            "Âm lượng",
            100,
            self.config.game_gain,
        )?;
        self.button(
            Page::Audio,
            Visibility::Main,
            BRIDGE,
            "Truyền qua HDMI",
            152,
            190,
        )?;
        self.item(
            HDMI_STATE,
            Some(Page::Audio),
            Visibility::Main,
            w!("STATIC"),
            "Đã dừng",
            WINDOW_STYLE(0),
            [386, 160, 310, 24],
            true,
            Font::Body,
        )?;
        self.label(
            Page::Audio,
            Visibility::Main,
            "Âm thanh từ máy streaming",
            224,
            Font::Heading,
        )?;
        self.combo(Page::Audio, Visibility::Main, LISTEN, "Loa / tai nghe", 272)?;
        self.slider(
            RETURN_GAIN,
            RETURN_PERCENT,
            "Âm lượng",
            324,
            self.config.return_gain,
        )?;
        self.label(
            Page::Audio,
            Visibility::Secondary,
            "Gửi âm thanh về máy gaming",
            0,
            Font::Heading,
        )?;
        self.combo(
            Page::Audio,
            Visibility::Secondary,
            AUDIO_MODE,
            "Nguồn âm thanh",
            48,
        )?;
        self.row(
            Page::Audio,
            Visibility::Apps,
            APP_SEARCH,
            "Tìm ứng dụng",
            100,
            w!("EDIT"),
            WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        self.combo(Page::Audio, Visibility::SingleApp, APP, "Ứng dụng", 152)?;
        self.item(
            APP_MULTI,
            Some(Page::Audio),
            Visibility::MultipleApps,
            w!("LISTBOX"),
            "",
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | WINDOW_STYLE((LBS_MULTIPLESEL | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32),
            [176, 152, 616, 208],
            true,
            Font::Body,
        )?;
        self.item(
            APP_COUNT,
            Some(Page::Audio),
            Visibility::MultipleApps,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            [176, 372, 616, 24],
            true,
            Font::Body,
        )?;
        self.item(
            EXCLUDE_OBS,
            Some(Page::Audio),
            Visibility::SystemAudio,
            w!("BUTTON"),
            "Loại âm thanh OBS khi gửi toàn máy",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 100, 616, 28],
            true,
            Font::Body,
        )?;
        self.item(
            MUTE_LOCAL,
            Some(Page::Audio),
            Visibility::Secondary,
            w!("BUTTON"),
            "Tắt tiếng máy streaming khi gửi",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 206, 616, 28],
            true,
            Font::Body,
        )?;
        self.button(
            Page::Audio,
            Visibility::All,
            NETWORK,
            "Nhận âm thanh",
            376,
            190,
        )?;
        self.item(
            LAN_STATE,
            Some(Page::Audio),
            Visibility::All,
            w!("STATIC"),
            "Đã dừng",
            WINDOW_STYLE(0),
            [386, 384, 310, 24],
            true,
            Font::Body,
        )?;
        self.item(
            AUDIO_STATS,
            Some(Page::Audio),
            Visibility::All,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            [176, 428, 616, 100],
            true,
            Font::Body,
        )?;
        self.label(
            Page::Connection,
            Visibility::All,
            "Kết nối âm thanh",
            0,
            Font::Heading,
        )?;
        self.row(
            Page::Connection,
            Visibility::All,
            BIND,
            "Máy này · IP:cổng",
            48,
            w!("EDIT"),
            WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        self.row(
            Page::Connection,
            Visibility::All,
            PEER,
            "Máy kia · IP:cổng",
            100,
            w!("EDIT"),
            WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        self.row(
            Page::Connection,
            Visibility::All,
            JITTER,
            "Bộ đệm (ms)",
            152,
            w!("EDIT"),
            WS_BORDER | WINDOW_STYLE((ES_NUMBER | ES_AUTOHSCROLL) as u32),
        )?;
        self.label(
            Page::Connection,
            Visibility::All,
            "Chuột và bàn phím",
            228,
            Font::Heading,
        )?;
        self.button(
            Page::Connection,
            Visibility::All,
            INPUT,
            "Mở Mouse Without Borders",
            276,
            270,
        )?;
        self.item(
            EDGE_ON,
            Some(Page::Connection),
            Visibility::All,
            w!("BUTTON"),
            "Chuyển chuột theo màn hình (thử nghiệm)",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 328, 616, 28],
            true,
            Font::Body,
        )?;
        self.combo(
            Page::Connection,
            Visibility::Main,
            EDGE_BELOW,
            "Máy streaming nằm dưới",
            380,
        )?;
        self.combo(
            Page::Connection,
            Visibility::Main,
            EDGE_RIGHT,
            "Máy streaming ở bên phải",
            432,
        )?;
        self.item(
            EDGE_STATUS,
            Some(Page::Connection),
            Visibility::All,
            w!("STATIC"),
            "Đã tắt",
            WINDOW_STYLE(0),
            [176, 484, 616, 28],
            true,
            Font::Body,
        )?;
        self.button(
            Page::Connection,
            Visibility::All,
            EDGE_HOME,
            "Về máy gaming",
            536,
            220,
        )?;
        self.label(
            Page::Settings,
            Visibility::All,
            "Khởi động và chạy nền",
            0,
            Font::Heading,
        )?;
        self.item(
            STARTUP,
            Some(Page::Settings),
            Visibility::All,
            w!("BUTTON"),
            "Khởi động cùng Windows",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [0, 48, 760, 30],
            true,
            Font::Body,
        )?;
        self.item(
            HIDDEN,
            Some(Page::Settings),
            Visibility::All,
            w!("BUTTON"),
            "Khởi động ẩn dưới khay hệ thống",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [0, 94, 760, 30],
            true,
            Font::Body,
        )?;
        self.combo(
            Page::Settings,
            Visibility::All,
            CLOSE,
            "Khi bấm nút đóng (X)",
            152,
        )?;
        self.label(
            Page::Settings,
            Visibility::All,
            concat!("Naqex Mirror ", env!("CARGO_PKG_VERSION")),
            248,
            Font::Heading,
        )?;
        self.item(
            COPYRIGHT,
            Some(Page::Settings),
            Visibility::All,
            w!("STATIC"),
            "Dựa trên RitschyMirror · © 2026 RitschyRigz · MIT",
            WINDOW_STYLE(0),
            [0, 286, 792, 28],
            true,
            Font::Body,
        )?;
        self.item(
            USAGE_DETAILS,
            Some(Page::Settings),
            Visibility::All,
            w!("STATIC"),
            &self.usage_snapshot.details(),
            WINDOW_STYLE(0),
            [0, 330, 792, 88],
            true,
            Font::Body,
        )?;
        self.item(
            RESTORE,
            Some(Page::Settings),
            Visibility::All,
            w!("BUTTON"),
            "Khôi phục các luồng đang bật khi mở ứng dụng",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [0, 202, 792, 30],
            true,
            Font::Body,
        )?;
        self.label(
            Page::Video,
            Visibility::Main,
            "Chất lượng và màu sắc · đầu ra SDR",
            390,
            Font::Heading,
        )?;
        for (id, title, y) in [
            (PRESET, "Bộ lọc nhanh", 438),
            (SOURCE_COLOR, "Nguồn màu", 490),
            (OPERATOR, "Chuyển HDR → SDR", 542),
            (FILTER, "Bộ lọc ảnh", 594),
            (DEPTH, "Độ sâu màu SDR", 646),
        ] {
            self.combo(Page::Video, Visibility::Main, id, title, y)?;
        }
        self.item(
            TONEMAP,
            Some(Page::Video),
            Visibility::Main,
            w!("BUTTON"),
            "Bật chuyển HDR sang SDR",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 698, 616, 28],
            true,
            Font::Body,
        )?;
        self.item(
            VSYNC,
            Some(Page::Video),
            Visibility::Main,
            w!("BUTTON"),
            "Đồng bộ khung hình (VSync)",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 742, 616, 28],
            true,
            Font::Body,
        )?;
        for (id, title, y) in [
            (PAPER, "Trắng SDR (nit)", 794),
            (PEAK, "Đỉnh nguồn HDR (nit)", 846),
            (EXPOSURE, "Phơi sáng (EV)", 898),
            (SATURATION, "Độ bão hòa", 950),
            (CONTRAST, "Độ tương phản", 1002),
            (GAMMA, "Gamma", 1054),
            (SHARPNESS, "Độ sắc nét (0–1)", 1106),
            (CROP_X, "Cắt · trái (%)", 1158),
            (CROP_Y, "Cắt · trên (%)", 1210),
            (CROP_W, "Cắt · rộng (%)", 1262),
            (CROP_H, "Cắt · cao (%)", 1314),
        ] {
            self.row(
                Page::Video,
                Visibility::Main,
                id,
                title,
                y,
                w!("EDIT"),
                WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            )?;
        }
        self.combo(
            Page::Video,
            Visibility::Secondary,
            OBS_SOURCE,
            "Nguồn OBS",
            0,
        )?;
        self.button(
            Page::Video,
            Visibility::Secondary,
            PREVIEW,
            "Mở xem trước",
            152,
            220,
        )?;
        self.combo(
            Page::Video,
            Visibility::Secondary,
            OBS_QUALITY,
            "Độ phân giải / FPS",
            48,
        )?;
        self.combo(
            Page::Video,
            Visibility::Secondary,
            OBS_BUFFERING,
            "Bộ đệm",
            100,
        )?;
        self.item(
            OBS_DETAILS,
            Some(Page::Video),
            Visibility::Secondary,
            w!("STATIC"),
            "Chưa đọc cấu hình OBS",
            WINDOW_STYLE(0),
            [0, 200, 792, 28],
            true,
            Font::Body,
        )?;
        self.item(
            OBS_METRICS,
            Some(Page::Video),
            Visibility::Secondary,
            w!("STATIC"),
            "Đang chờ số liệu OBS…",
            WINDOW_STYLE(0),
            [0, 234, 792, 42],
            true,
            Font::Body,
        )?;
        self.item(
            PREVIEW_HOST,
            Some(Page::Video),
            Visibility::Secondary,
            w!("STATIC"),
            "Chưa mở xem trước",
            WS_CLIPCHILDREN | WS_BORDER,
            [0, 240, 792, 360],
            true,
            Font::Body,
        )?;
        self.item(
            CURSOR,
            Some(Page::Video),
            Visibility::Main,
            w!("BUTTON"),
            "Hiện con trỏ chuột",
            WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            [176, 354, 616, 28],
            true,
            Font::Body,
        )?;
        for item in &mut self.items {
            if item.page == Some(Page::Video)
                && matches!(item.visibility, Visibility::Main)
                && (item.bounds[1] >= 390 || matches!(item.id, VIDEO | VIDEO_STATE | CURSOR))
            {
                item.bounds[1] += 84;
            }
        }
        self.combo(Page::Monitors, Visibility::All, PROFILE, "Hồ sơ đã lưu", 0)?;
        self.row(
            Page::Monitors,
            Visibility::All,
            PROFILE_NAME,
            "Tên hồ sơ",
            52,
            w!("EDIT"),
            WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        )?;
        for (id, title, x, y, width) in [
            (PROFILE_APPLY, "Áp dụng", 0, 106, 112),
            (PROFILE_SAVE, "Lưu hiện tại", 124, 106, 136),
            (PROFILE_DELETE, "Xóa", 272, 106, 80),
            (DISPLAY_SETTINGS, "Cấu hình Windows", 0, 154, 188),
            (TASKBAR_SETTINGS, "Taskbar · Windhawk", 200, 154, 188),
            (PROFILE_KEEP, "Giữ bố cục", 0, 248, 136),
            (PROFILE_REVERT, "Hoàn tác", 148, 248, 112),
        ] {
            self.item(
                id,
                Some(Page::Monitors),
                Visibility::All,
                w!("BUTTON"),
                title,
                WS_TABSTOP,
                [x, y, width, 36],
                false,
                Font::Body,
            )?;
        }
        self.item(
            PROFILE_CONFIRM,
            Some(Page::Monitors),
            Visibility::All,
            w!("STATIC"),
            "Chỉ các màn hình trong hồ sơ được bật trên desktop Windows.",
            WINDOW_STYLE(0),
            [0, 202, 792, 38],
            true,
            Font::Body,
        )?;
        self.item(
            PROFILE_DETAILS,
            Some(Page::Monitors),
            Visibility::All,
            w!("STATIC"),
            "",
            WINDOW_STYLE(0),
            [0, 302, 792, 360],
            true,
            Font::Body,
        )?;
        self.profile_choices(None);
        for (id, labels) in [
            (ROLE, vec!["Máy gaming", "Máy streaming"]),
            (MODE, vec!["Màn hình", "Cửa sổ", "Ứng dụng toàn màn hình"]),
            (
                LAYOUT,
                vec!["Giữ tỉ lệ", "Kéo giãn", "Dải phía trên", "Cắt vùng"],
            ),
            (PRESET, vec!["Nhẹ", "Cân bằng", "Tăng nét", "Tùy chỉnh"]),
            (SOURCE_COLOR, vec!["Tự nhận diện", "SDR", "HDR (scRGB)"]),
            (
                OPERATOR,
                vec![
                    "Giữ trắng · nhẹ",
                    "Reinhard theo độ sáng",
                    "Reinhard RGB",
                    "Hable",
                    "ACES",
                ],
            ),
            (
                FILTER,
                vec!["Điểm ảnh · ít lấy mẫu", "Bilinear", "Bilinear + tăng nét"],
            ),
            (DEPTH, vec!["8 bit · khuyên dùng cho card", "10 bit SDR"]),
            (
                AUDIO_MODE,
                vec!["Một ứng dụng", "Nhiều ứng dụng", "Toàn máy"],
            ),
            (
                OBS_QUALITY,
                obs::CAPTURE_PRESETS.iter().map(|v| v.1).collect(),
            ),
            (
                OBS_BUFFERING,
                vec![
                    "Giữ thiết lập OBS",
                    "Tự động",
                    "Tắt · ưu tiên độ trễ",
                    "Bật · ưu tiên ổn định",
                ],
            ),
            (FPS, vec!["30 fps", "60 fps", "120 fps"]),
            (CLOSE, vec!["Thu xuống khay hệ thống", "Thoát ứng dụng"]),
        ] {
            fill(
                self.hwnd,
                id,
                &labels.into_iter().map(str::to_string).collect::<Vec<_>>(),
            );
        }
        select(
            self.hwnd,
            ROLE,
            usize::from(self.config.role == Role::Secondary),
        );
        select(self.hwnd, MODE, self.config.capture_mode as usize);
        select(
            self.hwnd,
            LAYOUT,
            match self.config.layout.as_str() {
                "stretch" => 1,
                "top_strip" => 2,
                "crop_region" => 3,
                _ => 0,
            },
        );
        select(
            self.hwnd,
            FPS,
            match self.config.fps {
                30 => 0,
                120 => 2,
                _ => 1,
            },
        );
        select(self.hwnd, CLOSE, usize::from(!self.config.close_to_tray));
        check(self.hwnd, STARTUP, self.config.start_with_windows);
        check(self.hwnd, HIDDEN, self.config.start_hidden);
        set_text(self.hwnd, BIND, &self.config.network_bind);
        set_text(self.hwnd, PEER, &self.config.network_peer);
        set_text(self.hwnd, JITTER, &self.config.jitter_ms.to_string());
        select(self.hwnd, AUDIO_MODE, self.config.audio_source as usize);
        check(self.hwnd, RESTORE, self.config.resume_on_launch);
        check(self.hwnd, EXCLUDE_OBS, self.config.exclude_obs);
        check(self.hwnd, MUTE_LOCAL, self.config.mute_local_on_send);
        check(self.hwnd, CURSOR, self.config.image.show_cursor);
        check(self.hwnd, EDGE_ON, self.config.edges.enabled);
        select(
            self.hwnd,
            OBS_QUALITY,
            obs::CAPTURE_PRESETS
                .iter()
                .position(|v| v.0 == self.config.obs_quality)
                .unwrap_or(0),
        );
        select(
            self.hwnd,
            OBS_BUFFERING,
            match self.config.obs_buffering.as_str() {
                "auto" => 1,
                "off" => 2,
                "on" => 3,
                _ => 0,
            },
        );
        self.write_image_controls();
        self.make_fonts();
        self.update_gains();
        Ok(())
    }
    fn write_image_controls(&self) {
        let image = &self.config.image;
        select(
            self.hwnd,
            PRESET,
            match image.preset.as_str() {
                "economy" => 0,
                "balanced" => 1,
                "quality" => 2,
                _ => 3,
            },
        );
        select(
            self.hwnd,
            SOURCE_COLOR,
            match image.source_color.as_str() {
                "sdr" => 1,
                "hdr" => 2,
                _ => 0,
            },
        );
        select(
            self.hwnd,
            OPERATOR,
            match image.operator.as_str() {
                "luminance" => 1,
                "reinhard" => 2,
                "hable" => 3,
                "aces" => 4,
                _ => 0,
            },
        );
        select(
            self.hwnd,
            FILTER,
            match image.filter.as_str() {
                "point" => 0,
                "sharp" => 2,
                _ => 1,
            },
        );
        select(self.hwnd, DEPTH, usize::from(image.bit_depth == 10));
        check(self.hwnd, TONEMAP, image.tonemap);
        check(self.hwnd, VSYNC, image.vsync);
        for (id, value) in [
            (PAPER, self.config.paper_white),
            (PEAK, self.config.source_peak),
            (EXPOSURE, image.exposure),
            (SATURATION, image.saturation),
            (CONTRAST, image.contrast),
            (GAMMA, image.gamma),
            (SHARPNESS, image.sharpness),
            (CROP_X, image.crop[0] * 100.0),
            (CROP_Y, image.crop[1] * 100.0),
            (CROP_W, image.crop[2] * 100.0),
            (CROP_H, image.crop[3] * 100.0),
        ] {
            set_text(self.hwnd, id, &format!("{value:.2}"));
        }
    }
    fn window_identity(&self, key: &str) -> config::WindowIdentity {
        let Some((pid, title, _)) = self.windows.iter().find(|v| v.2 == key) else {
            return config::WindowIdentity::default();
        };
        let Some(raw) = key
            .strip_prefix("window:")
            .and_then(|v| v.parse::<usize>().ok())
        else {
            return config::WindowIdentity::default();
        };
        let mut class = [0u16; 256];
        let count = unsafe { GetClassNameW(HWND(raw as *mut _), &mut class) };
        config::WindowIdentity {
            image: config::process_image(*pid).unwrap_or_default(),
            class: String::from_utf16_lossy(&class[..count.max(0) as usize]),
            title: title.clone(),
        }
    }
    fn restore_source(&mut self) {
        for (identity, current) in [
            (
                &self.config.source_monitor_id,
                &mut self.config.source_display,
            ),
            (
                &self.config.target_monitor_id,
                &mut self.config.target_display,
            ),
        ] {
            if !identity.is_empty() {
                current.clear();
                let found: Vec<_> = self
                    .displays
                    .iter()
                    .filter(|d| d.stable_id == *identity)
                    .collect();
                if found.len() == 1 {
                    *current = found[0].name.clone();
                }
            }
        }
        if self.config.capture_mode != CaptureMode::Display
            && !self.config.source_window.image.is_empty()
        {
            self.config.source_display.clear();
            let candidates: Vec<_> = self
                .windows
                .iter()
                .filter(|v| {
                    let identity = self.window_identity(&v.2);
                    identity.image == self.config.source_window.image
                        && identity.class == self.config.source_window.class
                })
                .collect();
            let exact: Vec<_> = candidates
                .iter()
                .filter(|v| v.1 == self.config.source_window.title)
                .collect();
            if exact.len() == 1 {
                self.config.source_display = exact[0].2.clone();
            } else if candidates.len() == 1 {
                self.config.source_display = candidates[0].2.clone();
            }
        }
    }
    fn profile_choices(&mut self, selected: Option<&str>) {
        let profiles = &self.config.display_profiles;
        let selected = selected
            .and_then(|name| profiles.iter().position(|p| p.name == name))
            .or_else(|| (!profiles.is_empty()).then_some(0));
        choices(
            self.hwnd,
            PROFILE,
            "Chọn hồ sơ",
            &profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            selected,
        );
        set_text(
            self.hwnd,
            PROFILE_NAME,
            selected.map(|i| profiles[i].name.as_str()).unwrap_or(""),
        );
        set_text(
            self.hwnd,
            PROFILE_DETAILS,
            &selected.map(|i| profiles[i].summary()).unwrap_or_else(|| {
                "Sắp xếp và bật/tắt màn trong Cấu hình Windows, rồi lưu lại tại đây.".into()
            }),
        );
        let rows = selected.map_or(2, |i| profiles[i].screens.len()) as i32;
        if let Some(item) = self.items.iter_mut().find(|i| i.id == PROFILE_DETAILS) {
            item.bounds[1] = 244;
            item.bounds[3] = (rows * 28 + 16).max(80);
        }
    }
    fn begin_profile(&mut self, profile: display_profiles::Profile) -> Result<(), String> {
        if self.profile_guard.is_some() || self.queued_profile.is_some() {
            return Err("Đang chuyển bố cục màn hình.".into());
        }
        self.flush_save()?;
        profile.validate()?;
        self.profile_choices(Some(&profile.name));
        self.profile_resume = [self.video.is_some(), self.bridge.is_some()];
        for job in [&self.video, &self.bridge].into_iter().flatten() {
            job.request_stop();
        }
        self.restore_attempted[0] = true;
        self.restore_attempted[1] = true;
        self.queued_profile = Some(profile);
        self.set_page(Page::Monitors);
        self.show();
        self.note = "Đang chuyển bố cục…".into();
        Ok(())
    }
    fn finish_profile(&mut self) {
        if let Err(error) = self.refresh() {
            self.error = Some(error);
        }
        for (i, resume) in self.profile_resume.iter().enumerate() {
            self.restore_attempted[i] = !resume;
        }
        // Resume jobs that were active before switching even when sign-in restore is disabled.
        let restore = self.config.resume_on_launch;
        self.config.resume_on_launch = true;
        self.restore_jobs();
        self.config.resume_on_launch = restore;
        self.profile_resume = [false; 2];
    }
    fn poll_profile(&mut self) {
        if self.queued_profile.is_some() && self.video.is_none() && self.bridge.is_none() {
            let profile = self.queued_profile.take().unwrap();
            match display_profiles::Guard::start(&profile) {
                Ok(guard) => self.profile_guard = Some(guard),
                Err(error) => {
                    self.error = Some(error);
                    self.finish_profile();
                }
            }
        }
        let event = self
            .profile_guard
            .as_mut()
            .and_then(display_profiles::Guard::poll);
        if let Some(event) = event {
            match event {
                display_profiles::Event::Ready => {
                    self.show();
                    // Keep the confirmation window reachable when its previous monitor was disabled.
                    unsafe {
                        let monitor =
                            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
                        let mut info = MONITORINFO {
                            cbSize: size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(monitor, &mut info).as_bool() {
                            let _ = SetWindowPos(
                                self.hwnd,
                                None,
                                info.rcWork.left + 24,
                                info.rcWork.top + 24,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER,
                            );
                        }
                    }
                }
                final_event => {
                    self.profile_guard.take();
                    self.note = match final_event {
                        display_profiles::Event::Kept => "Đã giữ bố cục màn hình".into(),
                        display_profiles::Event::Reverted => "Đã khôi phục bố cục cũ".into(),
                        display_profiles::Event::Error(error) => {
                            self.error = Some(error);
                            String::new()
                        }
                        _ => unreachable!(),
                    };
                    self.finish_profile();
                }
            }
            self.layout();
        }
        let confirmation = self
            .profile_guard
            .as_ref()
            .map(|g| {
                if g.ready_at.is_some() {
                    format!("Giữ bố cục này? Tự hoàn tác sau {} giây.", g.seconds_left())
                } else {
                    "Windows đang chuyển bố cục…".into()
                }
            })
            .unwrap_or_else(|| {
                "Chỉ các màn hình trong hồ sơ được bật trên desktop Windows.".into()
            });
        set_text(self.hwnd, PROFILE_CONFIRM, &confirmation);
        let switching = self.queued_profile.is_some() || self.profile_guard.is_some();
        let details_y = if self.profile_guard.is_some() {
            302
        } else {
            244
        };
        if let Some(item) = self.items.iter_mut().find(|i| i.id == PROFILE_DETAILS) {
            if item.bounds[1] != details_y {
                item.bounds[1] = details_y;
                self.layout();
            }
        }
        for id in [
            PROFILE,
            PROFILE_NAME,
            PROFILE_SAVE,
            PROFILE_DELETE,
            PROFILE_APPLY,
            DISPLAY_SETTINGS,
            VIDEO,
            BRIDGE,
            ROLE,
            REFRESH,
        ] {
            if switching {
                unsafe {
                    let _ = EnableWindow(control(self.hwnd, id), false);
                }
            }
        }
        for id in [PROFILE, PROFILE_NAME, PROFILE_SAVE, DISPLAY_SETTINGS] {
            if !switching {
                unsafe {
                    let _ = EnableWindow(control(self.hwnd, id), true);
                }
            }
        }
        for id in [PROFILE_APPLY, PROFILE_DELETE] {
            unsafe {
                let _ = EnableWindow(
                    control(self.hwnd, id),
                    !switching && picked(self.hwnd, PROFILE).is_some(),
                );
            }
        }
        for id in [PROFILE_KEEP, PROFILE_REVERT] {
            unsafe {
                let _ = EnableWindow(
                    control(self.hwnd, id),
                    self.profile_guard
                        .as_ref()
                        .is_some_and(|g| g.ready_at.is_some()),
                );
            }
        }
    }
    fn schedule_save(&mut self) {
        if !self.smoke {
            self.pending_save = Some(Instant::now() + Duration::from_millis(500));
        }
    }
    fn flush_save(&mut self) -> Result<(), String> {
        if self.smoke {
            return Ok(());
        }
        self.read()?;
        let bytes = serde_json::to_vec(&self.config).map_err(|e| e.to_string())?;
        if bytes == self.last_saved {
            self.pending_save = None;
            return Ok(());
        }
        let previous = if self.startup_synced != self.config.start_with_windows {
            let old = startup::command()?;
            startup::apply(self.config.start_with_windows, &self.path)?;
            Some(old)
        } else {
            None
        };
        if let Err(error) = self.config.save(&self.path) {
            if let Some(old) = previous {
                startup::restore(old.as_deref())?;
            }
            return Err(error);
        }
        self.startup_synced = self.config.start_with_windows;
        self.last_saved = bytes;
        self.pending_save = None;
        self.note = "Đã tự lưu".into();
        self.error = None;
        if let Some(job) = &self.video {
            job.update_image(&self.config);
        }
        Ok(())
    }
    fn missing_job_sources(&self, job: usize) -> Vec<&'static str> {
        let mut missing = Vec::new();
        let listening = self
            .devices
            .iter()
            .any(|d| d.id == self.config.listening_device);
        match job {
            0 => {
                if self.config.source_display.is_empty() {
                    missing.push("màn hình/cửa sổ nguồn");
                }
                if self.config.target_display.is_empty() {
                    missing.push("màn hình xuất");
                }
            }
            1 => {
                if !self.devices.iter().any(|d| d.id == self.config.hdmi_device) {
                    missing.push("đầu ra HDMI");
                }
                if !listening {
                    missing.push("loa nghe");
                }
            }
            _ => match self.config.role {
                Role::Gaming if !listening => missing.push("loa nghe"),
                Role::Secondary
                    if self.config.audio_source != AudioSource::System
                        && self.config.return_apps.is_empty() =>
                {
                    missing.push("ứng dụng gửi tiếng")
                }
                _ => {}
            },
        }
        missing
    }
    fn waiting_sources(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.config.resume_on_launch {
            return missing;
        }
        for (i, enabled) in [
            self.config.video_enabled,
            self.config.bridge_enabled,
            self.config.network_enabled,
        ]
        .into_iter()
        .enumerate()
        {
            if !enabled || self.restore_attempted[i] || (i < 2 && self.config.role != Role::Gaming)
            {
                continue;
            }
            for source in self.missing_job_sources(i) {
                if !missing.contains(&source) {
                    missing.push(source);
                }
            }
        }
        missing
    }
    fn restore_jobs(&mut self) {
        if self.smoke || !self.config.resume_on_launch || self.closing {
            return;
        }
        let wanted = [
            self.config.video_enabled,
            self.config.bridge_enabled,
            self.config.network_enabled,
        ];
        for (i, on) in wanted.into_iter().enumerate() {
            if !on || self.restore_attempted[i] {
                continue;
            }
            if !self.missing_job_sources(i).is_empty() {
                continue;
            }
            self.restore_attempted[i] = true;
            let result = match i {
                0 if self.config.role == Role::Gaming => Job::video(&self.config),
                1 if self.config.role == Role::Gaming => Job::bridge(&self.config),
                2 => Job::network(&self.config),
                _ => continue,
            };
            match result {
                Ok(job) => {
                    match i {
                        0 => self.video = Some(job),
                        1 => self.bridge = Some(job),
                        _ => self.network = Some(job),
                    }
                    self.note.clear();
                }
                Err(e) => self.error = Some(e),
            }
        }
    }
    fn source_windows(&mut self) {
        let filtered: Vec<_> = self
            .windows
            .iter()
            .filter(|(_, _, key)| {
                self.config.capture_mode != CaptureMode::Fullscreen || fullscreen_window(key)
            })
            .collect();
        self.window_values = filtered.iter().map(|v| v.2.clone()).collect();
        choices(
            self.hwnd,
            WINDOW,
            if filtered.is_empty() {
                "Không có cửa sổ phù hợp"
            } else {
                "Chọn cửa sổ"
            },
            &filtered.iter().map(|v| v.1.clone()).collect::<Vec<_>>(),
            self.window_values
                .iter()
                .position(|v| *v == self.config.source_display),
        );
        set_text(
            self.hwnd,
            WINDOW_LABEL,
            if self.config.capture_mode == CaptureMode::Fullscreen {
                "Cửa sổ toàn màn hình"
            } else {
                "Cửa sổ nguồn"
            },
        );
    }
    fn output_resolution_choices(&mut self) {
        let target = picked(self.hwnd, TARGET).and_then(|i| self.displays.get(i));
        self.output_resolutions = vec!["native".into()];
        if let Some(display) = target {
            self.output_resolutions
                .extend(video::output_resolutions(&display.name));
        }
        if !self
            .output_resolutions
            .contains(&self.config.output_resolution)
        {
            self.output_resolutions
                .push(self.config.output_resolution.clone());
        }
        let labels: Vec<_> = self
            .output_resolutions
            .iter()
            .map(|resolution| {
                if resolution == "native" {
                    "Giữ độ phân giải Windows".into()
                } else {
                    resolution.replace('x', " × ")
                }
            })
            .collect();
        fill(self.hwnd, OUTPUT_RESOLUTION, &labels);
        select(
            self.hwnd,
            OUTPUT_RESOLUTION,
            self.output_resolutions
                .iter()
                .position(|v| *v == self.config.output_resolution)
                .unwrap_or(0),
        );
    }
    fn refresh(&mut self) -> Result<(), String> {
        self.displays = video::list_displays()?;
        self.refresh_audio_devices()?;
        self.windows = application_windows();
        self.restore_source();
        self.display_choices();
        self.refresh_audio_apps()?;
        self.output_resolution_choices();
        self.obs_sources = obs::sources();
        self.obs_source_choices();
        self.source_windows();
        self.layout();
        Ok(())
    }
    fn refresh_audio_devices(&mut self) -> Result<(), String> {
        if let Some(device) = picked(self.hwnd, HDMI)
            .and_then(|row| self.hdmi_rows.get(row))
            .and_then(|i| self.devices.get(*i))
        {
            self.config.hdmi_device = device.id.clone();
        }
        if let Some(device) = picked(self.hwnd, LISTEN).and_then(|i| self.devices.get(i)) {
            self.config.listening_device = device.id.clone();
        }

        let devices = audio::list_devices()?;
        let hdmi = refreshed_audio_choice(&self.devices, &devices, &self.config.hdmi_device, true);
        let listening = refreshed_audio_choice(
            &self.devices,
            &devices,
            &self.config.listening_device,
            false,
        );
        let changed = hdmi != self.config.hdmi_device || listening != self.config.listening_device;
        self.config.hdmi_device = hdmi;
        self.config.listening_device = listening;
        self.devices = devices;
        self.audio_device_choices();
        self.refresh_audio_gains();
        if changed {
            self.schedule_save();
        }
        Ok(())
    }
    fn audio_device_choices(&mut self) {
        let labels: Vec<_> = self
            .devices
            .iter()
            .map(|d| {
                format!(
                    "{}{}",
                    d.name,
                    if d.is_default {
                        " · Mặc định"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        self.hdmi_choices();
        choices(
            self.hwnd,
            LISTEN,
            "Chọn loa hoặc tai nghe",
            &labels,
            self.devices
                .iter()
                .position(|v| v.id == self.config.listening_device),
        );
    }
    fn refresh_displays(&mut self) -> Result<(), String> {
        let displays = video::list_displays()?;
        if displays == self.displays {
            return Ok(());
        }
        // Retain pending selections using the old row mapping before replacing it.
        if self.config.capture_mode == CaptureMode::Display {
            if let Some(display) = picked(self.hwnd, DISPLAY).and_then(|i| self.displays.get(i)) {
                self.config.source_monitor_id = display.stable_id.clone();
                self.config.source_display = display.name.clone();
            }
        }
        if let Some(display) = picked(self.hwnd, TARGET).and_then(|i| self.displays.get(i)) {
            self.config.target_monitor_id = display.stable_id.clone();
            self.config.target_display = display.name.clone();
        }
        if let Some(resolution) =
            index(self.hwnd, OUTPUT_RESOLUTION).and_then(|i| self.output_resolutions.get(i))
        {
            self.config.output_resolution = resolution.clone();
        }
        self.displays = displays;
        self.restore_source();
        self.display_choices();
        self.output_resolution_choices();
        self.layout();
        Ok(())
    }
    fn display_choices(&self) {
        let labels: Vec<_> = self
            .displays
            .iter()
            .map(|d| {
                format!(
                    "{} · {} · {} × {}{}",
                    d.name.rsplit("DISPLAY").next().unwrap_or("?"),
                    d.label,
                    d.width,
                    d.height,
                    if d.hdr { " · HDR" } else { "" }
                )
            })
            .collect();
        choices(
            self.hwnd,
            DISPLAY,
            "Chọn màn hình",
            &labels,
            self.displays
                .iter()
                .position(|v| v.name == self.config.source_display),
        );
        choices(
            self.hwnd,
            TARGET,
            "Chọn màn hình xuất",
            &labels,
            self.displays
                .iter()
                .position(|v| v.name == self.config.target_display),
        );
        for (id, selected) in [
            (EDGE_BELOW, &self.config.edges.below_monitor_id),
            (EDGE_RIGHT, &self.config.edges.right_monitor_id),
        ] {
            choices(
                self.hwnd,
                id,
                "Không dùng cạnh này",
                &labels,
                self.displays.iter().position(|d| d.stable_id == *selected),
            );
        }
    }
    fn refresh_audio_apps(&mut self) -> Result<(), String> {
        self.audio_device_choices();
        self.apps.clear();
        self.app_images.clear();
        let processes = crate::processes::list()?;
        let mut catalog = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let images_by_pid: std::collections::HashMap<_, _> =
            processes.iter().map(|p| (p.pid, p.image.clone())).collect();
        for process in processes {
            if !seen.insert(process.image.clone())
                || config::validate_audio_process(process.pid).is_err()
            {
                continue;
            }
            let window = self
                .windows
                .iter()
                .find(|v| images_by_pid.get(&v.0) == Some(&process.image));
            let title = window.map(|v| v.1.as_str());
            let name = crate::processes::application_name(&process.image);
            let executable = process.image.rsplit('\\').next().unwrap_or(&process.image);
            let label = match title {
                Some(title) => format!(
                    "{name} · {executable} · {}",
                    title.chars().take(70).collect::<String>()
                ),
                None => format!("{name} · {executable}"),
            };
            catalog.push((
                title.is_none(),
                name.to_lowercase(),
                window.map_or(process.pid, |v| v.0),
                label,
                process.image,
            ));
        }
        for image in &self.config.return_apps {
            if !catalog.iter().any(|v| &v.4 == image) {
                let name = crate::processes::application_name(image);
                catalog.push((
                    true,
                    name.to_lowercase(),
                    0,
                    format!("{name} · Chưa chạy"),
                    image.clone(),
                ));
            }
        }
        catalog.sort_by(|a, b| (&a.0, &a.1, &a.4).cmp(&(&b.0, &b.1, &b.4)));
        for (_, _, pid, label, image) in catalog {
            self.apps.push((pid, label));
            self.app_images.push(image);
        }
        self.filter_apps();
        Ok(())
    }
    fn hdmi_choices(&mut self) {
        self.hdmi_rows = self
            .devices
            .iter()
            .enumerate()
            .filter_map(|(i, device)| device.is_display_audio.then_some(i))
            .collect();
        let labels: Vec<_> = self
            .hdmi_rows
            .iter()
            .map(|i| {
                let device = &self.devices[*i];
                format!(
                    "{}{}",
                    device.name,
                    if device.is_default {
                        " · Mặc định"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        choices(
            self.hwnd,
            HDMI,
            hdmi_prompt(
                &self.config.hdmi_device,
                self.hdmi_rows
                    .iter()
                    .any(|i| self.devices[*i].id == self.config.hdmi_device),
                !self.hdmi_rows.is_empty(),
            ),
            &labels,
            self.hdmi_rows
                .iter()
                .position(|i| self.devices[*i].id == self.config.hdmi_device),
        );
    }
    fn obs_source_choices(&mut self) {
        if !self.config.obs_source.is_empty() && !self.obs_sources.contains(&self.config.obs_source)
        {
            self.obs_sources.push(self.config.obs_source.clone());
        }
        choices(
            self.hwnd,
            OBS_SOURCE,
            "Tự chọn khi OBS chỉ có một nguồn capture",
            &self.obs_sources,
            self.obs_sources
                .iter()
                .position(|v| *v == self.config.obs_source),
        );
    }
    fn read_app_selection(&mut self) {
        match self.config.audio_source {
            AudioSource::Single => {
                if let Some(i) = picked(self.hwnd, APP).and_then(|row| self.app_rows.get(row)) {
                    self.config.return_process_id = self.apps[*i].0;
                    self.config.return_apps = vec![self.app_images[*i].clone()];
                }
            }
            AudioSource::Multiple => {
                for (row, i) in self.app_rows.iter().enumerate() {
                    let image = &self.app_images[*i];
                    let selected = unsafe {
                        SendMessageW(
                            control(self.hwnd, APP_MULTI),
                            LB_GETSEL,
                            WPARAM(row),
                            LPARAM(0),
                        )
                        .0 > 0
                    };
                    if selected {
                        if !self.config.return_apps.contains(image) {
                            self.config.return_apps.push(image.clone());
                        }
                    } else {
                        self.config.return_apps.retain(|v| v != image);
                    }
                }
                self.config.return_process_id = 0;
            }
            AudioSource::System => self.config.return_process_id = 0,
        }
        set_text(
            self.hwnd,
            APP_COUNT,
            &format!("Đã chọn {} ứng dụng", self.config.return_apps.len()),
        );
    }
    fn filter_apps(&mut self) {
        let query = text(self.hwnd, APP_SEARCH).trim().to_lowercase();
        self.app_rows = self
            .apps
            .iter()
            .enumerate()
            .filter(|(i, app)| {
                app.1.to_lowercase().contains(&query) || self.app_images[*i].contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
        let selected = self
            .app_rows
            .iter()
            .position(|i| self.config.return_apps.first() == Some(&self.app_images[*i]));
        let current = self
            .app_images
            .iter()
            .position(|image| self.config.return_apps.first() == Some(image));
        let prompt = if selected.is_none() {
            current.map(|i| format!("Đã chọn: {}", self.apps[i].1))
        } else {
            None
        };
        choices(
            self.hwnd,
            APP,
            prompt.as_deref().unwrap_or(if self.app_rows.is_empty() {
                "Không tìm thấy ứng dụng"
            } else {
                "Chọn ứng dụng"
            }),
            &self
                .app_rows
                .iter()
                .map(|i| self.apps[*i].1.clone())
                .collect::<Vec<_>>(),
            selected,
        );
        unsafe {
            let list = control(self.hwnd, APP_MULTI);
            SendMessageW(list, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            SendMessageW(list, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
            for (row, i) in self.app_rows.iter().enumerate() {
                SendMessageW(
                    list,
                    LB_ADDSTRING,
                    WPARAM(0),
                    LPARAM(wide(&self.apps[*i].1).as_ptr() as isize),
                );
                if self.config.return_apps.contains(&self.app_images[*i]) {
                    SendMessageW(list, LB_SETSEL, WPARAM(1), LPARAM(row as isize));
                }
            }
            SendMessageW(list, WM_SETREDRAW, WPARAM(1), LPARAM(0));
            let _ = InvalidateRect(list, None, true);
        }
        set_text(
            self.hwnd,
            APP_COUNT,
            &format!("Đã chọn {} ứng dụng", self.config.return_apps.len()),
        );
    }
    fn read(&mut self) -> Result<(), String> {
        let previous = self.config.clone();
        if let Err(error) = self.read_inner() {
            self.config = previous;
            return Err(error);
        }
        Ok(())
    }
    fn read_inner(&mut self) -> Result<(), String> {
        self.config.source_display = if self.config.capture_mode == CaptureMode::Display {
            picked(self.hwnd, DISPLAY)
                .and_then(|i| self.displays.get(i))
                .map(|v| v.name.clone())
        } else {
            picked(self.hwnd, WINDOW)
                .and_then(|i| self.window_values.get(i))
                .cloned()
        }
        .unwrap_or_default();
        self.config.target_display = picked(self.hwnd, TARGET)
            .and_then(|i| self.displays.get(i))
            .map(|v| v.name.clone())
            .unwrap_or_default();
        if let Some(resolution) =
            index(self.hwnd, OUTPUT_RESOLUTION).and_then(|i| self.output_resolutions.get(i))
        {
            self.config.output_resolution = resolution.clone();
        }
        if let Some(device) = picked(self.hwnd, HDMI)
            .and_then(|row| self.hdmi_rows.get(row))
            .and_then(|i| self.devices.get(*i))
        {
            self.config.hdmi_device = device.id.clone();
        }
        if let Some(device) = picked(self.hwnd, LISTEN).and_then(|i| self.devices.get(i)) {
            self.config.listening_device = device.id.clone();
        }

        if self.config.capture_mode == CaptureMode::Display {
            if let Some(display) = picked(self.hwnd, DISPLAY).and_then(|i| self.displays.get(i)) {
                self.config.source_monitor_id = display.stable_id.clone();
            }
        } else if !self.config.source_display.is_empty() {
            self.config.source_window = self.window_identity(&self.config.source_display);
        }
        if let Some(display) = picked(self.hwnd, TARGET).and_then(|i| self.displays.get(i)) {
            self.config.target_monitor_id = display.stable_id.clone();
        }
        self.read_app_selection();
        self.config.fps = match index(self.hwnd, FPS) {
            Some(0) => 30,
            Some(2) => 120,
            _ => 60,
        };
        self.config.layout = match index(self.hwnd, LAYOUT) {
            Some(1) => "stretch",
            Some(2) => "top_strip",
            Some(3) => "crop_region",
            _ => "fit",
        }
        .into();
        self.config.network_bind = text(self.hwnd, BIND).trim().into();
        self.config.network_peer = text(self.hwnd, PEER).trim().into();
        self.config.jitter_ms = text(self.hwnd, JITTER)
            .trim()
            .parse()
            .map_err(|_| "Nhập bộ đệm từ 10 đến 200 ms.".to_string())?;
        self.config.game_gain = gain(self.hwnd, GAME_GAIN);
        self.config.return_gain = gain(self.hwnd, RETURN_GAIN);
        self.config.start_with_windows = checked(self.hwnd, STARTUP);
        self.config.start_hidden = checked(self.hwnd, HIDDEN);
        self.config.close_to_tray = index(self.hwnd, CLOSE) == Some(0);
        self.config.resume_on_launch = checked(self.hwnd, RESTORE);
        self.config.exclude_obs = checked(self.hwnd, EXCLUDE_OBS);
        self.config.mute_local_on_send = checked(self.hwnd, MUTE_LOCAL);
        self.config.obs_source = picked(self.hwnd, OBS_SOURCE)
            .and_then(|i| self.obs_sources.get(i))
            .cloned()
            .unwrap_or_default();
        self.config.image.show_cursor = checked(self.hwnd, CURSOR);
        self.config.edges.enabled = checked(self.hwnd, EDGE_ON);
        for (id, selected) in [
            (EDGE_BELOW, &mut self.config.edges.below_monitor_id),
            (EDGE_RIGHT, &mut self.config.edges.right_monitor_id),
        ] {
            if let Some(d) = picked(self.hwnd, id).and_then(|i| self.displays.get(i)) {
                *selected = d.stable_id.clone();
            }
        }
        self.config.obs_quality = obs::CAPTURE_PRESETS
            .get(index(self.hwnd, OBS_QUALITY).unwrap_or(0))
            .map_or("keep", |v| v.0)
            .into();
        self.config.obs_buffering = match index(self.hwnd, OBS_BUFFERING) {
            Some(1) => "auto",
            Some(2) => "off",
            Some(3) => "on",
            _ => "keep",
        }
        .into();
        let number = |id| {
            text(self.hwnd, id)
                .trim()
                .replace(',', ".")
                .parse::<f32>()
                .map_err(|_| "Thông số đang nhập chưa phải số hợp lệ.".to_string())
        };
        self.config.paper_white = number(PAPER)?;
        self.config.source_peak = number(PEAK)?;
        self.config.image.preset = match index(self.hwnd, PRESET) {
            Some(0) => "economy",
            Some(1) => "balanced",
            Some(2) => "quality",
            _ => "custom",
        }
        .into();
        self.config.image.source_color = match index(self.hwnd, SOURCE_COLOR) {
            Some(1) => "sdr",
            Some(2) => "hdr",
            _ => "auto",
        }
        .into();
        self.config.image.operator = match index(self.hwnd, OPERATOR) {
            Some(1) => "luminance",
            Some(2) => "reinhard",
            Some(3) => "hable",
            Some(4) => "aces",
            _ => "shoulder",
        }
        .into();
        self.config.image.filter = match index(self.hwnd, FILTER) {
            Some(0) => "point",
            Some(2) => "sharp",
            _ => "linear",
        }
        .into();
        self.config.image.bit_depth = if index(self.hwnd, DEPTH) == Some(1) {
            10
        } else {
            8
        };
        self.config.image.tonemap = checked(self.hwnd, TONEMAP);
        self.config.image.vsync = checked(self.hwnd, VSYNC);
        self.config.image.exposure = number(EXPOSURE)?;
        self.config.image.saturation = number(SATURATION)?;
        self.config.image.contrast = number(CONTRAST)?;
        self.config.image.gamma = number(GAMMA)?;
        self.config.image.sharpness = number(SHARPNESS)?;
        self.config.image.crop = [
            number(CROP_X)? / 100.0,
            number(CROP_Y)? / 100.0,
            number(CROP_W)? / 100.0,
            number(CROP_H)? / 100.0,
        ];
        self.config.validate()
    }
    fn set_page(&mut self, page: Page) {
        self.page = page;
        self.scroll = 0;
        self.layout();
        if page == Page::Audio {
            self.refresh_audio_gains();
        }
        unsafe {
            let _ = SetFocus(control(self.hwnd, TAB_FIRST + self.page as usize));
        }
    }
    fn command(&mut self, id: usize, notification: u32) -> Result<(), String> {
        if self.closing {
            return Ok(());
        }
        if matches!(id, HDMI | LISTEN) && notification == CBN_DROPDOWN {
            return self.refresh_audio_devices();
        }
        if matches!(id, DISPLAY | TARGET | EDGE_BELOW | EDGE_RIGHT) && notification == CBN_DROPDOWN
        {
            return self.refresh_displays();
        }
        if (TAB_FIRST..TAB_FIRST + Page::ALL.len()).contains(&id) && notification == BN_CLICKED {
            self.set_page(Page::ALL[id - TAB_FIRST]);
            return Ok(());
        }
        if id == PROFILE && notification == CBN_SELCHANGE {
            if let Some(profile) =
                picked(self.hwnd, PROFILE).and_then(|i| self.config.display_profiles.get(i))
            {
                set_text(self.hwnd, PROFILE_NAME, &profile.name);
                set_text(self.hwnd, PROFILE_DETAILS, &profile.summary());
                if let Some(item) = self.items.iter_mut().find(|i| i.id == PROFILE_DETAILS) {
                    item.bounds[3] = (profile.screens.len() as i32 * 28 + 16).max(80);
                }
            }
            return Ok(());
        }
        if notification == BN_CLICKED {
            if id == TASKBAR_SETTINGS {
                let path = std::env::var_os("LOCALAPPDATA")
                    .map(std::path::PathBuf::from)
                    .ok_or("Không tìm thấy thư mục ứng dụng.")?
                    .join("Programs/Windhawk/windhawk.exe");
                if !path.is_file() {
                    return Err("Chưa cài Windhawk trên máy này.".into());
                }
                std::process::Command::new(path)
                    .spawn()
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            if id == DISPLAY_SETTINGS {
                unsafe {
                    ShellExecuteW(
                        self.hwnd,
                        w!("open"),
                        w!("ms-settings:display"),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    );
                }
                return Ok(());
            }
            if matches!(id, PROFILE_KEEP | PROFILE_REVERT) {
                if let Some(guard) = self.profile_guard.as_mut() {
                    guard.confirm(id == PROFILE_KEEP)?;
                }
                return Ok(());
            }
            if id == PROFILE_APPLY || (MENU_PROFILE_FIRST..MENU_PROFILE_FIRST + 8).contains(&id) {
                let selected = if id == PROFILE_APPLY {
                    picked(self.hwnd, PROFILE)
                } else {
                    Some(id - MENU_PROFILE_FIRST)
                };
                let profile = selected
                    .and_then(|i| self.config.display_profiles.get(i))
                    .cloned()
                    .ok_or("Chọn hồ sơ màn hình trước.")?;
                return self.begin_profile(profile);
            }
            if id == PROFILE_SAVE {
                if self.profile_guard.is_some() || self.queued_profile.is_some() {
                    return Err("Đang chuyển bố cục.".into());
                }
                self.flush_save()?;
                let name = text(self.hwnd, PROFILE_NAME).trim().to_string();
                let profile = display_profiles::capture(name.clone())?;
                let old = self.config.display_profiles.clone();
                if let Some(existing) = self
                    .config
                    .display_profiles
                    .iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case(&name))
                {
                    *existing = profile;
                } else {
                    self.config.display_profiles.push(profile);
                }
                if let Err(error) = self.flush_save() {
                    self.config.display_profiles = old;
                    return Err(error);
                }
                self.profile_choices(Some(&name));
                self.note = "Đã lưu bố cục màn hình".into();
                return Ok(());
            }
            if id == PROFILE_DELETE {
                if self.profile_guard.is_some() || self.queued_profile.is_some() {
                    return Err("Đang chuyển bố cục.".into());
                }
                if let Some(i) = picked(self.hwnd, PROFILE) {
                    let old = self.config.display_profiles.clone();
                    self.config.display_profiles.remove(i);
                    if let Err(error) = self.flush_save() {
                        self.config.display_profiles = old;
                        return Err(error);
                    }
                    self.profile_choices(None);
                }
                return Ok(());
            }
        }
        if id == ROLE && notification == CBN_SELCHANGE {
            self.config.role = if index(self.hwnd, ROLE) == Some(1) {
                Role::Secondary
            } else {
                Role::Gaming
            };
            self.set_page(self.page);
            self.schedule_save();
            return Ok(());
        }
        if id == MODE && notification == CBN_SELCHANGE {
            self.config.capture_mode = match index(self.hwnd, MODE) {
                Some(1) => CaptureMode::Window,
                Some(2) => CaptureMode::Fullscreen,
                _ => CaptureMode::Display,
            };
            self.config.source_display.clear();
            self.config.source_monitor_id.clear();
            self.config.source_window = config::WindowIdentity::default();
            self.source_windows();
            self.layout();
            self.schedule_save();
            return Ok(());
        }
        if id == MUTE_LOCAL && notification == BN_CLICKED {
            let enabled = checked(self.hwnd, MUTE_LOCAL);
            if self.config.role == Role::Secondary {
                if let Some(job) = self.network.as_mut() {
                    if let Err(error) = job.set_local_mute(enabled) {
                        check(self.hwnd, MUTE_LOCAL, self.config.mute_local_on_send);
                        return Err(error);
                    }
                }
            }
            self.config.mute_local_on_send = enabled;
            self.schedule_save();
            return Ok(());
        }
        if id == APP_SEARCH && notification == EN_CHANGE {
            self.read_app_selection();
            self.filter_apps();
            return Ok(());
        }
        if id == APP_MULTI && notification == LBN_SELCHANGE {
            self.read_app_selection();
            self.schedule_save();
            return Ok(());
        }
        if id == AUDIO_MODE && notification == CBN_SELCHANGE {
            self.read_app_selection();
            self.config.audio_source = match index(self.hwnd, AUDIO_MODE) {
                Some(1) => AudioSource::Multiple,
                Some(2) => AudioSource::System,
                _ => AudioSource::Single,
            };
            self.filter_apps();
            self.schedule_save();
            self.layout();
            return Ok(());
        }
        if matches!(id, OBS_QUALITY | OBS_BUFFERING) && notification == CBN_SELCHANGE {
            self.schedule_save();
            self.note = "Đã chọn · mở lại xem trước để áp dụng capture".into();
            return Ok(());
        }
        if id == PRESET && notification == CBN_SELCHANGE {
            let preset = index(self.hwnd, PRESET).unwrap_or(3);
            if preset < 3 {
                self.config.image.preset = ["economy", "balanced", "quality"][preset].into();
                self.config.image.filter = match preset {
                    0 => "point",
                    2 => "sharp",
                    _ => "linear",
                }
                .into();
                self.config.image.sharpness = if preset == 2 { 0.25 } else { 0.0 };
                self.config.image.vsync = true;
                self.write_image_controls();
            }
            self.schedule_save();
            return Ok(());
        }
        if (MODE..=OUTPUT_RESOLUTION).contains(&id)
            && !matches!(id, VIDEO | BRIDGE | NETWORK)
            && (notification == CBN_SELCHANGE
                || notification == EN_CHANGE
                || notification == BN_CLICKED)
        {
            if matches!(
                id,
                LAYOUT
                    | SOURCE_COLOR
                    | TONEMAP
                    | OPERATOR
                    | PAPER
                    | PEAK
                    | EXPOSURE
                    | SATURATION
                    | CONTRAST
                    | GAMMA
                    | FILTER
                    | SHARPNESS
                    | DEPTH
                    | VSYNC
                    | CROP_X
                    | CROP_Y
                    | CROP_W
                    | CROP_H
            ) {
                select(self.hwnd, PRESET, 3);
            }
            if id == OBS_SOURCE {
                self.obs_metrics.take();
                self.obs_metrics_snapshot = obs::RuntimeStats::default();
            }
            if matches!(id, DISPLAY | WINDOW) && picked(self.hwnd, id).is_none() {
                self.config.source_monitor_id.clear();
                self.config.source_window = config::WindowIdentity::default();
            }
            if id == TARGET {
                if let Some(resolution) =
                    index(self.hwnd, OUTPUT_RESOLUTION).and_then(|i| self.output_resolutions.get(i))
                {
                    self.config.output_resolution = resolution.clone();
                }
                self.output_resolution_choices();
            }
            if id == TARGET && picked(self.hwnd, TARGET).is_none() {
                self.config.target_monitor_id.clear();
            }
            if id == EDGE_BELOW && picked(self.hwnd, id).is_none() {
                self.config.edges.below_monitor_id.clear();
            }
            if id == EDGE_RIGHT && picked(self.hwnd, id).is_none() {
                self.config.edges.right_monitor_id.clear();
            }
            if id == HDMI && picked(self.hwnd, HDMI).is_none() {
                self.config.hdmi_device.clear();
            }
            if id == LISTEN && picked(self.hwnd, LISTEN).is_none() {
                self.config.listening_device.clear();
            }
            if id == APP
                && picked(self.hwnd, APP).is_none()
                && self
                    .app_rows
                    .iter()
                    .any(|i| self.config.return_apps.first() == Some(&self.app_images[*i]))
            {
                self.config.return_apps.clear();
                self.config.return_process_id = 0;
            }
            self.schedule_save();
            return Ok(());
        }
        if notification != BN_CLICKED {
            return Ok(());
        }
        match id {
            EDGE_HOME => {
                if let Some(job) = &self.edges {
                    job.reclaim();
                }
                return Ok(());
            }
            PREVIEW => {
                if self.preview.take().is_some() {
                    self.config.preview_enabled = false;
                    self.schedule_save();
                    self.note = "Đã dừng xem trước".into();
                    return Ok(());
                }
                if self.obs_task.is_none() {
                    self.read()?;
                    self.config.preview_enabled = true;
                    self.schedule_save();
                    let source = self.config.obs_source.clone();
                    let quality = self.config.obs_quality.clone();
                    let buffering = self.config.obs_buffering.clone();
                    self.obs_task = Some(std::thread::spawn(move || {
                        obs::preview(&source, false, &quality, &buffering, true)
                    }));
                    self.note = "Đang mở OBS…".into();
                }
                return Ok(());
            }
            HIDE => return self.hide(),
            MENU_SHOW => {
                self.show();
                return Ok(());
            }
            MENU_QUIT => {
                self.quit();
                return Ok(());
            }
            MENU_STOP => {
                self.stop_jobs();
                return Ok(());
            }
            INPUT => return input_share::open_settings(),
            REFRESH => {
                if self.busy() {
                    return Err("Dừng các luồng trước khi làm mới thiết bị.".into());
                }
                self.read()?;
                self.refresh()?;
                self.note = "Đã làm mới danh sách".into();
                return Ok(());
            }
            _ => {}
        }
        let active = match id {
            VIDEO => &self.video,
            BRIDGE => &self.bridge,
            NETWORK => &self.network,
            _ => return Ok(()),
        };
        if let Some(job) = active {
            job.request_stop();
            match id {
                VIDEO => self.config.video_enabled = false,
                BRIDGE => self.config.bridge_enabled = false,
                _ => self.config.network_enabled = false,
            }
            self.schedule_save();
            return Ok(());
        }
        if matches!(id, BRIDGE | NETWORK) {
            self.refresh_audio_devices()?;
        }
        self.read()?;
        self.error = None;
        self.note.clear();
        match id {
            VIDEO => {
                if self.config.role != Role::Gaming {
                    return Err("Truyền hình chỉ chạy trên máy gaming.".into());
                }
                self.video = Some(Job::video(&self.config)?);
            }
            BRIDGE => self.bridge = Some(Job::bridge(&self.config)?),
            NETWORK => self.network = Some(Job::network(&self.config)?),
            _ => {}
        }
        match id {
            VIDEO => {
                self.config.video_enabled = true;
                self.restore_attempted[0] = true;
            }
            BRIDGE => {
                self.config.bridge_enabled = true;
                self.restore_attempted[1] = true;
            }
            NETWORK => {
                self.config.network_enabled = true;
                self.restore_attempted[2] = true;
            }
            _ => {}
        }
        self.schedule_save();
        Ok(())
    }
    fn update_gains(&self) {
        let game = gain(self.hwnd, GAME_GAIN);
        let received = gain(self.hwnd, RETURN_GAIN);
        set_text(
            self.hwnd,
            GAME_PERCENT,
            &format!("{}%", (game * 100.0).round() as u32),
        );
        set_text(
            self.hwnd,
            RETURN_PERCENT,
            &format!("{}%", (received * 100.0).round() as u32),
        );
        if let Some(job) = &self.bridge {
            job.set_gain(game);
        }
        if let Some(job) = &self.network {
            job.set_gain(received);
        }
    }
    fn refresh_audio_gains(&self) {
        unsafe {
            for id in [GAME_GAIN, RETURN_GAIN] {
                let slider = control(self.hwnd, id);
                let _ = EnableWindow(slider, !self.closing);
                let _ = InvalidateRect(slider, None, false);
                let _ = UpdateWindow(slider);
            }
        }
    }
    fn secondary_audio_y(&self, id: usize) -> i32 {
        let top = match self.config.audio_source {
            AudioSource::Multiple => 420,
            AudioSource::Single => 206,
            AudioSource::System => 154,
        };
        top + match id {
            NETWORK => 52,
            LAN_STATE => 60,
            AUDIO_STATS => 104,
            _ => 0,
        }
    }
    fn reveal_focus(&mut self) {
        let focus = unsafe { GetFocus() };
        let Some(item) = self
            .items
            .iter()
            .find(|item| item.hwnd == focus && item.page == Some(self.page) && self.visible(item))
        else {
            return;
        };
        let mut pane = RECT::default();
        unsafe {
            let _ = GetClientRect(self.pane, &mut pane);
        }
        let mut top = item.bounds[1];
        if self.config.role == Role::Secondary
            && matches!(item.id, MUTE_LOCAL | NETWORK | LAN_STATE | AUDIO_STATS)
        {
            top = self.secondary_audio_y(item.id);
        }
        let bottom = top + item.bounds[3];
        let height = self.unscale(pane.bottom);
        let scroll = if top < self.scroll {
            top
        } else if bottom > self.scroll + height {
            bottom - height
        } else {
            self.scroll
        };
        if scroll != self.scroll {
            self.scroll = scroll;
            self.layout();
        }
    }
    fn layout(&mut self) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let width = self.unscale(client.right);
        let height = self.unscale(client.bottom);
        let pane_width = (width - 48).max(300);
        let usage_height = if width < 760 { 44 } else { 24 };
        let pane_height = (height - 224 - usage_height).max(60);
        unsafe {
            let _ = MoveWindow(
                self.pane,
                self.scale(24),
                self.scale(132),
                self.scale(pane_width),
                self.scale(pane_height),
                true,
            );
        }
        let content_height = self
            .items
            .iter()
            .filter(|i| i.page.is_some() && self.visible(i))
            .map(|i| {
                if self.config.role == Role::Secondary && matches!(i.id, EDGE_STATUS | EDGE_HOME) {
                    (if i.id == EDGE_STATUS { 380 } else { 432 }) + i.bounds[3] + 24
                } else if self.config.role == Role::Secondary && i.page == Some(Page::Video) {
                    secondary_video_bounds(i.id, pane_width, pane_height, pane_width >= 680)
                        .map(|b| b[1] + b[3])
                        .unwrap_or(0)
                } else if self.config.role == Role::Secondary
                    && matches!(i.id, MUTE_LOCAL | NETWORK | LAN_STATE | AUDIO_STATS)
                {
                    self.secondary_audio_y(i.id) + i.bounds[3] + 24
                } else {
                    i.bounds[1] + i.bounds[3] + 24
                }
            })
            .max()
            .unwrap_or(0);
        let max_scroll = (content_height - pane_height).max(0);
        self.scroll = self.scroll.clamp(0, max_scroll);
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: content_height.saturating_sub(1),
            nPage: pane_height as u32,
            nPos: self.scroll,
            ..Default::default()
        };
        unsafe {
            SetScrollInfo(self.pane, SB_VERT, &info, true);
            let _ = ShowScrollBar(self.pane, SB_VERT, max_scroll > 0);
        }
        let inner = pane_width
            - if max_scroll > 0 {
                self.unscale(unsafe { GetSystemMetrics(SM_CXVSCROLL) })
            } else {
                0
            };
        for item in &self.items {
            let visible = self.visible(item) && (item.id != ERROR_DETAILS || self.error.is_some());
            let [mut x, mut y, mut width_item, mut height_item] = item.bounds;
            if item.page.is_none() {
                match item.id {
                    TITLE => width_item = (width - 400).clamp(160, 300),
                    ROLE => x = width - 328,
                    REFRESH => x = width - 136,
                    HIDE => {
                        x = width - 180;
                        y = height - 56;
                    }
                    ERROR_DETAILS => {
                        x = width - 284;
                        y = height - 56;
                    }
                    STATUS => {
                        y = height - 55;
                        width_item =
                            (width - if self.error.is_some() { 332 } else { 228 }).max(120);
                    }
                    USAGE => {
                        y = height - 67 - usage_height;
                        height_item = usage_height;
                        width_item = (width - 48).max(200);
                    }
                    id if (TAB_FIRST..TAB_FIRST + Page::ALL.len()).contains(&id) => {
                        width_item = (width - 48 - 8 * (Page::ALL.len() as i32 - 1))
                            / Page::ALL.len() as i32;
                        x = 24 + (id - TAB_FIRST) as i32 * (width_item + 8);
                    }
                    _ => {}
                }
            } else {
                if item.stretch {
                    width_item = (width_item + inner - 812).max(90);
                }
                if self.config.role == Role::Secondary && item.page == Some(Page::Video) {
                    if let Some(bounds) =
                        secondary_video_bounds(item.id, inner, pane_height, pane_width >= 680)
                    {
                        [x, y, width_item, height_item] = bounds;
                    }
                }
                if matches!(item.id, GAME_PERCENT | RETURN_PERCENT) {
                    x = inner - 60;
                }
                if self.config.role == Role::Secondary
                    && matches!(item.id, MUTE_LOCAL | NETWORK | LAN_STATE | AUDIO_STATS)
                {
                    y = self.secondary_audio_y(item.id);
                }
                if self.config.role == Role::Secondary {
                    if item.id == EDGE_STATUS {
                        y = 380;
                    }
                    if item.id == EDGE_HOME {
                        y = 432;
                    }
                }
                y -= self.scroll;
                if matches!(
                    item.id,
                    FPS | JITTER
                        | PAPER
                        | PEAK
                        | EXPOSURE
                        | SATURATION
                        | CONTRAST
                        | GAMMA
                        | SHARPNESS
                        | CROP_X
                        | CROP_Y
                        | CROP_W
                        | CROP_H
                ) {
                    width_item = 160;
                }
            }
            if matches!(
                item.id,
                ROLE | PRESET
                    | SOURCE_COLOR
                    | OPERATOR
                    | FILTER
                    | DEPTH
                    | EDGE_BELOW
                    | EDGE_RIGHT
                    | AUDIO_MODE
                    | OBS_SOURCE
                    | OBS_QUALITY
                    | OUTPUT_RESOLUTION
                    | OBS_BUFFERING
                    | MODE
                    | DISPLAY
                    | WINDOW
                    | TARGET
                    | HDMI
                    | LISTEN
                    | APP
                    | FPS
                    | LAYOUT
                    | CLOSE
            ) {
                height_item = 320;
            }
            unsafe {
                let _ = MoveWindow(
                    item.hwnd,
                    self.scale(x),
                    self.scale(y),
                    self.scale(x + width_item) - self.scale(x),
                    self.scale(y + height_item) - self.scale(y),
                    false,
                );
                let _ = ShowWindow(item.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
                if (TAB_FIRST..TAB_FIRST + Page::ALL.len()).contains(&item.id) {
                    SendMessageW(
                        item.hwnd,
                        BM_SETCHECK,
                        WPARAM(if item.id == TAB_FIRST + self.page as usize {
                            BST_CHECKED.0
                        } else {
                            BST_UNCHECKED.0
                        } as usize),
                        LPARAM(0),
                    );
                }
            }
        }
        self.update_controls();
        if let Some(preview) = &self.preview {
            preview.resize(control(self.hwnd, PREVIEW_HOST));
        }
        unsafe {
            let _ = RedrawWindow(
                self.hwnd,
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }
    fn scroll_message(&mut self, message: u32, wp: WPARAM) {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        if unsafe { GetScrollInfo(self.pane, SB_VERT, &mut info) }.is_err() {
            return;
        }
        let previous = self.scroll;
        let maximum = (info.nMax - info.nMin + 1 - info.nPage as i32).max(0);
        if message == WM_MOUSEWHEEL {
            self.scroll -= ((wp.0 >> 16) as u16 as i16 as i32) * 48 / 120;
        } else {
            match (wp.0 & 0xffff) as i32 {
                n if n == SB_LINEUP.0 => self.scroll -= 24,
                n if n == SB_LINEDOWN.0 => self.scroll += 24,
                n if n == SB_PAGEUP.0 => self.scroll -= 160,
                n if n == SB_PAGEDOWN.0 => self.scroll += 160,
                n if n == SB_TOP.0 => self.scroll = 0,
                n if n == SB_BOTTOM.0 => self.scroll = maximum,
                n if n == SB_THUMBTRACK.0 || n == SB_THUMBPOSITION.0 => {
                    self.scroll = info.nTrackPos;
                }
                _ => {}
            }
        }
        self.scroll = self.scroll.clamp(0, maximum);
        let dy = self.scale(previous) - self.scale(self.scroll);
        if dy == 0 {
            return;
        }
        // Keep range/page and preview dimensions stable during the scrollbar's modal drag.
        info.fMask = SIF_POS;
        info.nPos = self.scroll;
        unsafe {
            SetScrollInfo(self.pane, SB_VERT, &info, true);
        }
        let result = (|| -> windows::core::Result<()> {
            let mut positions = unsafe { BeginDeferWindowPos(self.items.len() as i32) }?;
            for item in self
                .items
                .iter()
                .filter(|item| item.page.is_some() && self.visible(item))
            {
                unsafe {
                    let mut rect = RECT::default();
                    GetWindowRect(item.hwnd, &mut rect)?;
                    let mut point = POINT {
                        x: rect.left,
                        y: rect.top,
                    };
                    let _ = ScreenToClient(self.pane, &mut point);
                    positions = DeferWindowPos(
                        positions,
                        item.hwnd,
                        None,
                        point.x,
                        point.y + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
                    )?;
                }
            }
            unsafe { EndDeferWindowPos(positions) }
        })();
        if let Err(error) = result {
            self.error = Some(format!("Không cập nhật được trang khi cuộn: {error}"));
            self.layout();
            return;
        }
        unsafe {
            let _ = RedrawWindow(
                self.pane,
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
        }
    }
    fn status_text(&self) -> String {
        let missing = self.waiting_sources();
        if self.closing {
            "Đang dừng ứng dụng…".into()
        } else if self.error.is_some() {
            "Có lỗi cần kiểm tra".into()
        } else if !missing.is_empty() {
            format!("Chờ: {} · chọn lại thiết bị", missing.join(", "))
        } else if !self.note.is_empty() {
            self.note.clone()
        } else {
            let active = [
                (self.video.is_some(), "Hình ảnh"),
                (self.bridge.is_some(), "HDMI"),
                (self.network.is_some(), "Âm thanh LAN"),
            ]
            .into_iter()
            .filter_map(|(on, label)| on.then_some(label))
            .collect::<Vec<_>>();
            if active.is_empty() {
                "Sẵn sàng".into()
            } else {
                active.join(" · ")
            }
        }
    }
    fn update_controls(&self) {
        set_text(
            self.hwnd,
            EDGE_STATUS,
            &self.edges.as_ref().map(|e| e.status()).unwrap_or_else(|| {
                if edges::AVAILABLE && self.config.edges.enabled {
                    "Chưa hoạt động; kiểm tra lỗi".into()
                } else {
                    "Đã tắt".into()
                }
            }),
        );
        unsafe {
            let _ = EnableWindow(
                control(self.hwnd, EDGE_HOME),
                self.edges.is_some() && !self.closing,
            );
        }
        set_text(
            self.hwnd,
            PREVIEW,
            if self.preview.is_some() {
                "Dừng xem trước"
            } else if self.obs_task.is_some() {
                "Đang mở…"
            } else {
                "Mở xem trước"
            },
        );
        for (id, job, start, stop, state) in [
            (
                VIDEO,
                &self.video,
                "Bắt đầu truyền hình",
                "Dừng truyền hình",
                VIDEO_STATE,
            ),
            (
                BRIDGE,
                &self.bridge,
                "Truyền qua HDMI",
                "Dừng truyền",
                HDMI_STATE,
            ),
            (
                NETWORK,
                &self.network,
                if self.config.role == Role::Gaming {
                    "Nhận âm thanh"
                } else {
                    "Gửi âm thanh"
                },
                "Dừng âm thanh",
                LAN_STATE,
            ),
        ] {
            set_text(self.hwnd, id, if job.is_some() { stop } else { start });
            set_text(
                self.hwnd,
                state,
                match job {
                    Some(j) if j.is_stopping() => "Đang dừng…",
                    Some(j)
                        if id == NETWORK
                            && self.config.role == Role::Gaming
                            && !j
                                .network_stats
                                .connected
                                .load(std::sync::atomic::Ordering::Relaxed) =>
                    {
                        "Đang chờ máy streaming"
                    }
                    Some(_) => "Đang hoạt động",
                    None => "Đã dừng",
                },
            );
            unsafe {
                let _ = EnableWindow(
                    control(self.hwnd, id),
                    !self.closing && !job.as_ref().is_some_and(|j| j.is_stopping()),
                );
            }
        }
        let details = self.network.as_ref().map(|job| {
            use std::sync::atomic::Ordering::Relaxed;
            let net = &job.network_stats;
            let info = &job.audio_stats;
            if self.config.role == Role::Secondary {
                format!("PCM 48 kHz · stereo · 16 bit\r\nGửi {} gói · bỏ {} · thiếu nguồn {} ms",
                    net.sent.load(Relaxed), net.dropped.load(Relaxed), net.empty_frames.load(Relaxed) / 48)
            } else {
                format!("PCM 48 kHz · stereo · 16 bit · đệm mạng {} ms\r\nNhận {} · bỏ/trễ {} · bù {} · nạp lại {}\r\nĐệm phát {} ms · hụt {} ms · giới hạn đỉnh {} ms",
                    self.config.jitter_ms, net.received.load(Relaxed), net.dropped.load(Relaxed),
                    net.concealed.load(Relaxed), net.rebuffered.load(Relaxed),
                    info.buffered_frames.load(Relaxed) / 48, info.underrun_frames.load(Relaxed) / 48,
                    info.limited_frames.load(Relaxed) / 48)
            }
        }).unwrap_or_else(|| "Đã dừng · PCM 48 kHz · stereo · 16 bit".into());
        set_text(self.hwnd, AUDIO_STATS, &details);
        let target = picked(self.hwnd, TARGET).and_then(|i| self.displays.get(i));
        let source = picked(self.hwnd, DISPLAY).and_then(|i| self.displays.get(i));
        let source_size = if self.config.capture_mode == CaptureMode::Display {
            source
                .map(|d| {
                    format!(
                        "{} × {} {}",
                        d.width,
                        d.height,
                        if d.hdr { "HDR" } else { "SDR" }
                    )
                })
                .unwrap_or_else(|| "Chưa chọn nguồn".into())
        } else {
            "Cửa sổ đã chọn".into()
        };
        let actual_output = self
            .video
            .as_ref()
            .map(|j| {
                use std::sync::atomic::Ordering::Relaxed;
                (
                    j.video_stats.output_width.load(Relaxed),
                    j.video_stats.output_height.load(Relaxed),
                )
            })
            .filter(|(w, h)| *w > 0 && *h > 0);
        let output_size = actual_output
            .map(|(w, h)| format!("{w} × {h} SDR"))
            .or_else(|| target.map(|d| format!("{} × {} SDR", d.width, d.height)))
            .unwrap_or_else(|| "Chưa chọn HDMI".into());
        let live_fps = self
            .video
            .as_ref()
            .map(|job| {
                use std::sync::atomic::Ordering::Relaxed;
                job.video_stats.output_fps_milli.load(Relaxed) as f64 / 1000.0
            })
            .filter(|fps| *fps > 0.0)
            .map(|fps| format!("FPS thực {fps:.1}/{}", self.config.fps))
            .unwrap_or_else(|| format!("FPS đặt {}", self.config.fps));
        set_text(
            self.hwnd,
            VIDEO_DETAILS,
            &format!("Nguồn {source_size} → HDMI {output_size} · {live_fps} · không nén"),
        );
        let any = self.busy();
        for (id, enabled) in [
            (ROLE, !any),
            (REFRESH, !any),
            (MODE, self.video.is_none()),
            (DISPLAY, self.video.is_none()),
            (WINDOW, self.video.is_none()),
            (TARGET, self.video.is_none()),
            (OUTPUT_RESOLUTION, self.video.is_none()),
            (FPS, true),
            (DEPTH, self.video.is_none()),
            (PRESET, true),
            (LAYOUT, true),
            (HDMI, self.bridge.is_none()),
            (LISTEN, self.bridge.is_none() && self.network.is_none()),
            (APP_SEARCH, self.network.is_none()),
            (APP, self.network.is_none()),
            (APP_MULTI, self.network.is_none()),
            (AUDIO_MODE, self.network.is_none()),
            (EXCLUDE_OBS, self.network.is_none()),
            (BIND, self.network.is_none()),
            (PEER, self.network.is_none()),
            (JITTER, self.network.is_none()),
            (TAB_FIRST, true),
            (PREVIEW, self.obs_task.is_none()),
            (GAME_GAIN, true),
            (RETURN_GAIN, true),
        ] {
            unsafe {
                let _ = EnableWindow(control(self.hwnd, id), enabled && !self.closing);
            }
        }
        set_text(self.hwnd, STATUS, &self.status_text());
    }
    fn hide(&self) -> Result<(), String> {
        if !self.tray_added {
            return Err(
                "Chưa tạo được biểu tượng khay hệ thống. Giữ cửa sổ mở để điều khiển ứng dụng."
                    .into(),
            );
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        Ok(())
    }
    fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = PostMessageW(self.hwnd, LAYOUT_MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
    fn close(&mut self) {
        if self.config.close_to_tray && self.tray_added && !self.closing {
            let _ = self.hide();
        } else {
            self.quit();
        }
    }
    fn stop_jobs(&mut self) {
        self.config.edges.enabled = false;
        check(self.hwnd, EDGE_ON, false);
        self.config.video_enabled = false;
        self.config.bridge_enabled = false;
        self.config.network_enabled = false;
        self.schedule_save();
        self.cancel_jobs();
    }
    fn cancel_jobs(&mut self) {
        if let Some(edge) = &self.edges {
            edge.request_stop();
        }
        for job in [&self.video, &self.bridge, &self.network]
            .into_iter()
            .flatten()
        {
            job.request_stop();
        }
        self.note.clear();
    }
    fn quit(&mut self) {
        if let Err(error) = self.flush_save() {
            self.error = Some(error);
        }
        self.closing = true;
        self.queued_profile.take();
        self.profile_guard.take();
        self.cancel_jobs();
        self.update_controls();
    }
    fn tick(&mut self) {
        let previous_error = self.error.is_some();
        if !self.closing
            && self
                .display_refresh_due
                .is_some_and(|due| Instant::now() >= due)
            && ![DISPLAY, TARGET, EDGE_BELOW, EDGE_RIGHT]
                .iter()
                .any(|id| unsafe {
                    SendMessageW(
                        control(self.hwnd, *id),
                        CB_GETDROPPEDSTATE,
                        WPARAM(0),
                        LPARAM(0),
                    )
                    .0 != 0
                })
        {
            self.display_refresh_due = None;
            if let Err(error) = self.refresh_displays() {
                self.error = Some(error);
            }
        }
        if !self.smoke {
            let active =
                unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() }
                    && !self.closing;
            if active && self.usage.is_none() {
                match usage::Sampler::start() {
                    Ok(sampler) => self.usage = Some(sampler),
                    Err(error) => set_text(self.hwnd, USAGE, &error),
                }
            }
            if let Some(sampler) = self.usage.as_mut() {
                sampler.set_active(active);
                if let Some(snapshot) = sampler.latest() {
                    set_text(self.hwnd, USAGE, &snapshot.summary());
                    set_text(self.hwnd, USAGE_DETAILS, &snapshot.details());
                    self.usage_snapshot = snapshot;
                }
            }
            let metrics_active =
                active && self.config.role == Role::Secondary && self.page == Page::Video;
            if metrics_active && self.config.obs_source.is_empty() {
                self.obs_metrics.take();
                self.obs_metrics_snapshot = obs::RuntimeStats {
                    error: Some("Chọn nguồn capture OBS".into()),
                    ..Default::default()
                };
            } else if metrics_active
                && self
                    .obs_metrics
                    .as_ref()
                    .is_none_or(|sampler| sampler.source() != self.config.obs_source)
            {
                self.obs_metrics.take();
                match obs::MetricsSampler::start(self.config.obs_source.clone()) {
                    Ok(sampler) => self.obs_metrics = Some(sampler),
                    Err(error) => {
                        self.obs_metrics_snapshot = obs::RuntimeStats {
                            error: Some(error),
                            ..Default::default()
                        }
                    }
                }
            }
            if let Some(sampler) = self.obs_metrics.as_mut() {
                sampler.set_active(metrics_active && !self.config.obs_source.is_empty());
                if let Some(snapshot) = sampler.latest() {
                    self.obs_metrics_snapshot = snapshot;
                }
            }
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| !preview.is_alive())
        {
            self.preview.take();
            if !self.closing {
                self.error = Some("Preview OBS đã đóng. Bấm Mở xem trước để kết nối lại.".into());
            }
        }
        if self
            .pending_save
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            if let Err(error) = self.flush_save() {
                self.pending_save = None;
                self.error = Some(error);
            }
        }
        if self
            .obs_task
            .as_ref()
            .is_some_and(|task| task.is_finished())
        {
            if let Some(task) = self.obs_task.take() {
                match task.join() {
                    Ok(Ok(result)) => {
                        if self.closing {
                            if let Some(raw) = result.window {
                                unsafe {
                                    let _ = PostMessageW(
                                        HWND(raw as *mut _),
                                        WM_CLOSE,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                            }
                        } else if let Some(raw) = result.window {
                            match obs::EmbeddedPreview::attach(
                                raw,
                                control(self.hwnd, PREVIEW_HOST),
                            ) {
                                Ok(preview) => {
                                    self.preview = Some(preview);
                                    self.note = result.note;
                                    if self.config.obs_fullscreen {
                                        unsafe {
                                            let _ = ShowWindow(self.hwnd, SW_MAXIMIZE);
                                        }
                                    }
                                    self.layout();
                                }
                                Err(error) => self.error = Some(error),
                            }
                        }
                    }
                    Ok(Err(error)) => self.error = Some(error),
                    Err(_) => self.error = Some("Không mở được preview OBS.".into()),
                }
            }
        }
        set_text(
            self.hwnd,
            OBS_DETAILS,
            &self.obs_metrics_snapshot.capture_details(),
        );
        set_text(self.hwnd, OBS_METRICS, &self.obs_metrics_snapshot.summary());
        if self.edges.as_ref().is_some_and(|e| e.finished()) {
            if let Some(edge) = self.edges.take() {
                if let Err(error) = edge.finish() {
                    self.error = Some(error);
                }
            }
        }
        if !self.smoke && !self.closing && self.pending_save.is_none() {
            let key = edges::key(&self.config);
            if key != self.edge_attempted {
                self.edges.take();
                self.edge_attempted = key;
                if self.config.edges.enabled {
                    match edges::Job::start(self.config.clone()) {
                        Ok(edge) => self.edges = Some(edge),
                        Err(error) => self.error = Some(error),
                    }
                }
            }
        }
        if !self.smoke
            && !self.closing
            && self.queued_profile.is_none()
            && self.profile_guard.is_none()
            && self.restore_check.elapsed() >= Duration::from_secs(2)
        {
            if [
                self.config.video_enabled,
                self.config.bridge_enabled,
                self.config.network_enabled,
            ]
            .iter()
            .enumerate()
            .any(|(i, v)| *v && !self.restore_attempted[i])
                && self.pending_save.is_none()
            {
                let _ = self.refresh();
            }
            self.restore_jobs();
            self.restore_check = Instant::now();
        }
        if unsafe { WaitForSingleObject(self.show_event, 0) } == WAIT_OBJECT_0 && !self.closing {
            self.show();
        }
        for job in [&mut self.video, &mut self.bridge, &mut self.network] {
            if let Some(active) = job.as_mut() {
                active.poll();
                if let Some(error) = active.failure() {
                    self.error = Some(error.into());
                    self.note.clear();
                }
                if active.finished() {
                    *job = None;
                }
            }
        }
        let visible = unsafe { IsWindowVisible(self.hwnd) }.as_bool();
        if previous_error != self.error.is_some() && visible {
            self.layout();
        }
        if visible || self.closing {
            self.update_controls();
        }
        if !self.smoke && !self.closing {
            self.poll_profile();
        }
        if self.closing && !self.busy() {
            self.preview.take();
            if self.tray_added {
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray);
                }
                self.tray_added = false;
            }
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
    fn smoke(&mut self) -> Result<(), String> {
        // Internal transitions only: no workers, registry writes or config changes on disk.
        match self.smoke_step {
            0 => {
                self.set_page(Page::Audio);
                self.set_page(Page::Connection);
                self.set_page(Page::Settings);
            }
            1 => {
                self.autosave_smoke()?;
                self.app_picker_smoke()?;
                self.source_recovery_smoke()?;
                self.display_refresh_smoke()?;
                self.hdmi_picker_smoke()?;
                let old = self.config.clone();
                let fps = index(self.hwnd, FPS).unwrap_or(1);
                select(self.hwnd, FPS, 2);
                select(self.hwnd, PRESET, 0);
                self.command(PRESET, CBN_SELCHANGE)?;
                if index(self.hwnd, FPS) != Some(2) {
                    return Err("Bộ lọc nhanh đã đổi FPS HDMI.".into());
                }
                select(self.hwnd, FPS, fps);
                self.config = old;
                self.write_image_controls();
                self.output_resolution_choices();
                if index(self.hwnd, OUTPUT_RESOLUTION).is_none() {
                    return Err("Thiếu lựa chọn độ phân giải HDMI.".into());
                }
                self.update_controls();
                if text(self.hwnd, AUDIO_STATS).is_empty() {
                    return Err("Thiếu trạng thái audio khi dừng.".into());
                }
                for mode in [
                    CaptureMode::Window,
                    CaptureMode::Fullscreen,
                    CaptureMode::Display,
                ] {
                    self.config.capture_mode = mode;
                    self.source_windows();
                    self.layout();
                }
                self.config.role = Role::Secondary;
                self.set_page(Page::Video);
                self.preview_layout_smoke()?;
                self.config.role = Role::Gaming;
                self.set_page(Page::Video);
                let original = self.dpi;
                for dpi in [96, 144, 192] {
                    self.dpi = dpi;
                    self.make_fonts();
                    self.layout();
                    let label = self
                        .items
                        .iter()
                        .find(|item| text(self.hwnd, item.id) == "FPS xuất HDMI")
                        .ok_or("Thiếu nhãn FPS HDMI")?;
                    let mut label_rect = RECT::default();
                    let mut combo_rect = RECT::default();
                    let mut details_rect = RECT::default();
                    unsafe {
                        GetWindowRect(label.hwnd, &mut label_rect).map_err(|e| e.to_string())?;
                        GetWindowRect(control(self.hwnd, FPS), &mut combo_rect)
                            .map_err(|e| e.to_string())?;
                        GetWindowRect(control(self.hwnd, VIDEO_DETAILS), &mut details_rect)
                            .map_err(|e| e.to_string())?;
                    }
                    if (label_rect.top - combo_rect.top).abs() > self.scale(8)
                        || label_rect.bottom > details_rect.top
                    {
                        return Err("Nhãn FPS lệch hàng hoặc chồng dòng độ phân giải.".into());
                    }
                }
                self.dpi = original;
                self.make_fonts();
                self.layout();
                self.wheel_smoke()?;
            }
            2 => {
                self.config.close_to_tray = true;
                self.close();
                if self.tray_added && unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
                    return Err("Nút đóng chưa thu cửa sổ xuống khay.".into());
                }
                unsafe {
                    windows::Win32::System::Threading::SetEvent(self.show_event)
                        .map_err(|e| e.to_string())?;
                }
            }
            3 => {
                if !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
                    return Err("Chưa mở lại được cửa sổ từ khay.".into());
                }
                println!(
                    "UI smoke: pages, capture modes, DPI layout, close/reopen/quit passed; tray={}",
                    self.tray_added
                );
                self.config.close_to_tray = false;
                self.close();
            }
            _ => {}
        }
        self.smoke_step += 1;
        Ok(())
    }
    fn preview_layout_smoke(&mut self) -> Result<(), String> {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe {
            GetWindowPlacement(self.hwnd, &mut placement).map_err(|e| e.to_string())?;
        }
        for (width, height) in [(620, 600), (900, 720)] {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    self.scale(width),
                    self.scale(height),
                    SWP_NOMOVE | SWP_NOZORDER,
                )
                .map_err(|e| e.to_string())?;
            }
            self.layout();
            let mut pane = RECT::default();
            let mut preview = RECT::default();
            let mut scroll = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_ALL,
                ..Default::default()
            };
            unsafe {
                GetWindowRect(self.pane, &mut pane).map_err(|e| e.to_string())?;
                GetWindowRect(control(self.hwnd, PREVIEW_HOST), &mut preview)
                    .map_err(|e| e.to_string())?;
                GetScrollInfo(self.pane, SB_VERT, &mut scroll).map_err(|e| e.to_string())?;
            }
            if preview.top < pane.top
                || preview.bottom > pane.bottom
                || scroll.nMax + 1 > scroll.nPage as i32
            {
                return Err(format!("Preview chưa vừa cửa sổ hoặc trang vẫn cần cuộn: {width}x{height}, pane={pane:?}, preview={preview:?}, range={}, page={}",scroll.nMax,scroll.nPage));
            }
            for id in [OBS_SOURCE, OBS_QUALITY, OBS_BUFFERING, PREVIEW, OBS_DETAILS] {
                let mut control_rect = RECT::default();
                unsafe {
                    GetWindowRect(control(self.hwnd, id), &mut control_rect)
                        .map_err(|e| e.to_string())?;
                }
                if control_rect.left < pane.left
                    || control_rect.right > pane.right
                    || control_rect.bottom > preview.top
                {
                    return Err(format!("Điều khiển capture bị cắt hoặc chồng lên preview: id={id}, {width}x{height}, pane={pane:?}, control={control_rect:?}, preview={preview:?}, dpi={}",self.dpi));
                }
            }
        }
        unsafe {
            SetWindowPlacement(self.hwnd, &placement).map_err(|e| e.to_string())?;
        }
        self.layout();
        println!("UI preview: compact/wide controls and embedded preview fit without scrolling.");
        Ok(())
    }
    fn hdmi_picker_smoke(&mut self) -> Result<(), String> {
        let config = self.config.clone();
        let devices = std::mem::replace(
            &mut self.devices,
            vec![
                audio::AudioDevice {
                    id: "usb".into(),
                    name: "USB speakers".into(),
                    is_default: true,
                    is_display_audio: false,
                },
                audio::AudioDevice {
                    id: "capture".into(),
                    name: "Capture HDMI".into(),
                    is_default: false,
                    is_display_audio: true,
                },
            ],
        );
        let result: Result<(), String> = (|| {
            self.config.hdmi_device = "capture".into();
            self.hdmi_choices();
            if self.hdmi_rows != [1] || picked(self.hwnd, HDMI) != Some(0) {
                return Err("Danh sách HDMI chưa loại loa USB hoặc sai lựa chọn.".into());
            }
            self.read()?;
            if self.config.hdmi_device != "capture" {
                return Err("Lưu lựa chọn HDMI đã ánh xạ nhầm sang loa USB.".into());
            }
            self.config.hdmi_device = "usb".into();
            self.hdmi_choices();
            if picked(self.hwnd, HDMI).is_some() {
                return Err("Cấu hình loa USB bị tự chọn lại làm HDMI.".into());
            }
            Ok(())
        })();
        self.config = config;
        self.devices = devices;
        self.hdmi_choices();
        result?;
        println!("UI HDMI: USB speakers excluded; filtered selection maps and saves the capture endpoint; invalid saved output is not guessed.");
        Ok(())
    }
    fn display_refresh_smoke(&mut self) -> Result<(), String> {
        let config = self.config.clone();
        let displays = self.displays.clone();
        let result: Result<(), String> = (|| {
            let Some(source) = displays.iter().find(|d| !d.stable_id.is_empty()) else {
                return Err("Không có màn hình để kiểm tra cập nhật danh sách.".into());
            };
            self.config.capture_mode = CaptureMode::Display;
            self.config.source_monitor_id = source.stable_id.clone();
            let target = displays.iter().find(|d| d.stable_id != source.stable_id);
            if let Some(target) = target {
                self.config.target_monitor_id = target.stable_id.clone();
            }
            // Model a screen arriving after startup, without changing Windows topology.
            self.displays.retain(|d| d.stable_id != source.stable_id);
            self.restore_source();
            self.display_choices();
            if !self.config.source_display.is_empty() {
                return Err("Màn hình nguồn vắng mặt vẫn bị nhận nhầm.".into());
            }
            self.command(DISPLAY, CBN_DROPDOWN)?;
            let selected = picked(self.hwnd, DISPLAY).and_then(|i| self.displays.get(i));
            if selected.map(|d| &d.stable_id) != Some(&source.stable_id)
                || self.displays != video::list_displays()?
            {
                return Err("Mở danh sách chưa khôi phục màn hình xuất hiện muộn.".into());
            }
            if let Some(target) = target {
                if picked(self.hwnd, TARGET)
                    .and_then(|i| self.displays.get(i))
                    .map(|d| &d.stable_id)
                    != Some(&target.stable_id)
                {
                    return Err("Cập nhật màn hình đã đổi đầu ra đang chọn.".into());
                }
            }
            let selection = index(self.hwnd, DISPLAY);
            self.command(DISPLAY, CBN_DROPDOWN)?;
            if index(self.hwnd, DISPLAY) != selection {
                return Err("Mở lại danh sách làm đổi màn hình nguồn.".into());
            }
            Ok(())
        })();
        self.config = config;
        self.displays = displays;
        self.display_choices();
        self.output_resolution_choices();
        result?;
        println!("UI displays: dropdown refresh recovers late screens, preserving stable source/target selections.");
        Ok(())
    }
    fn source_recovery_smoke(&mut self) -> Result<(), String> {
        let original = self.config.clone();
        let devices = std::mem::take(&mut self.devices);
        let attempted = self.restore_attempted;
        let result: Result<(), String> = (|| {
            self.restore_attempted = [false; 3];
            self.config.role = Role::Gaming;
            self.config.resume_on_launch = true;
            self.config.video_enabled = false;
            self.config.bridge_enabled = true;
            self.config.network_enabled = true;
            self.config.hdmi_device = "missing-hdmi".into();
            self.config.listening_device = "selected-usb".into();
            if self.waiting_sources() != ["đầu ra HDMI", "loa nghe"] {
                return Err("Thông báo chờ chưa xác định đúng đầu ra audio bị thiếu.".into());
            }
            self.devices.push(audio::AudioDevice {
                id: self.config.listening_device.clone(),
                name: "Test speakers".into(),
                is_default: true,
                is_display_audio: false,
            });
            if self.waiting_sources() != ["đầu ra HDMI"] {
                return Err("Đầu ra đã có vẫn bị báo thiếu.".into());
            }
            self.config.bridge_enabled = false;
            if !self.waiting_sources().is_empty() {
                return Err("Luồng đã tắt vẫn bị báo chờ nguồn.".into());
            }
            Ok(())
        })();
        self.config = original;
        self.devices = devices;
        self.restore_attempted = attempted;
        result?;
        println!("UI recovery: missing HDMI/speakers identified independently; disabled jobs do not wait.");
        Ok(())
    }
    fn app_picker_smoke(&mut self) -> Result<(), String> {
        let config = self.config.clone();
        let apps = std::mem::replace(
            &mut self.apps,
            vec![
                (1, "Discord · discord.exe".into()),
                (2, "Microsoft Edge · msedge.exe".into()),
            ],
        );
        let images = std::mem::replace(
            &mut self.app_images,
            vec!["discord.exe".into(), "msedge.exe".into()],
        );
        let query = text(self.hwnd, APP_SEARCH);
        let result: Result<(), String> = (|| {
            self.config.audio_source = AudioSource::Multiple;
            self.config.return_apps = self.app_images.clone();
            set_text(self.hwnd, APP_SEARCH, "EDGE");
            self.filter_apps();
            self.read_app_selection();
            if self.app_rows != [1] || self.config.return_apps.len() != 2 {
                return Err("Lọc ứng dụng làm mất lựa chọn đang ẩn.".into());
            }
            unsafe {
                SendMessageW(
                    control(self.hwnd, APP_MULTI),
                    LB_SETSEL,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            self.read_app_selection();
            if self.config.return_apps != ["discord.exe"] {
                return Err("Bỏ chọn sai ứng dụng sau khi lọc.".into());
            }
            self.config.audio_source = AudioSource::Single;
            self.filter_apps();
            self.read_app_selection();
            if self.config.return_apps != ["discord.exe"] {
                return Err("Lọc mất ứng dụng đơn đã chọn.".into());
            }
            select(self.hwnd, APP, 1);
            self.read_app_selection();
            if self.config.return_apps != ["msedge.exe"] || self.config.return_process_id != 2 {
                return Err("Chỉ số ứng dụng sau khi lọc bị sai.".into());
            }
            set_text(self.hwnd, APP_SEARCH, "no-match");
            self.filter_apps();
            self.read_app_selection();
            if !self.app_rows.is_empty() || self.config.return_apps != ["msedge.exe"] {
                return Err("Tìm không thấy làm mất lựa chọn.".into());
            }
            Ok(())
        })();
        self.config = config;
        self.apps = apps;
        self.app_images = images;
        set_text(self.hwnd, APP_SEARCH, &query);
        self.filter_apps();
        result?;
        println!(
            "UI smoke: app search, filtered single/multiple selection and hidden selections passed"
        );
        Ok(())
    }
    fn autosave_smoke(&mut self) -> Result<(), String> {
        let path =
            std::env::temp_dir().join(format!("naqex-ui-autosave-{}.json", std::process::id()));
        let old_path = std::mem::replace(&mut self.path, path.clone());
        let old_config = self.config.clone();
        let old_sources = self.obs_sources.clone();
        let old_saved = std::mem::take(&mut self.last_saved);
        let old_startup = self.startup_synced;
        let old_check = checked(self.hwnd, STARTUP);
        check(self.hwnd, STARTUP, false);
        self.startup_synced = false;
        self.smoke = false;
        let result = (|| {
            self.set_page(Page::Monitors);
            self.config.display_profiles.clear();
            set_text(self.hwnd, PROFILE_NAME, "Kiểm tra bố cục");
            self.command(PROFILE_SAVE, BN_CLICKED)?;
            if Config::load(&path)?.display_profiles.len() != 1 {
                return Err("Hồ sơ màn hình chưa được lưu.".into());
            }
            self.command(PROFILE, CBN_SELCHANGE)?;
            if !text(self.hwnd, PROFILE_DETAILS).contains("Hz") {
                return Err("Chưa hiện thông tin bố cục đã lưu.".into());
            }
            self.command(PROFILE_DELETE, BN_CLICKED)?;
            if !Config::load(&path)?.display_profiles.is_empty() {
                return Err("Chưa xóa được hồ sơ màn hình.".into());
            }
            println!("UI profiles: current layout saved/reloaded/deleted without changing Windows topology.");
            self.config.obs_source = "Missing saved capture source".into();
            self.obs_sources.clear();
            self.obs_source_choices();
            set_text(self.hwnd, GAMMA, "1.15");
            for (i, (key, _)) in obs::CAPTURE_PRESETS.iter().enumerate() {
                select(self.hwnd, OBS_QUALITY, i);
                self.flush_save()?;
                if Config::load(&path)?.obs_quality != *key {
                    return Err("Preset capture chưa tự lưu đúng.".into());
                }
            }
            unsafe {
                SendMessageW(
                    control(self.hwnd, RETURN_GAIN),
                    TBM_SETPOS,
                    WPARAM(1),
                    LPARAM(250),
                );
            }
            self.config.preview_enabled = true;
            check(self.hwnd, MUTE_LOCAL, true);
            self.flush_save()?;
            let saved = Config::load(&path)?;
            if saved.obs_source != "Missing saved capture source" {
                return Err("Nguồn OBS đã lưu bị mất khi chưa có trong danh sách.".into());
            }
            if (saved.return_gain - 2.5).abs() > 0.0001
                || !saved.preview_enabled
                || !saved.mute_local_on_send
            {
                return Err(
                    "Chưa tự lưu âm lượng tăng, xem trước hoặc tắt tiếng máy streaming.".into(),
                );
            }
            self.config.preview_enabled = false;
            self.flush_save()?;
            if Config::load(&path)?.preview_enabled {
                return Err("Chưa lưu trạng thái dừng xem trước.".into());
            }
            if (saved.image.gamma - 1.15).abs() > 0.0001 {
                return Err("Tự lưu gamma chưa chính xác.".into());
            }
            let before = std::fs::read(&path).map_err(|e| e.to_string())?;
            set_text(self.hwnd, GAMMA, "-");
            if self.flush_save().is_ok() {
                return Err("Đã chấp nhận giá trị đang nhập dở.".into());
            }
            if std::fs::read(&path).map_err(|e| e.to_string())? != before {
                return Err("Cấu hình hợp lệ bị ghi đè khi nhập sai.".into());
            }
            Ok(())
        })();
        self.smoke = true;
        self.path = old_path;
        self.config = old_config;
        self.profile_choices(None);
        self.obs_sources = old_sources;
        self.obs_source_choices();
        self.last_saved = old_saved;
        self.startup_synced = old_startup;
        check(self.hwnd, STARTUP, old_check);
        check(self.hwnd, MUTE_LOCAL, self.config.mute_local_on_send);
        unsafe {
            SendMessageW(
                control(self.hwnd, RETURN_GAIN),
                TBM_SETPOS,
                WPARAM(1),
                LPARAM((self.config.return_gain * 100.0).round() as isize),
            );
        }
        select(
            self.hwnd,
            OBS_QUALITY,
            obs::CAPTURE_PRESETS
                .iter()
                .position(|v| v.0 == self.config.obs_quality)
                .unwrap_or(0),
        );
        self.write_image_controls();
        let _ = std::fs::remove_file(path);
        result
    }
    fn wheel_smoke(&mut self) -> Result<(), String> {
        self.set_page(Page::Video);
        let fps = index(self.hwnd, FPS);
        let gamma = text(self.hwnd, GAMMA);
        let volume = gain(self.hwnd, GAME_GAIN);
        let mut original = RECT::default();
        unsafe {
            GetWindowRect(control(self.hwnd, FPS), &mut original).map_err(|e| e.to_string())?;
        }
        let wheel = WPARAM(((-120i16) as u16 as usize) << 16);
        unsafe {
            let _ = SetFocus(control(self.hwnd, FPS));
            for id in [FPS, GAMMA, GAME_GAIN] {
                SendMessageW(control(self.hwnd, id), WM_MOUSEWHEEL, wheel, LPARAM(0));
            }
            let mut message = MSG::default();
            while PeekMessageW(
                &mut message,
                self.hwnd,
                WM_MOUSEWHEEL,
                WM_MOUSEWHEEL,
                PM_REMOVE,
            )
            .as_bool()
            {
                self.scroll_message(message.message, message.wParam);
            }
        }
        if self.scroll == 0
            || index(self.hwnd, FPS) != fps
            || text(self.hwnd, GAMMA) != gamma
            || gain(self.hwnd, GAME_GAIN) != volume
        {
            return Err("Bánh xe chưa cuộn trang hoặc đã đổi giá trị ô điều khiển.".into());
        }
        let mut position = RECT::default();
        unsafe {
            GetWindowRect(control(self.hwnd, FPS), &mut position).map_err(|e| e.to_string())?;
        }
        if original.top - position.top != self.scale(self.scroll) {
            return Err("Vị trí nội dung chưa khớp với thanh cuộn.".into());
        }
        self.scroll_message(WM_VSCROLL, WPARAM(SB_BOTTOM.0 as usize));
        let mut bottom = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        unsafe {
            GetScrollInfo(self.pane, SB_VERT, &mut bottom).map_err(|e| e.to_string())?;
        }
        if bottom.nPos != (bottom.nMax + 1 - bottom.nPage as i32).max(0) {
            return Err("Thanh cuộn chưa xuống hết trang.".into());
        }
        self.scroll_message(WM_VSCROLL, WPARAM(SB_TOP.0 as usize));
        unsafe {
            GetWindowRect(control(self.hwnd, FPS), &mut position).map_err(|e| e.to_string())?;
        }
        if position != original || self.scroll != 0 {
            return Err("Nội dung bị lệch sau khi cuộn về đầu trang.".into());
        }
        self.set_page(Page::Video);
        println!("UI wheel: page scrolled; combo, edit and gain unchanged.");
        println!("UI scroll: content positions match; bottom/top restore without drift.");
        Ok(())
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.cancel_jobs();
        self.preview.take();
        self.usage.take();
        if self.tray_added {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray);
            }
        }
        for font in self.fonts {
            unsafe {
                let _ = DeleteObject(font);
            }
        }
    }
}
unsafe fn background(message: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if message == WM_CTLCOLORSTATIC || message == WM_CTLCOLORBTN {
        let dc = HDC(wp.0 as *mut _);
        let id = GetDlgCtrlID(HWND(lp.0 as *mut _)) as usize;
        let _ = SetBkMode(dc, TRANSPARENT);
        SetTextColor(
            dc,
            if matches!(
                id,
                COPYRIGHT | VIDEO_STATE | HDMI_STATE | LAN_STATE | STATUS
            ) {
                COLORREF(0x00695d52)
            } else {
                COLORREF(0x00312620)
            },
        );
        return Some(LRESULT(GetStockObject(WHITE_BRUSH).0 as isize));
    }
    None
}
unsafe extern "system" fn wheel_control(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
    kind: usize,
    root: usize,
) -> LRESULT {
    if message == WM_MOUSEWHEEL {
        // An explicitly opened menu may scroll; a closed field must not change values.
        if kind == 1 && SendMessageW(hwnd, CB_GETDROPPEDSTATE, WPARAM(0), LPARAM(0)).0 != 0 {
            return DefSubclassProc(hwnd, message, wp, lp);
        }
        let _ = PostMessageW(HWND(root as *mut _), WM_MOUSEWHEEL, wp, lp);
        return LRESULT(0);
    }
    if message == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(wheel_control), kind);
    }
    DefSubclassProc(hwnd, message, wp, lp)
}
unsafe extern "system" fn pane_procedure(
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if let Some(result) = background(message, wp, lp) {
        return result;
    }
    if matches!(
        message,
        WM_COMMAND | WM_HSCROLL | WM_VSCROLL | WM_MOUSEWHEEL
    ) {
        if let Ok(parent) = GetParent(hwnd) {
            return SendMessageW(parent, message, wp, lp);
        }
    }
    DefWindowProcW(hwnd, message, wp, lp)
}
unsafe fn tray_menu(hwnd: HWND) -> usize {
    let Ok(menu) = CreatePopupMenu() else {
        return 0;
    };
    let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, w!("Mở ứng dụng"));
    STATE.with(|s| {
        if let Ok(slot) = s.try_borrow() {
            if let Some(state) = slot.as_ref() {
                if !state.config.display_profiles.is_empty() {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                    for (i, profile) in state.config.display_profiles.iter().enumerate() {
                        let label = wide(&format!("Bố cục: {}", profile.name.replace('&', "&&")));
                        let flags =
                            if state.profile_guard.is_some() || state.queued_profile.is_some() {
                                MF_STRING | MF_GRAYED
                            } else {
                                MF_STRING
                            };
                        let _ = AppendMenuW(
                            menu,
                            flags,
                            MENU_PROFILE_FIRST + i,
                            PCWSTR(label.as_ptr()),
                        );
                    }
                }
            }
        }
    });
    let _ = AppendMenuW(menu, MF_STRING, MENU_STOP, w!("Dừng tất cả"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Thoát ứng dụng"));
    let mut position = POINT::default();
    let _ = GetCursorPos(&mut position);
    let _ = SetForegroundWindow(hwnd);
    let selected = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        position.x,
        position.y,
        0,
        hwnd,
        None,
    )
    .0 as usize;
    let _ = DestroyMenu(menu);
    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
    selected
}
fn command(id: usize, notification: u32) {
    if notification != BN_CLICKED
        && notification != CBN_SELCHANGE
        && notification != EN_CHANGE
        && notification != CBN_DROPDOWN
    {
        return;
    }
    // Modal dialogs pump messages. Clone their data, then release STATE before opening one.
    let error = STATE.with(|slot| {
        let mut binding = slot.try_borrow_mut().ok()?;
        let state = binding.as_mut()?;
        if id == ERROR_DETAILS {
            return state.error.clone().map(|error| (state.hwnd, error));
        }
        match state.command(id, notification) {
            Ok(()) => {
                state.layout();
                None
            }
            Err(e) => {
                state.error = Some(e.clone());
                state.layout();
                Some((state.hwnd, e))
            }
        }
    });
    if let Some((hwnd, error)) = error {
        unsafe {
            MessageBoxW(
                hwnd,
                PCWSTR(wide(&error).as_ptr()),
                w!("Naqex Mirror"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(result) = background(message, wp, lp) {
        return result;
    }
    match message {
        WM_DISPLAYCHANGE => {
            STATE.with(|s| {
                if let Ok(mut slot) = s.try_borrow_mut() {
                    if let Some(state) = slot.as_mut() {
                        state.display_refresh_due =
                            Some(Instant::now() + Duration::from_millis(750));
                    }
                } else {
                    let _ = PostMessageW(hwnd, message, wp, lp);
                }
            });
            LRESULT(0)
        }
        WM_COMMAND => {
            command(wp.0 & 0xffff, ((wp.0 >> 16) & 0xffff) as u32);
            LRESULT(0)
        }
        WM_HSCROLL => {
            STATE.with(|s| {
                if let Ok(mut slot) = s.try_borrow_mut() {
                    if let Some(state) = slot.as_mut() {
                        state.update_gains();
                        state.schedule_save();
                    }
                }
            });
            LRESULT(0)
        }
        WM_VSCROLL | WM_MOUSEWHEEL => {
            STATE.with(|s| {
                if let Ok(mut slot) = s.try_borrow_mut() {
                    if let Some(state) = slot.as_mut() {
                        state.scroll_message(message, wp);
                    }
                } else {
                    let _ = PostMessageW(hwnd, message, wp, lp);
                }
            });
            LRESULT(0)
        }
        WM_SIZE | LAYOUT_MESSAGE => {
            STATE.with(|s| {
                if let Ok(mut slot) = s.try_borrow_mut() {
                    if let Some(state) = slot.as_mut() {
                        state.layout();
                    }
                } else {
                    let _ = PostMessageW(hwnd, LAYOUT_MESSAGE, WPARAM(0), LPARAM(0));
                }
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.dpi = (wp.0 & 0xffff) as u32;
                    state.make_fonts();
                    match AppIcons::load(state.dpi) {
                        Ok(icons) => {
                            icons.apply(hwnd);
                            state.tray.hIcon = icons.small;
                            if state.tray_added {
                                let _ = Shell_NotifyIconW(NIM_MODIFY, &state.tray);
                            }
                            state.icons = icons;
                        }
                        Err(error) => state.error = Some(error),
                    }
                }
            });
            let rect = *(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let info = &mut *(lp.0 as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT {
                x: (620 * dpi / 96).min(GetSystemMetrics(SM_CXSCREEN) - 24),
                y: (400 * dpi / 96).min(GetSystemMetrics(SM_CYSCREEN) - 48),
            };
            LRESULT(0)
        }
        WM_TIMER => {
            let mut failure = None;
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    if state.smoke {
                        if let Err(error) = state.smoke() {
                            failure = Some(error);
                            state.quit();
                        }
                    }
                    state.tick();
                }
            });
            if let Some(error) = failure {
                eprintln!("UI smoke: {error}");
                PostQuitMessage(1);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.close();
                }
            });
            LRESULT(0)
        }
        AUDIO_STATS_MESSAGE => {
            let saved = STATE.with(|slot| {
                let Ok(binding) = slot.try_borrow() else {
                    return false;
                };
                let Some(state) = binding.as_ref() else {
                    return false;
                };
                let value = serde_json::json!({
                    "version": env!("CARGO_PKG_VERSION"), "pid":std::process::id(),
                    "role":state.config.role, "jitter_ms":state.config.jitter_ms,
                    "output_resolution":state.config.output_resolution, "output_options":state.output_resolutions,
                    "monitor_profiles":state.config.display_profiles.iter().map(|p| &p.name).collect::<Vec<_>>(),
                    "profile_switching":state.queued_profile.is_some() || state.profile_guard.is_some(),
                    "displays":state.displays.iter().map(|d| serde_json::json!({
                        "name":d.name, "label":d.label, "width":d.width, "height":d.height, "hdr":d.hdr
                    })).collect::<Vec<_>>(),
                    "ui": {"page":state.page.title(), "audio":text(state.hwnd, AUDIO_STATS),
                        "video":text(state.hwnd, VIDEO_DETAILS), "capture":text(state.hwnd, OBS_DETAILS),
                        "obs_metrics":text(state.hwnd, OBS_METRICS),
                        "status":state.status_text(), "has_error":state.error.is_some(),
                        "error":state.error,
                        "hdmi_output":text(state.hwnd, HDMI), "listening_output":text(state.hwnd, LISTEN),
                        "usage":text(state.hwnd,USAGE),
                        "usage_sampling":state.usage.as_ref().is_some_and(usage::Sampler::is_active),
                        "window_visible":IsWindowVisible(state.hwnd).as_bool(),
                        "preview_alive":state.preview.as_ref().is_some_and(obs::EmbeddedPreview::is_alive)},
                    "usage":state.usage_snapshot,
                    "video":state.video.as_ref().map(|job| {
                        use std::sync::atomic::Ordering::Relaxed;
                        let stats = &job.video_stats;
                        serde_json::json!({"presented":stats.presented.load(Relaxed),
                            "width":stats.output_width.load(Relaxed), "height":stats.output_height.load(Relaxed),
                            "fps":stats.output_fps_milli.load(Relaxed) as f64 / 1000.0,
                            "stopping":job.is_stopping(), "failed":job.failure().is_some()})
                    }),
                    "obs_metrics":state.obs_metrics_snapshot,
                    "network":state.network.as_ref().map(Job::audio_snapshot),
                    "hdmi":state.bridge.as_ref().map(Job::audio_snapshot)
                });
                serde_json::to_vec(&value).ok().is_some_and(|bytes| {
                    std::fs::write(audio_status_path(wp.0 as u32), bytes).is_ok()
                })
            });
            LRESULT(isize::from(saved))
        }
        QUIT_MESSAGE => {
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.quit();
                }
            });
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wp.0 != 0 {
                STATE.with(|s| {
                    if let Some(state) = s.borrow_mut().as_mut() {
                        state.quit();
                        // Windows need not keep dispatching our timer after
                        // this message returns. Restore mute leases now.
                        for job in [&mut state.video, &mut state.bridge, &mut state.network]
                            .into_iter()
                            .flatten()
                        {
                            job.poll();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        TRAY_MESSAGE => {
            if lp.0 as u32 == WM_LBUTTONUP {
                command(MENU_SHOW, BN_CLICKED);
            } else if lp.0 as u32 == WM_RBUTTONUP {
                let selected = tray_menu(hwnd);
                if selected != 0 {
                    command(selected, BN_CLICKED);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            if message != 0 && TASKBAR_MESSAGE.with(|m| m.get() == message) {
                STATE.with(|s| {
                    if let Some(state) = s.borrow_mut().as_mut() {
                        state.tray_added = Shell_NotifyIconW(NIM_ADD, &state.tray).as_bool();
                        if !state.tray_added {
                            state.show();
                        }
                    }
                });
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, message, wp, lp)
            }
        }
    }
}
fn audio_status_path(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("naqex-audio-status-{pid}.json"))
}
pub fn request_audio_status() -> Result<String, String> {
    let pid = std::process::id();
    let path = audio_status_path(pid);
    let result = (|| {
        let hwnd = unsafe { FindWindowW(w!("NaqexMirrorSettings"), None) }
            .map_err(|_| "Mirror chưa chạy trong phiên Windows này.")?;
        let mut response = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                AUDIO_STATS_MESSAGE,
                WPARAM(pid as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                2000,
                Some(&mut response),
            )
        };
        if sent.0 == 0 || response != 1 {
            return Err("Mirror chưa trả được số liệu audio.".into());
        }
        std::fs::read_to_string(&path).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(path);
    result
}
pub fn request_exit() -> Result<(), String> {
    unsafe {
        if let Ok(hwnd) = FindWindowW(w!("NaqexMirrorSettings"), None) {
            PostMessageW(hwnd, QUIT_MESSAGE, WPARAM(0), LPARAM(0)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
pub fn run(path: PathBuf, smoke: bool, force_show: bool, show_event: HANDLE) -> Result<(), String> {
    let _theme = ThemeContext::activate()?;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut config = Config::load(&path)?;
    if !edges::AVAILABLE {
        config.edges.enabled = false;
    }
    if !smoke {
        config.start_with_windows = startup::command()?.is_some();
    }
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let class_icon = unsafe { LoadIconW(HINSTANCE(instance.0), PCWSTR(101usize as *const u16)) }
        .map_err(|e| format!("Không tải được icon ứng dụng: {e}"))?;
    for (name, callback) in [
        (
            w!("NaqexMirrorSettings"),
            Some(procedure as unsafe extern "system" fn(_, _, _, _) -> _),
        ),
        (
            w!("NaqexMirrorPage"),
            Some(pane_procedure as unsafe extern "system" fn(_, _, _, _) -> _),
        ),
    ] {
        let class = WNDCLASSW {
            lpfnWndProc: callback,
            hInstance: HINSTANCE(instance.0),
            lpszClassName: name,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.map_err(|e| e.to_string())?,
            hIcon: class_icon,
            hbrBackground: HBRUSH(unsafe { GetStockObject(WHITE_BRUSH) }.0),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err("Không tạo được cửa sổ ứng dụng.".into());
        }
    }
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    let scale = |v: i32| (v as i64 * dpi as i64 / 96) as i32;
    let mut work = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let width = scale(900).min((work.right - work.left - 40).max(620));
    let height = scale(720).min((work.bottom - work.top - 40).max(400));
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NaqexMirrorSettings"),
            w!("Naqex Mirror"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let pane = unsafe {
        CreateWindowExW(
            WS_EX_CONTROLPARENT,
            w!("NaqexMirrorPage"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_VSCROLL,
            0,
            0,
            0,
            0,
            hwnd,
            HMENU(PANE as *mut _),
            HINSTANCE(instance.0),
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let icons = AppIcons::load(unsafe { GetDpiForWindow(hwnd) }.max(96))?;
    icons.apply(hwnd);
    let mut tray = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY_MESSAGE,
        hIcon: icons.small,
        ..Default::default()
    };
    let tip = wide("Naqex Mirror");
    tray.szTip[..tip.len()].copy_from_slice(&tip);
    let tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &tray) }.as_bool();
    TASKBAR_MESSAGE.with(|m| m.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }));
    let page = if config.role == Role::Secondary {
        Page::Audio
    } else {
        Page::Video
    };
    let mut state = State {
        hwnd,
        pane,
        config,
        path,
        items: Vec::new(),
        fonts: [HFONT::default(); 3],
        dpi: unsafe { GetDpiForWindow(hwnd) }.max(96),
        page,
        scroll: 0,
        displays: Vec::new(),
        output_resolutions: Vec::new(),
        windows: Vec::new(),
        window_values: Vec::new(),
        devices: Vec::new(),
        hdmi_rows: Vec::new(),
        apps: Vec::new(),
        video: None,
        bridge: None,
        network: None,
        note: String::new(),
        error: if smoke {
            None
        } else {
            audio::recover_output_mute().err()
        },
        closing: false,
        tray,
        tray_added,
        icons,
        show_event,
        smoke,
        smoke_step: 0,
        next_label: 1000,
        app_images: Vec::new(),
        app_rows: Vec::new(),
        obs_sources: Vec::new(),
        pending_save: None,
        display_refresh_due: None,
        last_saved: Vec::new(),
        startup_synced: false,
        restore_attempted: [false; 3],
        restore_check: Instant::now() - Duration::from_secs(3),
        obs_task: None,
        preview: None,
        obs_metrics: None,
        obs_metrics_snapshot: obs::RuntimeStats::default(),
        edges: None,
        edge_attempted: String::new(),
        usage: None,
        usage_snapshot: usage::Snapshot::default(),
        queued_profile: None,
        profile_guard: None,
        profile_resume: [false; 2],
    };
    if let Err(error) = state.build() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return Err(error);
    }
    if let Err(error) = state.refresh() {
        state.error = Some(error);
    }
    state.startup_synced = state.config.start_with_windows;
    state.last_saved = serde_json::to_vec(&state.config).map_err(|e| e.to_string())?;
    state.layout();
    if !smoke && state.config.role == Role::Secondary {
        if state.config.preview_enabled || std::env::args().any(|arg| arg == "--preview") {
            state.set_page(Page::Video);
        }
        if state.config.preview_enabled && state.config.resume_on_launch {
            if let Err(error) = state.command(PREVIEW, BN_CLICKED) {
                state.error = Some(error);
            }
        }
    }
    let background = std::env::args().any(|arg| arg == "--background");
    let hidden = (state.config.start_hidden || background) && tray_added && !force_show && !smoke;
    STATE.with(|s| *s.borrow_mut() = Some(state));
    unsafe {
        // A caller's STARTUPINFO affects the first call. Apply the saved choice explicitly,
        // with a visible fallback whenever the tray icon could not be created.
        let _ = ShowWindow(hwnd, if hidden { SW_HIDE } else { SW_SHOWNORMAL });
        let _ = ShowWindow(hwnd, if hidden { SW_HIDE } else { SW_SHOWNORMAL });
        SetTimer(hwnd, 1, if smoke { 100 } else { 500 }, None);
    }
    let mut message = MSG::default();
    let exit_code = loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) }.0;
        if result <= 0 {
            break if result < 0 { 1 } else { message.wParam.0 };
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            STATE.with(|slot| {
                if let Some(state) = slot.borrow_mut().as_mut() {
                    state.reveal_focus();
                }
            });
        }
    };
    STATE.with(|s| {
        s.borrow_mut().take();
    });
    if exit_code != 0 {
        Err("Kiểm tra giao diện chưa đạt.".into())
    } else {
        Ok(())
    }
}
