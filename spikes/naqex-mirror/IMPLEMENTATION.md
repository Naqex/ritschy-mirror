# Native implementation contract

Owner authorized implementation on 2026-11-30. Follow root AGENTS.md; preserve
the upstream program, MIT license and attribution. This directory is the isolated
native prototype until Phase 0-2 verification is complete, not a claim of release.

Version0.3.0 desktop UI uses four pages and explicit display/window/fullscreen
source selection. Fullscreen filters monitor-covering windows; WGC remains the
capture backend. `startup.rs` owns the optional current-user HKCU Run value;
`ui.rs` owns tray lifecycle, DPI layout and close behavior. Startup/preferences
do not auto-start video/audio. Release GUI uses the Windows subsystem and an
embedded Common Controls activation manifest written to the per-user cache.
Video/audio transport contracts below remain unchanged.

## Integration ownership

Root coordinator owns Cargo.toml, main.rs, pcm.rs, config.rs, video.rs, ui.rs,
supervisor.rs, packaging and docs. Audio implementer owns only src/audio.rs and
its internal tests. Transport implementer owns only src/transport.rs and its
internal tests. Neither worker stages/commits or edits the other's files.

Use windows crate 0.58.0, existing GNU Rust toolchain. Inspect the cached bindings
for the exact version. No new native/runtime service, driver, firewall or global
configuration changes. No Computer Use. No networking at startup without an
explicit valid network configuration. All runtime local config/log files
stay ignored and must never appear in commits. No user paths/IDs in reports.

Owner subsequently requested mouse/keyboard sharing. `input_share.rs` only
locates and opens the Microsoft PowerToys runner; hooks, peer connection and
pairing are owned by Mouse Without Borders, outside the audio transport.
`Setup-InputSharing.ps1 -Install` is the explicit per-user provider installer;
its signed vendor setup may add its own local-subnet firewall exception. It
seeds only new profiles and does not install the optional SYSTEM service.

## Shared audio block

`crate::pcm::{PcmBlock, SAMPLE_RATE, CHANNELS, BLOCK_FRAMES, BLOCK_SAMPLES}`.
Internal stereo interleaved f32 at 48000 Hz; max 240 frames (5 ms) per block.
PcmBlock is fixed-size to permit bounded sync_channel transport without allocating
each audio packet. frames is the valid frame count. Use try_send on producer
real-time paths, bounded receive waits, Arc<AtomicBool> cancellation. No unsafe
Send/Sync for COM objects: create and destroy each COM/audio client on its worker.

## audio.rs public contract

`AudioDevice { pub id: String, pub name: String, pub is_default: bool }`, Clone.
`CaptureMode::{ExcludeSelf, IncludeProcess(u32), EndpointLoopback(String)}`, Clone.
`AudioStats`: Default + thread-safe atomic counters, expose a snapshot if useful.
`list_devices() -> Result<Vec<AudioDevice>, String>` (active rendering endpoints).
`capture(mode: CaptureMode, tx: SyncSender<PcmBlock>, stop: Arc<AtomicBool>,
stats: Arc<AudioStats>) -> Result<(), String>` blocking worker function.
`render(device_id: String, rx: Receiver<PcmBlock>, stop: Arc<AtomicBool>,
stats: Arc<AudioStats>, gain: Arc<AtomicU32>) -> Result<(), String>`.
gain stores f32::to_bits(), default 1.0. Device IDs stay internal/local config.

Implement real WASAPI event-driven shared mode. ExcludeSelf is process loopback
excluding current process tree so received LAN audio and the HDMI copy are never
captured again. IncludeProcess is for laptop Discord/app selection. Endpoint
loopback is diagnostic/one-way only and must not silently replace process capture
if process activation fails. Float/PCM formats and sample-rate conversion must
be explicit; reject unsupported formats. Bounded resampling buffer, smooth clock
drift correction, silence on underrun, cancellation within bounded event waits,
MMCSS registration/revert. Return actual actionable errors, not silent fallbacks.

## transport.rs public contract

`NetworkConfig { pub bind: SocketAddr, pub peer: SocketAddr,
pub jitter_ms: u32 }`, Clone.
`NetworkStats`: Default + thread-safe counters.
`send_audio(config: NetworkConfig, rx: Receiver<PcmBlock>, stop: Arc<AtomicBool>,
stats: Arc<NetworkStats>) -> Result<(), String>` blocking worker.
`receive_audio(config: NetworkConfig, tx: SyncSender<PcmBlock>, stop: Arc<AtomicBool>,
stats: Arc<NetworkStats>) -> Result<(), String>` blocking worker.

Owner explicitly changed the scope: use direct plain UDP PCM16 48k stereo,
without encryption, authentication, pairing keys or handshake. Retain a versioned
fixed-size header, sequence/stream IDs for order and sender restarts, bounded
jitter/clock rebuffer, socket waits and backpressure. No dynamic allocation in
the packet codec. Tests cover format, ordering/gaps/stalls/restarts, direct send
without a receiver handshake, and localhost audio/shutdown. No OS firewall,
SSH, global security settings or service changes are implied by this scope.

## Runtime acceptance

The main PC captures display/window and outputs SDR to the existing display-4
card -> VGA adapter -> Dell passthrough. All four GPU outputs are occupied.
Laptop handles OBS/Discord. Separate laptop audio returns to main USB playback;
main ExcludeSelf capture prevents return audio entering the HDMI feed. No mic
forwarding or voice denoising. No claims about game FPS, HDR color, real HDMI
delivery or LAN latency without actual hardware evidence. Tests and local
loopback do not replace receiving-PC acceptance. UI must expose errors/state.
