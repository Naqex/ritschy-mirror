//! WASAPI worker functions. All COM interfaces stay on the calling worker thread.
use crate::pcm::{PcmBlock, BLOCK_FRAMES, CHANNELS, SAMPLE_RATE};
use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{implement, w, Interface, PCWSTR, PROPVARIANT};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
    WaitForSingleObject,
};

#[derive(Clone)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_display_audio: bool,
}

#[derive(Clone)]
pub enum CaptureMode {
    ExcludeSelf,
    IncludeProcess(u32),
    ExcludeProcess(u32),
    /// Diagnostic / one-way mode only: this includes playback received over LAN.
    EndpointLoopback(String),
}

#[derive(Default)]
pub struct AudioStats {
    pub captured_frames: AtomicU64,
    pub rendered_frames: AtomicU64,
    pub dropped_blocks: AtomicU64,
    pub underrun_frames: AtomicU64,
    pub discontinuities: AtomicU64,
    pub buffered_frames: AtomicU64,
    pub drift_ppm: AtomicU32,
    pub limited_frames: AtomicU64,
}
impl AudioStats {
    pub fn summary(&self) -> String {
        format!("Captured {} frames | Played {} | Buffer {} frames | Underrun {} | Dropped {} | Drift {:.0} ppm | Limited {} frames",
            self.captured_frames.load(Ordering::Relaxed), self.rendered_frames.load(Ordering::Relaxed),
            self.buffered_frames.load(Ordering::Relaxed), self.underrun_frames.load(Ordering::Relaxed),
            self.dropped_blocks.load(Ordering::Relaxed), f32::from_bits(self.drift_ppm.load(Ordering::Relaxed)), self.limited_frames.load(Ordering::Relaxed))
    }
}

struct ComGuard;
impl ComGuard {
    fn new() -> Result<Self, String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }
            .map_err(|e| format!("Initialize audio COM worker: {e}"))?;
        Ok(Self)
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OutputMuteState {
    owner: u32,
    owner_started: u64,
    outputs: Vec<(String, bool)>,
}
fn process_started(pid: u32) -> Result<u64, String> {
    use windows::Win32::{Foundation::FILETIME, System::Threading::*};
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| e.to_string())?;
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let result =
        unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) };
    let _ = unsafe { CloseHandle(process) };
    result.map_err(|e| e.to_string())?;
    Ok(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
}
fn mute_state_path() -> std::path::PathBuf {
    crate::config::default_path().with_file_name("output-mute.local.json")
}
fn output_volume(id: &str) -> Result<Endpoints::IAudioEndpointVolume, String> {
    let wide: Vec<_> = id.encode_utf16().chain(Some(0)).collect();
    let device = unsafe { enumerator()?.GetDevice(PCWSTR(wide.as_ptr())) }
        .map_err(|e| format!("Không tìm thấy đầu ra cần khôi phục tiếng: {e}"))?;
    unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Không điều chỉnh được tiếng máy phụ: {e}"))
}
fn restore_pending_outputs(
    outputs: &mut Vec<(String, bool)>,
    mut restore: impl FnMut(&str, bool) -> Result<(), String>,
) -> Result<(), String> {
    let mut error = None;
    outputs.retain(|(id, muted)| match restore(id, *muted) {
        Ok(()) => false,
        Err(e) => {
            error = Some(e);
            true
        }
    });
    error.map_or(Ok(()), Err)
}
fn restore_outputs(state: &mut OutputMuteState) -> Result<(), String> {
    let result = restore_pending_outputs(&mut state.outputs, |id, muted| {
        output_volume(id).and_then(|volume| unsafe {
            volume
                .SetMute(muted, std::ptr::null())
                .map_err(|e| e.to_string())
        })
    });
    if !state.outputs.is_empty() {
        // A disconnected endpoint must not make later recovery overwrite the
        // mute state of outputs already restored and subsequently edited by the user.
        let path = mute_state_path();
        let temp = path.with_extension("tmp");
        let bytes = serde_json::to_vec(state).map_err(|e| e.to_string())?;
        use std::io::Write;
        let mut file = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&temp, &path).map_err(|e| e.to_string())?;
        return result;
    }
    std::fs::remove_file(mute_state_path())
        .map_err(|e| format!("Không xóa được trạng thái tắt tiếng tạm: {e}"))
}
pub fn recover_output_mute() -> Result<(), String> {
    let path = mute_state_path();
    if !path.exists() {
        return Ok(());
    }
    let _com = ComGuard::new()?;
    let mut state: OutputMuteState =
        serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Không đọc được trạng thái khôi phục loa: {e}"))?;
    // Diagnostic runs can coexist with the UI. Never restore a live sender's mute lease.
    if process_started(state.owner).ok() == Some(state.owner_started) {
        return Ok(());
    }
    restore_outputs(&mut state)
}
pub struct OutputMute {
    state: OutputMuteState,
    active: bool,
    _com: ComGuard,
}
impl OutputMute {
    pub fn new() -> Result<Self, String> {
        recover_output_mute()?;
        let com = ComGuard::new()?;
        let collection = unsafe { enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
            .map_err(|e| e.to_string())?;
        let count = unsafe { collection.GetCount() }.map_err(|e| e.to_string())?;
        if count == 0 {
            return Err("Không có đầu ra âm thanh máy phụ đang hoạt động.".into());
        }
        let mut outputs = Vec::new();
        for i in 0..count {
            let device = unsafe { collection.Item(i) }.map_err(|e| e.to_string())?;
            let volume: Endpoints::IAudioEndpointVolume =
                unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|e| e.to_string())?;
            outputs.push((
                endpoint_id(&device)?,
                unsafe { volume.GetMute() }
                    .map_err(|e| e.to_string())?
                    .as_bool(),
            ));
        }
        let state = OutputMuteState {
            owner: std::process::id(),
            owner_started: process_started(std::process::id())?,
            outputs,
        };
        let path = mute_state_path();
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        // Persist original states before touching Windows, so reopening can recover after a crash.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| {
                "Một phiên Mirror khác đang quản lý tắt tiếng, hoặc loa chưa khôi phục được."
                    .to_string()
            })?;
        let bytes = serde_json::to_vec(&state).map_err(|e| e.to_string())?;
        use std::io::Write;
        if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(path);
            return Err(error.to_string());
        }
        drop(file);
        let mute = Self {
            state,
            active: true,
            _com: com,
        };
        for (id, _) in &mute.state.outputs {
            unsafe { output_volume(id)?.SetMute(true, std::ptr::null()) }
                .map_err(|e| e.to_string())?;
        }
        Ok(mute)
    }
    pub fn restore(&mut self) -> Result<(), String> {
        if self.active {
            restore_outputs(&mut self.state)?;
            self.active = false;
        }
        Ok(())
    }
}
impl Drop for OutputMute {
    fn drop(&mut self) {
        if let Err(error) = self.restore() {
            eprintln!("Khôi phục tiếng máy phụ: {error}");
        }
    }
}

struct AudioEvent(HANDLE);
impl AudioEvent {
    fn new() -> Result<Self, String> {
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|e| format!("Create audio event: {e}"))
    }
    fn wait(&self) -> Result<bool, String> {
        match unsafe { WaitForSingleObject(self.0, 50) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err("Audio event wait failed".into()),
        }
    }
}
impl Drop for AudioEvent {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(crate) struct Mmcss(HANDLE);
impl Mmcss {
    pub(crate) fn new() -> Result<Self, String> {
        let mut index = 0;
        unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) }
            .map(Self)
            .map_err(|e| format!("Register audio scheduling priority: {e}"))
    }
}
impl Drop for Mmcss {
    fn drop(&mut self) {
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

struct RunningClient<'a>(&'a IAudioClient);
impl Drop for RunningClient<'_> {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Stop() };
    }
}

struct MixFormat(*mut WAVEFORMATEX);
impl Drop for MixFormat {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator, String> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
        .map_err(|e| format!("Enumerate audio endpoints: {e}"))
}

fn endpoint_id(device: &IMMDevice) -> Result<String, String> {
    let raw = unsafe { device.GetId() }.map_err(|e| format!("Read audio endpoint ID: {e}"))?;
    let result =
        unsafe { raw.to_string() }.map_err(|e| format!("Read audio endpoint identity: {e}"));
    unsafe { CoTaskMemFree(Some(raw.0.cast())) };
    result
}

pub fn list_devices() -> Result<Vec<AudioDevice>, String> {
    let _com = ComGuard::new()?;
    let devices = enumerator()?;
    let default = unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|d| endpoint_id(&d).ok());
    let collection = unsafe { devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        .map_err(|e| format!("List active playback endpoints: {e}"))?;
    let count = unsafe { collection.GetCount() }.map_err(|e| e.to_string())?;
    let mut output = Vec::with_capacity(count as usize);
    for i in 0..count {
        let device = unsafe { collection.Item(i) }.map_err(|e| e.to_string())?;
        let id = endpoint_id(&device)?;
        let props = unsafe { device.OpenPropertyStore(STGM_READ) }.map_err(|e| e.to_string())?;
        let value =
            unsafe { props.GetValue(&PKEY_Device_FriendlyName) }.map_err(|e| e.to_string())?;
        let name = windows::core::BSTR::try_from(&value)
            .map_err(|e| format!("Read audio endpoint name: {e}"))?
            .to_string();
        output.push(AudioDevice {
            is_default: default.as_ref() == Some(&id),
            is_display_audio: unsafe { props.GetValue(&PKEY_AudioEndpoint_FormFactor) }
                .ok()
                .and_then(|value| u32::try_from(&value).ok())
                == Some(DigitalAudioDisplayDevice.0 as u32),
            id,
            name,
        });
    }
    Ok(output)
}

fn endpoint_client(id: &str) -> Result<IAudioClient, String> {
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let device = unsafe { enumerator()?.GetDevice(PCWSTR(wide.as_ptr())) }
        .map_err(|e| format!("Open selected audio device (reselect if unplugged): {e}"))?;
    unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|e| format!("Activate selected audio device: {e}"))
}

// VT_BLOB's x64 ABI; the borrowed PROPVARIANT must not be cleared by Rust.
// The callback owns both allocations until activation completion, including on timeout.
#[repr(C)]
struct ActivationBlob {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    padding: u32,
    data: usize,
}
struct ActivationData {
    _params: Box<AUDIOCLIENT_ACTIVATION_PARAMS>,
    blob: ActivationBlob,
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationCompletion {
    complete: Arc<AtomicBool>,
    _data: Arc<ActivationData>,
}
impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationCompletion_Impl {
    fn ActivateCompleted(
        &self,
        _: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        self.complete.store(true, Ordering::Release);
        Ok(())
    }
}

fn process_client(pid: u32, include: bool, stop: &AtomicBool) -> Result<IAudioClient, String> {
    if pid == 0 {
        return Err("A non-zero application PID is required".into());
    }
    if size_of::<ActivationBlob>() != size_of::<PROPVARIANT>() {
        return Err("Process loopback requires the supported x64 ABI".into());
    }
    let params = Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: if include {
                    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
                } else {
                    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
                },
            },
        },
    });
    let blob = ActivationBlob {
        vt: 65,
        reserved: [0; 3],
        size: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        padding: 0,
        data: (&*params as *const AUDIOCLIENT_ACTIVATION_PARAMS) as usize,
    };
    let data = Arc::new(ActivationData {
        _params: params,
        blob,
    });
    let complete = Arc::new(AtomicBool::new(false));
    let callback: IActivateAudioInterfaceCompletionHandler = ActivationCompletion {
        complete: complete.clone(),
        _data: data.clone(),
    }
    .into();
    let operation = unsafe {
        ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID,
            Some((&data.blob as *const ActivationBlob).cast()), &callback)
    }.map_err(|e| format!("Process audio capture activation requires supported Windows build 20348+; no endpoint fallback: {e}"))?;
    let started = Instant::now();
    while !complete.load(Ordering::Acquire) {
        if stop.load(Ordering::Relaxed) {
            return Err("Process audio activation cancelled".into());
        }
        if started.elapsed() >= Duration::from_secs(5) {
            return Err("Process audio activation timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut status = windows::core::HRESULT(0);
    let mut interface = None;
    unsafe { operation.GetActivateResult(&mut status, &mut interface) }
        .map_err(|e| format!("Read process audio activation: {e}"))?;
    status
        .ok()
        .map_err(|e| format!("Process audio capture unavailable; no endpoint fallback: {e}"))?;
    interface
        .ok_or("Process audio activation returned no interface")?
        .cast()
        .map_err(|e| format!("Process capture did not return IAudioClient: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Float32,
    Pcm16,
    Pcm24,
    Pcm32,
}
#[derive(Clone, Copy)]
struct Format {
    rate: u32,
    channels: usize,
    bytes: usize,
    encoding: Encoding,
}
impl Format {
    fn validate_capture_rate(&self) -> Result<(), String> {
        if self.rate > SAMPLE_RATE {
            return Err("Capture above 48 kHz requires a bandlimited resampler; configure the source endpoint at 48 kHz".into());
        }
        Ok(())
    }
    fn validate_render_rate(&self) -> Result<(), String> {
        if self.rate < SAMPLE_RATE {
            return Err("Playback below 48 kHz requires a bandlimited resampler; configure the playback endpoint at 48 kHz".into());
        }
        Ok(())
    }
    unsafe fn read(raw: *const WAVEFORMATEX) -> Result<Self, String> {
        if raw.is_null() {
            return Err("Audio device returned no format".into());
        }
        let value = std::ptr::read_unaligned(raw);
        let channels = value.nChannels as usize;
        let rate = value.nSamplesPerSec;
        if !(1..=2).contains(&channels) || !(8_000..=192_000).contains(&rate) {
            return Err(
                "Only mono/stereo audio at 8-192 kHz is supported; configure the device as stereo"
                    .into(),
            );
        }
        let mut tag = value.wFormatTag;
        if tag == 0xfffe {
            if value.cbSize < 22 {
                return Err("Truncated extensible audio format".into());
            }
            let ext = std::ptr::read_unaligned(raw.cast::<WAVEFORMATEXTENSIBLE>());
            let float = windows::core::GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
            let pcm = windows::core::GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
            let subtype = ext.SubFormat;
            tag = if subtype == float {
                3
            } else if subtype == pcm {
                1
            } else {
                return Err("Unsupported extensible audio subtype".into());
            };
        }
        let encoding = match (tag, value.wBitsPerSample) {
            (3, 32) => Encoding::Float32,
            (1, 16) => Encoding::Pcm16,
            (1, 24) => Encoding::Pcm24,
            (1, 32) => Encoding::Pcm32,
            _ => return Err("Unsupported audio format; use float32 or PCM16/24/32".into()),
        };
        let bytes = value.wBitsPerSample as usize / 8;
        if value.nBlockAlign as usize != channels * bytes {
            return Err("Invalid audio frame alignment".into());
        }
        Ok(Self {
            rate,
            channels,
            bytes,
            encoding,
        })
    }
    fn decode(&self, bytes: &[u8]) -> f32 {
        match self.encoding {
            Encoding::Float32 => {
                let v = f32::from_le_bytes(bytes[..4].try_into().unwrap());
                if v.is_finite() {
                    v.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            }
            Encoding::Pcm16 => i16::from_le_bytes(bytes[..2].try_into().unwrap()) as f32 / 32768.0,
            Encoding::Pcm24 => {
                ((i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]])) as f64 / 2147483648.0)
                    as f32
            }
            Encoding::Pcm32 => {
                (i32::from_le_bytes(bytes[..4].try_into().unwrap()) as f64 / 2147483648.0) as f32
            }
        }
    }
    fn encode(&self, value: f32, bytes: &mut [u8]) {
        let v = if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        match self.encoding {
            Encoding::Float32 => bytes[..4].copy_from_slice(&v.to_le_bytes()),
            Encoding::Pcm16 => bytes[..2].copy_from_slice(
                &((v as f64 * 32768.0).clamp(-32768.0, 32767.0) as i16).to_le_bytes(),
            ),
            Encoding::Pcm24 => bytes[..3].copy_from_slice(
                &((v as f64 * 8388608.0).clamp(-8388608.0, 8388607.0) as i32).to_le_bytes()[..3],
            ),
            Encoding::Pcm32 => bytes[..4].copy_from_slice(
                &((v as f64 * 2147483648.0).clamp(-2147483648.0, 2147483647.0) as i32)
                    .to_le_bytes(),
            ),
        }
    }
}

const MAX_RING_FRAMES: usize = 9_600;
const PREBUFFER_FRAMES: usize = 960;

pub(crate) struct PeakLimiter {
    gain: f32,
    release: f32,
}
impl PeakLimiter {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            gain: 1.0,
            release: 1.0 / (rate as f32 * 0.05).max(1.0),
        }
    }
    fn frame(&mut self, input: [f32; CHANNELS], boost: f32) -> ([f32; CHANNELS], bool) {
        let sample = input.map(|v| if v.is_finite() { v * boost } else { 0.0 });
        if boost <= 1.0 {
            self.gain = 1.0;
            return (sample, false);
        }
        self.limit(sample)
    }
    pub(crate) fn limit(&mut self, sample: [f32; CHANNELS]) -> ([f32; CHANNELS], bool) {
        let sample = sample.map(|v| if v.is_finite() { v } else { 0.0 });
        let peak = sample[0].abs().max(sample[1].abs());
        let required = if peak > 1.0 { 1.0 / peak } else { 1.0 };
        // Linked stereo, instantaneous attack, 50ms release; no extra buffer/lookahead.
        self.gain = (self.gain + (1.0 - self.gain) * self.release).min(required);
        (sample.map(|v| v * self.gain), self.gain < 0.9999)
    }
}

/// Streaming linear resampler: fixed capacity, fractional phase preserved across packets.
struct Resampler {
    frames: VecDeque<[f32; CHANNELS]>,
    position: f64,
}
impl Resampler {
    fn new() -> Self {
        Self {
            frames: VecDeque::with_capacity(MAX_RING_FRAMES),
            position: 0.0,
        }
    }
    fn push(&mut self, frame: [f32; CHANNELS]) -> bool {
        if self.frames.len() == MAX_RING_FRAMES {
            return false;
        }
        self.frames.push_back(frame);
        true
    }
    fn clear(&mut self) {
        self.frames.clear();
        self.position = 0.0;
    }
    fn pop(&mut self, step: f64) -> Option<[f32; CHANNELS]> {
        let index = self.position.floor() as usize;
        if index + 1 >= self.frames.len() {
            return None;
        }
        let fraction = (self.position - index as f64) as f32;
        let a = self.frames[index];
        let b = self.frames[index + 1];
        let result = [
            a[0] + (b[0] - a[0]) * fraction,
            a[1] + (b[1] - a[1]) * fraction,
        ];
        self.position += step;
        let consumed = self.position.floor() as usize;
        let remove = consumed.min(self.frames.len().saturating_sub(1));
        self.frames.drain(..remove);
        self.position -= remove as f64;
        Some(result)
    }
}

struct BlockWriter<'a> {
    block: PcmBlock,
    sender: &'a SyncSender<PcmBlock>,
    stats: &'a AudioStats,
}
impl BlockWriter<'_> {
    fn write(&mut self, frame: [f32; CHANNELS]) -> Result<(), String> {
        let i = self.block.frames * CHANNELS;
        self.block.samples[i..i + CHANNELS].copy_from_slice(&frame);
        self.block.frames += 1;
        if self.block.frames == BLOCK_FRAMES {
            self.flush()?;
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        if self.block.frames == 0 {
            return Ok(());
        }
        let block = std::mem::take(&mut self.block);
        self.stats
            .captured_frames
            .fetch_add(block.frames as u64, Ordering::Relaxed);
        match self.sender.try_send(block) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                self.stats.dropped_blocks.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(TrySendError::Disconnected(_)) => {
                Err("Audio capture destination disconnected".into())
            }
        }
    }
}

pub fn capture(
    mode: CaptureMode,
    tx: SyncSender<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<AudioStats>,
) -> Result<(), String> {
    let _com = ComGuard::new()?;
    let process = !matches!(mode, CaptureMode::EndpointLoopback(_));
    let client = match mode {
        CaptureMode::ExcludeSelf => process_client(std::process::id(), false, &stop)?,
        CaptureMode::IncludeProcess(pid) => process_client(pid, true, &stop)?,
        CaptureMode::ExcludeProcess(pid) => process_client(pid, false, &stop)?,
        CaptureMode::EndpointLoopback(id) => endpoint_client(&id)?,
    };
    let requested = WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let mix = if process {
        None
    } else {
        Some(MixFormat(
            unsafe { client.GetMixFormat() }.map_err(|e| format!("Read capture format: {e}"))?,
        ))
    };
    let raw_format = mix.as_ref().map_or(&requested as *const _, |f| f.0);
    let format = unsafe { Format::read(raw_format)? };
    format.validate_capture_rate()?;
    let event = AudioEvent::new()?;
    unsafe {
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                200_000,
                0,
                raw_format,
                None,
            )
            .map_err(|e| format!("Initialize event-driven audio capture: {e}"))?;
        client.SetEventHandle(event.0).map_err(|e| e.to_string())?;
    }
    let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(|e| e.to_string())?;
    let mut resampler = Resampler::new();
    let mut writer = BlockWriter {
        block: PcmBlock::default(),
        sender: &tx,
        stats: &stats,
    };
    let _priority = Mmcss::new()?;
    unsafe { client.Start() }.map_err(|e| format!("Start audio capture: {e}"))?;
    let _running = RunningClient(&client);
    while !stop.load(Ordering::Relaxed) {
        if !event.wait()? {
            continue;
        }
        while unsafe { capture.GetNextPacketSize() }
            .map_err(|e| format!("Read capture packet count: {e}"))?
            > 0
        {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
                .map_err(|e| format!("Read capture buffer: {e}"))?;
            // Always release the WASAPI packet before returning errors from conversion/send.
            let result = (|| {
                if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                    stats.discontinuities.fetch_add(1, Ordering::Relaxed);
                    resampler.clear();
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if !silent && data.is_null() {
                    return Err("Capture returned a null non-silent buffer".into());
                }
                let bytes_per_frame = format.channels * format.bytes;
                let bytes = if silent {
                    &[][..]
                } else {
                    unsafe { std::slice::from_raw_parts(data, frames as usize * bytes_per_frame) }
                };
                for frame in 0..frames as usize {
                    let sample = if silent {
                        [0.0; CHANNELS]
                    } else {
                        let start = frame * bytes_per_frame;
                        let left = format.decode(&bytes[start..start + format.bytes]);
                        let right = if format.channels == 1 {
                            left
                        } else {
                            format.decode(&bytes[start + format.bytes..start + bytes_per_frame])
                        };
                        [left, right]
                    };
                    if !resampler.push(sample) {
                        return Err("Capture conversion buffer capacity exceeded".into());
                    }
                    while let Some(value) = resampler.pop(format.rate as f64 / SAMPLE_RATE as f64) {
                        writer.write(value)?;
                    }
                }
                writer.flush()
            })();
            let release = unsafe { capture.ReleaseBuffer(frames) }
                .map_err(|e| format!("Release capture packet: {e}"));
            result?;
            release?;
        }
    }
    writer.flush()
}

pub fn render(
    device_id: String,
    rx: Receiver<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<AudioStats>,
    gain: Arc<AtomicU32>,
) -> Result<(), String> {
    let _com = ComGuard::new()?;
    let client = endpoint_client(&device_id)?;
    let mix = MixFormat(
        unsafe { client.GetMixFormat() }.map_err(|e| format!("Read playback format: {e}"))?,
    );
    let format = unsafe { Format::read(mix.0)? };
    format.validate_render_rate()?;
    let event = AudioEvent::new()?;
    unsafe {
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                200_000,
                0,
                mix.0,
                None,
            )
            .map_err(|e| format!("Initialize audio playback: {e}"))?;
        client.SetEventHandle(event.0).map_err(|e| e.to_string())?;
    }
    let capacity = unsafe { client.GetBufferSize() }.map_err(|e| e.to_string())?;
    let renderer: IAudioRenderClient = unsafe { client.GetService() }.map_err(|e| e.to_string())?;
    let mut limiter = PeakLimiter::new(format.rate);
    unsafe {
        renderer.GetBuffer(capacity).map_err(|e| e.to_string())?;
        renderer
            .ReleaseBuffer(capacity, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
            .map_err(|e| e.to_string())?;
    }
    let mut ring = Resampler::new();
    let mut primed = false;
    let mut correction = 0.0f64;
    let _priority = Mmcss::new()?;
    unsafe { client.Start() }.map_err(|e| format!("Start audio playback: {e}"))?;
    let _running = RunningClient(&client);
    while !stop.load(Ordering::Relaxed) {
        if !event.wait()? {
            continue;
        }
        // Bound receive work even when producers keep the channel continuously full.
        for _ in 0..64 {
            match rx.try_recv() {
                Ok(block) => {
                    if block.frames > BLOCK_FRAMES {
                        return Err("Invalid internal audio block length".into());
                    }
                    if ring.frames.len() + block.frames > MAX_RING_FRAMES {
                        ring.clear();
                        primed = false;
                        stats.dropped_blocks.fetch_add(1, Ordering::Relaxed);
                    }
                    for frame in block.samples[..block.frames * CHANNELS]
                        .as_chunks::<CHANNELS>()
                        .0
                    {
                        if !ring.push(*frame) {
                            return Err("Playback ring capacity exceeded".into());
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if stop.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    return Err("Audio playback source disconnected".into());
                }
            }
        }
        if !primed && ring.frames.len() >= PREBUFFER_FRAMES {
            primed = true;
        }
        let padding = unsafe { client.GetCurrentPadding() }
            .map_err(|e| format!("Read playback queue: {e}"))?;
        let available = capacity
            .checked_sub(padding)
            .ok_or("Invalid playback padding")?;
        if available == 0 {
            continue;
        }
        let error = (ring.frames.len() as f64 - PREBUFFER_FRAMES as f64) / SAMPLE_RATE as f64;
        let wanted = (error * 0.02).clamp(-0.002, 0.002);
        correction += (wanted - correction) * 0.01;
        stats.drift_ppm.store(
            ((correction * 1_000_000.0) as f32).to_bits(),
            Ordering::Relaxed,
        );
        stats
            .buffered_frames
            .store(ring.frames.len() as u64, Ordering::Relaxed);
        let raw = unsafe { renderer.GetBuffer(available) }
            .map_err(|e| format!("Get playback buffer: {e}"))?;
        if raw.is_null() {
            let _ =
                unsafe { renderer.ReleaseBuffer(available, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) };
            return Err("Playback returned a null buffer".into());
        }
        let output = unsafe {
            std::slice::from_raw_parts_mut(raw, available as usize * format.channels * format.bytes)
        };
        let gain_value = f32::from_bits(gain.load(Ordering::Relaxed));
        let gain_value = if gain_value.is_finite() {
            gain_value.clamp(0.0, crate::config::MAX_AUDIO_GAIN)
        } else {
            0.0
        };
        let mut audible = false;
        let mut limited = 0u64;
        let mut underrun = 0u64;
        for frame in output.chunks_exact_mut(format.channels * format.bytes) {
            let sample = if primed {
                ring.pop(SAMPLE_RATE as f64 / format.rate as f64 * (1.0 + correction))
            } else {
                None
            };
            let sample = match sample {
                Some(value) => {
                    audible = true;
                    value
                }
                None => {
                    primed = false;
                    underrun += 1;
                    [0.0; CHANNELS]
                }
            };
            let (sample, was_limited) = limiter.frame(sample, gain_value);
            limited += u64::from(was_limited);
            if format.channels == 1 {
                format.encode((sample[0] + sample[1]) * 0.5, frame);
            } else {
                format.encode(sample[0], &mut frame[..format.bytes]);
                format.encode(sample[1], &mut frame[format.bytes..]);
            }
        }
        stats.limited_frames.fetch_add(limited, Ordering::Relaxed);
        stats.underrun_frames.fetch_add(underrun, Ordering::Relaxed);
        unsafe {
            renderer.ReleaseBuffer(
                available,
                if audible {
                    0
                } else {
                    AUDCLNT_BUFFERFLAGS_SILENT.0 as u32
                },
            )
        }
        .map_err(|e| format!("Submit playback buffer: {e}"))?;
        stats
            .rendered_frames
            .fetch_add(available as u64, Ordering::Relaxed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardening_mute_recovery_only_retries_failed_outputs() {
        let mut outputs = vec![("restored".into(), false), ("disconnected".into(), true)];
        assert!(restore_pending_outputs(&mut outputs, |id, _| {
            if id == "disconnected" {
                Err("offline".into())
            } else {
                Ok(())
            }
        })
        .is_err());
        assert_eq!(outputs, vec![("disconnected".to_string(), true)]);
        let mut retried = Vec::new();
        restore_pending_outputs(&mut outputs, |id, muted| {
            retried.push((id.to_string(), muted));
            Ok(())
        })
        .unwrap();
        assert_eq!(retried, vec![("disconnected".to_string(), true)]);
        assert!(outputs.is_empty());
    }
    #[test]
    fn boost_limiter_keeps_stereo_ratio_and_unity_bypass() {
        let mut limiter = PeakLimiter::new(48_000);
        let (limited, active) = limiter.frame([0.8, -0.4], 3.0);
        assert!(active && limited[0] <= 1.0 && limited[0] > 0.99);
        assert!((limited[0] / limited[1] + 2.0).abs() < 0.00001);
        for _ in 0..24_000 {
            let (value, _) = limiter.frame([0.01, -0.01], 3.0);
            assert!(value.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        }
        assert!(limiter.gain > 0.999);
        assert_eq!(limiter.frame([0.8, -0.4], 1.0), ([0.8, -0.4], false));
        assert_eq!(limiter.frame([0.8, -0.4], 0.5), ([0.4, -0.2], false));
        assert_eq!(limiter.frame([f32::NAN, f32::INFINITY], 3.0).0, [0.0, 0.0]);
    }
    #[test]
    #[ignore = "Mutes playback briefly; run explicitly in an interactive Windows session"]
    fn process_loopback_survives_local_output_mute() -> Result<(), String> {
        let _com = ComGuard::new()?;
        let devices = list_devices()?;
        let output = devices
            .iter()
            .find(|d| d.is_default)
            .ok_or("No default playback device")?
            .id
            .clone();
        let original: Vec<_> = devices
            .iter()
            .map(|d| {
                Ok((
                    d.id.clone(),
                    unsafe { output_volume(&d.id)?.GetMute() }
                        .map_err(|e| e.to_string())?
                        .as_bool(),
                ))
            })
            .collect::<Result<_, String>>()?;
        let mut mute = OutputMute::new()?;
        recover_output_mute()?;
        for (id, _) in &original {
            assert!(unsafe { output_volume(id)?.GetMute() }
                .map_err(|e| e.to_string())?
                .as_bool());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(AudioStats::default());
        let (source, input) = std::sync::mpsc::sync_channel(24);
        let (captured, recording) = std::sync::mpsc::sync_channel(24);
        let end = stop.clone();
        let info = stats.clone();
        let capture = std::thread::spawn(move || {
            capture(
                CaptureMode::IncludeProcess(std::process::id()),
                captured,
                end,
                info,
            )
        });
        let end = stop.clone();
        let info = stats.clone();
        let playback = std::thread::spawn(move || {
            render(
                output,
                input,
                end,
                info,
                Arc::new(AtomicU32::new(3.0f32.to_bits())),
            )
        });
        let mut block = PcmBlock {
            frames: BLOCK_FRAMES,
            ..Default::default()
        };
        for frame in 0..BLOCK_FRAMES {
            let value =
                (frame as f32 * std::f32::consts::TAU * 1000.0 / SAMPLE_RATE as f32).sin() * 0.05;
            block.samples[frame * 2] = value;
            block.samples[frame * 2 + 1] = value;
        }
        let mut peak = 0.0f32;
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            let _ = source.try_send(block.clone());
            for block in recording.try_iter() {
                for value in &block.samples[..block.frames * 2] {
                    peak = peak.max(value.abs());
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.store(true, Ordering::Release);
        drop(source);
        let capture_result = capture.join().map_err(|_| "Capture test panicked")?;
        let render_result = playback.join().map_err(|_| "Playback test panicked")?;
        mute.restore()?;
        capture_result?;
        render_result?;
        assert!(
            peak > 0.07,
            "Muted process loopback lost the boosted signal: peak={peak}"
        );
        for (id, muted) in &original {
            assert_eq!(
                unsafe { output_volume(id)?.GetMute() }
                    .map_err(|e| e.to_string())?
                    .as_bool(),
                *muted
            );
        }
        // Simulate an exited owner's persisted lease, then exercise reopening recovery.
        let mut stale = OutputMute::new()?;
        stale.state.owner = u32::MAX;
        std::fs::write(
            mute_state_path(),
            serde_json::to_vec(&stale.state).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if let Err(error) = recover_output_mute() {
            return Err(error);
        }
        stale.active = false;
        for (id, muted) in &original {
            assert_eq!(
                unsafe { output_volume(id)?.GetMute() }
                    .map_err(|e| e.to_string())?
                    .as_bool(),
                *muted
            );
        }
        println!("Muted output capture peak={peak:.3}; normal-stop and stale-owner recovery restored every original mute state.");
        Ok(())
    }
    #[test]
    fn pcm_formats_roundtrip_and_sanitize() {
        for encoding in [
            Encoding::Float32,
            Encoding::Pcm16,
            Encoding::Pcm24,
            Encoding::Pcm32,
        ] {
            let bytes = match encoding {
                Encoding::Pcm16 => 2,
                Encoding::Pcm24 => 3,
                _ => 4,
            };
            let f = Format {
                rate: SAMPLE_RATE,
                channels: 2,
                bytes,
                encoding,
            };
            for value in [-1.0, -0.25, 0.0, 0.25, 0.999] {
                let mut out = [0u8; 4];
                f.encode(value, &mut out);
                assert!((f.decode(&out) - value).abs() <= 1.0 / 32768.0);
            }
            let mut out = [0u8; 4];
            f.encode(f32::NAN, &mut out);
            assert_eq!(f.decode(&out), 0.0);
        }
    }
    #[test]
    fn resampling_keeps_phase_across_packets() {
        let mut r = Resampler::new();
        let mut out = Vec::new();
        for i in 0..480 {
            assert!(r.push([i as f32, -(i as f32)]));
            while let Some(v) = r.pop(48_000.0 / 44_100.0) {
                out.push(v);
            }
        }
        assert!((out.len() as i32 - 440).abs() <= 1);
        for (i, sample) in out.iter().enumerate() {
            assert!((sample[0] - i as f32 * 48_000.0 / 44_100.0).abs() < 0.001);
            assert_eq!(sample[0], -sample[1]);
        }
    }
    #[test]
    fn ring_is_bounded_and_clears_phase() {
        let mut r = Resampler::new();
        for _ in 0..MAX_RING_FRAMES {
            assert!(r.push([1.0, 1.0]));
        }
        assert!(!r.push([1.0, 1.0]));
        assert!(r.pop(1.01).is_some());
        r.clear();
        assert_eq!(r.position, 0.0);
        assert!(r.pop(1.0).is_none());
    }
    #[test]
    fn rejects_unfiltered_nominal_downsampling() {
        let mut format = Format {
            rate: 96_000,
            channels: 2,
            bytes: 4,
            encoding: Encoding::Float32,
        };
        assert!(format.validate_capture_rate().is_err());
        assert!(format.validate_render_rate().is_ok());
        format.rate = 44_100;
        assert!(format.validate_capture_rate().is_ok());
        assert!(format.validate_render_rate().is_err());
        format.rate = SAMPLE_RATE;
        assert!(format.validate_capture_rate().is_ok());
        assert!(format.validate_render_rate().is_ok());
    }
    #[test]
    fn capture_backpressure_drops_without_blocking() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let stats = AudioStats::default();
        let mut writer = BlockWriter {
            block: PcmBlock::default(),
            sender: &tx,
            stats: &stats,
        };
        for _ in 0..BLOCK_FRAMES * 2 {
            writer.write([0.5, -0.5]).unwrap();
        }
        assert_eq!(stats.dropped_blocks.load(Ordering::Relaxed), 1);
        assert_eq!(rx.try_recv().unwrap().frames, BLOCK_FRAMES);
    }
    #[test]
    fn blob_matches_propvariant_x64_layout() {
        assert_eq!(size_of::<ActivationBlob>(), size_of::<PROPVARIANT>());
        assert_eq!(std::mem::offset_of!(ActivationBlob, size), 8);
        assert_eq!(std::mem::offset_of!(ActivationBlob, data), 16);
    }
}
