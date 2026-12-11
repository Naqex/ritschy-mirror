#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod audio_mix;
mod config;
mod display_profiles;
mod edges;
mod input_share;
mod obs;
mod pcm;
mod processes;
mod startup;
mod supervisor;
mod timing;
mod transport;
mod ui;
mod usage;
mod video;

fn main() {
    let cli = std::env::args().any(|arg| {
        matches!(
            arg.as_str(),
            "--help"
                | "--run"
                | "--inventory"
                | "--list-windows"
                | "--write-default"
                | "--input-status"
                | "--ui-smoke"
                | "--remember-displays"
                | "--remember-hdmi"
                | "--obs-preview"
                | "--edge-check"
                | "--audio-status"
                | "--display-check"
                | "--display-profile-current"
        )
    });
    if cli {
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(
                windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
    }
    if let Err(error) = execute() {
        eprintln!("Naqex Mirror: {error}");
        if !std::env::args().any(|arg| {
            matches!(
                arg.as_str(),
                "--run"
                    | "--inventory"
                    | "--ui-smoke"
                    | "--write-default"
                    | "--input-status"
                    | "--remember-displays"
                    | "--remember-hdmi"
                    | "--obs-preview"
                    | "--edge-check"
                    | "--audio-status"
                    | "--display-check"
                    | "--display-profile-current"
            )
        }) {
            use windows::core::{w, PCWSTR};
            use windows::Win32::UI::WindowsAndMessaging::*;
            let message: Vec<u16> = error.encode_utf16().chain(Some(0)).collect();
            unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(message.as_ptr()),
                    w!("Naqex Mirror"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
}

fn execute() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--display-watchdog") {
        if let Err(error) = display_profiles::watchdog() {
            println!(
                "{}",
                serde_json::to_string(&display_profiles::Event::Error(error)).unwrap()
            );
        }
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--display-check") {
        display_profiles::validate_current()?;
        println!("Current display profile validates without changing Windows topology.");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--display-profile-current") {
        println!(
            "{}",
            serde_json::to_string(&display_profiles::capture("Hiện tại".into())?)
                .map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help") {
        println!("Naqex Mirror · native prototype\n\
          No arguments: open settings; optionally restore saved enabled jobs.\n\
          --inventory: list active displays and playback devices; no private IDs.\n\
          --display-check: validate current monitor profile without changing the desktop.\n\
          --display-profile-current: export current monitor profile JSON for local diagnostics.\n\
          --ui-smoke: create settings and exit without starting workers.\n\
          --show: open settings even when hidden startup is enabled.\n\
          --background: start in tray without changing saved startup preferences.\n\
          --preview: show the secondary-PC video page; resume preview only when previously enabled.\n\
          --startup: Windows sign-in entrypoint; respects saved restore preferences.\n\
          --remember-displays --source NAME --target NAME: remember stable display identities only.\n\
          --remember-hdmi --device NAME: remember a unique HDMI/DisplayPort audio endpoint.\n\
          --obs-preview [--source NAME] [--fullscreen]: open the local OBS capture projector.\n\
          --audio-status: snapshot running audio counters without restarting workers.\n\
          --quit: stop workers and exit the running desktop app.\n\
          --input-status: report PowerToys installation, not peer connectivity.\n\
          --edge-check: validate saved mouse edges and the existing MWB TCP connection.\n\
          --input-settings: open Mouse Without Borders pairing/settings.\n\
          --config FILE: use explicit local JSON config.\n\
          --run video|bridge|network|process-capture|endpoint-capture --seconds N: bounded diagnostic run (1..3600).\n\
          --list-windows: list window titles/PIDs for local configuration.\n\
          --write-default FILE: create local config only if absent.\n\
          Windows startup is opt-in and applies only to the current user.");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--input-status") {
        println!("{}", input_share::status());
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--input-settings") {
        return input_share::open_settings();
    }
    if args.iter().any(|arg| arg == "--audio-status") {
        println!("{}", ui::request_audio_status()?);
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--quit") {
        return ui::request_exit();
    }
    if args.iter().any(|arg| arg == "--inventory") {
        println!("DISPLAY INVENTORY (identities must be selected explicitly)");
        for display in &video::list_displays()? {
            println!(
                "{}: {} | {}×{} | HDR={}",
                display.name.rsplit("DISPLAY").next().unwrap_or("?"),
                display.label,
                display.width,
                display.height,
                display.hdr
            );
        }
        println!("AUDIO INVENTORY");
        for device in audio::list_devices()? {
            println!(
                "{}{}{}",
                device.name,
                if device.is_default { " [default]" } else { "" },
                if device.is_display_audio {
                    " [HDMI/DisplayPort]"
                } else {
                    ""
                }
            );
        }
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--list-windows") {
        for (pid, title, source) in ui::application_windows() {
            println!("PID={pid} source={source} {title}");
        }
        return Ok(());
    }
    let value = |flag: &str| -> Result<Option<String>, String> {
        if let Some(index) = args.iter().position(|arg| arg == flag) {
            Ok(Some(
                args.get(index + 1)
                    .filter(|value| !value.starts_with("--"))
                    .ok_or_else(|| format!("Thiếu giá trị {flag}."))?
                    .clone(),
            ))
        } else {
            Ok(None)
        }
    };
    if let Some(path) = value("--write-default")? {
        let path = std::path::PathBuf::from(path);
        if path.exists() {
            return Err("File đã tồn tại; không ghi đè.".into());
        }
        config::Config::default().save(&path)?;
        println!("Default local configuration created; no worker started.");
        return Ok(());
    }
    let path = value("--config")?
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::default_path);
    if args.iter().any(|v| v == "--edge-check") {
        println!("{}", edges::check(&config::Config::load(&path)?)?);
        return Ok(());
    }
    if args.iter().any(|v| v == "--remember-displays") {
        let displays = video::list_displays()?;
        let select = |flag: &str| -> Result<&video::DisplayInfo, String> {
            let name = value(flag)?.ok_or_else(|| format!("Thiếu {flag}."))?;
            let found: Vec<_> = displays
                .iter()
                .filter(|d| d.name == name || d.label == name)
                .collect();
            if found.len() != 1 {
                return Err("Tên màn hình không có hoặc không duy nhất.".into());
            }
            Ok(found[0])
        };
        let source = select("--source")?;
        let target = select("--target")?;
        if source.stable_id.is_empty()
            || target.stable_id.is_empty()
            || source.stable_id == target.stable_id
        {
            return Err("Không xác định được hai màn hình riêng biệt.".into());
        }
        let mut config = config::Config::load(&path)?;
        config.source_monitor_id = source.stable_id.clone();
        config.target_monitor_id = target.stable_id.clone();
        config.save(&path)?;
        println!("Đã nhớ danh tính hai màn hình; không khởi chạy luồng.");
        return Ok(());
    }
    if args.iter().any(|v| v == "--remember-hdmi") {
        let name = value("--device")?.ok_or("Thiếu tên thiết bị sau --device.")?;
        let devices = audio::list_devices()?;
        let matches: Vec<_> = devices
            .iter()
            .filter(|device| device.is_display_audio && device.name == name)
            .collect();
        if matches.len() != 1 {
            return Err("Tên đầu ra HDMI/DisplayPort không có hoặc không duy nhất.".into());
        }
        let mut config = config::Config::load(&path)?;
        config.hdmi_device = matches[0].id.clone();
        config.save(&path)?;
        println!("Đã nhớ đầu ra HDMI/DisplayPort; không khởi chạy luồng.");
        return Ok(());
    }
    if args.iter().any(|v| v == "--obs-preview") {
        println!(
            "{}",
            obs::preview(
                &value("--source")?.unwrap_or_default(),
                args.iter().any(|v| v == "--fullscreen"),
                "keep",
                "keep",
                false
            )?
            .note
        );
        return Ok(());
    }
    let diagnostic = args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--run" | "--ui-smoke"));
    let Some(instance) = Instance::acquire(
        diagnostic,
        args.iter()
            .any(|arg| matches!(arg.as_str(), "--startup" | "--background")),
    )?
    else {
        return Ok(());
    };
    if let Some(mode) = value("--run")? {
        let seconds: u64 = value("--seconds")?
            .ok_or("Diagnostic run requires --seconds.")?
            .parse()
            .map_err(|_| "Invalid duration.")?;
        if !(1..=3600).contains(&seconds) {
            return Err("Duration must be 1..3600 seconds.".into());
        }
        let mut config = config::Config::load(&path)?;
        if let Some(pid) = value("--process-id")? {
            config.return_process_id = pid.parse().map_err(|_| "Invalid process ID.")?;
        }
        if mode == "video" {
            let source = value("--source")?
                .ok_or("Video diagnostic requires explicit --source display name.")?;
            let target = value("--target")?
                .ok_or("Video diagnostic requires explicit --target display name.")?;
            let displays = video::list_displays()?;
            let resolve = |value: String| -> Result<String, String> {
                if value.starts_with("window:") {
                    return Ok(value);
                }
                let candidates: Vec<_> = displays
                    .iter()
                    .filter(|display| display.name == value || display.label == value)
                    .collect();
                if candidates.len() != 1 {
                    return Err(
                        "Display name is absent or ambiguous; use the settings selector.".into(),
                    );
                }
                Ok(candidates[0].name.clone())
            };
            config.source_display = resolve(source)?;
            config.target_display = resolve(target)?;
        }
        let mut job = match mode.as_str() {
            "video" => supervisor::Job::video(&config)?,
            "bridge" => supervisor::Job::bridge(&config)?,
            "network" => supervisor::Job::network(&config)?,
            "endpoint-capture" => supervisor::Job::diagnostic_capture(&config, true)?,
            "process-capture" => supervisor::Job::diagnostic_capture(&config, false)?,
            _ => return Err("Unknown run mode.".into()),
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while std::time::Instant::now() < deadline && !job.is_stopping() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            job.poll();
        }
        let early = job.is_stopping();
        job.request_stop();
        while !job.finished() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        job.poll();
        println!(
            "{}\n{}\n{}\n{}",
            job.status,
            job.video_stats.summary(),
            job.audio_stats.summary(),
            job.network_stats.summary()
        );
        if early {
            return Err("Worker exited before diagnostic duration; see status above.".into());
        }
        return Ok(());
    }
    ui::run(
        path,
        args.iter().any(|arg| arg == "--ui-smoke"),
        args.iter().any(|arg| arg == "--show"),
        instance.show_event,
    )
}

struct Instance {
    mutex: windows::Win32::Foundation::HANDLE,
    show_event: windows::Win32::Foundation::HANDLE,
}
impl Instance {
    fn acquire(diagnostic: bool, startup: bool) -> Result<Option<Self>, String> {
        use windows::{
            core::w,
            Win32::{
                Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS},
                System::Threading::{CreateEventW, CreateMutexW, SetEvent},
            },
        };
        let handle = unsafe { CreateMutexW(None, false, w!("Local\\NaqexMirrorNativePrototype")) }
            .map_err(|_| "Không tạo được khóa ứng dụng.".to_string())?;
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let show_event =
            match unsafe { CreateEventW(None, false, false, w!("Local\\NaqexMirrorShowSettings")) }
            {
                Ok(event) => event,
                Err(error) => {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    return Err(format!("Không tạo được tín hiệu mở ứng dụng: {error}"));
                }
            };
        if exists {
            let result = if diagnostic {
                Err("Naqex Mirror đang chạy; thoát ứng dụng trước khi kiểm tra.".into())
            } else if !startup {
                unsafe { SetEvent(show_event) }
                    .map_err(|e| e.to_string())
                    .map(|_| None)
            } else {
                Ok(None)
            };
            unsafe {
                let _ = CloseHandle(handle);
                let _ = CloseHandle(show_event);
            }
            return result;
        }
        Ok(Some(Self {
            mutex: handle,
            show_event,
        }))
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.mutex);
            let _ = windows::Win32::Foundation::CloseHandle(self.show_event);
        }
    }
}
