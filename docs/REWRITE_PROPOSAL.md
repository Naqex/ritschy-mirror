# Rewrite recommendation for the dual-PC capture setup

Date: 2026-11-30. Status: **Recommendation for owner review; implementation not started.**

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

Keep scene composition, video encoding, virtual drivers, and network transport
outside the initial rewrite. Keep upstream history, MIT license, and attribution.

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
- Need capture-card model, actual supported input/capture modes, target resolution/
  FPS, HDR source display, and connected HDMI audio topology before hardware acceptance.
- Before replacement: compare baseline and candidate Release builds on identical
  workloads; include game frame-time percentiles, capture pacing, CPU/GPU load,
  color patterns, long-running A/V drift, and hotplug/recovery. Report sample count
  and variance. Do not infer end-to-end latency from software timestamps alone.

## Primary references checked

- [Microsoft Windows Rust bindings](https://github.com/microsoft/windows-rs)
- [Advanced Color and HDR capture](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range)
- [DXGI waitable swap chains](https://learn.microsoft.com/en-us/windows/uwp/gaming/reduce-latency-with-dxgi-1-3-swap-chains)
- [WASAPI loopback recording](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording)
- [Audio clock/device timing](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getposition)
- [Application audio loopback sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/)

This proposal supplements the existing charter and Phase 2 work; it does not
replace the status ledger or sign off any Phase 0-2 acceptance gate.
