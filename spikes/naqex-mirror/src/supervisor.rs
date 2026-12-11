use crate::{
    audio,
    config::{AudioSource, Config, Role},
    transport, video,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc::{self, Receiver, TryRecvError},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};

enum Event {
    Stopped(String),
    Failed(String),
}

pub struct Job {
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
    events: Receiver<Event>,
    failure: Option<String>,
    pub audio_stats: Arc<audio::AudioStats>,
    pub network_stats: Arc<transport::NetworkStats>,
    pub video_stats: Arc<video::VideoStats>,
    pub gain: Arc<AtomicU32>,
    local_mute: Option<audio::OutputMute>,
    pub status: String,
    pub video_settings: Option<Arc<Mutex<video::VideoConfig>>>,
}

impl Job {
    fn new(gain: f32) -> (Self, mpsc::Sender<Event>) {
        let (tx, rx) = mpsc::channel();
        (
            Self {
                stop: Arc::new(AtomicBool::new(false)),
                cancelled: Arc::new(AtomicBool::new(false)),
                workers: Vec::new(),
                events: rx,
                failure: None,
                audio_stats: Arc::default(),
                network_stats: Arc::default(),
                video_stats: Arc::default(),
                gain: Arc::new(AtomicU32::new(gain.to_bits())),
                local_mute: None,
                status: "Đang khởi tạo…".into(),
                video_settings: None,
            },
            tx,
        )
    }

    fn spawn<F>(
        &mut self,
        name: &'static str,
        events: mpsc::Sender<Event>,
        task: F,
    ) -> Result<(), String>
    where
        F: FnOnce(Arc<AtomicBool>) -> Result<(), String> + Send + 'static,
    {
        let stop = self.stop.clone();
        let cancelled = self.cancelled.clone();
        let handle = thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(stop.clone())));
                match result {
                    Ok(Ok(())) => {
                        let event = if stop.load(Ordering::Acquire) {
                            Event::Stopped(format!("{name}: đã dừng"))
                        } else {
                            Event::Failed(format!("{name}: luồng xử lý dừng ngoài dự kiến."))
                        };
                        let _ = events.send(event);
                    }
                    Ok(Err(error)) => {
                        if cancelled.load(Ordering::Acquire) {
                            let _ = events.send(Event::Stopped(format!("{name}: đã dừng")));
                        } else {
                            let _ = events.send(Event::Failed(format!("{name}: {error}")));
                        }
                    }
                    Err(_) => {
                        let _ =
                            events.send(Event::Failed(format!("{name}: worker gặp lỗi nội bộ")));
                    }
                }
                stop.store(true, Ordering::Release);
            })
            .map_err(|_| "Không tạo được luồng xử lý.".to_string())?;
        self.workers.push(handle);
        Ok(())
    }

    pub fn video(config: &Config) -> Result<Self, String> {
        config.validate()?;
        if config.source_display.is_empty()
            || config.target_display.is_empty()
            || config.source_display == config.target_display
        {
            return Err("Chọn nguồn và màn capture khác nhau trước khi bắt đầu.".into());
        }
        let settings = video::VideoConfig {
            source: config.source_display.clone(),
            target: config.target_display.clone(),
            output_resolution: config.output_resolution.clone(),
            fps: config.fps,
            paper_white: config.paper_white,
            source_peak: config.source_peak,
            layout: config.layout.clone(),
            image: config.image.clone(),
        };
        let (mut job, tx) = Self::new(1.0);
        let stats = job.video_stats.clone();
        let live = Arc::new(Mutex::new(settings.clone()));
        job.video_settings = Some(live.clone());
        job.spawn("Video", tx, move |stop| {
            video::run(settings, stop, stats, live)
        })?;
        job.status = "Đang chạy; xem bộ đếm để xác nhận frame.".into();
        Ok(job)
    }

    pub fn bridge(config: &Config) -> Result<Self, String> {
        config.validate()?;
        if config.role != Role::Gaming {
            return Err("Chuyển sang vai trò PC chính để gửi tiếng HDMI.".into());
        }
        let devices = audio::list_devices()?;
        let Some(hdmi) = devices
            .iter()
            .find(|device| device.id == config.hdmi_device)
        else {
            return Err(
                if config.hdmi_device.is_empty()
                    && devices.iter().any(|device| device.is_display_audio)
                {
                    "Chọn đầu ra HDMI / DisplayPort của capture card trong danh sách.".into()
                } else if config.hdmi_device.is_empty() {
                    "Windows chưa nhận đầu ra âm thanh HDMI / DisplayPort. Kiểm tra kết nối capture card và HDMI, rồi bấm Làm mới.".into()
                } else {
                    "Đầu ra HDMI đã lưu hiện không xuất hiện trong Windows. Bấm Làm mới rồi chọn lại; nếu chưa thấy, kiểm tra kết nối capture card và cáp HDMI.".into()
                },
            );
        };
        if !hdmi.is_display_audio {
            return Err(
                "Thiết bị đã chọn không phải đầu ra HDMI / DisplayPort của capture card. Chọn đúng đầu ra, không chọn loa USB.".into(),
            );
        }
        if !config.hdmi_device.is_empty() && config.hdmi_device == config.listening_device {
            return Err("Đầu ra HDMI và loa nghe đang chọn cùng thiết bị. Chọn đầu ra capture card ở mục Đầu ra HDMI; giữ loa USB ở mục Loa / tai nghe.".into());
        }
        if devices
            .iter()
            .any(|device| device.id == config.hdmi_device && device.is_default)
        {
            return Err("HDMI đang là đầu ra mặc định. Đặt loa USB làm mặc định trước để tránh gửi tiếng đôi.".into());
        }
        if config.listening_device.is_empty()
            || !devices
                .iter()
                .any(|device| device.id == config.listening_device)
        {
            return Err("Chọn loa nghe trực tiếp đang kết nối trước khi gửi tiếng HDMI.".into());
        }
        let (mut job, tx) = Self::new(config.game_gain);
        let (pcm_tx, pcm_rx) = mpsc::sync_channel(24);
        let stats = job.audio_stats.clone();
        job.spawn("Lấy tiếng PC", tx.clone(), move |stop| {
            audio::capture(audio::CaptureMode::ExcludeSelf, pcm_tx, stop, stats)
        })?;
        let stats = job.audio_stats.clone();
        let gain = job.gain.clone();
        let output = config.hdmi_device.clone();
        job.spawn("Tiếng HDMI", tx, move |stop| {
            audio::render(output, pcm_rx, stop, stats, gain)
        })?;
        job.status = "Gửi tiếng PC sang HDMI; đã loại tiếng app nhận từ LAN.".into();
        Ok(job)
    }

    pub fn network(config: &Config) -> Result<Self, String> {
        config.validate()?;
        let (bind, peer) = config.network()?;
        let settings = transport::NetworkConfig {
            bind,
            peer,
            jitter_ms: config.jitter_ms,
        };
        settings.validate()?;
        let (mut job, tx) = Self::new(config.return_gain);
        let (pcm_tx, pcm_rx) = mpsc::sync_channel(48);
        match config.role {
            Role::Gaming => {
                let output = config.listening_device.clone();
                if output.is_empty()
                    || !audio::list_devices()?
                        .iter()
                        .any(|device| device.id == output)
                {
                    return Err("Chọn loa USB hoặc tai nghe nhận tiếng laptop.".into());
                }
                if output == config.hdmi_device {
                    return Err("Không phát tiếng laptop vào đầu ra HDMI.".into());
                }
                let stats = job.network_stats.clone();
                job.spawn("Nhận LAN", tx.clone(), move |stop| {
                    transport::receive_audio(settings, pcm_tx, stop, stats)
                })?;
                let stats = job.audio_stats.clone();
                let gain = job.gain.clone();
                job.spawn("Nghe tiếng laptop", tx, move |stop| {
                    audio::render(output, pcm_rx, stop, stats, gain)
                })?;
                job.status = "Đang chờ/nhận tiếng laptop; xem bộ đếm gói nhận.".into();
            }
            Role::Secondary => {
                job.set_local_mute(config.mute_local_on_send)?;
                let stats = job.audio_stats.clone();
                if config.audio_source == AudioSource::System {
                    let exclude = config.exclude_obs;
                    job.spawn("Lấy tiếng toàn máy", tx.clone(), move |stop| {
                        crate::audio_mix::system(exclude, pcm_tx, stop, stats)
                    })?;
                } else {
                    let mut pids =
                        crate::processes::roots(&crate::processes::list()?, &config.return_apps);
                    if pids.is_empty() && config.return_process_id != 0 {
                        pids.push(config.return_process_id);
                    }
                    if pids.is_empty() && config.return_apps.is_empty() {
                        return Err("Chưa có ứng dụng đã chọn đang chạy.".into());
                    }
                    for pid in &pids {
                        crate::config::validate_audio_process(*pid)?;
                    }
                    let images = config.return_apps.clone();
                    job.spawn("Lấy tiếng ứng dụng", tx.clone(), move |stop| {
                        if images.is_empty() {
                            crate::audio_mix::selected(pids, pcm_tx, stop, stats)
                        } else {
                            crate::audio_mix::selected_apps(images, pcm_tx, stop, stats)
                        }
                    })?;
                }
                let stats = job.network_stats.clone();
                job.spawn("Gửi LAN", tx, move |stop| {
                    transport::send_audio(settings, pcm_rx, stop, stats)
                })?;
                job.status = "Gửi tiếng của ứng dụng đã chọn.".into();
            }
        }
        Ok(job)
    }

    pub fn diagnostic_capture(config: &Config, endpoint: bool) -> Result<Self, String> {
        let (mut job, tx) = Self::new(1.0);
        let devices = audio::list_devices()?;
        if !devices
            .iter()
            .any(|device| device.id == config.listening_device)
        {
            return Err("Chọn thiết bị loopback cho diagnostic.".into());
        }
        let mode = if endpoint {
            audio::CaptureMode::EndpointLoopback(config.listening_device.clone())
        } else {
            audio::CaptureMode::ExcludeSelf
        };
        let (pcm_tx, pcm_rx) = mpsc::sync_channel(24);
        let stats = job.audio_stats.clone();
        job.spawn("Diagnostic capture", tx.clone(), move |stop| {
            audio::capture(mode, pcm_tx, stop, stats)
        })?;
        job.spawn("Diagnostic sink", tx, move |stop| {
            while !stop.load(Ordering::Acquire) {
                match pcm_rx.recv_timeout(std::time::Duration::from_millis(50)) {
                    Ok(_) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            Ok(())
        })?;
        Ok(job)
    }

    pub fn set_local_mute(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && self.local_mute.is_none() {
            self.local_mute = Some(audio::OutputMute::new()?);
        } else if !enabled {
            if let Some(mute) = self.local_mute.as_mut() {
                mute.restore()?;
            }
            self.local_mute = None;
        }
        Ok(())
    }

    pub fn poll(&mut self) {
        if self.is_stopping() {
            if let Err(error) = self.set_local_mute(false) {
                self.failure.get_or_insert(error);
            }
        }
        loop {
            match self.events.try_recv() {
                Ok(Event::Failed(error)) => {
                    if let Some(previous) = &mut self.failure {
                        if !previous.lines().any(|line| line == error) {
                            previous.push('\n');
                            previous.push_str(&error);
                        }
                    } else {
                        self.failure = Some(error);
                    }
                    self.status = self.failure.clone().unwrap();
                }
                Ok(Event::Stopped(message)) => {
                    if self.failure.is_none() {
                        self.status = message;
                    }
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
    }

    pub fn is_stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn update_image(&self, config: &Config) {
        if let Some(live) = &self.video_settings {
            if let Ok(mut v) = live.lock() {
                v.fps = config.fps;
                v.paper_white = config.paper_white;
                v.source_peak = config.source_peak;
                v.layout = config.layout.clone();
                v.image = config.image.clone();
            }
        }
    }
    pub fn audio_snapshot(&self) -> serde_json::Value {
        let load = |value: &std::sync::atomic::AtomicU64| value.load(Ordering::Relaxed);
        let audio = &self.audio_stats;
        let net = &self.network_stats;
        serde_json::json!({
            "stopping": self.is_stopping(), "failed": self.failure.is_some(),
            "sent":load(&net.sent), "received":load(&net.received),
            "dropped":load(&net.dropped), "invalid":load(&net.rejected),
            "concealed":load(&net.concealed), "rebuffered":load(&net.rebuffered),
            "connected":net.connected.load(Ordering::Relaxed),
            "sender_empty_frames":load(&net.empty_frames),
            "max_arrival_gap_us":load(&net.max_arrival_gap_us),
            "captured_frames":load(&audio.captured_frames), "rendered_frames":load(&audio.rendered_frames),
            "buffered_frames":load(&audio.buffered_frames), "underrun_frames":load(&audio.underrun_frames),
            "audio_dropped_blocks":load(&audio.dropped_blocks), "discontinuities":load(&audio.discontinuities),
            "drift_ppm":f32::from_bits(audio.drift_ppm.load(Ordering::Relaxed)),
            "limited_frames":load(&audio.limited_frames),
            "gain":f32::from_bits(self.gain.load(Ordering::Relaxed))
        })
    }
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
    pub fn request_stop(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.stop.store(true, Ordering::Release);
    }
    pub fn finished(&self) -> bool {
        self.workers.iter().all(JoinHandle::is_finished)
    }
    pub fn set_gain(&self, gain: f32) {
        let gain = if gain.is_finite() {
            gain.clamp(0.0, crate::config::MAX_AUDIO_GAIN)
        } else {
            1.0
        };
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.request_stop();
        // Shutdown happens only after bounded I/O waits; retain handles until workers exit.
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_reports_same_output_before_default_device_warning() {
        let config = Config {
            hdmi_device: "usb-speakers".into(),
            listening_device: "usb-speakers".into(),
            ..Default::default()
        };
        let error = Job::bridge(&config).err().expect("same outputs must fail");
        assert!(error.contains("cùng thiết bị"));
        assert!(!error.contains("HDMI đang là đầu ra mặc định"));
    }
    #[test]
    fn hardening_causal_error_survives_sibling_stop_race() {
        let (mut job, tx) = Job::new(1.0);
        job.stop.store(true, Ordering::Release);
        tx.send(Event::Failed("sink disconnected".into())).unwrap();
        job.spawn("Source", tx, |_| Err("original device failure".into()))
            .unwrap();
        while !job.finished() {
            std::thread::yield_now();
        }
        job.poll();
        assert!(job.failure().unwrap().contains("original device failure"));
        assert!(job.failure().unwrap().contains("sink disconnected"));
    }
    #[test]
    fn hardening_saved_app_can_start_before_process_and_stop_cleanly() {
        let peer = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let local = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let config = Config {
            role: Role::Secondary,
            network_bind: local.local_addr().unwrap().to_string(),
            network_peer: peer.local_addr().unwrap().to_string(),
            return_apps: vec![r"z:\missing-naqex-test-app.exe".into()],
            ..Default::default()
        };
        drop(local);
        let mut job = Job::network(&config).unwrap();
        let mut bytes = [0; 1024];
        assert_eq!(peer.recv(&mut bytes).unwrap(), 992);
        job.request_stop();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while !job.finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(job.finished());
        job.poll();
        assert!(job.failure().is_none(), "{}", job.status);
    }
    #[test]
    fn hardening_unexpected_worker_exit_reports_failure() {
        let (mut job, tx) = Job::new(1.0);
        job.spawn("Source", tx, |_| Ok(())).unwrap();
        while !job.finished() {
            std::thread::yield_now();
        }
        job.poll();
        assert!(job.failure().unwrap().contains("ngoài dự kiến"));
        let (mut cancelled, tx) = Job::new(1.0);
        cancelled.request_stop();
        cancelled.spawn("Source", tx, |_| Ok(())).unwrap();
        while !cancelled.finished() {
            std::thread::yield_now();
        }
        cancelled.poll();
        assert!(cancelled.failure().is_none());
    }
    #[test]
    fn first_failure_survives_sibling_shutdown() {
        let (mut job, tx) = Job::new(1.0);
        tx.send(Event::Failed("capture failed".into())).unwrap();
        tx.send(Event::Stopped("renderer stopped".into())).unwrap();
        job.poll();
        assert_eq!(job.status, "capture failed");
    }
    #[test]
    fn gain_control_supports_boost_and_rejects_invalid_values() {
        let (job, _) = Job::new(1.0);
        job.set_gain(2.5);
        assert_eq!(f32::from_bits(job.gain.load(Ordering::Relaxed)), 2.5);
        job.set_gain(4.0);
        assert_eq!(
            f32::from_bits(job.gain.load(Ordering::Relaxed)),
            crate::config::MAX_AUDIO_GAIN
        );
        job.set_gain(f32::NAN);
        assert_eq!(f32::from_bits(job.gain.load(Ordering::Relaxed)), 1.0);
        job.set_gain(-1.0);
        assert_eq!(f32::from_bits(job.gain.load(Ordering::Relaxed)), 0.0);
    }
}
