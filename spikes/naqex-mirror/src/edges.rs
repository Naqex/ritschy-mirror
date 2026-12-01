use crate::{
    config::{Config, Role},
    video,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cell::RefCell,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    NetworkManagement::IpHelper::*,
    Networking::WinSock::AF_INET,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const INSET: i32 = 24;
// Paused after live handoff caused stuck keys. Keep transport disabled until revalidated.
pub const AVAILABLE: bool = false;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum Side {
    Below,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    side: Side,
    unit: u16,
}
#[derive(Clone, Copy)]
struct Portal {
    side: Side,
    rect: RECT,
}
fn inside(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}
fn unit(value: i32, start: i32, end: i32) -> u16 {
    ((value - start).clamp(0, end - start - 1) as i64 * 65535 / (end - start - 1).max(1) as i64)
        as u16
}
fn coordinate(u: u16, start: i32, end: i32) -> i32 {
    (start + (u as i64 * (end - start - 1) as i64 / 65535) as i32).clamp(
        start + INSET.min((end - start) / 3),
        end - 1 - INSET.min((end - start) / 3),
    )
}
fn entry(hit: Hit, rect: RECT, returning: bool) -> POINT {
    match (hit.side, returning) {
        (Side::Below, false) => POINT {
            x: coordinate(hit.unit, rect.left, rect.right),
            y: rect.top + INSET,
        },
        (Side::Right, false) => POINT {
            x: rect.left + INSET,
            y: coordinate(hit.unit, rect.top, rect.bottom),
        },
        (Side::Below, true) => POINT {
            x: coordinate(hit.unit, rect.left, rect.right),
            y: rect.bottom - 1 - INSET,
        },
        (Side::Right, true) => POINT {
            x: rect.right - 1 - INSET,
            y: coordinate(hit.unit, rect.top, rect.bottom),
        },
    }
}
fn crossing(
    p: POINT,
    previous: POINT,
    portals: &[Portal],
    screens: &[RECT],
    main: bool,
) -> Option<Hit> {
    portals.iter().find_map(|portal| {
        let r = portal.rect;
        if !inside(r, p) {
            return None;
        }
        let (at_edge, neighbor, u) = match (portal.side, main) {
            (Side::Below, true) => (
                p.y >= r.bottom - 2 && p.y >= previous.y,
                POINT {
                    x: p.x,
                    y: r.bottom,
                },
                unit(p.x, r.left, r.right),
            ),
            (Side::Right, true) => (
                p.x >= r.right - 2 && p.x >= previous.x,
                POINT { x: r.right, y: p.y },
                unit(p.y, r.top, r.bottom),
            ),
            (Side::Below, false) => (
                p.y <= r.top + 1 && p.y <= previous.y,
                POINT {
                    x: p.x,
                    y: r.top - 1,
                },
                unit(p.x, r.left, r.right),
            ),
            (Side::Right, false) => (
                p.x <= r.left + 1 && p.x <= previous.x,
                POINT {
                    x: r.left - 1,
                    y: p.y,
                },
                unit(p.y, r.top, r.bottom),
            ),
        };
        let away_from_corner = match portal.side {
            Side::Below => p.x >= r.left + INSET && p.x < r.right - INSET,
            Side::Right => p.y >= r.top + INSET && p.y < r.bottom - INSET,
        };
        (at_edge && away_from_corner && !screens.iter().any(|s| inside(*s, neighbor))).then_some(
            Hit {
                side: portal.side,
                unit: u,
            },
        )
    })
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
enum Wire {
    Ping {
        session: u64,
    },
    Pong {
        session: u64,
        ready: bool,
    },
    Enter {
        session: u64,
        seq: u64,
        side: Side,
        unit: u16,
    },
    Entered {
        session: u64,
        seq: u64,
    },
    Back {
        session: u64,
        seq: u64,
        side: Side,
        unit: u16,
    },
    Backed {
        session: u64,
        seq: u64,
    },
    Local {
        session: u64,
    },
}
fn send(socket: &UdpSocket, peer: SocketAddr, message: &Wire) -> Result<(), String> {
    let mut bytes = b"NME1".to_vec();
    bytes.extend(serde_json::to_vec(message).map_err(|e| e.to_string())?);
    socket
        .send_to(&bytes, peer)
        .map(|_| ())
        .map_err(|e| format!("Không gửi được lệnh chuyển chuột: {e}"))
}
fn decode(bytes: &[u8]) -> Option<Wire> {
    if bytes.len() > 512 {
        return None;
    }
    serde_json::from_slice(bytes.strip_prefix(b"NME1")?).ok()
}
fn endpoints(config: &Config) -> Result<(SocketAddr, SocketAddr), String> {
    let (a, b) = config.network()?;
    if !a.is_ipv4() || !b.is_ipv4() || a.ip() == b.ip() {
        return Err("Chuyển chuột cần địa chỉ IPv4 riêng của hai máy.".into());
    }
    Ok((
        SocketAddr::new(a.ip(), config.edges.port),
        SocketAddr::new(b.ip(), config.edges.port),
    ))
}
fn connected(peer: Ipv4Addr) -> bool {
    unsafe {
        let mut bytes = 0;
        if GetExtendedTcpTable(
            None,
            &mut bytes,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        ) != ERROR_INSUFFICIENT_BUFFER.0
            || bytes > 4 * 1024 * 1024
        {
            return false;
        }
        let mut data = vec![0u32; (bytes as usize + 3) / 4];
        if GetExtendedTcpTable(
            Some(data.as_mut_ptr().cast()),
            &mut bytes,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        ) != 0
        {
            return false;
        }
        let count = data[0] as usize;
        let offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
        if offset + count * std::mem::size_of::<MIB_TCPROW_OWNER_PID>() > bytes as usize {
            return false;
        }
        let rows = std::slice::from_raw_parts(
            (data.as_ptr() as *const u8)
                .add(offset)
                .cast::<MIB_TCPROW_OWNER_PID>(),
            count,
        );
        rows.iter().any(|r| {
            r.dwState == MIB_TCP_STATE_ESTAB.0 as u32
                && Ipv4Addr::from(r.dwRemoteAddr.to_ne_bytes()) == peer
                && crate::config::process_image(r.dwOwningPid)
                    .is_ok_and(|path| path.ends_with("\\powertoys.mousewithoutborders.exe"))
        })
    }
}

struct Provider {
    path: PathBuf,
    journal: PathBuf,
    original_easy: i64,
}
#[derive(Serialize, Deserialize)]
struct Lease {
    easy: i64,
    pid: u32,
}
impl Provider {
    fn read(config: &Config) -> Result<(PathBuf, Value, u16, u16), String> {
        let path = if config.edges.mwb_settings_path.is_empty() {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Không tìm thấy cấu hình MWB.")?)
                .join("Microsoft/PowerToys/MouseWithoutBorders/settings.json")
        } else {
            PathBuf::from(&config.edges.mwb_settings_path)
        };
        let bytes =
            std::fs::read(&path).map_err(|_| "Không đọc được cấu hình Mouse Without Borders.")?;
        if bytes.len() > 65536 {
            return Err("Cấu hình MWB vượt giới hạn.".into());
        }
        let settings: Value =
            serde_json::from_slice(&bytes).map_err(|_| "Cấu hình MWB không hợp lệ.")?;
        let p = &settings["properties"];
        let matrix = p["MachineMatrixString"]
            .as_array()
            .ok_or("MWB chưa ghép máy.")?;
        let name = std::env::var("COMPUTERNAME").map_err(|_| "Không đọc được tên máy.")?;
        let local = matrix
            .iter()
            .position(|v| v.as_str().is_some_and(|v| v.eq_ignore_ascii_case(&name)))
            .ok_or("Cấu hình MWB không thuộc máy hiện tại.")?;
        let others: Vec<_> = matrix
            .iter()
            .enumerate()
            .filter(|(i, v)| *i != local && v.as_str().is_some_and(|v| !v.trim().is_empty()))
            .collect();
        if matrix.len() > 4 || others.len() != 1 {
            return Err("Chuyển theo màn hình hiện hỗ trợ đúng hai máy đã ghép trong MWB.".into());
        }
        let base = p["HotKeySwitchMachine"]["value"].as_u64().unwrap_or(112);
        if base != 112 && base != 49 {
            return Err("Phím chuyển MWB cần là Ctrl+Alt+F1…F4 hoặc Ctrl+Alt+1…4.".into());
        }
        let peer = (base + others[0].0 as u64) as u16;
        Ok((path, settings, (base + local as u64) as u16, peer))
    }
    fn start(config: &Config) -> Result<Self, String> {
        let (path, mut settings, _, _) = Self::read(config)?;
        let mut original_easy = settings["properties"]["EasyMouse"]["value"]
            .as_i64()
            .unwrap_or(1);
        let journal = path.with_extension("naqex-edges-backup.json");
        if journal.exists() {
            let bytes = std::fs::read(&journal).map_err(|e| e.to_string())?;
            if bytes.len() > 1024 {
                return Err("Bản khôi phục MWB không hợp lệ.".into());
            }
            let prior: Lease =
                serde_json::from_slice(&bytes).map_err(|_| "Bản khôi phục MWB không hợp lệ.")?;
            if prior.pid != std::process::id()
                && crate::config::process_image(prior.pid)
                    .is_ok_and(|p| p.ends_with("\\naqex-mirror.exe"))
            {
                return Err("Một phiên Mirror khác đang quản lý biên MWB.".into());
            }
            if original_easy == 0 {
                original_easy = prior.easy;
            }
        }
        std::fs::write(
            &journal,
            serde_json::to_vec(&Lease {
                easy: original_easy,
                pid: std::process::id(),
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("Không lưu được trạng thái khôi phục MWB: {e}"))?;
        let provider = Self {
            path,
            journal,
            original_easy,
        };
        settings["properties"]["EasyMouse"]["value"] = 0.into();
        write_settings(&provider.path, &settings)?;
        Ok(provider)
    }
    fn restore(&self) -> Result<(), String> {
        if !self.journal.exists() {
            return Ok(());
        }
        let bytes = std::fs::read(&self.path).map_err(|e| e.to_string())?;
        let mut settings: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if settings["properties"]["EasyMouse"]["value"] == 0 {
            settings["properties"]["EasyMouse"]["value"] = self.original_easy.into();
            write_settings(&self.path, &settings)?;
        }
        std::fs::remove_file(&self.journal).map_err(|e| e.to_string())
    }
}
fn write_settings(path: &std::path::Path, value: &Value) -> Result<(), String> {
    let temp = path.with_extension("naqex.tmp");
    std::fs::write(
        &temp,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(temp, path)
        .map_err(|e| format!("Không cập nhật được chế độ chuyển biên MWB: {e}"))
}
impl Drop for Provider {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}
fn modifiers_held() -> bool {
    [
        VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON, VK_MBUTTON,
    ]
    .iter()
    .any(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0)
}
fn switch(key: u16) -> Result<(), String> {
    if modifiers_held() {
        return Err("Thả phím bổ trợ và nút chuột trước khi chuyển máy.".into());
    }
    let keys = [
        (VK_LCONTROL.0, false),
        (VK_LMENU.0, false),
        (key, false),
        (key, true),
        (VK_LMENU.0, true),
        (VK_LCONTROL.0, true),
    ];
    let inputs: Vec<_> = keys
        .into_iter()
        .map(|(key, up)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(key),
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    ..Default::default()
                },
            },
        })
        .collect();
    if unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) } != inputs.len() as u32 {
        let _ = unsafe { SendInput(&inputs[3..], std::mem::size_of::<INPUT>() as i32) };
        return Err(
            "Windows chặn lệnh chuyển MWB; kiểm tra ứng dụng đang chạy với quyền admin.".into(),
        );
    }
    Ok(())
}
fn bootstrap_remote_pointer() -> Result<(), String> {
    // MWB's hotkey arms one centered mouse packet; consume it before peer positioning.
    let inputs = [1, -1].map(|dx| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_MOVE_NOCOALESCE,
                ..Default::default()
            },
        },
    });
    if unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) } != inputs.len() as u32 {
        return Err("Windows chặn bước khởi tạo con trỏ MWB.".into());
    }
    Ok(())
}
fn fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class);
        if ["Progman", "WorkerW", "Shell_TrayWnd"]
            .contains(&String::from_utf16_lossy(&class[..n.max(0) as usize]).as_str())
        {
            return false;
        }
        let mut rect = RECT::default();
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetWindowRect(hwnd, &mut rect).is_ok()
            && GetMonitorInfoW(monitor, &mut info).as_bool()
            && rect.left <= info.rcMonitor.left
            && rect.top <= info.rcMonitor.top
            && rect.right >= info.rcMonitor.right
            && rect.bottom >= info.rcMonitor.bottom
    }
}
struct HookState {
    main: bool,
    active: bool,
    until: Instant,
    portals: Vec<Portal>,
    screens: Vec<RECT>,
    previous: Option<POINT>,
    pending: Option<Hit>,
}
thread_local! { static HOOK:RefCell<Option<HookState>>=const{RefCell::new(None)}; }
unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && wp.0 as u32 == WM_MOUSEMOVE {
        let p = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
        HOOK.with(|slot| {
            if let Ok(mut state) = slot.try_borrow_mut() {
                if let Some(s) = state.as_mut() {
                    if s.active && Instant::now() >= s.until {
                        if let Some(previous) = s.previous {
                            if let Some(hit) = crossing(p, previous, &s.portals, &s.screens, s.main)
                            {
                                s.pending = Some(hit);
                                s.active = false;
                            }
                        }
                    }
                    s.previous = Some(p);
                }
            }
        });
    }
    CallNextHookEx(None, code, wp, lp)
}
struct Hook(HHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
        HOOK.with(|s| s.borrow_mut().take());
    }
}
fn active(value: bool) {
    HOOK.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            s.active = value;
            s.until = Instant::now() + Duration::from_millis(300);
        }
    });
}
fn portals(config: &Config) -> Result<(Vec<Portal>, Vec<RECT>), String> {
    let displays = video::list_displays()?;
    let screens = displays.iter().map(|d| d.bounds).collect();
    let mut result = Vec::new();
    if config.role == Role::Gaming {
        for (side, id) in [
            (Side::Below, &config.edges.below_monitor_id),
            (Side::Right, &config.edges.right_monitor_id),
        ] {
            if id.is_empty() {
                continue;
            }
            let found: Vec<_> = displays.iter().filter(|d| d.stable_id == *id).collect();
            if found.len() != 1 {
                return Err("Không tìm thấy duy nhất màn hình đã chọn cho biên chuột.".into());
            }
            result.push(Portal {
                side,
                rect: found[0].bounds,
            });
        }
        if result.is_empty() {
            return Err("Chọn màn hình cho cạnh dưới hoặc cạnh phải.".into());
        }
    } else {
        let primary = displays
            .iter()
            .find(|d| inside(d.bounds, POINT { x: 0, y: 0 }))
            .ok_or("Không tìm thấy màn hình chính của máy phụ.")?;
        for side in [Side::Below, Side::Right] {
            result.push(Portal {
                side,
                rect: primary.bounds,
            });
        }
    }
    Ok((result, screens))
}
pub fn key(config: &Config) -> String {
    serde_json::to_string(&(
        &config.role,
        &config.edges,
        &config.network_bind,
        &config.network_peer,
    ))
    .unwrap_or_default()
}
pub struct Job {
    stop: Arc<AtomicBool>,
    reclaim: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    thread: Option<JoinHandle<Result<(), String>>>,
}
impl Job {
    pub fn start(config: Config) -> Result<Self, String> {
        if !AVAILABLE {
            return Err("Chuyển biên thử nghiệm đang tạm dừng; dùng MWB như bình thường.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let reclaim = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new("Đang kết nối chuyển chuột…".into()));
        let (a, b, c) = (stop.clone(), reclaim.clone(), status.clone());
        let thread = thread::Builder::new()
            .name("Biên chuột MWB".into())
            .spawn(move || run(config, a, b, c))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            reclaim,
            status,
            thread: Some(thread),
        })
    }
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
    pub fn reclaim(&self) {
        self.reclaim.store(true, Ordering::Release);
    }
    pub fn status(&self) -> String {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
    pub fn finish(mut self) -> Result<(), String> {
        self.thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| "Luồng chuyển chuột gặp lỗi nội bộ.".to_string())?
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.request_stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
pub fn check(config: &Config) -> Result<String, String> {
    let (_, peer) = endpoints(config)?;
    let (_, _, _, _) = Provider::read(config)?;
    let (p, _) = portals(config)?;
    let IpAddr::V4(ip) = peer.ip() else {
        unreachable!()
    };
    Ok(format!(
        "Biên chuột: {} cạnh; MWB TCP connected={}; UDP port={}",
        p.len(),
        connected(ip),
        config.edges.port
    ))
}
fn run(
    config: Config,
    stop: Arc<AtomicBool>,
    reclaim: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
) -> Result<(), String> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let (bind, peer) = endpoints(&config)?;
    let IpAddr::V4(peer_ip) = peer.ip() else {
        unreachable!()
    };
    let socket =
        UdpSocket::bind(bind).map_err(|e| format!("Không mở được cổng chuyển chuột: {e}"))?;
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (routes, screens) = portals(&config)?;
    let (_, _, local_key, peer_key) = Provider::read(&config)?;
    let mut provider: Option<Provider> = None;
    let main = config.role == Role::Gaming;
    let set_status = |value: &str| {
        if let Ok(mut s) = status.lock() {
            if *s != value {
                *s = value.into();
            }
        }
    };
    HOOK.with(|s| {
        *s.borrow_mut() = Some(HookState {
            main,
            active: false,
            until: Instant::now() + Duration::from_millis(500),
            portals: routes.clone(),
            screens,
            previous: None,
            pending: None,
        })
    });
    let _hook = Hook(
        unsafe {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse),
                HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0),
                0,
            )
        }
        .map_err(|e| e.to_string())?,
    );
    let mut session = if main {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64
    } else {
        0
    };
    let mut seq = 0u64;
    let mut remote = false;
    let mut local = false;
    let mut ready = false;
    let mut last_peer = Instant::now() - Duration::from_secs(10);
    let mut ping = Instant::now() - Duration::from_secs(2);
    let mut enter_pending: Option<(Hit, Instant, Instant)> = None;
    let mut back_pending: Option<(Hit, Instant, Instant)> = None;
    let mut warp: Option<(POINT, Instant)> = None;
    let mut message = MSG::default();
    let mut bytes = [0u8; 513];
    set_status("Đang chờ máy kia · MWB giữ truyền chuột/phím");
    let result = (|| -> Result<(), String> {
        while !stop.load(Ordering::Acquire) {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if ping.elapsed() >= Duration::from_secs(1) {
                let _ = send(&socket, peer, &Wire::Ping { session });
                ping = Instant::now();
            }
            // Bound receive work so a malformed/overactive peer cannot starve the hook pump.
            for _ in 0..32 {
                let Ok((n, from)) = socket.recv_from(&mut bytes) else {
                    break;
                };
                if from != peer {
                    continue;
                }
                let Some(packet) = decode(&bytes[..n]) else {
                    continue;
                };
                match packet {
                    Wire::Ping { session: s } if !main => {
                        if s != session {
                            session = s;
                            seq = 0;
                            local = false;
                            back_pending = None;
                            warp = None;
                            active(false);
                        }
                        last_peer = Instant::now();
                        let linked = connected(peer_ip);
                        ready = linked;
                        let _ = send(
                            &socket,
                            peer,
                            &Wire::Pong {
                                session,
                                ready: linked,
                            },
                        );
                        if !local {
                            set_status(if linked {
                                "Sẵn sàng · máy chính đang điều khiển"
                            } else {
                                "Chờ MWB kết nối hai máy"
                            });
                        }
                    }
                    Wire::Pong {
                        session: s,
                        ready: r,
                    } if main && s == session => {
                        last_peer = Instant::now();
                        ready = r;
                        if !remote {
                            set_status(if ready {
                                "Sẵn sàng · máy chính đang điều khiển"
                            } else {
                                "Chờ MWB kết nối hai máy"
                            });
                        }
                    }
                    Wire::Enter {
                        session: s,
                        seq: q,
                        side,
                        unit,
                    } if !main && s == session && session != 0 => {
                        if q < seq || !ready || last_peer.elapsed() > Duration::from_secs(3) {
                            continue;
                        }
                        if provider.is_none() {
                            provider = Some(Provider::start(&config)?);
                        }
                        if q > seq {
                            seq = q;
                            local = true;
                            back_pending = None;
                            let rect = routes[0].rect;
                            warp = Some((
                                entry(Hit { side, unit }, rect, false),
                                Instant::now() + Duration::from_millis(80),
                            ));
                            active(false);
                            set_status("Đang điều khiển tại máy phụ");
                        }
                        let _ = send(&socket, peer, &Wire::Entered { session, seq });
                    }
                    Wire::Entered { session: s, seq: q } if main && s == session && q == seq => {
                        if enter_pending.take().is_some() {
                            bootstrap_remote_pointer()?;
                        }
                    }
                    Wire::Back {
                        session: s,
                        seq: q,
                        side,
                        unit,
                    } if main && s == session && q == seq => {
                        if remote {
                            if modifiers_held() {
                                continue;
                            }
                            let Some(route) = routes.iter().find(|r| r.side == side) else {
                                continue;
                            };
                            switch(local_key)?;
                            let rect = route.rect;
                            warp = Some((
                                entry(Hit { side, unit }, rect, true),
                                Instant::now() + Duration::from_millis(80),
                            ));
                            remote = false;
                            enter_pending = None;
                            set_status("Sẵn sàng · máy chính đang điều khiển");
                        }
                        let _ = send(&socket, peer, &Wire::Backed { session, seq });
                    }
                    Wire::Backed { session: s, seq: q } if !main && s == session && q == seq => {
                        local = false;
                        active(false);
                        back_pending = None;
                        warp = None;
                        set_status("Sẵn sàng · máy chính đang điều khiển");
                    }
                    Wire::Local { session: s } if s == session => {
                        if main {
                            reclaim.store(true, Ordering::Release);
                        } else {
                            local = false;
                            active(false);
                            warp = None;
                            back_pending = None;
                        }
                    }
                    _ => {}
                }
            }
            if reclaim.load(Ordering::Acquire)
                || (main && remote && (!ready || last_peer.elapsed() > Duration::from_secs(3)))
            {
                if main {
                    if !modifiers_held() {
                        switch(local_key)?;
                        remote = false;
                        enter_pending = None;
                        active(provider.is_some());
                        reclaim.store(false, Ordering::Release);
                        let _ = send(&socket, peer, &Wire::Local { session });
                    }
                } else {
                    let _ = send(&socket, peer, &Wire::Local { session });
                    local = false;
                    active(false);
                    reclaim.store(false, Ordering::Release);
                }
            }
            if !main && local && (!ready || last_peer.elapsed() > Duration::from_secs(3)) {
                local = false;
                active(false);
                back_pending = None;
                warp = None;
            }
            // Lease Easy Mouse only while both Mirror and MWB peers are available.
            if ready && last_peer.elapsed() < Duration::from_secs(3) {
                if provider.is_none() {
                    provider = Some(Provider::start(&config)?);
                    active(if main { !remote } else { local });
                }
            } else if !remote && !local {
                if let Some(lease) = provider.take() {
                    lease.restore()?;
                }
                active(false);
                set_status("Đang chờ máy kia · MWB giữ truyền chuột/phím");
            }
            let hit = HOOK.with(|s| s.borrow_mut().as_mut().and_then(|s| s.pending.take()));
            if let Some(hit) = hit {
                if main {
                    if !remote
                        && ready
                        && last_peer.elapsed() < Duration::from_secs(2)
                        && !modifiers_held()
                        && !fullscreen()
                        && connected(peer_ip)
                    {
                        // Revalidate topology at the handoff rather than polling DXGI on every mouse move.
                        let (current, _) = portals(&config)?;
                        if current.iter().zip(&routes).any(|(a, b)| a.rect != b.rect) {
                            return Err(
                                "Bố trí màn hình đã đổi; tắt/bật chuyển chuột để cập nhật.".into(),
                            );
                        }
                        switch(peer_key)?;
                        seq = seq.wrapping_add(1);
                        remote = true;
                        send(
                            &socket,
                            peer,
                            &Wire::Enter {
                                session,
                                seq,
                                side: hit.side,
                                unit: hit.unit,
                            },
                        )?;
                        enter_pending = Some((hit, Instant::now(), Instant::now()));
                        set_status("Đang điều khiển tại máy phụ");
                    } else {
                        active(!remote && provider.is_some());
                    }
                } else if local {
                    send(
                        &socket,
                        peer,
                        &Wire::Back {
                            session,
                            seq,
                            side: hit.side,
                            unit: hit.unit,
                        },
                    )?;
                    back_pending = Some((hit, Instant::now(), Instant::now()));
                }
            }
            if let Some((point, deadline)) = warp {
                if Instant::now() >= deadline {
                    unsafe {
                        SetCursorPos(point.x, point.y).map_err(|e| e.to_string())?;
                    }
                    warp = None;
                    active(provider.is_some() && if main { !remote } else { local });
                }
            }
            if let Some((hit, started, last)) = enter_pending.as_mut() {
                if started.elapsed() > Duration::from_millis(800) {
                    reclaim.store(true, Ordering::Release);
                } else if last.elapsed() > Duration::from_millis(100) {
                    let _ = send(
                        &socket,
                        peer,
                        &Wire::Enter {
                            session,
                            seq,
                            side: hit.side,
                            unit: hit.unit,
                        },
                    );
                    *last = Instant::now();
                }
            }
            if let Some((hit, started, last)) = back_pending.as_mut() {
                if started.elapsed() > Duration::from_secs(2) {
                    back_pending = None;
                    active(local);
                } else if last.elapsed() > Duration::from_millis(100) {
                    let _ = send(
                        &socket,
                        peer,
                        &Wire::Back {
                            session,
                            seq,
                            side: hit.side,
                            unit: hit.unit,
                        },
                    );
                    *last = Instant::now();
                }
            }
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, 8, QS_ALLINPUT);
            }
        }
        Ok(())
    })();
    active(false);
    if main && remote && !modifiers_held() {
        let _ = switch(local_key);
    }
    let _ = send(&socket, peer, &Wire::Local { session });
    result.and(provider.as_ref().map(|p| p.restore()).unwrap_or(Ok(())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paused_feature_rejects_saved_enable_without_starting_hooks() {
        let config = Config {
            edges: crate::config::EdgeSettings {
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(matches!(Job::start(config),Err(message) if message.contains("tạm dừng")));
    }
    fn r(x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }
    #[test]
    fn gap_edges_only_and_proportional_return() {
        let screens = [
            r(0, 0, 1920, 1080),
            r(1920, 0, 1280, 720),
            r(0, 1080, 1536, 864),
        ];
        let routes = [
            Portal {
                side: Side::Below,
                rect: screens[1],
            },
            Portal {
                side: Side::Right,
                rect: screens[2],
            },
        ];
        let hit = crossing(
            POINT { x: 2560, y: 719 },
            POINT { x: 2560, y: 710 },
            &routes,
            &screens,
            true,
        )
        .unwrap();
        assert_eq!(hit.side, Side::Below);
        let peer = r(0, 0, 1920, 1080);
        let p = entry(hit, peer, false);
        assert!((p.x - 960).abs() < 2 && p.y == INSET);
        let back = entry(hit, screens[1], true);
        assert!((back.x - 2560).abs() < 2 && back.y == 719 - INSET);
        let right = crossing(
            POINT { x: 1535, y: 1500 },
            POINT { x: 1530, y: 1500 },
            &routes,
            &screens,
            true,
        )
        .unwrap();
        assert_eq!(right.side, Side::Right);
        assert_eq!(entry(right, peer, false).x, INSET);
        assert!(crossing(
            POINT { x: 1921, y: 719 },
            POINT { x: 1921, y: 710 },
            &routes,
            &screens,
            true
        )
        .is_none());
        let occupied = [screens[1], r(1920, 720, 1280, 720)];
        assert!(crossing(
            POINT { x: 2560, y: 719 },
            POINT { x: 2560, y: 710 },
            &routes,
            &occupied,
            true
        )
        .is_none());
    }
    #[test]
    fn control_packets_do_not_accept_audio_or_unknown_commands() {
        assert!(decode(b"NMPCM audio").is_none());
        assert!(decode(b"NME1{\"op\":\"run-command\"}").is_none());
        let mut packet = b"NME1".to_vec();
        packet.extend(
            serde_json::to_vec(&Wire::Enter {
                session: 1,
                seq: 2,
                side: Side::Right,
                unit: 32768,
            })
            .unwrap(),
        );
        assert!(matches!(decode(&packet), Some(Wire::Enter { seq: 2, .. })));
    }
    #[test]
    fn provider_restores_only_its_setting_and_recovers_a_stale_lease() {
        let path =
            std::env::temp_dir().join(format!("naqex-edge-provider-{}.json", std::process::id()));
        let original = serde_json::json!({"properties":{
            "MachineMatrixString":[std::env::var("COMPUTERNAME").unwrap(),"test-peer","",""],
            "EasyMouse":{"value":3},"SecurityKey":{"value":"test-only"},"ShareClipboard":{"value":false}
        }});
        std::fs::write(&path, serde_json::to_vec(&original).unwrap()).unwrap();
        let config = Config {
            edges: crate::config::EdgeSettings {
                mwb_settings_path: path.to_string_lossy().into_owned(),
                ..Default::default()
            },
            ..Default::default()
        };
        {
            let lease = Provider::start(&config).unwrap();
            assert_eq!(lease.original_easy, 3);
        }
        let after: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(after, original);
        let mut interrupted = original.clone();
        interrupted["properties"]["EasyMouse"]["value"] = 0.into();
        std::fs::write(&path, serde_json::to_vec(&interrupted).unwrap()).unwrap();
        std::fs::write(
            path.with_extension("naqex-edges-backup.json"),
            br#"{"easy":3,"pid":0}"#,
        )
        .unwrap();
        {
            let lease = Provider::start(&config).unwrap();
            assert_eq!(lease.original_easy, 3);
        }
        let after: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(after, original);
        assert!(!path.with_extension("naqex-edges-backup.json").exists());
        std::fs::remove_file(path).unwrap();
    }
}
