use crate::config;
use std::collections::{HashMap, HashSet};
use windows::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};

pub fn application_name(image: &str) -> String {
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::*};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let path = wide(image);
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size > 0 {
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(PCWSTR(path.as_ptr()), 0, size, data.as_mut_ptr().cast()).is_ok()
            {
                let mut pointer = std::ptr::null_mut();
                let mut length = 0;
                if VerQueryValueW(
                    data.as_ptr().cast(),
                    PCWSTR(wide("\\VarFileInfo\\Translation").as_ptr()),
                    &mut pointer,
                    &mut length,
                )
                .as_bool()
                    && length >= 4
                {
                    let translations =
                        std::slice::from_raw_parts(pointer.cast::<u16>(), length as usize / 2);
                    for pair in translations.chunks_exact(2) {
                        for field in ["FileDescription", "ProductName"] {
                            let key = wide(&format!(
                                "\\StringFileInfo\\{:04x}{:04x}\\{field}",
                                pair[0], pair[1]
                            ));
                            if VerQueryValueW(
                                data.as_ptr().cast(),
                                PCWSTR(key.as_ptr()),
                                &mut pointer,
                                &mut length,
                            )
                            .as_bool()
                                && length > 1
                            {
                                let value = String::from_utf16_lossy(std::slice::from_raw_parts(
                                    pointer.cast::<u16>(),
                                    length as usize - 1,
                                ));
                                if !value.trim().is_empty() {
                                    return value.trim().to_string();
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    image
        .rsplit('\\')
        .next()
        .unwrap_or(image)
        .trim_end_matches(".exe")
        .to_string()
}

pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub image: String,
}
pub fn list() -> Result<Vec<Process>, String> {
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|e| e.to_string())?;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    let mut result = Vec::new();
    while found {
        if let Ok(image) = config::process_image(entry.th32ProcessID) {
            result.push(Process {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                image,
            });
        }
        found = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    Ok(result)
}
pub fn roots(items: &[Process], images: &[String]) -> Vec<u32> {
    let selected: HashSet<_> = items
        .iter()
        .filter(|p| images.contains(&p.image))
        .map(|p| p.pid)
        .collect();
    let parents: HashMap<_, _> = items.iter().map(|p| (p.pid, p.parent)).collect();
    let mut result: Vec<_> = selected
        .iter()
        .copied()
        .filter(|pid| {
            let mut current = *pid;
            let mut seen = HashSet::new();
            while let Some(parent) = parents.get(&current) {
                if !seen.insert(current) || *parent == 0 || *parent == current {
                    break;
                }
                if selected.contains(parent) {
                    return false;
                }
                current = *parent;
            }
            true
        })
        .collect();
    result.sort_unstable();
    result
}
pub fn obs_roots() -> Result<Vec<u32>, String> {
    let all = list()?;
    let images: Vec<_> = all
        .iter()
        .filter(|p| matches!(p.image.rsplit('\\').next(), Some("obs64.exe" | "obs32.exe")))
        .map(|p| p.image.clone())
        .collect();
    Ok(roots(&all, &images))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avoids_duplicate_child_capture() {
        let p = |pid, parent, image: &str| Process {
            pid,
            parent,
            image: image.into(),
        };
        let all = vec![p(1, 0, "a"), p(2, 1, "a"), p(3, 2, "b"), p(4, 0, "b")];
        assert_eq!(roots(&all, &["a".into(), "b".into()]), vec![1, 4]);
    }
}
