//! Bounded, encrypted one-way LAN audio. The receiver contributes a fresh challenge
//! on each start, so a recording of an old session cannot start playback again.

use crate::pcm::{PcmBlock, BLOCK_FRAMES, BLOCK_SAMPLES, CHANNELS, SAMPLE_RATE};
use std::io::ErrorKind;
use std::mem::size_of;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Security::Cryptography::*;

const MAGIC: &[u8; 4] = b"NQXA";
const VERSION: u8 = 1;
const CHALLENGE_KIND: u8 = 1;
const AUDIO_KIND: u8 = 2;
const CHALLENGE_LEN: usize = 72;
const HEADER_LEN: usize = 88;
const TAG_LEN: usize = 16;
const PCM_BYTES: usize = BLOCK_SAMPLES * 2;
const PACKET_LEN: usize = HEADER_LEN + PCM_BYTES + TAG_LEN;
const WINDOW: usize = 64;
const BLOCK_TIME: Duration = Duration::from_millis(5);
const MAX_SESSIONS: usize = 32;
const _: () = assert!(PACKET_LEN < 1200);

#[derive(Clone)]
pub struct NetworkConfig {
    pub bind: SocketAddr,
    pub peer: SocketAddr,
    pub key: [u8; 32],
    pub jitter_ms: u32,
}

impl NetworkConfig {
    pub fn validate(&self) -> Result<(), String> {
        fn local(ip: IpAddr) -> bool {
            match ip {
                IpAddr::V4(v) => {
                    v.is_loopback()
                        || v.is_private()
                        || v.is_link_local()
                        || (v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1]))
                }
                IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00,
            }
        }
        if !local(self.bind.ip()) || !local(self.peer.ip()) {
            return Err(
                "Audio transport requires explicit local/private bind and peer addresses.".into(),
            );
        }
        if self.bind.is_ipv4() != self.peer.is_ipv4()
            || self.bind.port() == 0
            || self.peer.port() == 0
            || self.bind == self.peer
        {
            return Err("Audio transport addresses must use matching families and distinct, nonzero ports/endpoints.".into());
        }
        if !(10..=200).contains(&self.jitter_ms) {
            return Err("Audio jitter buffer must be between 10 and 200 ms.".into());
        }
        if self.key.iter().all(|&b| b == 0) {
            return Err("Audio transport needs a generated 32-byte pairing key.".into());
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
    pub sessions: AtomicU64,
    pub rebuffered: AtomicU64,
    pub connected: AtomicBool,
}

#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct NetworkSnapshot {
    pub sent: u64,
    pub received: u64,
    pub rejected: u64,
    pub dropped: u64,
    pub concealed: u64,
    pub sessions: u64,
    pub rebuffered: u64,
    pub connected: bool,
}

impl NetworkStats {
    pub fn snapshot(&self) -> NetworkSnapshot {
        NetworkSnapshot {
            sent: self.sent.load(Ordering::Relaxed),
            received: self.received.load(Ordering::Relaxed),
            rejected: self.rejected.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
            concealed: self.concealed.load(Ordering::Relaxed),
            sessions: self.sessions.load(Ordering::Relaxed),
            rebuffered: self.rebuffered.load(Ordering::Relaxed),
            connected: self.connected.load(Ordering::Relaxed),
        }
    }
    pub fn summary(&self) -> String {
        let state = self.snapshot();
        format!(
            "{} | sent {} received {} dropped {} rejected {} concealed {}",
            if state.connected {
                "Connected"
            } else {
                "Awaiting authenticated peer"
            },
            state.sent,
            state.received,
            state.dropped,
            state.rejected,
            state.concealed
        )
    }
}

fn crypto_status(
    status: windows::Win32::Foundation::NTSTATUS,
    operation: &str,
) -> Result<(), String> {
    status.ok().map_err(|_| {
        format!(
            "Windows cryptography {operation} failed (0x{:08X}).",
            status.0 as u32
        )
    })
}

pub fn generate_key() -> Result<[u8; 32], String> {
    let mut key = [0; 32];
    // SAFETY: CNG writes within the exact, live output slice; no provider handle is used.
    unsafe {
        crypto_status(
            BCryptGenRandom(None, &mut key, BCRYPT_USE_SYSTEM_PREFERRED_RNG),
            "random generation",
        )?;
    }
    Ok(key)
}

struct Algorithm(BCRYPT_ALG_HANDLE);
impl Algorithm {
    fn open(name: PCWSTR, flags: BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS) -> Result<Self, String> {
        let mut handle = BCRYPT_ALG_HANDLE::default();
        // SAFETY: provider name is a static Windows constant and the output is valid.
        unsafe {
            crypto_status(
                BCryptOpenAlgorithmProvider(&mut handle, name, None, flags),
                "provider open",
            )?;
        }
        Ok(Self(handle))
    }
}
impl Drop for Algorithm {
    fn drop(&mut self) {
        // SAFETY: this RAII object owns this provider, after dependent keys are destroyed.
        unsafe {
            let _ = BCryptCloseAlgorithmProvider(self.0, 0);
        }
    }
}

struct Authenticator(Algorithm);
impl Authenticator {
    fn new() -> Result<Self, String> {
        Ok(Self(Algorithm::open(
            BCRYPT_SHA256_ALGORITHM,
            BCRYPT_ALG_HANDLE_HMAC_FLAG,
        )?))
    }
    fn mac(&self, key: &[u8; 32], bytes: &[u8]) -> Result<[u8; 32], String> {
        let mut out = [0; 32];
        // SAFETY: HMAC provider and all slices are live and have bounded lengths.
        unsafe {
            crypto_status(BCryptHash(self.0 .0, Some(key), bytes, &mut out), "HMAC")?;
        }
        Ok(out)
    }
    fn session_key(
        &self,
        key: &[u8; 32],
        challenge: &[u8; 32],
        sender: &[u8; 32],
    ) -> Result<[u8; 32], String> {
        let mut input = [0; 96];
        input[..32].copy_from_slice(b"NaqexMirror audio AES-GCM key v1");
        input[32..64].copy_from_slice(challenge);
        input[64..].copy_from_slice(sender);
        self.mac(key, &input)
    }
}

struct Cipher {
    key: BCRYPT_KEY_HANDLE,
    _algorithm: Algorithm,
}
impl Cipher {
    fn new(key: &[u8; 32]) -> Result<Self, String> {
        let algorithm = Algorithm::open(
            BCRYPT_AES_ALGORITHM,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )?;
        let mode: Vec<u8> = "ChainingModeGCM\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let mut handle = BCRYPT_KEY_HANDLE::default();
        // SAFETY: CNG copies the input key; automatic key-object allocation is supported
        // on the Windows minimum targeted by this application.
        unsafe {
            crypto_status(
                BCryptSetProperty(
                    BCRYPT_HANDLE(algorithm.0 .0),
                    BCRYPT_CHAINING_MODE,
                    &mode,
                    0,
                ),
                "GCM mode",
            )?;
            crypto_status(
                BCryptGenerateSymmetricKey(algorithm.0, &mut handle, None, key, 0),
                "AES key",
            )?;
        }
        Ok(Self {
            key: handle,
            _algorithm: algorithm,
        })
    }
    fn crypt(
        &self,
        encrypt: bool,
        sequence: u64,
        header: &[u8],
        input: &[u8],
        output: &mut [u8],
        tag: &mut [u8; TAG_LEN],
    ) -> Result<(), String> {
        let mut nonce = [0; 12];
        nonce[4..].copy_from_slice(&sequence.to_be_bytes());
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: nonce.len() as u32,
            pbAuthData: header.as_ptr().cast_mut(),
            cbAuthData: header.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG_LEN as u32,
            ..Default::default()
        };
        let mut written = 0;
        // SAFETY: all pointers in info refer to slices alive for this synchronous call;
        // CNG treats auth data as input, and nonce is unique under the session-derived key.
        let status = unsafe {
            if encrypt {
                BCryptEncrypt(
                    self.key,
                    Some(input),
                    Some((&info as *const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast()),
                    None,
                    Some(output),
                    &mut written,
                    BCRYPT_FLAGS(0),
                )
            } else {
                BCryptDecrypt(
                    self.key,
                    Some(input),
                    Some((&info as *const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast()),
                    None,
                    Some(output),
                    &mut written,
                    BCRYPT_FLAGS(0),
                )
            }
        };
        crypto_status(
            status,
            if encrypt {
                "encryption"
            } else {
                "authentication/decryption"
            },
        )?;
        if written as usize != input.len() {
            return Err("AES-GCM output length mismatch.".into());
        }
        Ok(())
    }
}
impl Drop for Cipher {
    fn drop(&mut self) {
        // SAFETY: the key is owned here and the algorithm is still live.
        unsafe {
            let _ = BCryptDestroyKey(self.key);
        }
    }
}

fn same_tag(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b) {
        diff |= std::hint::black_box(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

fn prefix(kind: u8, out: &mut [u8]) {
    out[..4].copy_from_slice(MAGIC);
    out[4] = VERSION;
    out[5] = kind;
    out[6..8].fill(0);
}

fn valid_prefix(packet: &[u8], kind: u8) -> bool {
    packet.len() >= 8
        && &packet[..4] == MAGIC
        && packet[4] == VERSION
        && packet[5] == kind
        && packet[6..8] == [0, 0]
}

fn challenge_packet(
    auth: &Authenticator,
    key: &[u8; 32],
    challenge: &[u8; 32],
) -> Result<[u8; CHALLENGE_LEN], String> {
    let mut packet = [0; CHALLENGE_LEN];
    prefix(CHALLENGE_KIND, &mut packet);
    packet[8..40].copy_from_slice(challenge);
    let tag = auth.mac(key, &packet[..40])?;
    packet[40..].copy_from_slice(&tag);
    Ok(packet)
}

fn parse_challenge(
    auth: &Authenticator,
    key: &[u8; 32],
    packet: &[u8],
) -> Result<[u8; 32], String> {
    if packet.len() != CHALLENGE_LEN || !valid_prefix(packet, CHALLENGE_KIND) {
        return Err("Invalid audio handshake.".into());
    }
    let mac = auth.mac(key, &packet[..40])?;
    if !same_tag(&mac, &packet[40..]) {
        return Err("Audio handshake authentication failed.".into());
    }
    Ok(packet[8..40].try_into().unwrap())
}

struct Encoder {
    challenge: [u8; 32],
    sender: [u8; 32],
    cipher: Cipher,
    sequence: u64,
}
impl Encoder {
    fn new(auth: &Authenticator, key: &[u8; 32], challenge: [u8; 32]) -> Result<Self, String> {
        let sender = generate_key()?;
        let mut session_key = auth.session_key(key, &challenge, &sender)?;
        let cipher_result = Cipher::new(&session_key);
        // Volatile writes keep the copied session key from remaining in this stack slot.
        for byte in &mut session_key {
            unsafe {
                std::ptr::write_volatile(byte, 0);
            }
        }
        Ok(Self {
            challenge,
            sender,
            cipher: cipher_result?,
            sequence: 0,
        })
    }
    fn encode(&mut self, block: &PcmBlock) -> Result<[u8; PACKET_LEN], String> {
        if block.frames != BLOCK_FRAMES || self.sequence == u64::MAX {
            return Err(
                "Invalid audio packet size or exhausted sequence; restart the sender.".into(),
            );
        }
        let mut packet = [0; PACKET_LEN];
        prefix(AUDIO_KIND, &mut packet);
        packet[8..40].copy_from_slice(&self.challenge);
        packet[40..72].copy_from_slice(&self.sender);
        packet[72..80].copy_from_slice(&self.sequence.to_be_bytes());
        packet[80..82].copy_from_slice(&(BLOCK_FRAMES as u16).to_be_bytes());
        packet[82..84].copy_from_slice(&(SAMPLE_RATE as u16).to_be_bytes());
        packet[84] = CHANNELS as u8;
        packet[85] = 16;
        let mut pcm = [0; PCM_BYTES];
        for (chunk, &sample) in pcm
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(block.samples.iter())
        {
            let value = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            chunk.copy_from_slice(&((value * 32767.0).round() as i16).to_le_bytes());
        }
        let (header, body) = packet.split_at_mut(HEADER_LEN);
        let (encrypted, tag_output) = body.split_at_mut(PCM_BYTES);
        let mut tag = [0; TAG_LEN];
        self.cipher
            .crypt(true, self.sequence, header, &pcm, encrypted, &mut tag)?;
        tag_output.copy_from_slice(&tag);
        self.sequence += 1;
        Ok(packet)
    }
    fn skip_elapsed_slots(&mut self, due: Instant, now: Instant) -> Result<u64, String> {
        let skipped = now.saturating_duration_since(due).as_nanos() / BLOCK_TIME.as_nanos();
        let skipped = u64::try_from(skipped).map_err(|_| "Audio send clock overflow.")?;
        self.sequence = self
            .sequence
            .checked_add(skipped)
            .ok_or("Audio sequence exhausted; restart the sender.")?;
        Ok(skipped)
    }
}

#[derive(Default)]
struct ReplayWindow {
    highest: Option<u64>,
    seen: u128,
}
impl ReplayWindow {
    fn allows(&self, sequence: u64) -> bool {
        match self.highest {
            None => true,
            Some(high) if sequence > high => sequence - high <= WINDOW as u64,
            Some(high) => high - sequence < 128 && self.seen & (1u128 << (high - sequence)) == 0,
        }
    }
    fn commit(&mut self, sequence: u64) {
        if let Some(high) = self.highest {
            if sequence > high {
                self.seen = self.seen.checked_shl((sequence - high) as u32).unwrap_or(0) | 1;
                self.highest = Some(sequence);
            } else {
                self.seen |= 1u128 << (high - sequence);
            }
        } else {
            self.highest = Some(sequence);
            self.seen = 1;
        }
    }
}

struct DecodeSession {
    sender: [u8; 32],
    cipher: Cipher,
    replay: ReplayWindow,
}
struct Decoder {
    auth: Authenticator,
    key: [u8; 32],
    challenge: [u8; 32],
    session: Option<DecodeSession>,
    retired: Vec<[u8; 32]>,
    last_packet: Option<Instant>,
}
impl Decoder {
    fn new(key: [u8; 32]) -> Result<Self, String> {
        Ok(Self {
            auth: Authenticator::new()?,
            key,
            challenge: generate_key()?,
            session: None,
            retired: Vec::with_capacity(MAX_SESSIONS),
            last_packet: None,
        })
    }
    fn decode(&mut self, packet: &[u8], now: Instant) -> Result<(u64, PcmBlock, bool), String> {
        if packet.len() != PACKET_LEN
            || !valid_prefix(packet, AUDIO_KIND)
            || packet[8..40] != self.challenge
            || packet[80..82] != (BLOCK_FRAMES as u16).to_be_bytes()
            || packet[82..84] != (SAMPLE_RATE as u16).to_be_bytes()
            || packet[84..88] != [CHANNELS as u8, 16, 0, 0]
        {
            return Err("Invalid audio packet.".into());
        }
        let sequence = u64::from_be_bytes(packet[72..80].try_into().unwrap());
        let sender: [u8; 32] = packet[40..72].try_into().unwrap();
        let new_session = self.session.as_ref().is_none_or(|s| s.sender != sender);
        let mut candidate = None;
        if new_session {
            if self.retired.contains(&sender) || self.retired.len() >= MAX_SESSIONS {
                return Err("Retired audio session or session limit reached.".into());
            }
            if self
                .last_packet
                .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_secs(1))
            {
                return Err("Audio session is already active.".into());
            }
            let mut session_key = self.auth.session_key(&self.key, &self.challenge, &sender)?;
            let cipher_result = Cipher::new(&session_key);
            for byte in &mut session_key {
                unsafe {
                    std::ptr::write_volatile(byte, 0);
                }
            }
            candidate = Some(DecodeSession {
                sender,
                cipher: cipher_result?,
                replay: ReplayWindow::default(),
            });
        }
        let session = candidate.as_mut().or(self.session.as_mut()).unwrap();
        if !session.replay.allows(sequence) {
            return Err("Replayed or out-of-window audio packet.".into());
        }
        let mut plain = [0; PCM_BYTES];
        let mut tag: [u8; TAG_LEN] = packet[HEADER_LEN + PCM_BYTES..].try_into().unwrap();
        session.cipher.crypt(
            false,
            sequence,
            &packet[..HEADER_LEN],
            &packet[HEADER_LEN..HEADER_LEN + PCM_BYTES],
            &mut plain,
            &mut tag,
        )?;
        session.replay.commit(sequence);
        let mut block = PcmBlock {
            frames: BLOCK_FRAMES,
            ..Default::default()
        };
        for (sample, bytes) in block
            .samples
            .iter_mut()
            .zip(plain.as_chunks::<2>().0.iter())
        {
            *sample = i16::from_le_bytes(*bytes) as f32 / 32768.0;
        }
        if let Some(candidate) = candidate {
            if let Some(previous) = self.session.replace(candidate) {
                self.retired.push(previous.sender);
            }
        }
        self.last_packet = Some(now);
        Ok((sequence, block, new_session))
    }
}

struct Jitter {
    slots: [Option<(u64, PcmBlock)>; WINDOW],
    next: u64,
    due: Option<Instant>,
    delay: Duration,
    newest_authenticated: Option<u64>,
    consecutive_outside: u8,
    rebuffered: bool,
}
impl Jitter {
    fn new(delay_ms: u32) -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            next: 0,
            due: None,
            delay: Duration::from_millis(delay_ms as u64),
            newest_authenticated: None,
            consecutive_outside: 0,
            rebuffered: false,
        }
    }
    // Call only after packet authentication/replay acceptance. Reanchoring
    // playout does not clear the decoder replay window or change its session.
    fn push_authenticated(&mut self, sequence: u64, block: PcmBlock, now: Instant) -> bool {
        let is_newest = self
            .newest_authenticated
            .is_none_or(|newest| sequence > newest);
        if is_newest {
            self.newest_authenticated = Some(sequence);
        }
        let outside =
            self.due.is_some() && (sequence < self.next || sequence - self.next >= WINDOW as u64);
        self.rebuffered = false;
        if outside && is_newest {
            self.consecutive_outside += 1;
            if self.consecutive_outside >= 3 {
                self.slots.fill(None);
                self.due = None;
                self.consecutive_outside = 0;
                self.rebuffered = true;
            }
        } else if is_newest {
            self.consecutive_outside = 0;
        }
        self.push(sequence, block, now)
    }
    fn push(&mut self, sequence: u64, block: PcmBlock, now: Instant) -> bool {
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
    fn pop(&mut self, now: Instant) -> Option<(PcmBlock, bool)> {
        if now < self.due? {
            return None;
        }
        let slot = self.slots[self.next as usize % WINDOW].take();
        let block = slot
            .filter(|(seq, _)| *seq == self.next)
            .map(|(_, block)| block);
        self.next = self.next.saturating_add(1);
        self.due = self.due.map(|due| due + BLOCK_TIME);
        let missing = block.is_none();
        Some((
            block.unwrap_or(PcmBlock {
                frames: BLOCK_FRAMES,
                ..Default::default()
            }),
            missing,
        ))
    }
}

fn socket(config: &NetworkConfig) -> Result<UdpSocket, String> {
    config.validate()?;
    let socket = UdpSocket::bind(config.bind).map_err(|e| format!("Audio UDP bind failed: {e}"))?;
    socket
        .connect(config.peer)
        .map_err(|e| format!("Audio UDP peer selection failed: {e}"))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| format!("Audio UDP nonblocking setup failed: {e}"))?;
    Ok(socket)
}

fn send_packet(socket: &UdpSocket, packet: &[u8], stats: &NetworkStats) -> Result<bool, String> {
    match socket.send(packet) {
        Ok(n) if n == packet.len() => Ok(true),
        Ok(_) => Err("Audio UDP datagram was truncated on send.".into()),
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::WouldBlock | ErrorKind::ConnectionReset | ErrorKind::ConnectionRefused
            ) =>
        {
            stats.dropped.fetch_add(1, Ordering::Relaxed);
            Ok(false)
        }
        Err(e) => Err(format!("Audio UDP send failed: {e}")),
    }
}

struct ConnectionFlag<'a>(&'a AtomicBool);
impl Drop for ConnectionFlag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

pub fn send_audio(
    config: NetworkConfig,
    rx: Receiver<PcmBlock>,
    stop: Arc<AtomicBool>,
    stats: Arc<NetworkStats>,
) -> Result<(), String> {
    let _connection = ConnectionFlag(&stats.connected);
    let socket = socket(&config)?;
    let auth = Authenticator::new()?;
    let mut encoder: Option<Encoder> = None;
    let mut partial = PcmBlock::default();
    let mut packet = [0u8; PACKET_LEN + 1];
    let mut next_send = Instant::now() + BLOCK_TIME;
    let mut last_challenge = None;
    let mut carry: Option<PcmBlock> = None;
    while !stop.load(Ordering::Acquire) {
        // Limit handshake work each iteration so a datagram flood cannot starve cancellation.
        for _ in 0..8 {
            match socket.recv(&mut packet) {
                Ok(n) => match parse_challenge(&auth, &config.key, &packet[..n]) {
                    Ok(challenge) => {
                        last_challenge = Some(Instant::now());
                        stats.connected.store(true, Ordering::Relaxed);
                        if encoder.as_ref().is_none_or(|e| e.challenge != challenge) {
                            encoder = Some(Encoder::new(&auth, &config.key, challenge)?);
                            partial.frames = 0;
                            partial.samples.fill(0.0);
                            carry = None;
                            next_send = Instant::now() + BLOCK_TIME;
                            stats.sessions.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(_) => {
                        stats.rejected.fetch_add(1, Ordering::Relaxed);
                    }
                },
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionRefused
                    ) =>
                {
                    break
                }
                // WSAEMSGSIZE means an oversize peer datagram; never allocate to fit it.
                Err(e) if e.raw_os_error() == Some(10040) => {
                    stats.rejected.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => return Err(format!("Audio UDP handshake receive failed: {e}")),
            }
        }
        if last_challenge.is_some_and(|last: Instant| last.elapsed() > Duration::from_secs(2)) {
            stats.connected.store(false, Ordering::Relaxed);
            encoder = None;
            partial = PcmBlock::default();
            carry = None;
        }
        let now = Instant::now();
        if let Some(encoder) = encoder.as_mut() {
            if now >= next_send {
                // Sequence counts elapsed 5 ms audio slots, including scheduling
                // stalls. Otherwise receiver concealment would run ahead forever.
                let skipped = encoder.skip_elapsed_slots(next_send, now)?;
                stats.dropped.fetch_add(skipped, Ordering::Relaxed);
                // Silence is transmitted on the same cadence as active audio. This
                // keeps sequence timing valid when the OS loopback stops on idle.
                partial.samples[partial.frames * CHANNELS..].fill(0.0);
                partial.frames = BLOCK_FRAMES;
                if send_packet(&socket, &encoder.encode(&partial)?, &stats)? {
                    stats.sent.fetch_add(1, Ordering::Relaxed);
                }
                partial.frames = 0;
                next_send += BLOCK_TIME.mul_f64((skipped + 1) as f64);
            }
        }
        if partial.frames == BLOCK_FRAMES {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        if let Some(block) = carry.take() {
            partial.samples[partial.frames * CHANNELS..(partial.frames + block.frames) * CHANNELS]
                .copy_from_slice(&block.samples[..block.frames * CHANNELS]);
            partial.frames += block.frames;
            continue;
        }
        let wait = if encoder.is_some() {
            next_send
                .saturating_duration_since(Instant::now())
                .min(BLOCK_TIME)
        } else {
            BLOCK_TIME
        };
        match rx.recv_timeout(wait) {
            Ok(block) => {
                if block.frames == 0 || block.frames > BLOCK_FRAMES {
                    stats.rejected.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                if encoder.is_none() {
                    stats.dropped.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                let take = (BLOCK_FRAMES - partial.frames).min(block.frames);
                partial.samples[partial.frames * CHANNELS..(partial.frames + take) * CHANNELS]
                    .copy_from_slice(&block.samples[..take * CHANNELS]);
                partial.frames += take;
                if take < block.frames {
                    let remaining = block.frames - take;
                    let mut remainder = PcmBlock {
                        frames: remaining,
                        ..Default::default()
                    };
                    remainder.samples[..remaining * CHANNELS]
                        .copy_from_slice(&block.samples[take * CHANNELS..block.frames * CHANNELS]);
                    carry = Some(remainder);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                stats.connected.store(false, Ordering::Relaxed);
                return Ok(());
            }
        }
    }
    stats.connected.store(false, Ordering::Relaxed);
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
    let mut decoder = Decoder::new(config.key)?;
    let mut challenge = challenge_packet(&decoder.auth, &config.key, &decoder.challenge)?;
    let mut last_challenge = Instant::now() - Duration::from_secs(1);
    let mut jitter = Jitter::new(config.jitter_ms);
    let mut packet = [0; PACKET_LEN + 1];
    while !stop.load(Ordering::Acquire) {
        let now = Instant::now();
        if decoder
            .last_packet
            .is_some_and(|last| now.duration_since(last) > Duration::from_secs(2))
        {
            // Rotate the receiver challenge after a sustained outage, rather than
            // weakening the replay window to accept arbitrarily advanced packets.
            decoder = Decoder::new(config.key)?;
            challenge = challenge_packet(&decoder.auth, &config.key, &decoder.challenge)?;
            jitter = Jitter::new(config.jitter_ms);
            stats.connected.store(false, Ordering::Relaxed);
            last_challenge = now - Duration::from_secs(1);
        }
        if now.duration_since(last_challenge) >= Duration::from_millis(250) {
            send_packet(&socket, &challenge, &stats)?;
            last_challenge = now;
        }
        for _ in 0..32 {
            match socket.recv(&mut packet) {
                Ok(n) => match decoder.decode(&packet[..n], Instant::now()) {
                    Ok((sequence, block, new_session)) => {
                        stats.connected.store(true, Ordering::Relaxed);
                        if new_session {
                            jitter = Jitter::new(config.jitter_ms);
                            stats.sessions.fetch_add(1, Ordering::Relaxed);
                        }
                        // Long-term host-clock mismatch must not permanently strand
                        // authenticated audio outside playout. Three advancing, already
                        // authenticated packets permit a bounded rebuffer; replay state
                        // is retained and reordered/duplicate packets cannot trigger it.
                        if jitter.push_authenticated(sequence, block, Instant::now()) {
                            stats.received.fetch_add(1, Ordering::Relaxed);
                        } else {
                            stats.dropped.fetch_add(1, Ordering::Relaxed);
                        }
                        if jitter.rebuffered {
                            stats.rebuffered.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(_) => {
                        stats.rejected.fetch_add(1, Ordering::Relaxed);
                    }
                },
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock
                            | ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionRefused
                    ) =>
                {
                    break
                }
                Err(e) if e.raw_os_error() == Some(10040) => {
                    stats.rejected.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => return Err(format!("Audio UDP receive failed: {e}")),
            }
        }
        // A stalled worker discards stale playout slots instead of bursting old
        // sound into the renderer; its drift buffer handles ordinary clock mismatch.
        let now = Instant::now();
        if let Some(due) = jitter.due {
            let skipped = now.saturating_duration_since(due).as_millis() / 5;
            if skipped > 1 {
                for _ in 0..skipped.min(WINDOW as u128) {
                    let _ = jitter.pop(now);
                }
                if skipped > WINDOW as u128 {
                    jitter.next = jitter
                        .next
                        .saturating_add((skipped - WINDOW as u128) as u64);
                    jitter.due = Some(now);
                }
                stats.dropped.fetch_add(skipped as u64, Ordering::Relaxed);
            }
        }
        if let Some((block, missing)) = jitter.pop(now) {
            if missing {
                stats.concealed.fetch_add(1, Ordering::Relaxed);
            }
            match tx.try_send(block) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    stats.dropped.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {
                    stats.connected.store(false, Ordering::Relaxed);
                    return Ok(());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    stats.connected.store(false, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    fn example() -> PcmBlock {
        let mut block = PcmBlock {
            frames: BLOCK_FRAMES,
            ..Default::default()
        };
        for (i, sample) in block.samples.iter_mut().enumerate() {
            *sample = ((i % 67) as f32 - 33.0) / 64.0;
        }
        block
    }
    fn encoder_decoder() -> (Encoder, Decoder) {
        let key = generate_key().unwrap();
        let decoder = Decoder::new(key).unwrap();
        let encoder = Encoder::new(&decoder.auth, &key, decoder.challenge).unwrap();
        (encoder, decoder)
    }
    #[test]
    fn aes_gcm_roundtrip_authenticates_header_ciphertext_tag() {
        let (mut encoder, mut decoder) = encoder_decoder();
        let block = example();
        let packet = encoder.encode(&block).unwrap();
        for at in [72, HEADER_LEN + 10, PACKET_LEN - 1] {
            let mut altered = packet;
            altered[at] ^= 1;
            assert!(decoder.decode(&altered, Instant::now()).is_err());
        }
        let (seq, decoded, new_session) = decoder.decode(&packet, Instant::now()).unwrap();
        assert_eq!(seq, 0);
        assert!(new_session);
        for (a, b) in block.samples.iter().zip(decoded.samples.iter()) {
            assert!((a - b).abs() < 0.00006);
        }
        assert!(decoder.decode(&packet, Instant::now()).is_err());
    }
    #[test]
    fn previous_receiver_session_and_wrong_key_are_rejected() {
        let (mut encoder, mut decoder) = encoder_decoder();
        let packet = encoder.encode(&example()).unwrap();
        let mut restarted = Decoder::new(decoder.key).unwrap();
        assert!(restarted.decode(&packet, Instant::now()).is_err());
        let mut wrong =
            Encoder::new(&decoder.auth, &generate_key().unwrap(), decoder.challenge).unwrap();
        assert!(decoder
            .decode(&wrong.encode(&example()).unwrap(), Instant::now())
            .is_err());
        assert!(decoder.decode(&packet, Instant::now()).is_ok());
    }
    #[test]
    fn stale_sender_session_cannot_resume_after_restart() {
        let (mut old, mut decoder) = encoder_decoder();
        let start = Instant::now();
        decoder
            .decode(&old.encode(&example()).unwrap(), start)
            .unwrap();
        let old_unseen = old.encode(&example()).unwrap();
        let mut replacement = Encoder::new(&decoder.auth, &decoder.key, decoder.challenge).unwrap();
        let fresh = replacement.encode(&example()).unwrap();
        assert!(decoder
            .decode(&fresh, start + Duration::from_millis(50))
            .is_err());
        assert!(
            decoder
                .decode(&fresh, start + Duration::from_secs(2))
                .unwrap()
                .2
        );
        assert!(decoder
            .decode(&old_unseen, start + Duration::from_secs(4))
            .is_err());
    }
    #[test]
    fn handshake_mac_tampering_and_bounds_are_rejected() {
        let key = generate_key().unwrap();
        let challenge = generate_key().unwrap();
        let auth = Authenticator::new().unwrap();
        let mut packet = challenge_packet(&auth, &key, &challenge).unwrap();
        assert_eq!(parse_challenge(&auth, &key, &packet).unwrap(), challenge);
        packet[20] ^= 1;
        assert!(parse_challenge(&auth, &key, &packet).is_err());
        let (mut encoder, mut decoder) = encoder_decoder();
        let packet = encoder.encode(&example()).unwrap();
        for n in 0..PACKET_LEN {
            assert!(decoder.decode(&packet[..n], Instant::now()).is_err());
        }
        let mut block = example();
        block.frames = BLOCK_FRAMES + 1;
        assert!(encoder.encode(&block).is_err());
    }
    #[test]
    fn replay_reordering_and_far_future_window() {
        let mut replay = ReplayWindow::default();
        assert!(replay.allows(3));
        replay.commit(3);
        assert!(replay.allows(2));
        replay.commit(2);
        assert!(!replay.allows(2));
        assert!(!replay.allows(68));
        assert!(replay.allows(4));
        replay.commit(4);
        assert!(replay.allows(0));
        replay.commit(0);
        assert!(!replay.allows(0));
    }
    #[test]
    fn jitter_reorders_conceals_and_rejects_stale_frames() {
        let start = Instant::now();
        let mut jitter = Jitter::new(10);
        assert!(jitter.push(0, example(), start));
        assert!(jitter.push(2, example(), start));
        assert!(jitter.pop(start + Duration::from_millis(9)).is_none());
        assert!(!jitter.pop(start + Duration::from_millis(10)).unwrap().1);
        assert!(jitter.pop(start + Duration::from_millis(15)).unwrap().1);
        assert!(!jitter.pop(start + Duration::from_millis(20)).unwrap().1);
        assert!(!jitter.push(1, example(), start));
        assert!(!jitter.push(100, example(), start));
    }
    #[test]
    fn sender_stall_sequence_catches_up_with_receiver_concealment() {
        let (mut encoder, mut decoder) = encoder_decoder();
        let start = Instant::now();
        let first = encoder.encode(&example()).unwrap();
        let (_, block, _) = decoder.decode(&first, start).unwrap();
        let mut jitter = Jitter::new(10);
        assert!(jitter.push(0, block, start));
        for tick in 0..21 {
            let now = start + Duration::from_millis(10 + tick * 5);
            assert!(jitter.pop(now).is_some());
        }
        // First packet was slot 0. Slot 1 was due at +5 ms; a worker that
        // resumes at +105 ms skips 20 slots and sends slot 21, not stale slot 1.
        let resume = start + Duration::from_millis(105);
        assert_eq!(
            encoder
                .skip_elapsed_slots(start + BLOCK_TIME, resume)
                .unwrap(),
            20
        );
        let packet = encoder.encode(&example()).unwrap();
        let (seq, block, _) = decoder.decode(&packet, resume).unwrap();
        assert_eq!(seq, 21);
        assert!(jitter.push(seq, block, resume));
        let (block, missing) = jitter.pop(start + Duration::from_millis(115)).unwrap();
        assert!(!missing);
        assert!(block.samples.iter().any(|x| *x != 0.0));
    }
    #[test]
    fn authenticated_jitter_recovers_under_both_host_clock_drift_signs() {
        // Accelerated 5000 ppm drift over 20000 packets (~100 s of audio).
        // No wall-clock sleeps: execute the actual authentication + jitter path
        // on a deterministic virtual receive timeline.
        for sender_period_ns in [4_975_000u64, 5_025_000u64] {
            let (mut encoder, mut decoder) = encoder_decoder();
            let start = Instant::now();
            let mut jitter = Jitter::new(10);
            let mut heard = 0;
            let mut rebuffered = 0;
            let mut last_heard_seq = 0;
            for sequence in 0..20_000u64 {
                let now = start + Duration::from_nanos(sequence * sender_period_ns);
                while let Some((_, missing)) = jitter.pop(now) {
                    if !missing {
                        heard += 1;
                        last_heard_seq = sequence;
                    }
                }
                let packet = encoder.encode(&example()).unwrap();
                let (seq, block, _) = decoder.decode(&packet, now).unwrap();
                jitter.push_authenticated(seq, block, now);
                if jitter.rebuffered {
                    rebuffered += 1;
                }
            }
            assert!(heard > 19_000, "sustained audio lost under drift");
            assert!(
                last_heard_seq > 19_990,
                "audio failed to recover near test end"
            );
            assert!(
                rebuffered > 0,
                "drift test did not exercise bounded rebuffering"
            );
        }
    }
    #[test]
    fn unsafe_network_config_is_rejected() {
        let stats = NetworkStats::default();
        assert!(stats.summary().starts_with("Awaiting authenticated peer"));
        let mut cfg = NetworkConfig {
            bind: "127.0.0.1:31001".parse().unwrap(),
            peer: "127.0.0.1:31002".parse().unwrap(),
            key: [1; 32],
            jitter_ms: 20,
        };
        cfg.validate().unwrap();
        cfg.bind = "0.0.0.0:31001".parse().unwrap();
        assert!(cfg.validate().is_err());
        cfg.bind = "127.0.0.1:31001".parse().unwrap();
        cfg.peer = "8.8.8.8:31002".parse().unwrap();
        assert!(cfg.validate().is_err());
        cfg.peer = cfg.bind;
        assert!(cfg.validate().is_err());
    }
    #[test]
    fn localhost_encrypted_stream_and_bounded_shutdown() {
        let a = UdpSocket::bind("127.0.0.1:0").unwrap();
        let b = UdpSocket::bind("127.0.0.1:0").unwrap();
        let aa = a.local_addr().unwrap();
        let bb = b.local_addr().unwrap();
        drop(a);
        drop(b);
        let key = generate_key().unwrap();
        let send_cfg = NetworkConfig {
            bind: aa,
            peer: bb,
            key,
            jitter_ms: 10,
        };
        let recv_cfg = NetworkConfig {
            bind: bb,
            peer: aa,
            key,
            jitter_ms: 10,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (input, source) = sync_channel(8);
        let (sink, output) = sync_channel(16);
        let send_stats = Arc::new(NetworkStats::default());
        let recv_stats = Arc::new(NetworkStats::default());
        let send_stop = stop.clone();
        let receive_stop = stop.clone();
        let ss = send_stats.clone();
        let rs = recv_stats.clone();
        let receiver = std::thread::spawn(move || receive_audio(recv_cfg, sink, receive_stop, rs));
        let sender = std::thread::spawn(move || send_audio(send_cfg, source, send_stop, ss));
        let deadline = Instant::now() + Duration::from_secs(3);
        while send_stats.sessions.load(Ordering::Relaxed) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            send_stats.sessions.load(Ordering::Relaxed) > 0,
            "handshake timed out"
        );
        input.send(example()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let block = loop {
            let block = output.recv_timeout(Duration::from_millis(100)).unwrap();
            if block.samples.iter().any(|x| *x != 0.0) {
                break block;
            }
            assert!(
                Instant::now() < deadline,
                "non-silent test content did not arrive"
            );
        };
        assert_eq!(block.frames, BLOCK_FRAMES);
        assert!((block.samples[1] - example().samples[1]).abs() < 0.00006);
        assert!(recv_stats.received.load(Ordering::Relaxed) >= 1);
        stop.store(true, Ordering::Release);
        let end = Instant::now();
        sender.join().unwrap().unwrap();
        receiver.join().unwrap().unwrap();
        assert!(end.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn unauthenticated_source_cannot_trigger_playback_or_connect() {
        let remote = UdpSocket::bind("127.0.0.1:0").unwrap();
        let reserve = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = reserve.local_addr().unwrap();
        drop(reserve);
        let config = NetworkConfig {
            bind: addr,
            peer: remote.local_addr().unwrap(),
            key: generate_key().unwrap(),
            jitter_ms: 10,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let child_stop = stop.clone();
        let stats = Arc::new(NetworkStats::default());
        let child_stats = stats.clone();
        let (tx, rx) = sync_channel(4);
        let receiver =
            std::thread::spawn(move || receive_audio(config, tx, child_stop, child_stats));
        std::thread::sleep(Duration::from_millis(20));
        for _ in 0..10 {
            remote.send_to(&[0u8; PACKET_LEN], addr).unwrap();
        }
        std::thread::sleep(Duration::from_millis(20));
        assert!(rx.try_recv().is_err());
        assert!(!stats.connected.load(Ordering::Relaxed));
        assert!(stats.rejected.load(Ordering::Relaxed) > 0);
        stop.store(true, Ordering::Release);
        receiver.join().unwrap().unwrap();
    }
}
