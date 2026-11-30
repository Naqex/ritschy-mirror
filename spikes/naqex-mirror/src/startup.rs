use std::path::Path;
use windows::core::{w, PCWSTR};
use windows::Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("NaqexMirror");

pub fn command() -> Result<Option<String>, String> {
    let mut buffer = [0u16; 32768];
    let mut bytes = (buffer.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    result
        .ok()
        .map_err(|e| format!("Không đọc được cài đặt khởi động: {e}"))?;
    let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Ok(Some(String::from_utf16_lossy(&buffer[..length])))
}

pub fn restore(value: Option<&str>) -> Result<(), String> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    }
    .ok()
    .map_err(|e| format!("Không mở được cài đặt khởi động: {e}"))?;
    let result = unsafe {
        if let Some(value) = value {
            let utf16: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(utf16.as_ptr().cast::<u8>(), utf16.len() * 2);
            RegSetValueExW(key, NAME, 0, REG_SZ, Some(bytes))
        } else {
            RegDeleteValueW(key, NAME)
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if value.is_none() && result == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    result
        .ok()
        .map_err(|e| format!("Không cập nhật được khởi động cùng Windows: {e}"))
}

fn make_command(exe: &Path, config: &Path) -> Result<String, String> {
    let exe = exe.to_str().ok_or("Đường dẫn ứng dụng không hợp lệ.")?;
    let config = config.to_str().ok_or("Đường dẫn cấu hình không hợp lệ.")?;
    if [exe, config].iter().any(|s| s.contains(['\"', '\0'])) {
        return Err("Đường dẫn khởi động chứa ký tự không hợp lệ.".into());
    }
    let command = format!("\"{exe}\" --config \"{config}\" --startup");
    if command.encode_utf16().count() > 260 {
        return Err(
            "Đường dẫn khởi động quá dài. Dùng thư mục ứng dụng ngắn hơn hoặc cấu hình mặc định."
                .into(),
        );
    }
    Ok(command)
}

pub fn apply(enabled: bool, config: &Path) -> Result<(), String> {
    if !enabled {
        return restore(None);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let config = if config.is_absolute() {
        config.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(config)
    };
    restore(Some(&make_command(&exe, &config)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_command_keeps_paths_with_spaces_and_vietnamese_intact() {
        assert_eq!(make_command(Path::new(r"C:\Program Files\Mirror\app.exe"), Path::new(r"D:\Cài đặt\config.json")).unwrap(),
            "\"C:\\Program Files\\Mirror\\app.exe\" --config \"D:\\Cài đặt\\config.json\" --startup");
        assert!(make_command(Path::new("app.exe\" --bad"), Path::new("config.json")).is_err());
        assert!(make_command(Path::new(&"a".repeat(250)), Path::new("config.json")).is_err());
    }
    #[test]
    #[ignore = "Writes only the app's current-user Run value, then restores it; run explicitly for startup changes"]
    fn startup_entry_can_be_enabled_disabled_and_restored() {
        struct Restore(Option<String>);
        impl Drop for Restore {
            fn drop(&mut self) {
                restore(self.0.as_deref()).expect("Restore previous startup entry");
            }
        }
        let original = Restore(command().unwrap());
        let path = std::env::temp_dir().join("Naqex startup kiểm tra.json");
        apply(true, &path).unwrap();
        let value = command().unwrap().unwrap();
        assert!(value.contains("--config") && value.ends_with(" --startup"));
        assert!(value.contains("Naqex startup kiểm tra.json"));
        apply(false, &path).unwrap();
        assert!(command().unwrap().is_none());
        drop(original);
    }
}
