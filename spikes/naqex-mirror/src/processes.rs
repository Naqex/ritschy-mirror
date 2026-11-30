use crate::config;
use std::collections::{HashMap, HashSet};
use windows::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};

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
