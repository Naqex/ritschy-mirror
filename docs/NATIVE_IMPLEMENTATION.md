# Native prototype implementation and verification

Date: 2026-11-30. Owner authorized execution of the agreed design. Implementation
is isolated under `spikes/naqex-mirror/`; upstream C#/build/config/installer files,
root roadmap/changelog/license and upstream history are preserved. This is a
checkpoint for a runnable native prototype, not full-product acceptance.

## Implemented

- A single Rust executable with PC gaming and secondary-PC roles; no autostart
  workers, service, driver or firewall changes. Native Win32 settings and tray.
- D3D11 Desktop Duplication and WGC window capture, linear FP16 scRGB processing,
  same-GPU SDR target, fit/stretch/top-strip, extended-Reinhard HDR mapping,
  cached HLSL, bounded target cadence and waitable flip chain, maximum latency 1.
- WASAPI shared-mode event-driven process capture with exclude-self mix-minus,
  selected application capture for return audio, native endpoint render, bounded
  PCM buffers, gain, silence handling, drift feedback and cancellation.
- Encrypted authenticated UDP PCM16 stereo48k/5ms packets, explicit peer/local
  binding, Windows CNG AES-256-GCM, receiver challenge, derived session keys,
  sequence replay guard, bounded reorder/jitter and bounded rebuffer on sustained
  clock mismatch. No Internet listener/autodiscovery/default weak key.
- Independent game/return gain, explicit device choices, retained worker error,
  fail-closed default-HDMI duplicate guard, reject OBS as return source, atomic
  local config replacement, process/display reselection after restart to avoid
  reuse of raw HWND/PID/GDI identities.
- Portable local kit with executable, original MIT license, instructions and hash
  manifest; no credentials/configuration/private device IDs in the kit.

Data ownership: video worker owns D3D/WinRT objects on its thread; audio workers
own their COM clients on their threads. Fixed-size PCM blocks pass through bounded
channels. A coupled worker failure sets cancellation and retains the first error.
The bridge captures other processes but excludes its own process tree, so audio
it receives from LAN and renders to USB is not captured again for HDMI. Laptop
return capture selects an original app; OBS is rejected to avoid returning the
monitored capture-card game. Microphones remain independent of these paths.

## Release verification observed

Commands are from `spikes/naqex-mirror/` unless noted.

| Check | Observed result |
|---|---|
| `cargo +stable-x86_64-pc-windows-gnu check --offline` | Passed |
| `cargo +stable-x86_64-pc-windows-gnu clippy --offline --all-targets -- -D warnings` | Passed, no suppressed check |
| `cargo +stable-x86_64-pc-windows-gnu test --release --offline` | 28 passed, 0 failed/ignored, 0.29s execution in the integrated run |
| `cargo +stable-x86_64-pc-windows-gnu build --release --offline` | Passed, observed incremental build 9.61s after diagnostic CLI change |
| `--inventory` | Four displays; active USB speakers, headset and Dell HDMI outputs |
| `--ui-smoke` | Created native settings/tray, enumerated devices and exited cleanly without workers |
| `--config .local/smoke.local.json --run process-capture --seconds 3` | ExcludeSelf capture completed: 143519 frames, 0 dropped blocks, no render started |
| `--config .local/smoke.local.json --run endpoint-capture --seconds 2` | Opened USB loopback and shut down cleanly; 0 frames while that endpoint was idle |
| `--config .local/smoke.local.json --run bridge --seconds 2` | Correctly refused: Dell HDMI was currently the Windows default output; no duplicate bridge started |
| `--config .local/smoke.local.json --run video --source MP59G --target 'DELL E1916HV' --seconds 5` | Live capture/present completed: 51 presented frames, 224 idle checks; returned target to desktop on stop |
| Same bounded video diagnostic with `--source Monitor` | HDR-flagged source path completed: 1 presented frame, 278 idle checks on static content |

Frame counters are source-activity observations, not FPS/performance benchmarks
and not proof of the image received by OBS. Audio frame counts likewise establish
API progress, not sound recognition, electrical HDMI transmission or microphone
processing quality. No pixels or audio recordings from the owner's apps are
saved as evidence. The local diagnostic config is ignored and not distributed.

Three consecutive Release UI startup/shutdown smoke trials, sampled every20ms:

| Trial | Exit | Wall including enumeration and automatic close (ms) | Maximum sampled working set (bytes) |
|---|---|---|---|
| 1 | 0 | 345 | 18337792 |
| 2 | 0 | 329 | 18870272 |
| 3 | 0 | 324 | 18874368 |

Wall mean332.67ms, range324..345ms; sample standard deviation10.97ms. These are
brief settings lifecycle measurements, **not steady active mirror memory or
startup-to-first-capture timings**. Executable size727552 bytes for the measured
build, SHA256 `A4EC670CF7A96FBB58788D470191B35B678E7AC4BBE4D6BBA82AEDC7D79D6A6A`.
Final package after the network preflight validation change:727552 bytes, SHA256
`9880772FDBD37471BFDAB96943FC643C9D627DFEAA2078A0DC486926EDD76A79`.
Final integrated Release run again passed28/28 in0.17s; clippy warnings-denied
passed. This was rerun because validation code changed after the measured smoke.
Use the packaged manifest's current hash, not an earlier binary hash.

Unmodified upstream baseline build from repository root: `dotnet build -c Release`
passed after restore, with two upstream warnings (CS8604 shader view nullability;
WFO0003 manifest DPI). An initial `--no-restore` attempt failed because assets
were absent; the normal restore/build repaired that prerequisite without source
changes. Baseline DLL SHA256
`3AF55C3BCA2F52FAFDFF2CE437E559E3A4F72BF0298F6289CDBFE25918B96AA2`.
No baseline/candidate game-workload comparison has been performed.

## Independent review

Audio, video and transport each received an independent read-only source/focused
test review. The reviewers found and verified fixes for:

- Flip-model Present unbinding the RTV before subsequent Draw calls.
- An audio worker's root error being overwritten by its sibling's normal stop.
- Sending a second audio copy when HDMI is already the system default output.
- Nominal downsampling without an antialias filter (now explicitly rejected).
- Raw HWND/PID/GDI identity reuse (now requires explicit per-session selection).
- Mismatched config/video validation ranges.
- Sender stalls and differing host clocks causing permanent silent late packets
  (elapsed sequence catchup and bounded authenticated jitter rebuffer).

Reviewer-specific runs: audio6/6, supervisor2/2, video5/5, config4/4,
transport11/11 (includes crypto/tamper/replay/restart/bounds/localhost). They are
subsets or independent reruns, not extra unique coverage to add to the28 total.
Local reviewer receipts are `.tmp/swarm_dropbox/` (ignored), including source
hashes. Root integration also rejects OBS as a return-audio process and validates
network config before starting workers. No reviewer claimed hardware acceptance.

## Current hardware and blocked acceptance

Observed output inventory: source MP59G1920x1080SDR, portrait Dell P2314H1080x1920,
HDR-flagged Monitor1536x864, capture/Dell E1916HV1280x720SDR. The latter is the
existing fourth output/card->HDMI-VGA->Dell passthrough. All four outputs remain
occupied; no rewiring or desktop mode changes occurred. The app paces at60fps by
default but **does not force the target to1080p60**. Target mode is configured and
verified separately; current720p is not reported as1080p acceptance.

Laptop SSH via existing LAN/Tailscale aliases still times out on port22 while the
peer is reported online. A subsequent owner-supplied laptop screenshot shows
`Get-Service sshd` reports no such service. OpenSSH.Server capability status is
not yet known; do not assume credentials are the cause or silently install it.
No laptop files, OBS settings, SSH/firewall rules or
system services were modified. A key/network config can be prepared in the app,
but no real two-PC stream has been enabled in this checkpoint.

Still NOT RUN / incomplete:

- Full HDMI sender/OBS receiver listening/recording confirmation, including the
  corrected USB3 digital input (earlier photo selected laptop microphone).
- Native two-PC encrypted audio deployment, LAN/Wi-Fi latency, dropout and
  multi-hour clock/heat/power/reconnect tests.
- HDR reference-pattern correctness and captured SDR gamma/range checks; the
  HDR-flagged static-source smoke is not colour acceptance.
- Foreground-game1%/0.1% lows and equivalent upstream/native workload comparison.
- UI visual/keyboard/DPI acceptance; no Computer Use was used for the rewrite.
- Automatic hotplug/device loss recovery, stable persisted display/app identity,
  desktop cursor, rotated capture, cross-GPU, arbitrary crop, installer/update.

Nominal capture rates>48k and output rates<48k are rejected pending a proper
bandlimited resampler;48k stereo is the first supported hardware profile. Linear
interpolation and bounded jitter rebuffer are explicit quality limitations.
Device loss currently fails with actionable state and needs manual restart.
Do not replace the old app or declare Phase0-2/whole-product gates passed yet.

## Resume

Run `spikes/naqex-mirror/package.ps1 -Build` for the portable kit, copy the kit to
the laptop once existing SSH works, verify the executable hash there, and run the
same executable in the secondary role. Do not transfer local settings/keys into
Git. Confirm USB speakers are the gaming default before bridging. Select the
current source/card outputs in the app and start bounded checks before a stream.
Keep OBS card audio and Discord separate; preserve microphones and Krisp settings.
Continue the remaining hardware gates above before promoting a runtime replacement.
