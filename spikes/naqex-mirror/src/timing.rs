use std::time::Instant;
use windows::Win32::{Foundation::*, System::Threading::*};

pub struct AudioTimer(HANDLE);
impl AudioTimer {
    pub fn new() -> Result<Self, String> {
        unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .map(Self)
        .map_err(|e| format!("Không tạo được bộ định nhịp audio: {e}"))
    }
    pub fn wait(&self, deadline: Instant, event: Option<HANDLE>) -> Result<(), String> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(());
        }
        let ticks = -(remaining.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64).max(1);
        unsafe {
            SetWaitableTimer(self.0, &ticks, 0, None, None, false).map_err(|e| e.to_string())?;
            let handles = [self.0, event.unwrap_or(self.0)];
            let result =
                WaitForMultipleObjects(&handles[..if event.is_some() { 2 } else { 1 }], false, 100);
            if result != WAIT_OBJECT_0 && !(event.is_some() && result.0 == WAIT_OBJECT_0.0 + 1) {
                return Err("Bộ định nhịp audio không phản hồi.".into());
            }
        }
        Ok(())
    }
}
impl Drop for AudioTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
