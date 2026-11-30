# Roadmap — Naqex Mirror (Phases 0–10)

> **Note on Root `ROADMAP.md`:** The repository root [`ROADMAP.md`](../ROADMAP.md) is preserved verbatim as the upstream `RitschyMirror` (`v1.0.2`–`v1.3.2`) historical roadmap and backlog. This document (`docs/ROADMAP.md`) defines the phased **Naqex Mirror** engineering roadmap starting from upstream baseline `d9ca2cf`.
> **Current Active Scope:** Owner authorized Rust implementation on 2026-11-30.
> A runnable prototype is isolated under `spikes/naqex-mirror/`; see
> [STATUS.md](STATUS.md) and [NATIVE_IMPLEMENTATION.md](NATIVE_IMPLEMENTATION.md).
> Phase0-2 gates remain incomplete; the prototype is not a promoted replacement.

---

## Phase Overview

| Phase | Name | Primary Deliverables | Gate / Exit Criteria |
|---|---|---|---|
| **Phase 0** | **Upstream Audit & Diagnostics Blueprint** *(Active)* | `docs/UPSTREAM_AUDIT.md`, governance baseline (`AGENTS.md`, charter, risks, status) | Every upstream file audited with line-cited evidence (`P0`–`P3`); startup "do nothing" causes and diagnostic patches specified. |
| **Phase 1** | **Hardware Discovery & Baseline Benchmarking** *(Active)* | `benchmarks/**`, `docs/BASELINE_BENCHMARK.md`, `docs/TEST_MATRIX.md` | Host CPU/GPU/monitor/HDR/audio inventory recorded; unmodified `v1.3.2` Release binary built & checksummed; Scenarios A–H measured or marked `NOT RUN`. |
| **Phase 2** | **Target Architecture, ADRs & Vertical-Slice Spikes** *(Active)* | `docs/UPSTREAM_ARCHITECTURE.md`, `docs/ARCHITECTURE.md`, `docs/ADR/ADR-0001..0005`, `docs/COLOR_PIPELINE.md`, `docs/AUDIO_PIPELINE.md`, `docs/PERFORMANCE.md`, `spikes/**` | 3+ runtime/stack options evaluated on evidence; runnable prototypes compiled & measured on host; ADR decisions signed off by verifier & coordinator. |
| **Phase 3** | **Core Engine Foundation & Startup/Diagnostics Hardening** | Core runtime skeleton (per ADR-0001/0002), preflight validator, structured logging, explicit error surfacing | Zero silent "do nothing" startups; invalid display/window/same-monitor configs report clear actionable errors in UI, tray, and API. |
| **Phase 4** | **Capture & Frame-Pacing Optimization** | DXGI Desktop Duplication + WGC pipeline, dirty/new-frame gating, waitable flip-model swap chain, fast device/capture recovery | Eliminates duplicate-frame re-renders on idle; measurable reduction in GPU/CPU overhead and frame-time P99 vs Phase 1 baseline. |
| **Phase 5** | **HDR & Color Pipeline Precision** | Calibrated `BT.2390`/`BT.2446`/`Reinhard`/`Hable`/`ACES` shaders, precompiled shaders, dynamic window/display HDR updates, optional HDR passthrough (per ADR-0005) | Passes synthetic scRGB/SDR/HDR test patterns (`v1.3.2` SDR linear scRGB invariant verified); zero stale HDR transfer math across monitor toggles/moves. |
| **Phase 6** | **WASAPI Audio Duplication Engine** | Event-driven WASAPI loopback capture → capture-card/HDMI render endpoint, ring buffer + drift resampling, MMCSS, loop guard, hotplug recovery (per ADR-0004) | Stable synchronized audio mirroring without feedback loops, audible glitches, or deadlocks across endpoint unplug/sleep-wake cycles. |
| **Phase 7** | **Native UI, Localization & Tray/Remote UX** | Native localized UI (`EN`/`DE`+, per ADR-0003), tray lifecycle, live telemetry panel, modernized dock parity | Complete UI parity for capture, layout, color, audio, and diagnostics without German-only hardcoded strings or thread-blocking forms. |
| **Phase 8** | **Security & Remote Control Hardening** | Hardened control agent (`127.0.0.1` default bind, token/Origin/Host validation, bounded bodies), sanitized logs, Naqex release update check | Passes localhost CSRF/unbounded-body/unauthorized-LAN security checks; zero PII or secrets persisted in configs or logs. |
| **Phase 9** | **End-to-End Performance & Soak Verification** | Full Scenarios A–H benchmark comparison against Phase 1 baseline, multi-hour soak & device-loss chaos tests | Meets or exceeds Phase 1 baseline targets on FPS, 1%/0.1% lows, latency, CPU/RAM/VRAM, and clean recovery across simulated `ACCESS_LOST`/hotplug faults. |
| **Phase 10** | **Packaging, Installer & Naqex Mirror Release** | Reproducible CI/build scripts, per-user installer & config migration, SHA-256 release manifests, MIT attribution audit | Clean install/upgrade/uninstall on Windows 10/11 `x64`; full `RitschyRigz` MIT attribution preserved; verified Naqex Mirror release tag. |
