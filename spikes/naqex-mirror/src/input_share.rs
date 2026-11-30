use std::os::windows::process::CommandExt;
use std::{path::PathBuf, process::Command};

pub fn provider() -> Option<PathBuf> {
    [
        ("LOCALAPPDATA", "PowerToys/PowerToys.exe"),
        ("LOCALAPPDATA", "Programs/PowerToys/PowerToys.exe"),
        ("ProgramFiles", "PowerToys/PowerToys.exe"),
    ]
    .into_iter()
    .filter_map(|(root, relative)| {
        std::env::var_os(root).map(|root| PathBuf::from(root).join(relative))
    })
    .find(|path| path.is_file())
}

pub fn status() -> &'static str {
    if provider().is_some() {
        "Đã cài PowerToys; trạng thái ghép máy xem trong Mouse Without Borders."
    } else {
        "Chưa cài PowerToys. Chạy ./Setup-InputSharing.ps1 -Install trong bộ portable trên cả hai máy."
    }
}

pub fn open_settings() -> Result<(), String> {
    let path = provider().ok_or_else(|| status().to_string())?;
    // The runner owns activation and single-instance IPC; don't launch its worker directly.
    Command::new(path)
        .arg("--open-settings=MouseWithoutBorders")
        .creation_flags(0x08000000) // CREATE_NO_WINDOW for the launcher, not the settings window.
        .spawn()
        .map_err(|error| format!("Không mở được Mouse Without Borders: {error}"))?;
    Ok(())
}
