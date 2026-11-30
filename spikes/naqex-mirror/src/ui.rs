use crate::{
    audio,
    config::{self, Config, Role},
    supervisor::Job,
    transport, video,
};
use std::{cell::RefCell, mem::size_of, path::PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Controls::EM_SETPASSWORDCHAR;
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::EnableWindow, Shell::*, WindowsAndMessaging::*},
};

const ROLE: usize = 101;
const SOURCE: usize = 102;
const TARGET: usize = 103;
const HDMI: usize = 104;
const LISTEN: usize = 105;
const APP: usize = 106;
const BIND: usize = 107;
const PEER: usize = 108;
const KEY: usize = 109;
const GAME_GAIN: usize = 110;
const RETURN_GAIN: usize = 111;
const VIDEO: usize = 201;
const BRIDGE: usize = 202;
const NETWORK: usize = 203;
const SAVE: usize = 204;
const GENERATE: usize = 205;
const REFRESH: usize = 206;
const HIDE: usize = 207;
const STATUS: usize = 301;
const TRAY: u32 = WM_APP + 10;
const SHOW_KEY: usize = 208;

thread_local! {static STATE:RefCell<Option<State>>=const {RefCell::new(None)};}

struct State {
    hwnd: HWND,
    config: Config,
    path: PathBuf,
    source_values: Vec<String>,
    displays: Vec<video::DisplayInfo>,
    devices: Vec<audio::AudioDevice>,
    apps: Vec<(u32, String)>,
    video: Option<Job>,
    bridge: Option<Job>,
    network: Option<Job>,
    note: String,
    closing: bool,
    smoke: bool,
    tray: bool,
    key_visible: bool,
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn control(hwnd: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(hwnd, id as i32).unwrap_or_default() }
}
fn text(hwnd: HWND, id: usize) -> String {
    let mut buffer = [0u16; 4096];
    let length = unsafe { GetWindowTextW(control(hwnd, id), &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}
fn set_text(hwnd: HWND, id: usize, value: &str) {
    unsafe {
        let _ = SetWindowTextW(control(hwnd, id), PCWSTR(wide(value).as_ptr()));
    }
}
fn index(hwnd: HWND, id: usize) -> Option<usize> {
    let value = unsafe { SendMessageW(control(hwnd, id), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
    (value >= 0).then_some(value as usize)
}
fn select(hwnd: HWND, id: usize, value: usize) {
    unsafe {
        SendMessageW(control(hwnd, id), CB_SETCURSEL, WPARAM(value), LPARAM(0));
    }
}
fn fill(hwnd: HWND, id: usize, items: &[String]) {
    unsafe {
        SendMessageW(control(hwnd, id), CB_RESETCONTENT, WPARAM(0), LPARAM(0));
        for item in items {
            SendMessageW(
                control(hwnd, id),
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(wide(item).as_ptr() as isize),
            );
        }
    }
}

pub fn application_windows() -> Vec<(u32, String, String)> {
    unsafe extern "system" fn callback(hwnd: HWND, param: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        let mut title = [0u16; 512];
        let count = GetWindowTextW(hwnd, &mut title);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if count > 0 && pid != std::process::id() {
            let name = String::from_utf16_lossy(&title[..count as usize]);
            let items = &mut *(param.0 as *mut Vec<(u32, String, String)>);
            items.push((pid, name, format!("window:{}", hwnd.0 as usize)));
        }
        true.into()
    }
    let mut items = Vec::<(u32, String, String)>::new();
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut items as *mut _ as isize));
    }
    items
}

impl State {
    fn refresh(&mut self) -> Result<(), String> {
        self.displays = video::list_displays()?;
        self.devices = audio::list_devices()?;
        let windows = application_windows();
        self.source_values = self
            .displays
            .iter()
            .map(|display| display.name.clone())
            .collect();
        let mut source_labels: Vec<String> = self
            .displays
            .iter()
            .map(|display| {
                format!(
                    "{} · {}×{}{}",
                    display.label,
                    display.width,
                    display.height,
                    if display.hdr { " · HDR" } else { "" }
                )
            })
            .collect();
        for (_, title, key) in &windows {
            source_labels.push(format!("Cửa sổ · {title}"));
            self.source_values.push(key.clone());
        }
        fill(self.hwnd, SOURCE, &source_labels);
        fill(
            self.hwnd,
            TARGET,
            &self
                .displays
                .iter()
                .map(|display| {
                    format!(
                        "{} · {}×{}{}",
                        display.label,
                        display.width,
                        display.height,
                        if display.hdr { " · HDR" } else { "" }
                    )
                })
                .collect::<Vec<_>>(),
        );
        for id in [HDMI, LISTEN] {
            fill(
                self.hwnd,
                id,
                &self
                    .devices
                    .iter()
                    .map(|device| {
                        format!(
                            "{}{}",
                            device.name,
                            if device.is_default {
                                " (mặc định)"
                            } else {
                                ""
                            }
                        )
                    })
                    .collect::<Vec<_>>(),
            );
        }
        self.apps.clear();
        for (pid, title, _) in windows {
            if !self.apps.iter().any(|item| item.0 == pid)
                && config::validate_audio_process(pid).is_ok()
            {
                self.apps.push((pid, title));
            }
        }
        fill(
            self.hwnd,
            APP,
            &self
                .apps
                .iter()
                .map(|(_, name)| name.clone())
                .collect::<Vec<_>>(),
        );
        if let Some(i) = self
            .source_values
            .iter()
            .position(|value| *value == self.config.source_display)
        {
            select(self.hwnd, SOURCE, i);
        }
        if let Some(i) = self
            .displays
            .iter()
            .position(|value| value.name == self.config.target_display)
        {
            select(self.hwnd, TARGET, i);
        }
        if let Some(i) = self
            .devices
            .iter()
            .position(|value| value.id == self.config.hdmi_device)
        {
            select(self.hwnd, HDMI, i);
        }
        if let Some(i) = self
            .devices
            .iter()
            .position(|value| value.id == self.config.listening_device)
        {
            select(self.hwnd, LISTEN, i);
        }
        if let Some(i) = self
            .apps
            .iter()
            .position(|value| value.0 == self.config.return_process_id)
        {
            select(self.hwnd, APP, i);
        }
        self.note = "Chọn lại nguồn, màn capture và ứng dụng sau khi mở app.".into();
        Ok(())
    }

    fn read(&mut self) -> Result<(), String> {
        self.config.role = if index(self.hwnd, ROLE) == Some(1) {
            Role::Secondary
        } else {
            Role::Gaming
        };
        self.config.source_display = index(self.hwnd, SOURCE)
            .and_then(|i| self.source_values.get(i))
            .cloned()
            .unwrap_or_default();
        self.config.target_display = index(self.hwnd, TARGET)
            .and_then(|i| self.displays.get(i))
            .map(|v| v.name.clone())
            .unwrap_or_default();
        self.config.hdmi_device = index(self.hwnd, HDMI)
            .and_then(|i| self.devices.get(i))
            .map(|v| v.id.clone())
            .unwrap_or_default();
        self.config.listening_device = index(self.hwnd, LISTEN)
            .and_then(|i| self.devices.get(i))
            .map(|v| v.id.clone())
            .unwrap_or_default();
        self.config.return_process_id = index(self.hwnd, APP)
            .and_then(|i| self.apps.get(i))
            .map(|v| v.0)
            .unwrap_or(0);
        self.config.network_bind = text(self.hwnd, BIND).trim().into();
        self.config.network_peer = text(self.hwnd, PEER).trim().into();
        self.config.network_key = text(self.hwnd, KEY).trim().into();
        self.config.game_gain = text(self.hwnd, GAME_GAIN)
            .parse::<f32>()
            .map_err(|_| "Âm lượng game không hợp lệ.".to_string())?
            / 100.0;
        self.config.return_gain = text(self.hwnd, RETURN_GAIN)
            .parse::<f32>()
            .map_err(|_| "Âm lượng laptop không hợp lệ.".to_string())?
            / 100.0;
        self.config.validate()
    }

    fn command(&mut self, id: usize) -> Result<(), String> {
        if id == SHOW_KEY {
            self.key_visible = !self.key_visible;
            unsafe {
                SendMessageW(
                    control(self.hwnd, KEY),
                    EM_SETPASSWORDCHAR,
                    WPARAM(if self.key_visible { 0 } else { '●' as usize }),
                    LPARAM(0),
                );
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(
                    control(self.hwnd, KEY),
                    None,
                    true,
                );
            }
            set_text(
                self.hwnd,
                SHOW_KEY,
                if self.key_visible {
                    "Ẩn khóa"
                } else {
                    "Hiện khóa"
                },
            );
            return Ok(());
        }
        if id == HIDE {
            if self.tray {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            } else {
                self.note = "Không có tray; giữ cửa sổ để có thể dừng.".into();
            }
            return Ok(());
        }
        if id == REFRESH {
            if self.video.is_some() || self.bridge.is_some() || self.network.is_some() {
                return Err("Dừng các luồng trước khi làm mới thiết bị.".into());
            }
            self.read()?;
            return self.refresh();
        }
        if id == GENERATE {
            if self.network.is_some() {
                return Err("Dừng LAN trước khi đổi khóa.".into());
            }
            self.config.network_key = config::key_to_hex(&transport::generate_key()?);
            set_text(self.hwnd, KEY, &self.config.network_key);
            self.note = "Đã tạo khóa; dùng cùng khóa ở hai máy.".into();
            return Ok(());
        }
        let active = match id {
            VIDEO => &self.video,
            BRIDGE => &self.bridge,
            NETWORK => &self.network,
            _ => &None,
        };
        if let Some(active) = active {
            active.request_stop();
            return Ok(());
        }
        self.read()?;
        match id {
            VIDEO => {
                if self.config.role != Role::Gaming {
                    return Err("Video chạy trên PC chính.".into());
                }
                self.video = Some(Job::video(&self.config)?);
            }
            BRIDGE => self.bridge = Some(Job::bridge(&self.config)?),
            NETWORK => self.network = Some(Job::network(&self.config)?),
            SAVE => {
                self.config.save(&self.path)?;
                self.note = "Đã lưu cấu hình local; chưa tự khởi chạy.".into();
            }
            _ => {}
        }
        Ok(())
    }

    fn tick(&mut self) {
        let mut lines = Vec::new();
        for (label, job) in [
            ("Hình", &mut self.video),
            ("HDMI", &mut self.bridge),
            ("LAN", &mut self.network),
        ] {
            if let Some(active) = job.as_mut() {
                active.poll();
                lines.push(format!("{label}: {}", active.status));
                let stats = match label {
                    "Hình" => active.video_stats.summary(),
                    "HDMI" => active.audio_stats.summary(),
                    _ => format!(
                        "{} | {}",
                        active.network_stats.summary(),
                        active.audio_stats.summary()
                    ),
                };
                lines.push(stats);
                if active.finished() {
                    self.note = active.status.clone();
                    *job = None;
                }
            }
        }
        set_text(
            self.hwnd,
            VIDEO,
            if self.video.is_some() {
                "Dừng hình"
            } else {
                "Bật mirror"
            },
        );
        set_text(
            self.hwnd,
            BRIDGE,
            if self.bridge.is_some() {
                "Dừng HDMI"
            } else {
                "Gửi tiếng HDMI"
            },
        );
        set_text(
            self.hwnd,
            NETWORK,
            if self.network.is_some() {
                "Dừng LAN"
            } else {
                "Bật audio LAN"
            },
        );
        let busy = self.video.is_some() || self.bridge.is_some() || self.network.is_some();
        unsafe {
            let _ = EnableWindow(control(self.hwnd, ROLE), !busy);
        }
        if let Ok(gain) = text(self.hwnd, GAME_GAIN).parse::<f32>() {
            if let Some(job) = &self.bridge {
                if gain.is_finite() {
                    job.set_gain(gain / 100.0);
                }
            }
        }
        if let Ok(gain) = text(self.hwnd, RETURN_GAIN).parse::<f32>() {
            if let Some(job) = &self.network {
                if gain.is_finite() {
                    job.set_gain(gain / 100.0);
                }
            }
        }
        lines.push(self.note.clone());
        set_text(self.hwnd, STATUS, &lines.join("\r\n"));
        if self.closing && !busy {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }

    fn stop_all(&mut self) {
        self.closing = true;
        self.note = "Đang dừng và giải phóng thiết bị…".into();
        for job in [&self.video, &self.bridge, &self.network]
            .into_iter()
            .flatten()
        {
            job.request_stop();
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_COMMAND => {
            if ((wp.0 >> 16) & 0xffff) == 0 {
                STATE.with(|state| {
                    if let Some(state) = state.borrow_mut().as_mut() {
                        if let Err(error) = state.command(wp.0 & 0xffff) {
                            state.note = error;
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_TIMER => {
            STATE.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    if state.smoke {
                        state.stop_all();
                    }
                    state.tick();
                }
            });
            LRESULT(0)
        }
        WM_CLOSE => {
            STATE.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    state.stop_all();
                }
            });
            LRESULT(0)
        }
        TRAY => {
            if lp.0 as u32 == WM_LBUTTONUP || lp.0 as u32 == WM_RBUTTONUP {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wp, lp),
    }
}

fn add(
    hwnd: HWND,
    class: &str,
    title: &str,
    id: usize,
    style: WINDOW_STYLE,
    bounds: [i32; 4],
) -> Result<HWND, String> {
    let [x, y, width, height] = bounds;
    let child = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(wide(class).as_ptr()),
            PCWSTR(wide(title).as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            width,
            height,
            hwnd,
            HMENU(id as *mut _),
            HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0),
            None,
        )
    }
    .map_err(|e| format!("Không tạo được điều khiển: {e}"))?;
    unsafe {
        SendMessageW(
            child,
            WM_SETFONT,
            WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize),
            LPARAM(1),
        );
    }
    Ok(child)
}
fn label(hwnd: HWND, title: &str, x: i32, y: i32, width: i32) -> Result<(), String> {
    add(hwnd, "STATIC", title, 0, WINDOW_STYLE(0), [x, y, width, 22]).map(|_| ())
}
fn combo(hwnd: HWND, id: usize, x: i32, y: i32, width: i32) -> Result<(), String> {
    add(
        hwnd,
        "COMBOBOX",
        "",
        id,
        WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
        [x, y, width, 300],
    )
    .map(|_| ())
}
fn edit(
    hwnd: HWND,
    id: usize,
    value: &str,
    x: i32,
    y: i32,
    width: i32,
    secret: bool,
) -> Result<(), String> {
    add(
        hwnd,
        "EDIT",
        value,
        id,
        WS_TABSTOP
            | WS_BORDER
            | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | if secret { ES_PASSWORD as u32 } else { 0 }),
        [x, y, width, 26],
    )
    .map(|_| ())
}
fn button(hwnd: HWND, id: usize, title: &str, x: i32, y: i32, width: i32) -> Result<(), String> {
    add(
        hwnd,
        "BUTTON",
        title,
        id,
        WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
        [x, y, width, 30],
    )
    .map(|_| ())
}

pub fn run(path: PathBuf, smoke: bool) -> Result<(), String> {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let config = Config::load(&path)?;
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: HINSTANCE(instance.0),
        lpszClassName: w!("NaqexMirrorSettings"),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.map_err(|e| e.to_string())?,
        hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
        ..Default::default()
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err("Không đăng ký được cửa sổ.".into());
    }
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NaqexMirrorSettings"),
            w!("Naqex Mirror · Bản thử nghiệm"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            930,
            730,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let setup = (|| {
        label(hwnd, "Máy này", 22, 20, 120)?;
        combo(hwnd, ROLE, 150, 16, 230)?;
        fill(hwnd, ROLE, &["PC gaming".into(), "Laptop / PC phụ".into()]);
        select(
            hwnd,
            ROLE,
            if config.role == Role::Secondary { 1 } else { 0 },
        );
        button(hwnd, REFRESH, "Làm mới thiết bị", 650, 16, 220)?;
        label(hwnd, "Nguồn hình", 22, 65, 120)?;
        combo(hwnd, SOURCE, 150, 60, 720)?;
        label(hwnd, "Màn capture", 22, 104, 120)?;
        combo(hwnd, TARGET, 150, 99, 720)?;
        label(hwnd,"Màn capture và Dell passthrough hiển thị cùng hình. Dừng mirror sẽ lộ desktop cho card.",150,138,720)?;
        button(hwnd, VIDEO, "Bật mirror", 150, 166, 180)?;
        label(hwnd, "Tiếng HDMI", 22, 220, 120)?;
        combo(hwnd, HDMI, 150, 215, 540)?;
        edit(
            hwnd,
            GAME_GAIN,
            &format!("{:.0}", config.game_gain * 100.0),
            710,
            215,
            65,
            false,
        )?;
        label(hwnd, "%", 786, 219, 40)?;
        button(hwnd, BRIDGE, "Gửi tiếng HDMI", 150, 253, 180)?;
        label(hwnd, "Loa nghe LAN", 22, 305, 125)?;
        combo(hwnd, LISTEN, 150, 300, 540)?;
        edit(
            hwnd,
            RETURN_GAIN,
            &format!("{:.0}", config.return_gain * 100.0),
            710,
            300,
            65,
            false,
        )?;
        label(hwnd, "%", 786, 304, 40)?;
        label(hwnd, "App gửi từ laptop", 22, 344, 125)?;
        combo(hwnd, APP, 150, 339, 720)?;
        label(hwnd, "Máy này IP:cổng", 22, 386, 130)?;
        edit(hwnd, BIND, &config.network_bind, 150, 381, 285, false)?;
        label(hwnd, "Máy kia IP:cổng", 465, 386, 130)?;
        edit(hwnd, PEER, &config.network_peer, 600, 381, 270, false)?;
        label(hwnd, "Khóa ghép nối", 22, 426, 125)?;
        edit(hwnd, KEY, &config.network_key, 150, 421, 540, true)?;
        button(hwnd, GENERATE, "Tạo khóa", 710, 418, 160)?;
        button(hwnd, NETWORK, "Bật audio LAN", 150, 463, 180)?;
        button(hwnd, SAVE, "Lưu cấu hình", 350, 463, 180)?;
        button(hwnd, HIDE, "Thu xuống tray", 550, 463, 180)?;
        button(hwnd, SHOW_KEY, "Hiện khóa", 750, 463, 120)?;
        add(
            hwnd,
            "STATIC",
            "Chưa chạy.",
            STATUS,
            WINDOW_STYLE(0),
            [22, 513, 850, 108],
        )?;
        label(
            hwnd,
            "Naqex Mirror · Dựa trên RitschyMirror © 2026 RitschyRigz · MIT",
            22,
            643,
            850,
        )?;
        Ok::<(), String>(())
    })();
    if let Err(error) = setup {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return Err(error);
    }
    let mut tray = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION) }.map_err(|e| e.to_string())?,
        ..Default::default()
    };
    let tip = wide("Naqex Mirror — bấm để mở điều khiển");
    tray.szTip[..tip.len()].copy_from_slice(&tip);
    let tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &tray) }.as_bool();
    let mut state = State {
        hwnd,
        config,
        path,
        source_values: Vec::new(),
        displays: Vec::new(),
        devices: Vec::new(),
        apps: Vec::new(),
        video: None,
        bridge: None,
        network: None,
        note: String::new(),
        closing: false,
        smoke,
        tray: tray_added,
        key_visible: false,
    };
    if let Err(error) = state.refresh() {
        state.note = error;
    }
    STATE.with(|slot| *slot.borrow_mut() = Some(state));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        SetTimer(hwnd, 1, if smoke { 100 } else { 500 }, None);
    }
    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) }.0;
        if result <= 0 {
            break;
        }
        unsafe {
            if !IsDialogMessageW(hwnd, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    if tray_added {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &tray);
        }
    }
    STATE.with(|slot| {
        slot.borrow_mut().take();
    });
    Ok(())
}
