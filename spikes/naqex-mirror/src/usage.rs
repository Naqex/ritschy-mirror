use std::{
    mem::size_of,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::FILETIME,
        System::{
            Performance::*,
            ProcessStatus::*,
            Threading::{
                GetActiveProcessorCount, GetCurrentProcess, GetProcessTimes, ALL_PROCESSOR_GROUPS,
            },
        },
    },
};

#[derive(Clone, Default, serde::Serialize)]
pub struct Snapshot {
    pub cpu_percent: Option<f64>,
    pub ram_bytes: Option<u64>,
    pub private_bytes: Option<u64>,
    pub gpu_percent: Option<f64>,
    pub dedicated_gpu_bytes: Option<u64>,
    pub shared_gpu_bytes: Option<u64>,
}
impl Snapshot {
    pub fn summary(&self) -> String {
        let percent = |value: Option<f64>| value.map(|v| format!("{v:.1}%")).unwrap_or("—".into());
        format!(
            "Mirror · CPU {} · RAM {} · GPU {} · VRAM {} · Chia sẻ {}",
            percent(self.cpu_percent),
            memory(self.ram_bytes),
            percent(self.gpu_percent),
            memory(self.dedicated_gpu_bytes),
            memory(self.shared_gpu_bytes)
        )
    }
    pub fn details(&self) -> String {
        format!("Bộ nhớ cam kết: {}\r\nSố liệu riêng Mirror, cập nhật mỗi giây khi cửa sổ hiện. OBS dùng tài nguyên riêng. GPU — khi driver chưa cung cấp số liệu.", memory(self.private_bytes))
    }
}
fn memory(bytes: Option<u64>) -> String {
    bytes
        .map(|v| format!("{} MiB", v.div_ceil(1024 * 1024)))
        .unwrap_or("—".into())
}
fn cpu_time() -> Option<u64> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .ok()?;
    let ticks = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    Some(ticks(kernel).saturating_add(ticks(user)))
}
fn cpu_percent(previous: u64, current: u64, elapsed: Duration, processors: u32) -> Option<f64> {
    if elapsed.is_zero() || processors == 0 || current < previous {
        return None;
    }
    Some(
        ((current - previous) as f64 / 10_000_000.0 / elapsed.as_secs_f64() / processors as f64
            * 100.0)
            .clamp(0.0, 100.0),
    )
}

struct GpuCounters {
    query: isize,
    engine: isize,
    dedicated: isize,
    shared: isize,
}
impl GpuCounters {
    fn new() -> Option<Self> {
        let mut query = 0;
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: String| {
            let wide: Vec<_> = path.encode_utf16().chain(Some(0)).collect();
            let mut counter = 0;
            if unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter) } == 0
            {
                counter
            } else {
                0
            }
        };
        let pid = std::process::id();
        let result = Self {
            query,
            engine: add(format!(r"\GPU Engine(pid_{pid}_*)\Utilization Percentage")),
            dedicated: add(format!(r"\GPU Process Memory(pid_{pid}_*)\Dedicated Usage")),
            shared: add(format!(r"\GPU Process Memory(pid_{pid}_*)\Shared Usage")),
        };
        unsafe {
            PdhCollectQueryData(query);
        }
        Some(result)
    }
    fn values(counter: isize) -> Option<Vec<f64>> {
        if counter == 0 {
            return None;
        }
        let (mut bytes, mut count) = (0, 0);
        if unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None)
        } != PDH_MORE_DATA
            || bytes == 0
            || bytes > 2 * 1024 * 1024
        {
            return None;
        }
        // PDH writes an array plus strings; u64 storage retains native alignment.
        let mut storage = vec![0u64; (bytes as usize).div_ceil(8)];
        let capacity = storage.len() * 8;
        bytes = capacity as u32;
        let pointer = storage.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(pointer),
            )
        } != 0
            || count as usize > capacity / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
        {
            return None;
        }
        let items = unsafe { std::slice::from_raw_parts(pointer, count as usize) };
        let values: Vec<_> = items
            .iter()
            .filter_map(|item| {
                if !matches!(
                    item.FmtValue.CStatus,
                    PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                ) {
                    return None;
                }
                let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                (value.is_finite() && value >= 0.0).then_some(value)
            })
            .collect();
        (!values.is_empty()).then_some(values)
    }
    fn collect(&self, snapshot: &mut Snapshot) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        snapshot.gpu_percent = Self::values(self.engine)
            .and_then(|v| v.into_iter().reduce(f64::max))
            .map(|v| v.min(100.0));
        snapshot.dedicated_gpu_bytes =
            Self::values(self.dedicated).map(|v| v.into_iter().sum::<f64>() as u64);
        snapshot.shared_gpu_bytes =
            Self::values(self.shared).map(|v| v.into_iter().sum::<f64>() as u64);
    }
}
impl Drop for GpuCounters {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

enum Command {
    Active(bool),
    Stop,
}
pub struct Sampler {
    commands: mpsc::Sender<Command>,
    snapshots: mpsc::Receiver<Snapshot>,
    worker: Option<thread::JoinHandle<()>>,
    active: bool,
}
impl Sampler {
    pub fn start() -> Result<Self, String> {
        let (commands, incoming) = mpsc::channel();
        let (outgoing, snapshots) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("Tài nguyên Mirror".into())
            .spawn(move || {
                let processors = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1);
                let mut gpu = None;
                let mut gpu_initialized = false;
                let mut active = false;
                let mut previous: Option<(Instant, u64)> = None;
                loop {
                    let command = if active {
                        incoming.recv_timeout(Duration::from_secs(1))
                    } else {
                        incoming
                            .recv()
                            .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                    };
                    match command {
                        Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Ok(Command::Active(value)) => {
                            active = value;
                            previous = None;
                            if !active {
                                continue;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if !gpu_initialized {
                        gpu = GpuCounters::new();
                        gpu_initialized = true;
                    }
                    let now = Instant::now();
                    let current = cpu_time();
                    let warming = previous.is_none();
                    let mut snapshot = Snapshot::default();
                    if let (Some((before, ticks)), Some(current)) = (previous, current) {
                        snapshot.cpu_percent =
                            cpu_percent(ticks, current, now.duration_since(before), processors);
                    }
                    previous = current.map(|ticks| (now, ticks));
                    let mut memory = PROCESS_MEMORY_COUNTERS_EX {
                        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                        ..Default::default()
                    };
                    if unsafe {
                        GetProcessMemoryInfo(
                            GetCurrentProcess(),
                            (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                        )
                    }
                    .is_ok()
                    {
                        snapshot.ram_bytes = Some(memory.WorkingSetSize as u64);
                        snapshot.private_bytes = Some(memory.PrivateUsage as u64);
                    }
                    if let Some(gpu) = &gpu {
                        if warming {
                            gpu.collect(&mut Snapshot::default());
                        } else {
                            gpu.collect(&mut snapshot);
                        }
                    }
                    let _ = outgoing.try_send(snapshot);
                }
            })
            .map_err(|e| format!("Không đo được tài nguyên: {e}"))?;
        Ok(Self {
            commands,
            snapshots,
            worker: Some(worker),
            active: false,
        })
    }
    pub fn set_active(&mut self, active: bool) {
        if active != self.active {
            self.active = active;
            let _ = self.commands.send(Command::Active(active));
        }
    }
    pub fn latest(&self) -> Option<Snapshot> {
        self.snapshots.try_iter().last()
    }
    pub fn is_active(&self) -> bool {
        self.active
    }
}
impl Drop for Sampler {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_is_normalized_and_missing_gpu_is_not_a_fake_zero() {
        assert_eq!(
            cpu_percent(0, 10_000_000, Duration::from_secs(1), 8),
            Some(12.5)
        );
        assert_eq!(cpu_percent(4, 3, Duration::from_secs(1), 8), None);
        assert_eq!(cpu_percent(0, 1, Duration::ZERO, 8), None);
        assert!(Snapshot::default().summary().contains("GPU —"));
    }
}
