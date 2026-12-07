pub const MAX_AUDIO_GAIN: f32 = 3.0;
const MAX_CONFIG_BYTES: usize = 65536;

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Gaming,
    Secondary,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    #[default]
    Display,
    Window,
    Fullscreen,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    #[default]
    Single,
    Multiple,
    System,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct EdgeSettings {
    pub enabled: bool,
    pub below_monitor_id: String,
    pub right_monitor_id: String,
    pub mwb_settings_path: String,
    pub port: u16,
}
impl Default for EdgeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            below_monitor_id: String::new(),
            right_monitor_id: String::new(),
            mwb_settings_path: String::new(),
            port: 48082,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct WindowIdentity {
    pub image: String,
    pub class: String,
    pub title: String,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImageSettings {
    pub show_cursor: bool,
    pub preset: String,
    pub source_color: String,
    pub operator: String,
    pub tonemap: bool,
    pub exposure: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub sharpness: f32,
    pub filter: String,
    pub vsync: bool,
    pub bit_depth: u32,
    pub crop: [f32; 4],
}
impl Default for ImageSettings {
    fn default() -> Self {
        Self {
            show_cursor: false,
            preset: "balanced".into(),
            source_color: "auto".into(),
            operator: "shoulder".into(),
            tonemap: true,
            exposure: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            gamma: 1.0,
            sharpness: 0.0,
            filter: "linear".into(),
            vsync: true,
            bit_depth: 8,
            crop: [0.0, 0.0, 1.0, 1.0],
        }
    }
}
impl ImageSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.source_color.as_str(), "auto" | "sdr" | "hdr")
            || !matches!(
                self.operator.as_str(),
                "shoulder" | "luminance" | "reinhard" | "hable" | "aces"
            )
            || !matches!(self.filter.as_str(), "point" | "linear" | "sharp")
            || ![8, 10].contains(&self.bit_depth)
        {
            return Err("Chế độ hình ảnh không hợp lệ.".into());
        }
        for (value, min, max) in [
            (self.exposure, -5.0, 5.0),
            (self.saturation, 0.0, 2.0),
            (self.contrast, 0.1, 2.0),
            (self.gamma, 0.2, 3.0),
            (self.sharpness, 0.0, 1.0),
        ] {
            if !value.is_finite() || !(min..=max).contains(&value) {
                return Err("Thông số màu sắc nằm ngoài khoảng hỗ trợ.".into());
            }
        }
        let [x, y, w, h] = self.crop;
        if self.crop.iter().any(|v| !v.is_finite())
            || x < 0.0
            || y < 0.0
            || w <= 0.0
            || h <= 0.0
            || x + w > 1.00001
            || y + h > 1.00001
        {
            return Err("Vùng cắt phải nằm trong ảnh nguồn.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub display_profiles: Vec<crate::display_profiles::Profile>,
    pub edges: EdgeSettings,
    pub version: u32,
    pub role: Role,
    pub capture_mode: CaptureMode,
    pub start_with_windows: bool,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    pub resume_on_launch: bool,
    pub video_enabled: bool,
    pub bridge_enabled: bool,
    pub network_enabled: bool,
    pub source_monitor_id: String,
    pub target_monitor_id: String,
    pub source_window: WindowIdentity,
    pub image: ImageSettings,
    pub audio_source: AudioSource,
    pub return_apps: Vec<String>,
    pub exclude_obs: bool,
    pub mute_local_on_send: bool,
    pub preview_enabled: bool,
    pub obs_source: String,
    pub obs_fullscreen: bool,
    pub obs_quality: String,
    pub obs_buffering: String,
    pub source_display: String,
    pub target_display: String,
    pub output_resolution: String,
    pub fps: u32,
    pub paper_white: f32,
    pub source_peak: f32,
    pub layout: String,
    pub hdmi_device: String,
    pub listening_device: String,
    pub game_gain: f32,
    pub return_gain: f32,
    pub return_process_id: u32,
    pub network_bind: String,
    pub network_peer: String,
    pub jitter_ms: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            display_profiles: Vec::new(),
            edges: EdgeSettings::default(),
            version: 1,
            role: Role::Gaming,
            capture_mode: CaptureMode::Display,
            start_with_windows: false,
            start_hidden: false,
            close_to_tray: true,
            resume_on_launch: true,
            video_enabled: false,
            bridge_enabled: false,
            network_enabled: false,
            source_monitor_id: String::new(),
            target_monitor_id: String::new(),
            source_window: WindowIdentity::default(),
            image: ImageSettings::default(),
            audio_source: AudioSource::Single,
            return_apps: Vec::new(),
            exclude_obs: true,
            mute_local_on_send: false,
            preview_enabled: false,
            obs_source: String::new(),
            obs_fullscreen: false,
            obs_quality: "keep".into(),
            obs_buffering: "keep".into(),
            source_display: String::new(),
            target_display: String::new(),
            output_resolution: "native".into(),
            fps: 60,
            paper_white: 200.0,
            source_peak: 1000.0,
            layout: "fit".into(),
            hdmi_device: String::new(),
            listening_device: String::new(),
            game_gain: 1.0,
            return_gain: 1.0,
            return_process_id: 0,
            network_bind: "127.0.0.1:48080".into(),
            network_peer: "127.0.0.1:48081".into(),
            jitter_ms: 30,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.display_profiles.len() > 8 {
            return Err("Lưu tối đa 8 hồ sơ màn hình.".into());
        }
        let mut names = std::collections::HashSet::new();
        for profile in &self.display_profiles {
            profile.validate()?;
            if !names.insert(profile.name.to_lowercase()) {
                return Err("Tên hồ sơ màn hình bị trùng.".into());
            }
        }
        if self.edges.port == 0 {
            return Err("Cổng chuyển chuột phải khác 0.".into());
        }
        self.image.validate()?;
        if !matches!(
            self.output_resolution.as_str(),
            "native" | "1280x720" | "1920x1080"
        ) {
            return Err("Độ phân giải HDMI không hợp lệ.".into());
        }
        if !matches!(
            self.obs_quality.as_str(),
            "keep" | "720p30" | "720p60" | "1080p30" | "1080p60"
        ) || !matches!(self.obs_buffering.as_str(), "keep" | "auto" | "off" | "on")
        {
            return Err("Chế độ capture OBS không hợp lệ.".into());
        }
        if self.return_apps.len() > 16 {
            return Err("Chọn tối đa 16 ứng dụng gửi âm thanh.".into());
        }
        if self.version != 1 {
            return Err("Phiên bản cấu hình chưa được hỗ trợ.".into());
        }
        if !matches!(self.fps, 30 | 60 | 120) {
            return Err("FPS phải là 30, 60 hoặc 120.".into());
        }
        if !self.paper_white.is_finite()
            || !(80.0..=500.0).contains(&self.paper_white)
            || !self.source_peak.is_finite()
            || !(80.0..=10000.0).contains(&self.source_peak)
        {
            return Err("Thông số độ sáng HDR không hợp lệ.".into());
        }
        if !matches!(
            self.layout.as_str(),
            "fit" | "stretch" | "top_strip" | "crop_region"
        ) {
            return Err("Cách hiển thị không được hỗ trợ.".into());
        }
        for gain in [self.game_gain, self.return_gain] {
            if !gain.is_finite() || !(0.0..=MAX_AUDIO_GAIN).contains(&gain) {
                return Err("Âm lượng phải từ 0 đến 300%.".into());
            }
        }
        if !(10..=200).contains(&self.jitter_ms) {
            return Err("Bộ đệm mạng phải từ 10 đến 200 ms.".into());
        }
        Ok(())
    }

    pub fn network(&self) -> Result<(SocketAddr, SocketAddr), String> {
        let bind: SocketAddr = self
            .network_bind
            .parse()
            .map_err(|_| "Địa chỉ máy này phải có dạng IP:cổng.".to_string())?;
        let peer: SocketAddr = self
            .network_peer
            .parse()
            .map_err(|_| "Địa chỉ máy kia phải có dạng IP:cổng.".to_string())?;
        if bind.port() == 0
            || peer.port() == 0
            || bind == peer
            || peer.ip().is_unspecified()
            || peer.ip().is_multicast()
            || bind.ip().is_multicast()
        {
            return Err("Địa chỉ ghép nối không hợp lệ hoặc trùng nhau.".into());
        }
        if bind.is_ipv4() != peer.is_ipv4() {
            return Err("Hai địa chỉ phải cùng IPv4 hoặc IPv6.".into());
        }
        Ok((bind, peer))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        use std::io::Read;
        let file = std::fs::File::open(path).map_err(|_| "Không đọc được cấu hình.".to_string())?;
        let mut content = Vec::new();
        file.take(MAX_CONFIG_BYTES as u64 + 1)
            .read_to_end(&mut content)
            .map_err(|_| "Không đọc được cấu hình.".to_string())?;
        if content.len() > MAX_CONFIG_BYTES {
            return Err("Cấu hình quá lớn.".into());
        }
        let mut value: serde_json::Value = serde_json::from_slice(&content)
            .map_err(|_| "Cấu hình JSON không hợp lệ; giữ file hiện tại để sửa.".to_string())?;
        if let Some(object) = value.as_object_mut() {
            object.remove("network_key");
        }
        let mut config: Self = serde_json::from_value(value)
            .map_err(|_| "Cấu hình JSON không hợp lệ; giữ file hiện tại để sửa.".to_string())?;
        config.validate()?;
        // HWNDs and process IDs can be reused by unrelated apps after restart.
        // Prototype display IDs are GDI names rather than replug-stable identities.
        config.source_display.clear();
        config.target_display.clear();
        config.return_process_id = 0;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let bytes =
            serde_json::to_vec_pretty(self).map_err(|_| "Không tạo được JSON.".to_string())?;
        if bytes.len() > MAX_CONFIG_BYTES {
            return Err("Cấu hình quá lớn; giữ nguyên bản đã lưu.".into());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| "Không tạo được thư mục cấu hình.".to_string())?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let result = (|| {
            {
                use std::io::Write;
                let mut file = std::fs::File::create(&temp)
                    .map_err(|_| "Không ghi được cấu hình tạm.".to_string())?;
                file.write_all(&bytes)
                    .and_then(|_| file.sync_all())
                    .map_err(|_| "Không hoàn tất ghi cấu hình.".to_string())?;
            }
            // MoveFileEx replaces atomically, preserving the last valid config until the write succeeds.
            use std::os::windows::ffi::OsStrExt;
            use windows::core::PCWSTR;
            use windows::Win32::Storage::FileSystem::{
                MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
            };
            let from: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
            let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe {
                MoveFileExW(
                    PCWSTR(from.as_ptr()),
                    PCWSTR(to.as_ptr()),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            }
            .map_err(|_| "Không thay được cấu hình hiện tại.".to_string())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result
    }
}

pub fn default_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".local"));
    base.join("NaqexMirror").join("config.local.json")
}

pub fn validate_audio_process(pid: u32) -> Result<(), String> {
    let name = process_image(pid)?;
    let base = name.rsplit(['\\', '/']).next().unwrap_or("");
    if matches!(base, "obs64.exe" | "obs32.exe" | "naqex-mirror.exe") {
        return Err("Không gửi tiếng OBS hoặc Naqex Mirror về máy chính.".into());
    }
    Ok(())
}

pub fn process_image(pid: u32) -> Result<String, String> {
    use windows::core::PWSTR;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 || pid == std::process::id() {
        return Err("Chọn một ứng dụng phát tiếng khác.".into());
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|_| "Ứng dụng không còn chạy hoặc không đọc được danh tính.".to_string())?;
    let mut name = [0u16; 32768];
    let mut size = name.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut size,
        )
    };
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(handle);
    }
    result.map_err(|_| "Không xác nhận được ứng dụng gửi tiếng.".to_string())?;
    Ok(String::from_utf16_lossy(&name[..size as usize]).to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardening_oversized_config_cannot_replace_a_loadable_save() {
        let path = std::env::temp_dir().join(format!("naqex-size-{}.json", std::process::id()));
        let mut config = Config::default();
        config.save(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        config.obs_source = "x".repeat(MAX_CONFIG_BYTES);
        assert!(config.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(Config::load(&path).is_ok());
        std::fs::write(&path, vec![b' '; MAX_CONFIG_BYTES + 1]).unwrap();
        assert_eq!(Config::load(&path).err().unwrap(), "Cấu hình quá lớn.");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn stores_stable_choices_and_desired_jobs_without_reusing_runtime_handles() {
        let path = std::env::temp_dir().join(format!("naqex-stable-{}.json", std::process::id()));
        let config = Config {
            source_monitor_id: "monitor-source".into(),
            target_monitor_id: "monitor-target".into(),
            video_enabled: true,
            network_enabled: true,
            mute_local_on_send: true,
            preview_enabled: true,
            return_gain: 2.5,
            output_resolution: "1280x720".into(),
            return_apps: vec!["test-app.exe".into()],
            source_window: WindowIdentity {
                image: "app.exe".into(),
                class: "Window".into(),
                title: "Test".into(),
            },
            ..Default::default()
        };
        config.save(&path).unwrap();
        let saved = Config::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(saved.video_enabled && saved.network_enabled && saved.resume_on_launch);
        assert_eq!(saved.source_monitor_id, "monitor-source");
        assert_eq!(saved.return_apps, vec!["test-app.exe"]);
        assert!(saved.preview_enabled && saved.mute_local_on_send);
        assert_eq!(saved.return_gain, 2.5);
        assert_eq!(saved.output_resolution, "1280x720");
        assert_eq!(saved.source_window.class, "Window");
        assert_eq!(saved.return_process_id, 0);
    }
    #[test]
    fn image_rejects_invalid_crop_and_keeps_sdr_neutral_defaults() {
        let mut image = ImageSettings::default();
        assert_eq!(
            (
                image.exposure,
                image.saturation,
                image.contrast,
                image.gamma
            ),
            (0.0, 1.0, 1.0, 1.0)
        );
        image.crop = [0.6, 0.0, 0.5, 1.0];
        assert!(image.validate().is_err());
        image.crop = [0.0, 0.0, 1.0, 1.0];
        image.exposure = f32::NAN;
        assert!(image.validate().is_err());
    }
    #[test]
    fn defaults_do_not_enable_network_or_pick_displays() {
        let config = Config::default();
        assert!(config.validate().is_ok());
        assert!(config.network().is_ok());
        assert!(config.source_display.is_empty() && config.target_display.is_empty());
        assert!(config.close_to_tray && !config.start_hidden && !config.start_with_windows);
    }
    #[test]
    fn desktop_preferences_survive_reload_without_reusing_window_ids() {
        let path =
            std::env::temp_dir().join(format!("naqex-preferences-{}.json", std::process::id()));
        let config = Config {
            capture_mode: CaptureMode::Fullscreen,
            start_with_windows: true,
            start_hidden: true,
            close_to_tray: false,
            source_display: "window:123".into(),
            ..Default::default()
        };
        config.save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(loaded.capture_mode == CaptureMode::Fullscreen);
        assert!(loaded.start_with_windows && loaded.start_hidden && !loaded.close_to_tray);
        assert!(loaded.source_display.is_empty());
    }
    #[test]
    fn old_config_key_is_discarded_on_reload() {
        let path =
            std::env::temp_dir().join(format!("naqex-config-migrate-{}.json", std::process::id()));
        std::fs::write(&path, br#"{"version":1,"network_key":"obsolete"}"#).unwrap();
        let config = Config::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(config.network().is_ok());
        assert!(!serde_json::to_string(&config)
            .unwrap()
            .contains("network_key"));
    }
    #[test]
    fn rejects_unbounded_gain_and_invalid_network() {
        let mut config = Config {
            return_gain: f32::NAN,
            ..Default::default()
        };
        assert!(config.validate().is_err());
        config.return_gain = MAX_AUDIO_GAIN + 0.01;
        assert!(config.validate().is_err());
        config.return_gain = MAX_AUDIO_GAIN;
        assert!(config.validate().is_ok());
        config.network_peer = config.network_bind.clone();
        assert!(config.network().is_err());
        config.network_peer = "127.0.0.1:48081".into();
        assert!(config.network().is_ok());
    }
    #[test]
    fn reload_requires_reselection_of_display_window_and_process() {
        let path =
            std::env::temp_dir().join(format!("naqex-config-test-{}.json", std::process::id()));
        let config = Config {
            source_display: "window:12345".into(),
            target_display: "display:test".into(),
            return_process_id: 42,
            ..Default::default()
        };
        config.save(&path).unwrap();
        let restored = Config::load(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(restored.source_display.is_empty() && restored.target_display.is_empty());
        assert_eq!(restored.return_process_id, 0);
    }
}
