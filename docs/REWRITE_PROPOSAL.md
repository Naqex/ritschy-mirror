# Rewrite recommendation for the dual-PC capture setup

Date: 2026-11-30. Status: **Owner approved execution; runnable native prototype
implemented, hardware acceptance pending.** See [current status](STATUS.md) and
[implementation evidence](NATIVE_IMPLEMENTATION.md) for the current result.
Latest owner override removes LAN encryption, authentication and pairing. The
current implementation uses direct PCM UDP between configured endpoints; ordering
and bounded audio buffers remain. No SSH/OS protection is changed by that request.

## Scope and decision

The main PC keeps local playback through USB speakers and sends video plus a copy
of playback audio through a GPU HDMI output to a capture card on a second PC.
The card does not support HDR. Preserve HDR/high-refresh use on the source display
where the actual display, GPU, and Windows configuration permit it.

Recommend native **Rust + Microsoft windows-rs + D3D11/DXGI + HLSL + WASAPI**,
with a small native Win32 settings/tray interface. Rust owns the application;
HLSL remains the GPU shader language. No network video server or encoder is
required on the main PC. Recording/stream encoding belongs on the receiving PC.

This is an engineering choice for a substantial rewrite, not evidence that Rust
increases game FPS relative to an equally optimized C# implementation. Its main
advantages are explicit resource ownership, no managed GC, and native packaging.
Win32/COM interop still requires carefully audited unsafe boundaries. D3D11 keeps
the capture path simpler than introducing D3D12 interop for this workload.

## Video path

Source display/window -> D3D11 capture texture -> GPU tone map, gamut mapping,
scale/crop -> SDR swap chain on the capture-card output -> HDMI -> capture card.

- **Owner hardware constraint:** all four display outputs are occupied. Retain
  the existing display-4 path: GPU -> capture-card HDMI input -> HDMI loop-out ->
  HDMI-to-VGA adapter -> Dell; USB goes to the receiving laptop. Do not assume a
  spare GPU output or require rewiring Dell directly to another output.
- The card's USB capture and Dell loop-out show the same input. While mirroring,
  Dell shows the game; after stopping the mirror, it can show the extended desktop
  again. Independent Dell content while capturing different game content is not
  supported by this shared passthrough topology. Stopping the mirror alone is not
  a privacy boundary: the card also sees the desktop then. A receiver-side privacy
  scene can hide it from the stream, but does not change what the card captures.
- Use an extended desktop output for the card, with HDR disabled on that output;
  avoid relying on Windows display cloning for independent source/target modes.
- Retain DXGI Desktop Duplication for display capture and WGC for window capture.
  Prefer source and target on the same physical GPU; diagnose cross-adapter paths.
- Keep FP16 linear scRGB through HDR processing. Preserve upstream SDR input
  handling: no second sRGB decode, and no HDR compression for SDR sources.
- Default to compatible 8-bit SDR output and a measured supported card mode.
  Check RGB range, receiver YUV conversion, and receiver Rec.709 settings together.
- Schedule to output cadence, use the freshest available source frame, bound
  queued frames, and avoid repeating shader work when input/config is unchanged.
  A slower source can legitimately require repeated output frames.
- Use a flip-model waitable swap chain with maximum frame latency 1 as the initial
  configuration; benchmark presentation behavior rather than enabling tearing by
  default. Capture needs complete, stable frames.
- Avoid CPU pixel readback. Remove GPU copies only when API texture binding,
  frame ownership, and lifetime permit it; do not promise universal zero-copy.
- Precompile shaders and fuse compatible color/layout operations. Validate the
  tone curve rather than inheriting the upstream `bt2390` label as certification.

## Audio path and synchronization

Application/system audio -> Windows USB playback endpoint -> local speakers.
WASAPI loopback of that endpoint -> bounded preallocated buffer -> adaptive
resampling -> WASAPI HDMI playback endpoint -> same HDMI cable -> capture card.

- Start with shared-mode event-driven stereo audio; prefer 48 kHz when supported,
  negotiate actual formats/periods, and keep audio work independent of GPU waits.
- USB and HDMI have separate device clocks even at the same nominal sample rate.
  Track device/QPC timing and buffer occupancy to compensate drift smoothly.
- Treat drift correction and fixed A/V offset separately. Provide a flash/click
  sync test and configurable delay; receiver-side compensation can cover cases
  where video must be delayed. Measure the complete receiving pipeline.
- Local USB sound remains direct. The mirrored HDMI stream necessarily adds
  buffering; do not promise sample-synchronous sound from both physical devices.
- Block source=target routing, handle silence/device loss, and expose underruns.
  Endpoint loopback does not automatically add microphone audio and cannot cover
  every exclusive/protected playback path.

## Features worth prioritizing

1. Source/target preflight, clear first-run setup, and actionable failure status.
2. Stable device selection and reconnect after HDMI/USB hotplug, sleep, or HDR change.
3. Frame pacing, CPU/GPU timings, buffer/drift and recovery telemetry.
4. A/V calibration, HDR/SDR test patterns, and privacy pause/blank output shortcut.
5. Optional application-only audio on supported Windows builds, after system audio
   works reliably; optional remote control only with explicit secure configuration.

Keep scene composition, video encoding, virtual drivers, and network video
transport outside the rewrite. The later owner-approved scope includes selected-
app audio return over LAN. Keep upstream history, MIT license, and attribution.

## Evidence and unresolved gates

- Inspected checkout: `86540cc`, branch `spike/phase0-2-audit-baseline`.
- Direct source observations: `MirrorEngine.cs:415-434` ignores acquisition's bool
  before rendering; `Renderer.cs:45-59` uses a two-buffer flip chain without a
  waitable flag; `Capture.cs:85` and `WindowCapture.cs:118` copy captured textures;
  `Shaders.cs:78-84` implements the named `TmBt2390` with a Reinhard-style formula.
- Current read-only CIM/PnP inventory: Windows 11 Pro build 26300, i5-9400F,
  RTX 2070 SUPER, a LanPanel virtual display, and an active USB speaker endpoint.
  The PnP queries did not list an active HDMI audio endpoint or recognizable local
  capture device. This does not establish whether the card is attached to the
  receiving PC or recognized as an HDMI display. No display/audio settings changed.
- Read committed Phase 2 proposals/probe source at `5dcfef7` on the separate
  `swarm-arch-proto-25f7543b` branch. Those files are not integrated here. Their
  `Accepted` headings do not establish current owner approval or a passed gate.
  `proto-rust` is a capability probe; its memory/size numbers are not measurements
  of a complete mirroring product. `PERFORMANCE.md` reports capture initialization
  blocked by `E_ACCESSDENIED`. No benchmark from that branch was rerun this turn.
- **NOT RUN this turn:** Release builds, live capture, HDR color validation,
  USB-to-HDMI audio transfer, sustained drift tests, or game-performance comparison.
- Capture-card manual evidence is recorded below. Exact model/chipset, actual
  negotiated capture formats/FPS, HDR source display, and HDMI audio topology
  still require hardware verification before acceptance.
- Before replacement: compare baseline and candidate Release builds on identical
  workloads; include game frame-time percentiles, capture pacing, CPU/GPU load,
  color patterns, long-running A/V drift, and hotplug/recovery. Report sample count
  and variance. Do not infer end-to-end latency from software timestamps alone.

## Capture-card manual follow-up (2026-11-30)

Read the owner's two supplied photos, including a rotated inspection and enlarged
technical table. Found a matching original leaflet PDF: same `HDTV Game Capture
Card` / `Fighting for The Dream` cover, diagrams, and technical parameter table.

Manual identity is a generic product-family match, **not an exact brand, model,
chipset, or firmware identification**. Aggregator branding is not reliable enough
to identify the owner's unit; do not infer MS2130/MS2131 or a specific seller.

Printed claims, not measured capabilities:

| Path | Maximum listed mode |
|---|---|
| HDMI input | 3840x2160p60 (also p30 and lower modes) |
| HDMI output / loop-out | 3840x2160p60 (also p30 and lower modes) |
| USB 3.0 capture output | 1920x1080p60 |

The diagrams show HDMI input/output, USB to the receiving PC, a microphone input,
and headphone monitoring output. These analog jacks do not duplicate playback
from the main PC's USB speakers; the proposed WASAPI-to-HDMI bridge is still needed.
The leaflet recommends a direct USB 3.0 connection without a hub/extension and
acknowledges that the captured preview can lag the source. It gives no measured
latency, detailed pixel-format/FPS matrix, or confirmed HDR/VRR behavior.

Design consequence: choose **1080p60 SDR as the first validation profile**, not
4K capture. Keep the main gaming display on its existing direct GPU connection
and the card on its existing SDR output. The owner subsequently confirmed no
spare display output; Dell must remain on the card's HDMI loop-out as specified
above. Do not rely on that path preserving the gaming display's HDR/high refresh.
Prefer performing the required resize in the GPU shader before sending 1080p
to the card, then compare color and frame pacing on the actual receiving PC.

Still **NOT RUN**: reading the receiver's USB video/audio descriptors, negotiating
1080p60, checking unique captured frames, verifying USB link speed/pixel formats,
and end-to-end color/audio/latency tests. Printed `4K` support does not prove 4K
USB capture or any particular real-world latency. Rust does not remove hardware
capture buffering. These findings refine the proposed profile, not implementation
status or Phase 0-2 gate acceptance.

Sources: [matching original leaflet PDF](https://m.media-amazon.com/images/I/B1UNsTAbqsL.pdf),
[manual index/transcription](https://manuals.plus/m/e65bc29b5ca56d648671b3ae43057ea31980dcf542b19133ae8cebc424117ebf).
Original photos remain outside Git; no personal/background image content is added.

## HDMI audio diagnostic preflight (2026-11-30)

Owner reports that display 4 is routed through the capture card's HDMI loop-out
to a Dell monitor, and that the receiving laptop has video but no audio. This
establishes video reception by owner observation, not audio-path acceptance.

Read-only PnP and direct MMDevice enumeration initially found the NVIDIA audio
driver OK, `HD TO USB` entries NotPresent, and `Monitor` / `DELL E1916HV` audio
outputs Disabled. On a later preflight, `DELL E1916HV (NVIDIA High Definition
Audio)` appeared present/OK and in SAPI's available playback outputs; the cause
of this intervening state change was not observed.

Windows SAPI `SpVoice.AudioOutput` successfully selected that exact Dell output
for a test instance, without speech playback or changing the global default.
Its initial/default output remained `Speakers (USB2.0 Device)`. No audio routing,
volume, mute, driver, or display setting was changed by that preflight.

Sender test uses the reproducible diagnostic script
`benchmarks/audio/hdmi-audio-check.ps1`; it uses existing Windows SAPI for speech
and Core Audio for mute/volume/meter inspection, without installing dependencies
or changing the default output. No Computer Use is required.

Commands run from the repository root:

```powershell
./benchmarks/audio/hdmi-audio-check.ps1 -TargetName 'DELL E1916HV (NVIDIA High Definition Audio)'
./benchmarks/audio/hdmi-audio-check.ps1 -TargetName 'DELL E1916HV (NVIDIA High Definition Audio)' -Play
```

Observed target volume 100%, mute false. Two metered speech trials measured peak
0.173166275 (about -15.23 dBFS), 316/307 meter samples, and 17668/17685 ms playback.
These are diagnostic speech durations, **not latency/performance benchmarks**.
Default playback remained the USB speakers before/after. An absent-target check
was rejected before playback with no fallback to the default device. Inspect-only
mode also compiled/ran without requesting playback. Sender peaks establish
Windows render-path activity, not physical HDMI delivery.

Owner initially reported no meter activity in OBS, then reported meter activity
when manually playing a video through Dell audio. They clarified that the output
was Dell (an intervening mention of Monitor was corrected). This reports receiver
meter activity by owner observation; the screenshot correction below limits its
interpretation. Hearing/recording the received content and continuous A/V
synchronization are still unverified. Do not conclude
that the initial silence proved a bad adapter or incorrect endpoint.

Owner confirms the card loop-out feeds a Dell through HDMI-to-VGA. An analog
audio jack on that converter is not required by the proposed HDMI-to-USB capture
path; EDID effects remain a hypothesis. No converter was swapped in this task.

OBS receiver guidance: capture-source Audio Output Mode = Capture audio only;
select its USB audio interface where required, or use a dedicated Audio Input
Capture source. For listening, select the laptop speakers/headphones as OBS's
monitoring device and enable monitoring for only the intended card audio source.
Verify a short recording separately before calling end-to-end audio accepted.

At the owner's request, attempted the existing laptop SSH LAN/Tailscale aliases
and Tailscale IPv6. All SSH attempts timed out at port 22 before authentication;
Tailscale ping did succeed. Thus no laptop OBS configuration was read or changed
remotely, and no SSH/firewall/network configuration was changed. No addresses,
account names, or credentials are recorded here. **Full audio acceptance pending.**

References: [OBS capture-source audio options](https://obsproject.com/kb/video-capture-sources),
[Microsoft SAPI output selection](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/ms723596(v=vs.85)).

## Receiver screenshot correction and return-audio discussion (2026-11-30)

The owner's later OBS Video Capture Device Properties photo shows Use custom
audio device enabled with **Microphone Array (Intel Smart Sound Technology)**
selected. **Digital Audio Interface (USB3 Digital Audio)** is available in the
same dropdown and is the appropriate capture-card audio candidate to test.
The photo does not establish how the separate test source was configured.
Consequently, earlier blinking meters could have been microphone activity;
do not promote those observations to confirmed HDMI reception.

The receiver should select the USB3 digital input, then configure monitoring in
the main OBS Settings -> Audio -> Advanced -> Monitoring Device, choosing the
laptop speakers/headphones. Enable monitoring on one intended card audio source
in Advanced Audio Properties. Capture audio only receives audio; monitoring is
the separate path that lets the operator hear it. Still require recognizable
test content or a short recording from the card to verify reception.

Owner additionally requests discussion, **before implementation**, of hearing
Discord/other secondary-PC playback on the main PC. Recommend a wired-LAN return
audio path, with Wi-Fi as a separately measured option. Proposed initial audio
format: stereo PCM 48 kHz/16-bit (1.536 Mbit/s payload before network overhead),
with bounded buffering, timestamps/sequences and device-clock drift handling.
Transport/library and any network permissions remain design work, not deployed
capabilities. No new service, driver or network rule has been installed.

Routing must use mix-minus: main-PC game/selected audio -> HDMI -> receiver OBS;
secondary-PC selected applications (e.g. Discord) -> LAN -> main USB playback.
Do not capture the entire main USB mix after adding the return stream, and do not
send OBS's monitored capture-card game sound back to the main PC. Use explicit
process selection/exclusion or separate buses; Microsoft process-loopback APIs
support include/exclude process trees on supported Windows builds. The original
endpoint-loopback-only proposal remains suitable only for the one-way case.

Owner states the main mic stays on the main PC and the secondary PC also has its
own mic. Main-mic injection into secondary-PC Discord is **not resolved by the
return playback path** and has not been approved/implemented as a virtual input.
Keep microphone routing distinct from playback monitoring in the design.

Owner's echo/noise question is prospective; they explicitly report no current
echo/noise fault. Do not describe it as a reproduced bug. LAN playback forwarding
does not inherently disable Discord's integrated Krisp microphone processing.
Keep voice denoising on the microphone path; do not apply speech suppression to
the mixed game/music return stream or stack multiple denoisers by default.
Mix-minus prevents digital recirculation but does not remove acoustic pickup
from loudspeakers. Cross-PC playback adds delay and separates the microphone
from physical rendering, so Discord echo cancellation must be validated with
the actual speaker/mic arrangement rather than promised equivalent. A headset
provides a useful baseline; testing must cover simultaneous talk and playback.
Reference: [Discord Krisp FAQ](https://support.discord.com/hc/en-us/articles/360040843952-Krisp-FAQ).

This is a proposed audio scope extension to discuss with the owner; it does not
authorize starting the rewrite or supersede acceptance gates. Target latency,
Wi-Fi reliability, capture exclusion and feedback prevention remain unmeasured.

References: [OBS source audio options](https://obsproject.com/kb/video-capture-sources),
[Microsoft process loopback](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/),
[existing UDP/PCM audio-over-IP example, VBAN](https://vb-audio.com/Voicemeeter/vban.htm).

## Primary references checked

- [Microsoft Windows Rust bindings](https://github.com/microsoft/windows-rs)
- [Advanced Color and HDR capture](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range)
- [DXGI waitable swap chains](https://learn.microsoft.com/en-us/windows/uwp/gaming/reduce-latency-with-dxgi-1-3-swap-chains)
- [WASAPI loopback recording](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording)
- [Audio clock/device timing](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getposition)
- [Application audio loopback sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/)

This proposal supplements the existing charter and Phase 2 work; it does not
replace the status ledger or sign off any Phase 0-2 acceptance gate.

## Receiver GPU and shared-output power decision — 2026-12-01

Keep the existing GPU -> card -> HDMI/VGA -> Dell wiring. The Dell and USB capture
consume one incoming HDMI image; software cannot make those two physical paths
independent GPU outputs. Turning off display4 in Windows can remove the card's
signal as well. Stopping mirroring merely restores the shared extended desktop,
so it is not a capture/stream privacy switch.

- Dell off, capture on: use the Dell's own power button while keeping the card
  powered. Continued capture depends on the actual card/adapter retaining its
  HDMI connection/EDID when the downstream monitor powers off; this must be tested.
- Dell on, capture off: stop/deactivate USB acquisition in OBS while preserving
  card power and loop-out. Closing Mirror's projector alone does not deactivate
  the OBS source. Disabling USB power/device is not equivalent and may break Dell.
- Both off: stop capture and power off Dell. Avoid adding an app control labelled
  Dell-only power until the exact target and DDC path have been verified.

Dell documents DDC/CI on E1916HV, but support by the monitor does not establish
that commands traverse this capture-card and HDMI/VGA path. The current read-only
probe could not find display4 in the execution desktop, so capability remains
unknown. No power/brightness command or display-mode change was sent.

Keep the default neutral image settings first: exposure0, saturation/contrast/
gamma1, linear scaling, sharpness0, SDR8bit. HDR must be tone-mapped before the
non-HDR card receives it; lost/clipped HDR detail cannot be reconstructed on the
receiver. Receiver post-processing/mods add work and may change the calibrated
look. Do not stack another HDR-to-SDR pass onto the already mapped SDR signal.

The last online laptop inventory reported Core i5-10310U and Intel UHD. Its OBS
log showed D3D11 on Intel, QuickSync H.264/HEVC encoders available, and a1080p60
MJPEG card source. This is availability/negotiated-source evidence, not proof of
sustained unique60fps, a specific active encoder profile or low CPU usage.
Recommend QSV H.264 for that receiver's stream; for a secondary NVIDIA PC, choose
its supported NVENC encoder. Check the actual GPU/model before selecting codecs.
The gaming RTX2070SUPER already runs the D3D11 mapping/scaling shader; encoding
on that GPU would add an unnecessary stage to the current raw-HDMI design.

Next useful tuning when the laptop is available: compare supported card formats
and buffering, avoid unnecessary upscaling, verify Rec.709/range and A/V offset,
and measure receiver/render/encoder load before adding effects. Multi-app audio
buffer drops remain a separate unresolved quality issue. No claim of maximum
performance or measured FPS improvement is supported yet. No receiver encoder,
format, firmware or graphics mod was changed during the offline phase.

Primary sources: [Dell E1916HV manual](https://dl.dell.com/manuals/all-products/esuprt_electronics_accessories/esuprt_electronics_accessories_monitors/dell-e1916hv-monitor_User%27s-Guide_en-us.pdf),
[OBS hardware encoder guidance](https://obsproject.com/kb/hardware-encoding).
