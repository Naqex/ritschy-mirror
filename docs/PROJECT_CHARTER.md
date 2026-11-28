# Project Charter — Naqex Mirror

## 1. Mission

Build **Naqex Mirror**, a high-efficiency, low-latency, color-accurate Windows display/window mirroring and audio duplication tool for dual-PC capture-card streaming and recording setups — evolving the MIT-licensed [RitschyMirror](https://github.com/RitschyRigz/ritschy-mirror) (`v1.3.2`, commit `d9ca2cf`) into an observable, fault-tolerant, zero-compromise capture pipeline while preserving full upstream attribution, MIT licensing, and Git history.

---

## 2. Priority Objectives (1–10)

1. **Zero-Compromise Capture & Frame Pacing:** Eliminate wasted duplicate-frame rendering, unnecessary texture copies, CPU readbacks, and present-queue stalls so capture mirroring adds minimal GPU/DWM latency and preserves foreground game 1% / 0.1% lows.
2. **Color & HDR Pipeline Accuracy:** Preserve the upstream `v1.3.2` linear scRGB SDR color fix, eliminate stale window-HDR detection and polling lag, implement calibrated HDR → SDR tone mapping (`bt2390`, `bt2446`, `reinhard`, `hable`, `aces`), and evaluate native HDR passthrough.
3. **Resilient Display & Window Capture:** Maintain both whole-monitor capture (DXGI Desktop Duplication) and single-window/app capture (`Windows.Graphics.Capture`) with fast, leak-free recovery across resolution changes, HDR toggles, UAC prompts, exclusive fullscreen switches, and cross-GPU adapters.
4. **Low-Latency WASAPI Audio Duplication:** Add an event-driven audio duplication engine (not present in upstream `v1.3.2`) to mirror system/application audio cleanly to capture-card HDMI/USB endpoints with clock-drift compensation, MMCSS thread priority, hotplug recovery, and feedback-loop prevention.
5. **Diagnostics & Zero Silent Failures:** Eliminate "launch appears to do nothing" failure modes through explicit startup validation, actionable error dialogs/status indicators, structured logging, and live pipeline telemetry (acquisition/render/present/drop counters).
6. **Minimal CPU Saturation & Deterministic Runtime:** Remove hot-path managed/native allocations, redundant config polling, and unthrottled wakeups so background mirroring leaves maximum CPU headroom for games and encoders.
7. **Native UI, Tray Ergonomics & Multi-Language UX:** Replace German-only hardcoded WinForms UI strings with a clean, responsive, localized (EN/DE+) interface, predictable tray/settings lifecycle, and live control parity.
8. **Security & Control Surface Hardening:** Harden the built-in HTTP control agent and embedded browser dock (`localhost` safe-by-default binding, request-size limits, origin/auth/CSRF protection, safe update checks, and strict no-PII logging).
9. **Dual-PC Layout & Input Usability:** Preserve and refine `fit`, `stretch`, `top_strip`, and `crop_region` layouts, smooth cursor locking (`fullscreen_block`), exclusive fullscreen fallback, sleep/display-off prevention (`keep_awake`), and replug-stable EDID/window identities.
10. **Reproducible Builds, Verification & OSS Compliance:** Enforce measurable Release-mode performance regression gates, automated synthetic color/pipeline tests, clean per-user packaging/upgrade paths, and strict compliance with the upstream MIT license (`Copyright (c) 2026 RitschyRigz`).

---

## 3. Target Hardware & Deployment Context

> **Note:** Exact measured specifications of the local Phase 1 benchmark workstation (CPU, GPU(s), connected displays, EDID/HDR capabilities, and WASAPI endpoints) are discovered and recorded in `docs/BASELINE_BENCHMARK.md` and `docs/TEST_MATRIX.md`. This charter defines the general target deployment envelope derived from the repository and dual-PC streaming problem space.

- **Operating System:** Windows 10 (`10.0.19041.0` / 2004+ minimum for WGC, per `MirrorTool.csproj`) and Windows 11 (`x64`), Per-Monitor-V2 DPI aware (`app.manifest`, `Program.cs`).
- **Topology A — Dual-PC Capture Card Rig:** Gaming PC driving a primary high-refresh / HDR gaming monitor (e.g., 16:9 or 21:9 ultrawide) and a secondary HDMI/DisplayPort output connected to a capture card on a dedicated streaming PC.
- **Topology B — Single-GPU vs Cross-GPU Multi-Adapter:** Source display and capture-card target output attached either to the same discrete GPU or across separate adapters (e.g., discrete GPU + iGPU or dual GPU), requiring robust DXGI Desktop Duplication and cross-adapter WGC/DWM handling.
- **Topology C — Remote Control Surface:** Same-PC or LAN OBS Custom Browser Dock / Stream Deck / dashboard controlling the mirror over HTTP (`ControlAgent`, port `8788` by default) while a full-screen game is active.

---

## 4. Phase 0–2 Acceptance Gates

Before transitioning from Phase 0–2 (Audit, Baseline, Architecture) to Phase 3 implementation:

| Gate | Required Evidence | Pass Criteria |
|---|---|---|
| **G0 — Governance & Repo Hygiene** | `AGENTS.md`, `docs/PROJECT_CHARTER.md`, `docs/RISK_REGISTER.md`, `docs/ROADMAP.md`, `docs/STATUS.md` | `main` untouched at `d9ca2cf`; `upstream` -> `RitschyRigz/ritschy-mirror`; `origin` verified or blocker documented; MIT attribution intact; zero PII/secrets committed. |
| **G1 — Upstream Audit** | `docs/UPSTREAM_AUDIT.md` | Every upstream source/build/installer/web file inspected; all P0–P3 findings cite exact paths, lines, code, repro/measurement, and mitigation; startup "do nothing" causes and diagnostic design fully documented. |
| **G2 — Baseline Benchmarks** | `benchmarks/**`, `docs/BASELINE_BENCHMARK.md`, `docs/TEST_MATRIX.md` | Host hardware/display/audio inventory recorded; unmodified `v1.3.2` Release build verified with SHA-256; Scenarios A–H measured with repeat variance or explicitly marked `NOT RUN` with observed reason; zero fabricated data. |
| **G3 — Architecture & Spikes** | `docs/UPSTREAM_ARCHITECTURE.md`, `docs/ARCHITECTURE.md`, `docs/ADR/ADR-0001..0005`, `docs/COLOR_PIPELINE.md`, `docs/AUDIO_PIPELINE.md`, `docs/PERFORMANCE.md`, `spikes/**` | Upstream doc preserved; 3+ stack options evaluated with evidence; prototypes compile/run on host with measured compile/size/memory/startup metrics; color/audio/frame-pacing contracts explicitly separate measured facts from targets. |
| **G4 — Independent Verification** | Verifier report on board | Independent verifier confirms file/line accuracy, clean builds/checks, absence of fabricated claims or PII, and integration readiness on `develop`. |

---

## 5. Non-Goals

- **Not a general-purpose broadcaster or video recorder:** Naqex Mirror does not replace OBS Studio, perform H.264/HEVC/AV1 video encoding, stream over RTMP/SRT, or manage multi-scene overlays.
- **Not a game-process DLL injector:** Capture remains strictly OS-compositor/DXGI-based (Desktop Duplication and WGC) to avoid anti-cheat conflicts and privilege-escalation requirements.
- **Not a cross-platform tool:** Scope is strictly Windows 10/11 `x64` (`DXGI` / `D3D11` / `WGC` / `WASAPI`).
- **Not an uncredited fork:** Naqex Mirror will never drop upstream `RitschyRigz` MIT attribution or rewrite upstream Git history.
- **Not a silent auto-mutating background service:** It must never silently swallow fatal startup/device errors or alter system/display settings without user visibility.
