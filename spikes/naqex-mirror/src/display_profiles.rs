use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader, Read, Write},
    mem::size_of,
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Devices::Display::*, Foundation::*, Graphics::Gdi::DISPLAYCONFIG_PATH_ACTIVE,
};

pub const CONFIRM_SECONDS: u64 = 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    pub screens: Vec<Screen>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Screen {
    pub identity: String,
    pub label: String,
    pub position: [i32; 2],
    pub size: [u32; 2],
    pixel_format: i32,
    rotation: i32,
    scaling: i32,
    refresh: [u32; 2],
    scanline: i32,
    signal: Signal,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Signal {
    pixel_rate: u64,
    horizontal: [u32; 2],
    vertical: [u32; 2],
    active: [u32; 2],
    total: [u32; 2],
    standard: u32,
    scanline: i32,
}
impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 48
            || self.name.chars().any(char::is_control)
            || self.screens.is_empty()
            || self.screens.len() > 16
        {
            return Err("Hồ sơ cần tên từ 1–48 ký tự và ít nhất một màn hình.".into());
        }
        let mut identities = HashSet::new();
        for screen in &self.screens {
            if screen.identity.is_empty()
                || screen.identity.len() > 1024
                || !identities.insert(&screen.identity)
                || screen.size.iter().any(|v| *v == 0 || *v > 32768)
                || screen.position.iter().any(|v| v.unsigned_abs() > 131072)
                || screen.refresh[1] == 0
                || !(1..=4).contains(&screen.rotation)
            {
                return Err("Dữ liệu màn hình trong hồ sơ không hợp lệ.".into());
            }
        }
        if self.screens.iter().filter(|s| s.position == [0, 0]).count() != 1 {
            return Err("Hồ sơ cần đúng một màn hình chính tại vị trí 0, 0.".into());
        }
        Ok(())
    }
    pub fn summary(&self) -> String {
        self.screens
            .iter()
            .map(|s| {
                format!(
                    "{} · {} × {} · {:.2} Hz · ({}, {}){}",
                    s.label,
                    s.size[0],
                    s.size[1],
                    s.refresh[0] as f64 / s.refresh[1].max(1) as f64,
                    s.position[0],
                    s.position[1],
                    if s.position == [0, 0] {
                        " · Chính"
                    } else {
                        ""
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\r\n")
    }
}

struct Topology {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}
fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Result<Topology, String> {
    for _ in 0..3 {
        let (mut count, mut modes_count) = (0, 0);
        let status = unsafe { GetDisplayConfigBufferSizes(flags, &mut count, &mut modes_count) };
        if status != WIN32_ERROR(0) {
            return Err(format!("Không đọc được số màn hình: {}", status.0));
        }
        if count > 4096 || modes_count > 8192 {
            return Err("Cấu hình màn hình quá lớn.".into());
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_count as usize];
        let status = unsafe {
            QueryDisplayConfig(
                flags,
                &mut count,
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
            return Err(format!("Không đọc được bố cục màn hình: {}", status.0));
        }
        paths.truncate(count as usize);
        modes.truncate(modes_count as usize);
        return Ok(Topology { paths, modes });
    }
    Err("Màn hình đang thay đổi kết nối; thử lại sau.".into())
}
fn wide(value: &[u16]) -> String {
    String::from_utf16_lossy(&value[..value.iter().position(|v| *v == 0).unwrap_or(value.len())])
}
fn target_name(path: &DISPLAYCONFIG_PATH_INFO) -> Result<(String, String), String> {
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
        return Err("Không đọc được danh tính màn hình.".into());
    }
    let identity = wide(&name.monitorDevicePath).to_lowercase();
    if identity.is_empty() {
        return Err("Màn hình chưa có danh tính ổn định.".into());
    }
    Ok((identity, wide(&name.monitorFriendlyDeviceName)))
}
fn rational(value: [u32; 2]) -> DISPLAYCONFIG_RATIONAL {
    DISPLAYCONFIG_RATIONAL {
        Numerator: value[0],
        Denominator: value[1],
    }
}
fn pair(value: DISPLAYCONFIG_RATIONAL) -> [u32; 2] {
    [value.Numerator, value.Denominator]
}
fn source_key(path: &DISPLAYCONFIG_PATH_INFO) -> (i32, u32, u32) {
    (
        path.sourceInfo.adapterId.HighPart,
        path.sourceInfo.adapterId.LowPart,
        path.sourceInfo.id,
    )
}
fn snapshot(topology: &Topology, name: String) -> Result<Profile, String> {
    let mut screens = Vec::new();
    let mut sources = HashSet::new();
    for path in &topology.paths {
        if !sources.insert(source_key(path)) {
            return Err(
                "Dùng chế độ Extend trước khi lưu hồ sơ; chưa hỗ trợ bố cục Duplicate.".into(),
            );
        }
        let source = topology
            .modes
            .get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize)
            .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
            .ok_or("Thiếu thông tin vị trí màn hình.")?;
        let target = topology
            .modes
            .get(unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize)
            .filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
            .ok_or("Thiếu thông tin tín hiệu màn hình.")?;
        let source = unsafe { source.Anonymous.sourceMode };
        let signal = unsafe { target.Anonymous.targetMode.targetVideoSignalInfo };
        let (identity, label) = target_name(path)?;
        screens.push(Screen {
            identity,
            label,
            position: [source.position.x, source.position.y],
            size: [source.width, source.height],
            pixel_format: source.pixelFormat.0,
            rotation: path.targetInfo.rotation.0,
            scaling: path.targetInfo.scaling.0,
            refresh: pair(path.targetInfo.refreshRate),
            scanline: path.targetInfo.scanLineOrdering.0,
            signal: Signal {
                pixel_rate: signal.pixelRate,
                horizontal: pair(signal.hSyncFreq),
                vertical: pair(signal.vSyncFreq),
                active: [signal.activeSize.cx, signal.activeSize.cy],
                total: [signal.totalSize.cx, signal.totalSize.cy],
                standard: unsafe { signal.Anonymous.videoStandard },
                scanline: signal.scanLineOrdering.0,
            },
        });
    }
    let profile = Profile { name, screens };
    profile.validate()?;
    Ok(profile)
}
pub fn capture(name: String) -> Result<Profile, String> {
    snapshot(&query(QDC_ONLY_ACTIVE_PATHS)?, name)
}

fn plan(profile: &Profile) -> Result<Topology, String> {
    profile.validate()?;
    let available = query(QDC_ALL_PATHS)?;
    let mut names = HashMap::new();
    let mut candidates = Vec::new();
    for path in available
        .paths
        .into_iter()
        .filter(|p| p.targetInfo.targetAvailable.as_bool())
    {
        let key = (
            path.targetInfo.adapterId.HighPart,
            path.targetInfo.adapterId.LowPart,
            path.targetInfo.id,
        );
        let name = names.entry(key).or_insert_with(|| target_name(&path).ok());
        if let Some((identity, _)) = name {
            candidates.push((identity.clone(), path));
        }
    }
    // Preserve active routes first; disabled monitors can use another free source on their adapter.
    candidates.sort_by_key(|(_, p)| p.flags & DISPLAYCONFIG_PATH_ACTIVE == 0);
    let mut screens: Vec<_> = profile.screens.iter().collect();
    screens.sort_by_key(|s| {
        !candidates
            .iter()
            .any(|(id, p)| id == &s.identity && p.flags & DISPLAYCONFIG_PATH_ACTIVE != 0)
    });
    let mut used = HashSet::new();
    let mut paths = Vec::new();
    let mut modes = Vec::new();
    for screen in screens {
        let mut path = candidates
            .iter()
            .find(|(id, p)| id == &screen.identity && !used.contains(&source_key(p)))
            .map(|(_, p)| *p)
            .ok_or_else(|| {
                format!(
                    "Không tìm thấy đường kết nối cho {}. Kiểm tra cáp và cổng màn hình.",
                    screen.label
                )
            })?;
        used.insert(source_key(&path));
        path.flags = DISPLAYCONFIG_PATH_ACTIVE;
        path.sourceInfo.Anonymous.modeInfoIdx = modes.len() as u32;
        modes.push(DISPLAYCONFIG_MODE_INFO {
            infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
            id: path.sourceInfo.id,
            adapterId: path.sourceInfo.adapterId,
            Anonymous: DISPLAYCONFIG_MODE_INFO_0 {
                sourceMode: DISPLAYCONFIG_SOURCE_MODE {
                    width: screen.size[0],
                    height: screen.size[1],
                    pixelFormat: DISPLAYCONFIG_PIXELFORMAT(screen.pixel_format),
                    position: POINTL {
                        x: screen.position[0],
                        y: screen.position[1],
                    },
                },
            },
        });
        path.targetInfo.Anonymous.modeInfoIdx = modes.len() as u32;
        let signal = &screen.signal;
        modes.push(DISPLAYCONFIG_MODE_INFO {
            infoType: DISPLAYCONFIG_MODE_INFO_TYPE_TARGET,
            id: path.targetInfo.id,
            adapterId: path.targetInfo.adapterId,
            Anonymous: DISPLAYCONFIG_MODE_INFO_0 {
                targetMode: DISPLAYCONFIG_TARGET_MODE {
                    targetVideoSignalInfo: DISPLAYCONFIG_VIDEO_SIGNAL_INFO {
                        pixelRate: signal.pixel_rate,
                        hSyncFreq: rational(signal.horizontal),
                        vSyncFreq: rational(signal.vertical),
                        activeSize: DISPLAYCONFIG_2DREGION {
                            cx: signal.active[0],
                            cy: signal.active[1],
                        },
                        totalSize: DISPLAYCONFIG_2DREGION {
                            cx: signal.total[0],
                            cy: signal.total[1],
                        },
                        Anonymous: DISPLAYCONFIG_VIDEO_SIGNAL_INFO_0 {
                            videoStandard: signal.standard,
                        },
                        scanLineOrdering: DISPLAYCONFIG_SCANLINE_ORDERING(signal.scanline),
                    },
                },
            },
        });
        path.targetInfo.rotation = DISPLAYCONFIG_ROTATION(screen.rotation);
        path.targetInfo.scaling = DISPLAYCONFIG_SCALING(screen.scaling);
        path.targetInfo.refreshRate = rational(screen.refresh);
        path.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING(screen.scanline);
        paths.push(path);
    }
    Ok(Topology { paths, modes })
}
impl Topology {
    fn set(&self, flags: SET_DISPLAY_CONFIG_FLAGS) -> Result<(), String> {
        let status = unsafe {
            SetDisplayConfig(
                Some(&self.paths),
                Some(&self.modes),
                SDC_USE_SUPPLIED_DISPLAY_CONFIG | flags,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("Windows không áp dụng được bố cục (mã {status})."))
        }
    }
}
pub fn validate_current() -> Result<(), String> {
    let profile = capture("Kiểm tra bố cục hiện tại".into())?;
    plan(&profile)?.set(SDC_VALIDATE)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "state", content = "message")]
pub enum Event {
    Ready,
    Kept,
    Reverted,
    Error(String),
}
fn emit(event: Event) -> Result<(), String> {
    let mut output = std::io::stdout().lock();
    writeln!(
        output,
        "{}",
        serde_json::to_string(&event).map_err(|e| e.to_string())?
    )
    .and_then(|_| output.flush())
    .map_err(|e| e.to_string())
}
// A separate process retains the original topology if Mirror exits or crashes mid-switch.
pub fn watchdog() -> Result<(), String> {
    let mut input = BufReader::new(std::io::stdin());
    let mut line = String::new();
    input
        .by_ref()
        .take(65537)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    if line.len() > 65536 {
        return Err("Hồ sơ quá lớn.".into());
    }
    let profile: Profile = serde_json::from_str(&line).map_err(|_| "Hồ sơ không hợp lệ.")?;
    let original = query(QDC_ONLY_ACTIVE_PATHS)?;
    let desired = plan(&profile)?;
    desired.set(SDC_VALIDATE)?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut command = String::new();
        let _ = input.read_line(&mut command);
        let _ = send.send(command);
    });
    if let Err(error) = desired.set(SDC_APPLY) {
        let _ = original.set(SDC_APPLY);
        return Err(error);
    }
    if emit(Event::Ready).is_err() {
        original.set(SDC_APPLY)?;
        return Ok(());
    }
    let keep = receive
        .recv_timeout(Duration::from_secs(CONFIRM_SECONDS))
        .is_ok_and(|v| v.trim() == "keep");
    if keep {
        if let Err(error) = desired.set(SDC_APPLY | SDC_SAVE_TO_DATABASE) {
            let _ = original.set(SDC_APPLY);
            return Err(error);
        }
        emit(Event::Kept)?;
    } else {
        original.set(SDC_APPLY)?;
        emit(Event::Reverted)?;
    }
    Ok(())
}
pub struct Guard {
    child: Child,
    input: Option<ChildStdin>,
    events: mpsc::Receiver<Event>,
    pub ready_at: Option<Instant>,
}
impl Guard {
    pub fn start(profile: &Profile) -> Result<Self, String> {
        profile.validate()?;
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .arg("--display-watchdog")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Không mở được bộ khôi phục màn hình: {e}"))?;
        let mut input = child.stdin.take().ok_or("Thiếu kênh điều khiển bố cục.")?;
        writeln!(
            input,
            "{}",
            serde_json::to_string(profile).map_err(|e| e.to_string())?
        )
        .map_err(|e| e.to_string())?;
        input.flush().map_err(|e| e.to_string())?;
        let output = child.stdout.take().ok_or("Thiếu kênh trạng thái bố cục.")?;
        let (send, events) = mpsc::channel();
        std::thread::spawn(move || {
            let mut final_event = false;
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if let Ok(event) = serde_json::from_str::<Event>(&line) {
                    final_event = !matches!(event, Event::Ready);
                    if send.send(event).is_err() {
                        break;
                    }
                }
            }
            if !final_event {
                let _ = send.send(Event::Error(
                    "Bộ chuyển bố cục đã đóng trước khi xác nhận.".into(),
                ));
            }
        });
        Ok(Self {
            child,
            input: Some(input),
            events,
            ready_at: None,
        })
    }
    pub fn poll(&mut self) -> Option<Event> {
        let event = self.events.try_recv().ok()?;
        if matches!(event, Event::Ready) {
            self.ready_at = Some(Instant::now());
        }
        Some(event)
    }
    pub fn confirm(&mut self, keep: bool) -> Result<(), String> {
        let mut input = self.input.take().ok_or("Bố cục đang được xử lý.")?;
        writeln!(input, "{}", if keep { "keep" } else { "revert" }).map_err(|e| e.to_string())?;
        self.ready_at = None;
        Ok(())
    }
    pub fn seconds_left(&self) -> u64 {
        self.ready_at.map_or(CONFIRM_SECONDS, |at| {
            CONFIRM_SECONDS.saturating_sub(at.elapsed().as_secs())
        })
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        // Closing stdin causes the independent watchdog to revert without waiting for its timeout.
        self.input.take();
        let _ = self.child.try_wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_reject_empty_layout_and_keep_roundtrip_geometry() {
        assert!(Profile {
            name: "Trống".into(),
            screens: vec![]
        }
        .validate()
        .is_err());
        let profile = Profile {
            name: "Bố cục kiểm tra".into(),
            screens: vec![Screen {
                identity: "test-monitor".into(),
                label: "Test screen".into(),
                position: [0, 0],
                size: [1920, 1080],
                pixel_format: 4,
                rotation: 1,
                scaling: 1,
                refresh: [60000, 1001],
                scanline: 1,
                signal: Signal {
                    pixel_rate: 148500000,
                    horizontal: [67500, 1],
                    vertical: [60000, 1001],
                    active: [1920, 1080],
                    total: [2200, 1125],
                    standard: 0,
                    scanline: 1,
                },
            }],
        };
        profile.validate().unwrap();
        let json = serde_json::to_vec(&profile).unwrap();
        assert_eq!(serde_json::from_slice::<Profile>(&json).unwrap(), profile);
        let mut duplicate = profile.clone();
        duplicate.screens.push(duplicate.screens[0].clone());
        assert!(duplicate.validate().is_err());
    }
}
