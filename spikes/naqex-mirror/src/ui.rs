use crate::{
    audio,
    config::{self, CaptureMode, Config, Role},
    input_share, startup,
    supervisor::Job,
    video,
};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    path::PathBuf,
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
const SAVE: usize = 204;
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
const TAB_FIRST: usize = 400;
const MENU_SHOW: usize = 501;
const MENU_STOP: usize = 502;
const MENU_QUIT: usize = 503;
const TRAY_MESSAGE: u32 = WM_APP + 10;
const QUIT_MESSAGE: u32 = WM_APP + 11;
const LAYOUT_MESSAGE: u32 = WM_APP + 12;
const TBM_GETPOS: u32 = WM_USER;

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
}
impl Page {
    const ALL: [Self; 4] = [Self::Video, Self::Audio, Self::Connection, Self::Settings];
    fn title(self) -> &'static str {
        match self {
            Self::Video => "Hình ảnh",
            Self::Audio => "Âm thanh",
            Self::Connection => "Kết nối",
            Self::Settings => "Cài đặt",
        }
    }
}
#[derive(Clone, Copy)]
enum Visibility {
    All,
    Main,
    Secondary,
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
    windows: Vec<(u32, String, String)>,
    window_values: Vec<String>,
    devices: Vec<audio::AudioDevice>,
    apps: Vec<(u32, String)>,
    video: Option<Job>,
    bridge: Option<Job>,
    network: Option<Job>,
    note: String,
    error: Option<String>,
    closing: bool,
    tray: NOTIFYICONDATAW,
    tray_added: bool,
    show_event: HANDLE,
    smoke: bool,
    smoke_step: usize,
    next_label: usize,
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
            .clamp(0, 100) as f32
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
        self.video.is_some() || self.bridge.is_some() || self.network.is_some()
    }
    fn visible(&self, item: &Item) -> bool {
        if item.page.is_some_and(|page| page != self.page) {
            return false;
        }
        match item.visibility {
            Visibility::All => true,
            Visibility::Main => self.config.role == Role::Gaming,
            Visibility::Secondary => self.config.role == Role::Secondary,
            Visibility::Display => self.config.capture_mode == CaptureMode::Display,
            Visibility::Window => self.config.capture_mode != CaptureMode::Display,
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
        self.item(
            self.next_label,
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
                LPARAM(100 << 16),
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
        self.item(
            SAVE,
            None,
            Visibility::All,
            w!("BUTTON"),
            "Lưu cài đặt",
            WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            [0, 0, 144, 34],
            false,
            Font::Body,
        )?;
        self.label(
            Page::Video,
            Visibility::All,
            "Nguồn và đầu ra",
            0,
            Font::Heading,
        )?;
        self.combo(Page::Video, Visibility::All, MODE, "Nguồn ghi", 48)?;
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
        self.combo(Page::Video, Visibility::All, TARGET, "Màn hình xuất", 152)?;
        self.combo(Page::Video, Visibility::All, LAYOUT, "Cách hiển thị", 204)?;
        self.combo(Page::Video, Visibility::All, FPS, "Tốc độ khung hình", 256)?;
        self.button(
            Page::Video,
            Visibility::All,
            VIDEO,
            "Bắt đầu truyền hình",
            312,
            190,
        )?;
        self.item(
            VIDEO_STATE,
            Some(Page::Video),
            Visibility::All,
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
            "Âm thanh từ máy phụ",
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
            "Gửi âm thanh về máy chính",
            0,
            Font::Heading,
        )?;
        self.combo(Page::Audio, Visibility::Secondary, APP, "Ứng dụng", 48)?;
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
        for (id, labels) in [
            (ROLE, vec!["Máy chính", "Máy phụ"]),
            (MODE, vec!["Màn hình", "Cửa sổ", "Ứng dụng toàn màn hình"]),
            (LAYOUT, vec!["Giữ tỉ lệ", "Kéo giãn", "Dải phía trên"]),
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
        self.make_fonts();
        self.update_gains();
        Ok(())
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
    fn refresh(&mut self) -> Result<(), String> {
        self.displays = video::list_displays()?;
        self.devices = audio::list_devices()?;
        self.windows = application_windows();
        let labels: Vec<_> = self
            .displays
            .iter()
            .enumerate()
            .map(|(i, d)| {
                format!(
                    "{} · {} · {} × {}{}",
                    i + 1,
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
        choices(
            self.hwnd,
            HDMI,
            "Chọn đầu ra HDMI",
            &labels,
            self.devices
                .iter()
                .position(|v| v.id == self.config.hdmi_device),
        );
        choices(
            self.hwnd,
            LISTEN,
            "Chọn loa hoặc tai nghe",
            &labels,
            self.devices
                .iter()
                .position(|v| v.id == self.config.listening_device),
        );
        self.apps.clear();
        for (pid, title, _) in &self.windows {
            if !self.apps.iter().any(|v| v.0 == *pid)
                && config::validate_audio_process(*pid).is_ok()
            {
                self.apps.push((*pid, title.clone()));
            }
        }
        choices(
            self.hwnd,
            APP,
            "Chọn ứng dụng",
            &self.apps.iter().map(|v| v.1.clone()).collect::<Vec<_>>(),
            self.apps
                .iter()
                .position(|v| v.0 == self.config.return_process_id),
        );
        self.source_windows();
        self.layout();
        Ok(())
    }
    fn read(&mut self) -> Result<(), String> {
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
        self.config.hdmi_device = picked(self.hwnd, HDMI)
            .and_then(|i| self.devices.get(i))
            .map(|v| v.id.clone())
            .unwrap_or_default();
        self.config.listening_device = picked(self.hwnd, LISTEN)
            .and_then(|i| self.devices.get(i))
            .map(|v| v.id.clone())
            .unwrap_or_default();
        self.config.return_process_id = picked(self.hwnd, APP)
            .and_then(|i| self.apps.get(i))
            .map(|v| v.0)
            .unwrap_or(0);
        self.config.fps = match index(self.hwnd, FPS) {
            Some(0) => 30,
            Some(2) => 120,
            _ => 60,
        };
        self.config.layout = match index(self.hwnd, LAYOUT) {
            Some(1) => "stretch",
            Some(2) => "top_strip",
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
        self.config.validate()
    }
    fn save(&mut self) -> Result<(), String> {
        self.read()?;
        let previous = startup::command()?;
        startup::apply(self.config.start_with_windows, &self.path)?;
        if let Err(error) = self.config.save(&self.path) {
            if let Err(rollback) = startup::restore(previous.as_deref()) {
                return Err(format!("{error}\n{rollback}"));
            }
            return Err(error);
        }
        self.note = "Đã lưu cài đặt".into();
        self.error = None;
        Ok(())
    }
    fn set_page(&mut self, page: Page) {
        self.page = if page == Page::Video && self.config.role == Role::Secondary {
            Page::Audio
        } else {
            page
        };
        self.scroll = 0;
        self.layout();
        unsafe {
            let _ = SetFocus(control(self.hwnd, TAB_FIRST + self.page as usize));
        }
    }
    fn command(&mut self, id: usize, notification: u32) -> Result<(), String> {
        if self.closing {
            return Ok(());
        }
        if (TAB_FIRST..TAB_FIRST + 4).contains(&id) && notification == BN_CLICKED {
            self.set_page(Page::ALL[id - TAB_FIRST]);
            return Ok(());
        }
        if id == ROLE && notification == CBN_SELCHANGE {
            self.config.role = if index(self.hwnd, ROLE) == Some(1) {
                Role::Secondary
            } else {
                Role::Gaming
            };
            self.set_page(self.page);
            return Ok(());
        }
        if id == MODE && notification == CBN_SELCHANGE {
            self.config.capture_mode = match index(self.hwnd, MODE) {
                Some(1) => CaptureMode::Window,
                Some(2) => CaptureMode::Fullscreen,
                _ => CaptureMode::Display,
            };
            self.config.source_display.clear();
            self.source_windows();
            self.layout();
            return Ok(());
        }
        if notification != BN_CLICKED {
            return Ok(());
        }
        match id {
            SAVE => return self.save(),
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
            return Ok(());
        }
        self.read()?;
        self.error = None;
        self.note.clear();
        match id {
            VIDEO => {
                if self.config.role != Role::Gaming {
                    return Err("Truyền hình chỉ chạy trên máy chính.".into());
                }
                self.video = Some(Job::video(&self.config)?);
            }
            BRIDGE => self.bridge = Some(Job::bridge(&self.config)?),
            NETWORK => self.network = Some(Job::network(&self.config)?),
            _ => {}
        }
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
        if self.config.role == Role::Secondary && matches!(item.id, NETWORK | LAN_STATE) {
            top -= 272;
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
        let pane_height = (height - 218).max(60);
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
                if self.config.role == Role::Secondary && matches!(i.id, NETWORK | LAN_STATE) {
                    152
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
                    SAVE => {
                        x = width - 168;
                        y = height - 56;
                    }
                    HIDE => {
                        x = width - 336;
                        y = height - 56;
                    }
                    ERROR_DETAILS => {
                        x = width - 440;
                        y = height - 56;
                    }
                    STATUS => {
                        y = height - 55;
                        width_item =
                            (width - if self.error.is_some() { 488 } else { 384 }).max(120);
                    }
                    id if (TAB_FIRST..TAB_FIRST + 4).contains(&id) => {
                        width_item = (width - 48 - 24) / 4;
                        x = 24 + (id - TAB_FIRST) as i32 * (width_item + 8);
                    }
                    _ => {}
                }
            } else {
                if item.stretch {
                    width_item = (width_item + inner - 812).max(90);
                }
                if matches!(item.id, GAME_PERCENT | RETURN_PERCENT) {
                    x = inner - 60;
                }
                if self.config.role == Role::Secondary && matches!(item.id, NETWORK | LAN_STATE) {
                    y -= 272;
                }
                y -= self.scroll;
                if matches!(item.id, FPS | JITTER) {
                    width_item = 160;
                }
            }
            if matches!(
                item.id,
                ROLE | MODE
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
                    self.scale(width_item),
                    self.scale(height_item),
                    true,
                );
                let _ = ShowWindow(item.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
                if (TAB_FIRST..TAB_FIRST + 4).contains(&item.id) {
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
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, true);
        }
    }
    fn update_controls(&self) {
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
        let any = self.busy();
        for (id, enabled) in [
            (ROLE, !any),
            (REFRESH, !any),
            (MODE, self.video.is_none()),
            (DISPLAY, self.video.is_none()),
            (WINDOW, self.video.is_none()),
            (TARGET, self.video.is_none()),
            (FPS, self.video.is_none()),
            (LAYOUT, self.video.is_none()),
            (HDMI, self.bridge.is_none()),
            (LISTEN, self.bridge.is_none() && self.network.is_none()),
            (APP, self.network.is_none()),
            (BIND, self.network.is_none()),
            (PEER, self.network.is_none()),
            (JITTER, self.network.is_none()),
            (TAB_FIRST, self.config.role == Role::Gaming),
        ] {
            unsafe {
                let _ = EnableWindow(control(self.hwnd, id), enabled && !self.closing);
            }
        }
        let status = if self.closing {
            "Đang dừng ứng dụng…".into()
        } else if self.error.is_some() {
            "Có lỗi cần kiểm tra".into()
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
        };
        set_text(self.hwnd, STATUS, &status);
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
        for job in [&self.video, &self.bridge, &self.network]
            .into_iter()
            .flatten()
        {
            job.request_stop();
        }
        self.note.clear();
    }
    fn quit(&mut self) {
        self.closing = true;
        self.stop_jobs();
        self.update_controls();
    }
    fn tick(&mut self) {
        if unsafe { WaitForSingleObject(self.show_event, 0) } == WAIT_OBJECT_0 && !self.closing {
            self.show();
        }
        let previous_error = self.error.is_some();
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
        if self.closing && !self.busy() {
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
                if self.page != Page::Audio {
                    return Err("Trang hình ảnh chưa ẩn trên máy phụ.".into());
                }
                self.config.role = Role::Gaming;
                self.set_page(Page::Video);
                let original = self.dpi;
                for dpi in [96, 144, 192] {
                    self.dpi = dpi;
                    self.make_fonts();
                    self.layout();
                }
                self.dpi = original;
                self.make_fonts();
                self.layout();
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
}
impl Drop for State {
    fn drop(&mut self) {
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
    if notification != BN_CLICKED && notification != CBN_SELCHANGE {
        return;
    }
    // Modal dialogs pump messages. Clone their data, then release STATE before opening one.
    let error = STATE.with(|slot| {
        let mut binding = slot.borrow_mut();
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
        WM_COMMAND => {
            command(wp.0 & 0xffff, ((wp.0 >> 16) & 0xffff) as u32);
            LRESULT(0)
        }
        WM_HSCROLL => {
            STATE.with(|s| {
                if let Ok(slot) = s.try_borrow() {
                    if let Some(state) = slot.as_ref() {
                        state.update_gains();
                    }
                }
            });
            LRESULT(0)
        }
        WM_VSCROLL | WM_MOUSEWHEEL => {
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    if message == WM_MOUSEWHEEL {
                        state.scroll -= ((wp.0 >> 16) as u16 as i16 as i32) * 48 / 120;
                    } else {
                        match (wp.0 & 0xffff) as i32 {
                            n if n == SB_LINEUP.0 => state.scroll -= 24,
                            n if n == SB_LINEDOWN.0 => state.scroll += 24,
                            n if n == SB_PAGEUP.0 => state.scroll -= 160,
                            n if n == SB_PAGEDOWN.0 => state.scroll += 160,
                            n if n == SB_THUMBTRACK.0 || n == SB_THUMBPOSITION.0 => {
                                let mut info = SCROLLINFO {
                                    cbSize: size_of::<SCROLLINFO>() as u32,
                                    fMask: SIF_TRACKPOS,
                                    ..Default::default()
                                };
                                if GetScrollInfo(state.pane, SB_VERT, &mut info).is_ok() {
                                    state.scroll = info.nTrackPos;
                                }
                            }
                            _ => {}
                        }
                    }
                    state.layout();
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
    if !smoke {
        config.start_with_windows = startup::command()?.is_some();
    }
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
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
    let height = scale(660).min((work.bottom - work.top - 40).max(400));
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
    let mut tray = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY_MESSAGE,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION) }.map_err(|e| e.to_string())?,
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
        windows: Vec::new(),
        window_values: Vec::new(),
        devices: Vec::new(),
        apps: Vec::new(),
        video: None,
        bridge: None,
        network: None,
        note: String::new(),
        error: None,
        closing: false,
        tray,
        tray_added,
        show_event,
        smoke,
        smoke_step: 0,
        next_label: 1000,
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
    state.layout();
    let hidden = state.config.start_hidden && tray_added && !force_show && !smoke;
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
