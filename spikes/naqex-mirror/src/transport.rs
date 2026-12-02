//! Direct PCM16 UDP audio between two configured endpoints. No handshake or encryption.
use crate::pcm::{PcmBlock, BLOCK_FRAMES, BLOCK_SAMPLES, CHANNELS, SAMPLE_RATE};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::{Foundation::HANDLE, Networking::WinSock::*};

const HEADER_LEN: usize = 32;
const PACKET_LEN: usize = HEADER_LEN + BLOCK_SAMPLES * 2;
const PREFIX: [u8; 8] = [b'N', b'Q', b'X', b'A', 2, CHANNELS as u8, 16, 0];
const WINDOW: usize = 64;
const BLOCK_TIME: Duration = Duration::from_millis(5);
const _: () = assert!(PACKET_LEN < 1200);

#[derive(Clone)]
pub struct NetworkConfig {
    pub bind: SocketAddr,
    pub peer: SocketAddr,
    pub jitter_ms: u32,
}
impl NetworkConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.bind.is_ipv4() != self.peer.is_ipv4()
            || self.bind.port() == 0
            || self.peer.port() == 0
            || self.bind == self.peer
            || self.bind.ip().is_multicast()
            || self.peer.ip().is_multicast()
            || self.peer.ip().is_unspecified()
        {
            return Err("Choose distinct IP:port endpoints using the same address family.".into());
        }
        if !(10..=200).contains(&self.jitter_ms) {
            return Err("Audio jitter buffer must be between 10 and 200 ms.".into());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct NetworkStats {
    pub sent: AtomicU64,
    pub received: AtomicU64,
    pub rejected: AtomicU64,
    pub dropped: AtomicU64,
    pub concealed: AtomicU64,
    pub rebuffered: AtomicU64,
    pub connected: AtomicBool,
    pub empty_frames: AtomicU64,
    pub max_arrival_gap_us: AtomicU64,
}
impl NetworkStats {
    pub fn summary(&self) -> String {
        let sent = self.sent.load(Ordering::Relaxed);
        let state = if self.connected.load(Ordering::Relaxed) {
            "Đang nhận"
        } else if sent > 0 {
            "Đang gửi"
        } else {
            "Chờ audio"
        };
        format!(
            "{state} | sent {sent} received {} dropped {} invalid {} concealed {} rebuffered {} empty_frames {} max_gap_us {}",
            self.received.load(Ordering::Relaxed),
            self.dropped.load(Ordering::Relaxed),
            self.rejected.load(Ordering::Relaxed),
            self.concealed.load(Ordering::Relaxed),
            self.rebuffered.load(Ordering::Relaxed),
            self.empty_frames.load(Ordering::Relaxed),
            self.max_arrival_gap_us.load(Ordering::Relaxed)
        )
    }
}

fn stream_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    // This identifies a restarted sender; it is deliberately not a secret or nonce.
    let mut previous = LAST.load(Ordering::Relaxed);
    loop {
        let next = time.max(previous.saturating_add(1));
        match LAST.compare_exchange_weak(previous, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(actual) => previous = actual,
        }
    }
}

fn encode_packet(stream: u64, sequence: u64, block: &PcmBlock) -> [u8; PACKET_LEN] {
    let mut packet = [0; PACKET_LEN];
    packet[..8].copy_from_slice(&PREFIX);
    packet[8..12].copy_from_slice(&SAMPLE_RATE.to_le_bytes());
    packet[12..14].copy_from_slice(&(BLOCK_FRAMES as u16).to_le_bytes());
    packet[16..24].copy_from_slice(&stream.to_le_bytes());
    packet[24..32].copy_from_slice(&sequence.to_le_bytes());
    for (bytes, &sample) in packet[HEADER_LEN..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(block.samples.iter())
    {
        let sample = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        bytes.copy_from_slice(&((sample * 32767.0).round() as i16).to_le_bytes());
    }
    packet
}

fn decode_packet(packet: &[u8]) -> Option<(u64, u64, PcmBlock)> {
    if packet.len() != PACKET_LEN
        || packet[..8] != PREFIX
        || packet[8..12] != SAMPLE_RATE.to_le_bytes()
        || packet[12..14] != (BLOCK_FRAMES as u16).to_le_bytes()
        || packet[14..16] != [0, 0]
    {
        return None;
    }
    let mut block = PcmBlock {
        frames: BLOCK_FRAMES,
        ..Default::default()
    };
    for (sample, bytes) in block
        .samples
        .iter_mut()
        .zip(packet[HEADER_LEN..].as_chunks::<2>().0.iter())
    {
        *sample = i16::from_le_bytes([bytes[0], bytes[1]]) as f32 / 32768.0;
    }
    Some((
        u64::from_le_bytes(packet[16..24].try_into().ok()?),
        u64::from_le_bytes(packet[24..32].try_into().ok()?),
        block,
    ))
}

struct Jitter {
    slots: [Option<(u64, PcmBlock)>; WINDOW],
    next: u64,
    due: Option<Instant>,
    delay: Duration,
    newest: Option<u64>,
    consecutive_outside: u8,
    rebuffered: bool,
    last: [f32; CHANNELS],
    missing: bool,
}
impl Jitter {
    fn new(delay_ms: u32) -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            next: 0,
            due: None,
            delay: Duration::from_millis(delay_ms as u64),
            newest: None,
            consecutive_outside: 0,
            rebuffered: false,
            last: [0.0; CHANNELS],
            missing: false,
        }
    }
    fn push(&mut self, sequence: u64, block: PcmBlock, now: Instant) -> bool {
        let advancing = self.newest.is_none_or(|newest| sequence > newest);
        if advancing {
            self.newest = Some(sequence);
        }
        let outside =
            self.due.is_some() && (sequence < self.next || sequence - self.next >= WINDOW as u64);
        self.rebuffered = false;
        if outside && advancing {
            self.consecutive_outside += 1;
            if self.consecutive_outside >= 3 {
                self.slots.fill(None);
                self.due = None;
                self.consecutive_outside = 0;
                self.rebuffered = true;
                self.last = [0.0; CHANNELS];
                self.missing = false;
            }
        } else if advancing {
            self.consecutive_outside = 0;
        }
        if self.due.is_none() {
            self.next = sequence;
            self.due = Some(now + self.delay);
        }
        if sequence < self.next || sequence - self.next >= WINDOW as u64 {
            return false;
        }
        let slot = &mut self.slots[sequence as usize % WINDOW];
        if slot.is_some() {
            return false;
        }
        *slot = Some((sequence, block));
        true
    }
    fn discard_stale(&mut self, now: Instant) -> u64 {
        let Some(due) = self.due else {
            return 0;
        };
        // Let ordinary scheduler jitter drain queued audio; only drop a genuine stall.
        if now.saturating_duration_since(due) <= self.delay.max(Duration::from_millis(20)) {
            return 0;
        }
        let skipped =
            (now.saturating_duration_since(due).as_nanos() / BLOCK_TIME.as_nanos()) as u64;
        if skipped > 0 {
            self.last = [0.0; CHANNELS];
            self.missing = false;
            self.next = self.next.saturating_add(skipped);
            self.due = Some(due + BLOCK_TIME.mul_f64(skipped as f64));
            for slot in &mut self.slots {
                if slot.as_ref().is_some_and(|(seq, _)| *seq < self.next) {
                    *slot = None;
                }
            }
        }
        skipped
    }
    fn pop(&mut self, now: Instant) -> Option<(PcmBlock, bool)> {
        if now < self.due? {
            return None;
        }
        let block = self.slots[self.next as usize % WINDOW]
            .take()
            .filter(|(seq, _)| *seq == self.next)
            .map(|(_, block)| block);
        self.next = self.next.saturating_add(1);
        self.due = self.due.map(|due| due + BLOCK_TIME);
        let missing = block.is_none();
        let mut block = block.unwrap_or(PcmBlock {
            frames: BLOCK_FRAMES,
            ..Default::default()
        });
        // A 1ms boundary fade softens clicks without replaying stale sound or adding latency.
        const FADE: usize = SAMPLE_RATE as usize / 1000;
        if missing || self.missing {
            for frame in 0..FADE {
                let mix = frame as f32 / (FADE - 1) as f32;
                for channel in 0..CHANNELS {
                    let value = &mut block.samples[frame * CHANNELS + channel];
                    *value = if missing {
                        self.last[channel] * (1.0 - mix)
                    } else {
                        *value * mix
                    };
                }
            }
        }
        self.last
            .copy_from_slice(&block.samples[(BLOCK_FRAMES - 1) * CHANNELS..]);
        self.missing = missing;
        Some((block, missing))
    }
}

fn socket(config: &NetworkConfig) -> Result<UdpSocket, String> {
    config.validate()?;
    let socket = UdpSocket::bind(config.bind).map_err(|e| format!("Audio UDP bind failed: {e}"))?;
    socket
        .connect(config.peer)
        .map_err(|e| format!("Audio UDP peer selection failed: {e}"))?;
    socket
        .set_read_timeout(Some(BLOCK_TIME))
        .map_err(|e| format!("Audio UDP timeout setup failed: {e}"))?;
    socket
        .set_write_timeout(Some(BLOCK_TIME))
        .map_err(|e| format!("Audio UDP timeout setup failed: {e}"))?;
    Ok(socket)
}
fn transient(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::WouldBlock
            | ErrorKind::TimedOut
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionRefused
            | ErrorKind::Interrupted
    )
}
struct ConnectionFlag<'a>(&'a AtomicBool);
impl Drop for ConnectionFlag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

fn elapsed_slots(due: Instant, now: Instant) -> u64 {
    (now.saturating_duration_since(due).as_nanos() / BLOCK_TIME.as_nanos()) as u64
}

// Advance PCM along with the send clock after a scheduler stall. Otherwise a
// bounded channel can still replay hundreds of milliseconds of stale sound.
fn skip_source_frames(
    mut frames: u64,
    partial: &mut PcmBlock,
    carry: &mut Option<PcmBlock>,
    rx: &Receiver<PcmBlock>,
) {
    for _ in 0..64 {
        let take = frames.min(partial.frames as u64) as usize;
        partial
            .samples
            .copy_within(take * CHANNELS..partial.frames * CHANNELS, 0);
        partial.frames -= take;
        frames -= take as u64;
        if frames == 0 {
            return;
        }
        let Some(block) = carry.take().or_else(|| rx.try_recv().ok()) else {
            return;
        };
        if block.frames <= BLOCK_FRAMES {
            *partial = block;
        }
    }
}

fn append_source_block(partial: &mut PcmBlock, block: PcmBlock, carry: &mut Option<PcmBlock>) {
    let take = (BLOCK_FRAMES - partial.frames).min(block.frames);
    partial.samples[partial.frames * CHANNELS..(partial.frames + take) * CHANNELS]
        .copy_from_slice(&block.samples[..take * CHANNELS]);
    partial.frames += take;
    if take < block.frames {
        let mut rest = PcmBlock {
            frames: block.frames - take,
            ..Default::default()
        };
        rest.samples[..rest.frames * CHANNELS]
            .copy_from_slice(&block.samples[take * CHANNELS..block.frames * CHANNELS]);
        *carry = Some(rest);
    }
}

pub fn send_audio(
    config: NetworkConfig,
    rx: Receiver<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<NetworkStats>,
) -> Result<(), String> {
    let socket = socket(&config)?;
    let _priority = crate::audio::Mmcss::new()?;
    let stream = stream_id();
    let mut sequence = 0u64;
    let mut partial = PcmBlock::default();
    let mut carry: Option<PcmBlock> = None;
    let mut due = Instant::now() + BLOCK_TIME;
    let timer = crate::timing::AudioTimer::new()?;
    while !stop.load(Ordering::Acquire) {
        // The channel's timeout is not a high-resolution audio clock. Consume
        // available PCM at the deadline instead of waking once for input and
        // again for sending, or letting a timed channel wait miss that deadline.
        timer.wait(due, None)?;
        if stop.load(Ordering::Acquire) {
            break;
        }
        let now = Instant::now();
        if now >= due {
            let skipped = elapsed_slots(due, now);
            sequence = sequence
                .checked_add(skipped)
                .ok_or("Audio send clock overflow.")?;
            stats.dropped.fetch_add(skipped, Ordering::Relaxed);
            if skipped > 0 {
                skip_source_frames(
                    skipped.saturating_mul(BLOCK_FRAMES as u64),
                    &mut partial,
                    &mut carry,
                    &rx,
                );
            }
            for _ in 0..64 {
                if partial.frames == BLOCK_FRAMES {
                    break;
                }
                let block = if let Some(block) = carry.take() {
                    block
                } else {
                    match rx.try_recv() {
                        Ok(block) => block,
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => return Ok(()),
                    }
                };
                if block.frames == 0 || block.frames > BLOCK_FRAMES {
                    stats.rejected.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                append_source_block(&mut partial, block, &mut carry);
            }
            stats
                .empty_frames
                .fetch_add((BLOCK_FRAMES - partial.frames) as u64, Ordering::Relaxed);
            partial.samples[partial.frames * CHANNELS..].fill(0.0);
            match socket.send(&encode_packet(stream, sequence, &partial)) {
                Ok(PACKET_LEN) => {
                    stats.sent.fetch_add(1, Ordering::Relaxed);
                }
                Ok(_) => return Err("Audio UDP datagram was truncated on send.".into()),
                Err(e) if transient(&e) => {
                    stats.dropped.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => return Err(format!("Audio UDP send failed: {e}")),
            }
            sequence = sequence
                .checked_add(1)
                .ok_or("Audio send clock overflow.")?;
            partial.frames = 0;
            due += BLOCK_TIME.mul_f64((skipped + 1) as f64);
        }
    }
    Ok(())
}

pub fn receive_audio(
    config: NetworkConfig,
    tx: SyncSender<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<NetworkStats>,
) -> Result<(), String> {
    let _connection = ConnectionFlag(&stats.connected);
    let socket = socket(&config)?;
    let _priority = crate::audio::Mmcss::new()?;
    let timer = crate::timing::AudioTimer::new()?;
    struct ReadEvent(WSAEVENT, SOCKET);
    impl Drop for ReadEvent {
        fn drop(&mut self) {
            unsafe {
                let _ = WSAEventSelect(self.1, WSAEVENT(0), 0);
                let _ = WSACloseEvent(self.0);
            }
        }
    }
    let raw = SOCKET(socket.as_raw_socket() as usize);
    let event = ReadEvent(unsafe { WSACreateEvent() }.map_err(|e| e.to_string())?, raw);
    if unsafe { WSAEventSelect(raw, event.0, FD_READ as i32) } != 0 {
        return Err(format!(
            "Không theo dõi được gói audio: {}",
            unsafe { WSAGetLastError() }.0
        ));
    }
    let mut jitter = Jitter::new(config.jitter_ms);
    let mut packet = [0; PACKET_LEN + 1];
    let mut current_stream = None;
    let mut retired = [None; 8];
    let mut retired_index = 0;
    let mut last_packet = Instant::now();
    while !stop.load(Ordering::Acquire) {
        let mut events = WSANETWORKEVENTS::default();
        if unsafe { WSAEnumNetworkEvents(raw, event.0, &mut events) } != 0 {
            return Err("Không đọc được sự kiện audio UDP.".into());
        }
        // Nonblocking drain before playout retains frames delivered together by Wi-Fi/the scheduler.
        for _ in 0..WINDOW {
            match socket.recv(&mut packet) {
                Ok(n) => match decode_packet(&packet[..n]) {
                    Some((stream, sequence, block)) => {
                        if retired.contains(&Some(stream)) {
                            stats.dropped.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        if current_stream != Some(stream) {
                            retired[retired_index] = current_stream;
                            retired_index = (retired_index + 1) % retired.len();
                            current_stream = Some(stream);
                            jitter = Jitter::new(config.jitter_ms);
                        } else {
                            stats.max_arrival_gap_us.fetch_max(
                                last_packet.elapsed().as_micros().min(u64::MAX as u128) as u64,
                                Ordering::Relaxed,
                            );
                        }
                        last_packet = Instant::now();
                        stats.connected.store(true, Ordering::Relaxed);
                        if jitter.push(sequence, block, last_packet) {
                            stats.received.fetch_add(1, Ordering::Relaxed);
                        } else {
                            stats.dropped.fetch_add(1, Ordering::Relaxed);
                        }
                        if jitter.rebuffered {
                            stats.rebuffered.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    None => {
                        stats.rejected.fetch_add(1, Ordering::Relaxed);
                    }
                },
                Err(e) if transient(&e) => break,
                Err(e) if e.raw_os_error() == Some(10040) => {
                    stats.rejected.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => return Err(format!("Audio UDP receive failed: {e}")),
            }
        }
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let now = Instant::now();
        if now.duration_since(last_packet) > Duration::from_secs(2) {
            jitter = Jitter::new(config.jitter_ms);
            stats.connected.store(false, Ordering::Relaxed);
            last_packet = now;
        }
        stats
            .dropped
            .fetch_add(jitter.discard_stale(now), Ordering::Relaxed);
        for _ in 0..WINDOW {
            if let Some((block, missing)) = jitter.pop(now) {
                if missing {
                    stats.concealed.fetch_add(1, Ordering::Relaxed);
                }
                match tx.try_send(block) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => {
                        stats.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(TrySendError::Disconnected(_)) => return Ok(()),
                }
            } else {
                break;
            }
        }
        timer.wait(
            jitter.due.unwrap_or(now + BLOCK_TIME).min(now + BLOCK_TIME),
            Some(HANDLE(event.0 .0 as *mut _)),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;
    fn example() -> PcmBlock {
        PcmBlock {
            samples: [0.25; BLOCK_SAMPLES],
            frames: BLOCK_FRAMES,
        }
    }
    #[test]
    fn hardening_sender_stall_skips_pcm_including_split_blocks() {
        let (tx, rx) = sync_channel(4);
        let mut partial = example();
        let mut second = example();
        second.samples.fill(0.5);
        let mut carry = Some(second);
        let mut newest = example();
        newest.samples.fill(0.75);
        tx.send(newest).unwrap();
        skip_source_frames((BLOCK_FRAMES + 120) as u64, &mut partial, &mut carry, &rx);
        assert_eq!(partial.frames, 120);
        assert_eq!(partial.samples[0], 0.5);
        let block = rx.try_recv().unwrap();
        append_source_block(&mut partial, block, &mut carry);
        assert_eq!(partial.frames, BLOCK_FRAMES);
        assert_eq!(partial.samples[238], 0.5);
        assert_eq!(partial.samples[240], 0.75);
        assert_eq!(carry.as_ref().unwrap().frames, 120);
        skip_source_frames(u64::MAX, &mut partial, &mut carry, &rx);
        assert_eq!(partial.frames, 0);
        assert!(carry.is_none());
    }
    #[test]
    fn loss_fades_to_silence_and_recovers_without_stale_replay() {
        let now = Instant::now();
        let mut jitter = Jitter::new(10);
        jitter.push(0, example(), now);
        jitter.push(3, example(), now);
        assert_eq!(
            jitter
                .pop(now + Duration::from_millis(10))
                .unwrap()
                .0
                .samples[0],
            0.25
        );
        let (lost, missing) = jitter.pop(now + Duration::from_millis(15)).unwrap();
        assert!(missing);
        assert_eq!(lost.samples[0], 0.25);
        assert!(lost.samples[..96]
            .as_chunks::<2>()
            .0
            .windows(2)
            .all(|w| w[1][0] <= w[0][0]));
        assert!(lost.samples[94..].iter().all(|v| *v == 0.0));
        let (silent, _) = jitter.pop(now + Duration::from_millis(20)).unwrap();
        assert!(silent.samples.iter().all(|v| *v == 0.0));
        let (recovered, missing) = jitter.pop(now + Duration::from_millis(25)).unwrap();
        assert!(!missing);
        assert_eq!(recovered.samples[0], 0.0);
        assert!(recovered.samples[94..].iter().all(|v| *v == 0.25));
        jitter.discard_stale(now + Duration::from_secs(1));
        let (silent, _) = jitter.pop(now + Duration::from_secs(1)).unwrap();
        assert!(silent.samples.iter().all(|v| *v == 0.0));
    }
    fn config(bind: SocketAddr, peer: SocketAddr) -> NetworkConfig {
        NetworkConfig {
            bind,
            peer,
            jitter_ms: 10,
        }
    }
    #[test]
    fn pcm_packet_roundtrip_and_invalid_headers() {
        let mut block = example();
        block.samples[0] = f32::NAN;
        block.samples[1] = 2.0;
        let packet = encode_packet(1, 42, &block);
        assert_eq!(packet.len(), 992);
        let (stream, sequence, decoded) = decode_packet(&packet).unwrap();
        assert_eq!((stream, sequence), (1, 42));
        assert_eq!(decoded.samples[0], 0.0);
        assert!(decoded.samples[1] < 1.0 && decoded.samples[1] > 0.99);
        assert!((decoded.samples[2] - 0.25).abs() < 0.0001);
        for index in [0, 4, 5, 6, 7, 8, 12, 14] {
            let mut bad = packet;
            bad[index] ^= 1;
            assert!(decode_packet(&bad).is_none());
        }
        assert!(decode_packet(&packet[..PACKET_LEN - 1]).is_none());
        assert!(decode_packet(&[0; PACKET_LEN + 1]).is_none());
    }
    #[test]
    fn jitter_reorders_ignores_duplicates_and_conceals_gaps() {
        let now = Instant::now();
        let mut jitter = Jitter::new(10);
        assert!(jitter.push(10, example(), now));
        assert!(jitter.push(12, example(), now));
        assert!(!jitter.push(12, example(), now));
        assert!(jitter.pop(now).is_none());
        assert!(!jitter.pop(now + Duration::from_millis(10)).unwrap().1);
        assert!(jitter.pop(now + Duration::from_millis(15)).unwrap().1);
        assert!(!jitter.pop(now + Duration::from_millis(20)).unwrap().1);
    }
    #[test]
    fn sender_stall_and_clock_skew_recover_without_queue_growth() {
        let now = Instant::now();
        assert_eq!(elapsed_slots(now, now + Duration::from_millis(100)), 20);
        for ppm in [-5000.0, 5000.0] {
            let mut jitter = Jitter::new(10);
            let mut recovered = 0;
            for sequence in 0..20000 {
                let at = now + Duration::from_secs_f64(sequence as f64 * 0.005 * (1.0 + ppm / 1e6));
                jitter.discard_stale(at);
                let _ = jitter.pop(at);
                if jitter.push(sequence, example(), at) && sequence > 19000 {
                    recovered += 1;
                }
            }
            assert!(
                recovered > 900,
                "clock skew must not cause permanent silence"
            );
        }
    }
    #[test]
    fn stalled_receiver_discards_stale_sound() {
        let now = Instant::now();
        let mut jitter = Jitter::new(10);
        jitter.push(0, example(), now);
        assert_eq!(jitter.discard_stale(now + Duration::from_secs(10)), 1998);
        assert!(jitter.pop(now + Duration::from_secs(10)).unwrap().1);
    }
    #[test]
    fn short_scheduler_delay_preserves_queued_frames() {
        let now = Instant::now();
        let mut jitter = Jitter::new(30);
        for sequence in 0..8 {
            assert!(jitter.push(sequence, example(), now));
        }
        let wake = now + Duration::from_millis(42);
        assert_eq!(jitter.discard_stale(wake), 0);
        for _ in 0..3 {
            assert!(!jitter.pop(wake).unwrap().1);
        }
        assert!(jitter.pop(wake).is_none());
    }
    #[test]
    fn network_requires_valid_endpoints_not_keys() {
        let mut value = config(
            "127.0.0.1:48080".parse().unwrap(),
            "127.0.0.1:48081".parse().unwrap(),
        );
        assert!(value.validate().is_ok());
        value.peer = value.bind;
        assert!(value.validate().is_err());
        value.peer = "127.0.0.1:0".parse().unwrap();
        assert!(value.validate().is_err());
    }
    #[test]
    fn stream_restart_ids_are_distinct() {
        assert_ne!(stream_id(), stream_id());
    }
    #[test]
    fn sender_transmits_directly_without_receiver_handshake() {
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        let reserved = UdpSocket::bind("127.0.0.1:0").unwrap();
        let a = reserved.local_addr().unwrap();
        let b = peer.local_addr().unwrap();
        drop(reserved);
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let (tx, rx) = sync_channel(4);
        tx.send(example()).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker =
            std::thread::spawn(move || send_audio(config(a, b), rx, worker_stop, Arc::default()));
        let mut bytes = [0; PACKET_LEN + 1];
        let received = peer.recv_from(&mut bytes);
        stop.store(true, Ordering::Release);
        worker.join().unwrap().unwrap();
        let (n, from) = received.unwrap();
        assert_eq!(from, a);
        assert!(decode_packet(&bytes[..n]).is_some());
        assert_eq!(&bytes[HEADER_LEN..HEADER_LEN + 2], &8192i16.to_le_bytes());
    }
    #[test]
    fn receiver_switches_sender_stream_and_discards_delayed_previous_audio() {
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        let reserved = UdpSocket::bind("127.0.0.1:0").unwrap();
        let a = peer.local_addr().unwrap();
        let b = reserved.local_addr().unwrap();
        drop(reserved);
        peer.connect(b).unwrap();
        let (tx, rx) = sync_channel(24);
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(NetworkStats::default());
        let worker_stats = stats.clone();
        let worker_stop = stop.clone();
        let worker =
            std::thread::spawn(move || receive_audio(config(b, a), tx, worker_stop, worker_stats));
        // Wait for bind without relying on a fixed sleep or a protocol handshake.
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut old_heard = false;
        while Instant::now() < deadline {
            let _ = peer.send(&encode_packet(11, 0, &example()));
            if let Ok(block) = rx.recv_timeout(Duration::from_millis(20)) {
                if block.samples[0] > 0.2 {
                    old_heard = true;
                    break;
                }
            }
        }
        let fresh = PcmBlock {
            samples: [0.5; BLOCK_SAMPLES],
            frames: BLOCK_FRAMES,
        };
        for sequence in 0..4 {
            let _ = peer.send(&encode_packet(22, sequence, &fresh));
        }
        let _ = peer.send(&encode_packet(11, 1, &example()));
        let mut fresh_heard = false;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Ok(block) = rx.recv_timeout(Duration::from_millis(20)) {
                if block.samples[0] > 0.4 {
                    fresh_heard = true;
                    break;
                }
            }
        }
        stop.store(true, Ordering::Release);
        worker.join().unwrap().unwrap();
        assert!(old_heard && fresh_heard);
        assert!(stats.dropped.load(Ordering::Relaxed) > 0);
    }
    #[test]
    fn localhost_direct_audio_and_bounded_shutdown() {
        let socket_a = UdpSocket::bind("127.0.0.1:0").unwrap();
        let socket_b = UdpSocket::bind("127.0.0.1:0").unwrap();
        let a = socket_a.local_addr().unwrap();
        let b = socket_b.local_addr().unwrap();
        drop(socket_a);
        drop(socket_b);
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(NetworkStats::default());
        let (input_tx, input_rx) = sync_channel(24);
        let (output_tx, output_rx) = sync_channel(24);
        let (s, t) = (stop.clone(), stats.clone());
        let receiver = std::thread::spawn(move || receive_audio(config(b, a), output_tx, s, t));
        let (s, t) = (stop.clone(), stats.clone());
        let sender = std::thread::spawn(move || send_audio(config(a, b), input_rx, s, t));
        for _ in 0..12 {
            input_tx.send(example()).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut heard = false;
        while Instant::now() < deadline {
            if let Ok(block) = output_rx.recv_timeout(Duration::from_millis(30)) {
                if block.samples[0] > 0.2 {
                    heard = true;
                    break;
                }
            }
        }
        stop.store(true, Ordering::Release);
        let shutdown = Instant::now();
        sender.join().unwrap().unwrap();
        receiver.join().unwrap().unwrap();
        assert!(heard);
        assert!(shutdown.elapsed() < Duration::from_millis(500));
        assert!(
            stats.sent.load(Ordering::Relaxed) > 0 && stats.received.load(Ordering::Relaxed) > 0
        );
    }
}
