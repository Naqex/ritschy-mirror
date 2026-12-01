use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Networking::WinHttp::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

pub struct PreviewResult {
    pub note: String,
    pub window: Option<usize>,
}
fn projector_windows(pid: u32) -> Vec<usize> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        let (wanted, items) = &mut *(param.0 as *mut (u32, Vec<usize>));
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == *wanted && IsWindowVisible(hwnd).as_bool() {
            items.push(hwnd.0 as usize);
        }
        true.into()
    }
    let mut result = (pid, Vec::new());
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut result as *mut _ as isize));
    }
    result.1
}
pub struct EmbeddedPreview {
    window: HWND,
    pid: u32,
}
impl EmbeddedPreview {
    pub fn attach(raw: usize, host: HWND) -> Result<Self, String> {
        unsafe {
            let window = HWND(raw as *mut _);
            if !IsWindow(window).as_bool() {
                return Err("Cửa sổ preview OBS đã đóng.".into());
            }
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let image = crate::config::process_image(pid)?;
            if !image.ends_with("\\obs64.exe") {
                return Err("Cửa sổ không thuộc OBS.".into());
            }
            // Cross-process SetParent can reset OBS's DPI mode when contexts differ.
            if !AreDpiAwarenessContextsEqual(
                GetWindowDpiAwarenessContext(window),
                GetWindowDpiAwarenessContext(host),
            )
            .as_bool()
            {
                let _ = PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0));
                return Err("OBS và Mirror đang dùng chế độ DPI khác nhau. Tắt tùy chỉnh High DPI trong Compatibility của hai ứng dụng rồi mở lại.".into());
            }
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            let next = (style as u32
                & !(WS_POPUP
                    | WS_CAPTION
                    | WS_THICKFRAME
                    | WS_SYSMENU
                    | WS_MINIMIZEBOX
                    | WS_MAXIMIZEBOX)
                    .0)
                | WS_CHILD.0;
            SetWindowLongPtrW(window, GWL_STYLE, next as isize);
            SetLastError(WIN32_ERROR(0));
            let result = SetParent(window, host);
            let error = GetLastError();
            if result.is_err() && error != WIN32_ERROR(0) {
                SetWindowLongPtrW(window, GWL_STYLE, style);
                let _ = PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0));
                return Err(format!("Không nhúng được preview OBS: {}", error.0));
            }
            let preview = Self { window, pid };
            if GetParent(window).ok() != Some(host) {
                return Err("Preview chưa được gắn vào ứng dụng.".into());
            }
            let _ = SetWindowPos(
                window,
                None,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
            );
            preview.resize(host);
            let _ = ShowWindow(window, SW_SHOWNA);
            println!(
                "OBS preview embedded: parent verified, visible={}",
                IsWindowVisible(window).as_bool()
            );
            Ok(preview)
        }
    }
    pub fn resize(&self, host: HWND) {
        unsafe {
            if !IsWindow(self.window).as_bool() {
                return;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(self.window, Some(&mut pid));
            if pid != self.pid {
                return;
            }
            let mut rect = RECT::default();
            if GetClientRect(host, &mut rect).is_ok() {
                let mut current = RECT::default();
                if GetClientRect(self.window, &mut current).is_ok() && current == rect {
                    return;
                }
                let _ = SetWindowPos(
                    self.window,
                    None,
                    0,
                    0,
                    rect.right,
                    rect.bottom,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }
}
impl Drop for EmbeddedPreview {
    fn drop(&mut self) {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(self.window, Some(&mut pid));
            if pid == self.pid {
                let _ = PostMessageW(self.window, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn root() -> Result<PathBuf, String> {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("obs-studio"))
        .ok_or("Không tìm thấy cấu hình OBS.".into())
}
pub fn sources() -> Vec<String> {
    let mut result = Vec::new();
    if let Ok(root) = root() {
        if let Ok(files) = std::fs::read_dir(root.join("basic/scenes")) {
            for file in files.flatten() {
                if file.path().extension().is_none_or(|x| x != "json") {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(file.path()) {
                    if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                        if let Some(sources) = v["sources"].as_array() {
                            for source in sources {
                                if source["id"] == "dshow_input"
                                    || source["versioned_id"] == "dshow_input"
                                {
                                    if let Some(name) = source["name"].as_str() {
                                        if !result.iter().any(|v| v == name) {
                                            result.push(name.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    result.sort();
    result
}
struct Handle(*mut c_void);
impl Handle {
    fn checked(raw: *mut c_void) -> Result<Self, String> {
        if raw.is_null() {
            Err("Không kết nối được OBS. Kiểm tra OBS và WebSocket Server.".into())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
struct Client {
    socket: Handle,
    _connection: Handle,
    _session: Handle,
}
impl Client {
    fn connect(port: u16) -> Result<Self, String> {
        unsafe {
            let session = Handle::checked(WinHttpOpen(
                w!("NaqexMirror"),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                None,
                None,
                0,
            ))?;
            WinHttpSetTimeouts(session.0, 1500, 1500, 2500, 2500).map_err(|e| e.to_string())?;
            let connection = Handle::checked(WinHttpConnect(session.0, w!("127.0.0.1"), port, 0))?;
            let request = Handle::checked(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                w!("/"),
                None,
                None,
                std::ptr::null(),
                WINHTTP_OPEN_REQUEST_FLAGS(0),
            ))?;
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)
                .map_err(|e| e.to_string())?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)
                .map_err(|_| "Không kết nối được OBS trên máy này.".to_string())?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| e.to_string())?;
            let socket = Handle::checked(WinHttpWebSocketCompleteUpgrade(request.0, 0))?;
            Ok(Self {
                socket,
                _connection: connection,
                _session: session,
            })
        }
    }
    fn send(&self, value: &Value) -> Result<(), String> {
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        let status = unsafe {
            WinHttpWebSocketSend(
                self.socket.0,
                WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE,
                Some(&bytes),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("Không gửi được lệnh OBS ({status})."))
        }
    }
    fn receive(&self) -> Result<Value, String> {
        let mut result = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let mut read = 0;
            let mut kind = WINHTTP_WEB_SOCKET_BUFFER_TYPE::default();
            let status = unsafe {
                WinHttpWebSocketReceive(
                    self.socket.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut read,
                    &mut kind,
                )
            };
            if status != 0 || kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
                return Err("OBS đã đóng hoặc không phản hồi kết nối.".into());
            }
            result.extend_from_slice(&buffer[..read as usize]);
            if result.len() > 1024 * 1024 {
                return Err("Phản hồi OBS vượt giới hạn.".into());
            }
            if kind == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE {
                break;
            }
            if kind != WINHTTP_WEB_SOCKET_UTF8_FRAGMENT_BUFFER_TYPE {
                return Err("OBS trả về kiểu dữ liệu không hỗ trợ.".into());
            }
        }
        serde_json::from_slice(&result).map_err(|_| "OBS trả về JSON không hợp lệ.".into())
    }
    fn identify(&self, password: &str) -> Result<(), String> {
        let hello = self.receive()?;
        if hello["op"] != 0 {
            return Err("Giao thức OBS không phù hợp.".into());
        }
        let mut data = json!({"rpcVersion":1,"eventSubscriptions":0});
        if let Some(auth) = hello["d"].get("authentication") {
            let salt = auth["salt"].as_str().ok_or("Thiếu salt OBS.")?;
            let challenge = auth["challenge"].as_str().ok_or("Thiếu challenge OBS.")?;
            data["authentication"] = authentication(password, salt, challenge).into();
        }
        self.send(&json!({"op":1,"d":data}))?;
        if self.receive()?["op"] != 2 {
            return Err("Không xác thực được với OBS.".into());
        }
        Ok(())
    }
    fn request(&self, kind: &str, data: Value) -> Result<Value, String> {
        self.send(&json!({"op":6,"d":{"requestType":kind,"requestId":"naqex-preview","requestData":data}}))?;
        for _ in 0..8 {
            let value = self.receive()?;
            if value["op"] == 7 && value["d"]["requestId"] == "naqex-preview" {
                if value["d"]["requestStatus"]["result"] != true {
                    return Err(format!(
                        "OBS: {}",
                        value["d"]["requestStatus"]["comment"]
                            .as_str()
                            .unwrap_or("Lệnh preview không được hỗ trợ.")
                    ));
                }
                return Ok(value["d"]["responseData"].clone());
            }
        }
        Err("Không nhận được kết quả từ OBS.".into())
    }
}
fn authentication(password: &str, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{password}{salt}")));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}")))
}
pub fn preview(
    source: &str,
    fullscreen: bool,
    quality: &str,
    buffering: &str,
    embedded: bool,
) -> Result<PreviewResult, String> {
    let running = crate::processes::list()?
        .iter()
        .any(|p| p.image.ends_with("\\obs64.exe"));
    let path = root()?.join("plugin_config/obs-websocket/config.json");
    let mut config = if path.exists() {
        serde_json::from_slice::<Value>(&std::fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|_| "Cấu hình OBS WebSocket không hợp lệ.")?
    } else {
        json!({"server_port":4455,"auth_required":true})
    };
    if !running {
        if config["auth_required"] == true
            && config["server_password"].as_str().is_none_or(str::is_empty)
        {
            config["server_password"] = format!(
                "{:?}",
                windows::core::GUID::new().map_err(|e| e.to_string())?
            )
            .into();
        }
        config["server_enabled"] = true.into();
        if path.exists() {
            let backup = path.with_extension("before-naqex.json");
            if !backup.exists() {
                std::fs::copy(&path, backup).map_err(|e| e.to_string())?;
            }
        }
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let exe = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .ok_or("Không tìm thấy OBS.")?
            .join("obs-studio/bin/64bit/obs64.exe");
        if !exe.exists() {
            return Err("Cài OBS Studio hoặc mở OBS thủ công trước.".into());
        }
        std::process::Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .arg("--minimize-to-tray")
            .spawn()
            .map_err(|e| e.to_string())?;
    } else if config["server_enabled"] != true {
        return Err(
            "Trong OBS: Tools → WebSocket Server Settings → Enable WebSocket server.".into(),
        );
    }
    let port = config["server_port"].as_u64().unwrap_or(4455);
    if !(1..=65535).contains(&port) {
        return Err("Cổng OBS không hợp lệ.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    let client = loop {
        match Client::connect(port as u16) {
            Ok(client) => break client,
            Err(e) => {
                if running || Instant::now() >= deadline {
                    return Err(format!("{e} Nếu OBS đang hỏi khôi phục sau lần tắt trước, chọn Run Normally; Safe Mode không bật WebSocket."));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    };
    client.identify(config["server_password"].as_str().unwrap_or(""))?;
    let inputs = client.request("GetInputList", json!({"inputKind":"dshow_input"}))?;
    let list = inputs["inputs"]
        .as_array()
        .ok_or("OBS chưa có nguồn capture card.")?;
    let selected = if source.is_empty() {
        if list.len() != 1 {
            return Err("Chọn nguồn capture card trong mục Hình ảnh; OBS cần có nguồn Video Capture Device.".into());
        }
        list[0]["inputName"]
            .as_str()
            .ok_or("Tên nguồn OBS không hợp lệ.")?
    } else {
        source
    };
    if !list.iter().any(|v| v["inputName"] == selected) {
        return Err("Nguồn capture đã lưu không có trong scene collection OBS hiện tại.".into());
    }
    let monitor = if fullscreen { 0 } else { -1 };
    if quality != "keep" || buffering != "keep" {
        let current = client.request("GetInputSettings", json!({"inputName":selected}))?;
        let mut settings = json!({});
        if quality != "keep" {
            let (resolution, fps) = match quality {
                "720p30" => ("1280x720", 30),
                "1080p30" => ("1920x1080", 30),
                "1080p60" => ("1920x1080", 60),
                _ => return Err("Preset capture không hợp lệ.".into()),
            };
            let options = client.request(
                "GetInputPropertiesListPropertyItems",
                json!({"inputName":selected,"propertyName":"resolution"}),
            )?;
            if !options["propertyItems"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["itemValue"] == resolution))
            {
                return Err(format!(
                    "Nguồn capture không công bố chế độ {resolution}; giữ nguyên cấu hình OBS."
                ));
            }
            settings["res_type"] = 1.into();
            settings["resolution"] = resolution.into();
            settings["frame_interval"] = (10_000_000 / fps).into();
        }
        if buffering != "keep" {
            settings["buffering"] = match buffering {
                "auto" => 0,
                "on" => 1,
                "off" => 2,
                _ => return Err("Bộ đệm capture không hợp lệ.".into()),
            }
            .into();
        }
        let backup = root()?.join("naqex-source-backups");
        std::fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
        let name = format!("{:x}.json", Sha256::digest(selected.as_bytes()));
        let path = backup.join(name);
        if !path.exists() {
            std::fs::write(
                path,
                serde_json::to_vec_pretty(&current).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        if let Err(error) = client.request(
            "SetInputSettings",
            json!({"inputName":selected,"inputSettings":settings,"overlay":true}),
        ) {
            let _=client.request("SetInputSettings",json!({"inputName":selected,"inputSettings":current["inputSettings"],"overlay":false}));
            return Err(error);
        }
    }
    let obs_pid = crate::processes::list()?
        .into_iter()
        .find(|p| p.image.ends_with("\\obs64.exe"))
        .ok_or("Không tìm thấy tiến trình OBS.")?
        .pid;
    let before = if embedded {
        projector_windows(obs_pid)
    } else {
        Vec::new()
    };
    client.request(
        "OpenSourceProjector",
        json!({"sourceName":selected,"monitorIndex":monitor}),
    )?;
    let window = if embedded {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let found: Vec<_> = projector_windows(obs_pid)
                .into_iter()
                .filter(|hwnd| !before.contains(hwnd))
                .collect();
            if found.len() == 1 {
                break Some(found[0]);
            }
            if found.len() > 1 || Instant::now() >= deadline {
                return Err("Không xác định duy nhất được vùng preview mới của OBS.".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    } else {
        None
    };
    Ok(PreviewResult {
        note: format!("Đã mở preview OBS · {selected}"),
        window,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obs_auth_uses_two_base64_sha256_steps() {
        let result = authentication("secret", "salt", "challenge");
        assert_eq!(STANDARD.decode(result).unwrap().len(), 32);
        assert_ne!(
            authentication("secret", "salt", "challenge"),
            authentication("other", "salt", "challenge")
        );
    }
}
