use crate::{
    audio,
    pcm::{PcmBlock, BLOCK_FRAMES},
    processes,
};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

struct Input {
    rx: Receiver<PcmBlock>,
    queue: VecDeque<PcmBlock>,
    ready: bool,
}
impl Input {
    fn block(&mut self) -> Option<PcmBlock> {
        while let Ok(block) = self.rx.try_recv() {
            if self.queue.len() == 8 {
                self.queue.pop_front();
            }
            self.queue.push_back(block);
        }
        if !self.ready {
            self.ready = self.queue.len() >= 2;
        }
        if !self.ready {
            return None;
        }
        let next = self.queue.pop_front();
        if next.is_none() {
            self.ready = false;
        }
        next
    }
}
fn sum(blocks: impl Iterator<Item = PcmBlock>) -> PcmBlock {
    let mut result = PcmBlock {
        frames: BLOCK_FRAMES,
        ..Default::default()
    };
    for block in blocks {
        for (dst, src) in result
            .samples
            .iter_mut()
            .zip(block.samples.iter().take(block.frames * 2))
        {
            *dst += src;
        }
    }
    result
}

pub fn selected(
    pids: Vec<u32>,
    tx: SyncSender<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<audio::AudioStats>,
) -> Result<(), String> {
    if pids.len() > 32 {
        return Err("Có quá nhiều tiến trình audio độc lập; thu hẹp danh sách ứng dụng.".into());
    }
    if pids.len() == 1 {
        return audio::capture(audio::CaptureMode::IncludeProcess(pids[0]), tx, stop, stats);
    }
    let local_stop = Arc::new(AtomicBool::new(false));
    let timer = crate::timing::AudioTimer::new()?;
    let _priority = audio::Mmcss::new()?;
    let mut workers = Vec::new();
    let mut inputs = Vec::new();
    let mut limiter = audio::PeakLimiter::new(crate::pcm::SAMPLE_RATE);
    let result = (|| {
        for pid in pids {
            let (sender, rx) = mpsc::sync_channel(8);
            let end = local_stop.clone();
            let info = stats.clone();
            workers.push(
                thread::Builder::new()
                    .name("Audio ứng dụng".into())
                    .spawn(move || {
                        audio::capture(audio::CaptureMode::IncludeProcess(pid), sender, end, info)
                    })
                    .map_err(|e| e.to_string())?,
            );
            inputs.push(Input {
                rx,
                queue: VecDeque::with_capacity(8),
                ready: false,
            });
        }
        let mut next = Instant::now();
        while !stop.load(Ordering::Acquire) {
            if workers.iter().any(thread::JoinHandle::is_finished) {
                return Err("Một luồng lấy âm thanh đã dừng; chọn lại ứng dụng.".into());
            }
            let now = Instant::now();
            if now < next {
                timer.wait(next, None)?;
                continue;
            }
            // Preserve cadence across ordinary wake-up jitter; skip only whole missed blocks.
            let skipped = (now.duration_since(next).as_millis() / 5) as u32;
            next += Duration::from_millis(5) * (skipped.saturating_add(1));
            let mut mixed = sum(inputs.iter_mut().filter_map(Input::block));
            for frame in mixed.samples.as_chunks_mut::<2>().0 {
                *frame = limiter.limit(*frame).0;
            }
            match tx.try_send(mixed) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(_)) => {
                    stats.dropped_blocks.fetch_add(1, Ordering::Relaxed);
                }
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    return Err("Bộ gửi âm thanh đã dừng.".into())
                }
            }
        }
        Ok(())
    })();
    local_stop.store(true, Ordering::Release);
    let mut capture_error = None;
    for worker in workers {
        match worker.join() {
            Ok(Err(error)) => {
                capture_error = Some(error);
            }
            Err(_) => capture_error = Some("Luồng audio gặp lỗi nội bộ.".into()),
            _ => {}
        }
    }
    if let Some(error) = capture_error {
        return Err(error);
    }
    result
}

pub fn selected_apps(
    images: Vec<String>,
    tx: SyncSender<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<audio::AudioStats>,
) -> Result<(), String> {
    while !stop.load(Ordering::Acquire) {
        let pids = processes::roots(&processes::list()?, &images);
        if pids.is_empty() {
            let next_check = Instant::now() + Duration::from_secs(1);
            while !stop.load(Ordering::Acquire) && Instant::now() < next_check {
                match tx.try_send(PcmBlock {
                    frames: BLOCK_FRAMES,
                    ..Default::default()
                }) {
                    Ok(()) | Err(mpsc::TrySendError::Full(_)) => {}
                    Err(_) => return Err("Bộ gửi âm thanh đã dừng.".into()),
                }
                thread::sleep(Duration::from_millis(5));
            }
            continue;
        }
        for pid in &pids {
            crate::config::validate_audio_process(*pid)?;
        }
        let local = Arc::new(AtomicBool::new(false));
        let end = local.clone();
        let sender = tx.clone();
        let info = stats.clone();
        let current = pids.clone();
        let worker = thread::Builder::new()
            .name("Theo dõi ứng dụng audio".into())
            .spawn(move || selected(current, sender, end, info))
            .map_err(|e| e.to_string())?;
        let mut check = Instant::now();
        let mut changed = false;
        let mut error = None;
        while !stop.load(Ordering::Acquire) && !worker.is_finished() {
            if check.elapsed() >= Duration::from_secs(1) {
                match processes::list() {
                    Ok(all) => {
                        if processes::roots(&all, &images) != pids {
                            changed = true;
                            break;
                        }
                    }
                    Err(e) => {
                        error = Some(e);
                        break;
                    }
                }
                check = Instant::now();
            }
            thread::sleep(Duration::from_millis(25));
        }
        local.store(true, Ordering::Release);
        let result = worker
            .join()
            .map_err(|_| "Bộ trộn âm thanh gặp lỗi nội bộ.".to_string())?;
        if !stop.load(Ordering::Acquire) && processes::roots(&processes::list()?, &images) != pids {
            changed = true;
        }
        if let Some(e) = error {
            return Err(e);
        }
        if !changed {
            result?;
            if !stop.load(Ordering::Acquire) {
                return Err("Lấy âm thanh ứng dụng đã dừng.".into());
            }
        }
    }
    Ok(())
}

pub fn system(
    exclude_obs: bool,
    tx: SyncSender<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<audio::AudioStats>,
) -> Result<(), String> {
    loop {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let obs = if exclude_obs {
            processes::obs_roots()?
        } else {
            Vec::new()
        };
        if obs.len() > 1 {
            return Err(
                "Có nhiều phiên OBS; chọn ứng dụng cụ thể để tránh gửi lặp âm thanh.".into(),
            );
        }
        let mode = obs.first().map_or(audio::CaptureMode::ExcludeSelf, |pid| {
            audio::CaptureMode::ExcludeProcess(*pid)
        });
        let local = Arc::new(AtomicBool::new(false));
        let end = local.clone();
        let sender = tx.clone();
        let info = stats.clone();
        let worker = thread::Builder::new()
            .name("Audio toàn máy".into())
            .spawn(move || audio::capture(mode, sender, end, info))
            .map_err(|e| e.to_string())?;
        let mut check = Instant::now();
        let mut failure = None;
        let mut changed = false;
        while !stop.load(Ordering::Acquire) && !worker.is_finished() {
            if exclude_obs && check.elapsed() >= Duration::from_secs(1) {
                match processes::obs_roots() {
                    Ok(current) if current != obs => {
                        changed = true;
                        break;
                    }
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                    _ => {}
                }
                check = Instant::now();
            }
            thread::sleep(Duration::from_millis(25));
        }
        local.store(true, Ordering::Release);
        worker
            .join()
            .map_err(|_| "Luồng audio toàn máy gặp lỗi nội bộ.".to_string())??;
        if let Some(error) = failure {
            return Err(error);
        }
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        if !changed {
            return Err("Lấy âm thanh toàn máy đã dừng ngoài dự kiến.".into());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardening_mixing_preserves_shape_instead_of_hard_clipping() {
        let mut a = PcmBlock {
            frames: BLOCK_FRAMES,
            ..Default::default()
        };
        a.samples.fill(0.75);
        a.samples[1] = 0.375;
        let b = a.clone();
        let mixed = sum([a, b].into_iter());
        assert_eq!(mixed.frames, BLOCK_FRAMES);
        assert_eq!(&mixed.samples[..2], &[1.5, 0.75]);
        let mut limiter = audio::PeakLimiter::new(crate::pcm::SAMPLE_RATE);
        let (frame, limited) = limiter.limit([mixed.samples[0], mixed.samples[1]]);
        assert!(limited);
        assert_eq!(frame, [1.0, 0.5]);
        assert_eq!(mixed.samples.len(), crate::pcm::BLOCK_SAMPLES);
    }
    #[test]
    fn silence_is_a_full_timed_block() {
        let mixed = sum(std::iter::empty());
        assert_eq!(mixed.frames, BLOCK_FRAMES);
        assert!(mixed.samples.iter().all(|v| *v == 0.0));
    }
}
