# AGENTS.md — Naqex Mirror Repository Governance & Working Rules

> **Product:** Naqex Mirror (derived from [RitschyMirror](https://github.com/RitschyRigz/ritschy-mirror))
> **Upstream Baseline:** `https://github.com/RitschyRigz/ritschy-mirror` at `d9ca2cf` (tag `v1.3.2`)
> **Target Organization / Fork:** `https://github.com/Naqex/ritschy-mirror` (see `docs/STATUS.md` for current fork verification status)

---

## 1. Licensing, Attribution & History Preservation

1. **Preserve the MIT License & Copyright:** Do **not** delete, replace, or weaken `LICENSE` (`MIT License`, `Copyright (c) 2026 RitschyRigz`), upstream copyright headers, or attribution in `README.md`, `AppInfo.cs`, or installer/about metadata. Additions by Naqex may append attribution cleanly alongside upstream credit; upstream credit must remain intact.
2. **Preserve Git History:** Never rewrite shared commit history, squash away `d9ca2cf` or earlier upstream commits, or rebase public/integration branches.
3. **Preserve Upstream Reference Docs:**
   - Do **not** delete or overwrite root `ROADMAP.md` (upstream `v1.0.2`–`v1.3.2` changelog-style roadmap) or `CHANGELOG.md`.
   - Upstream `docs/ARCHITECTURE.md` is archived as `docs/UPSTREAM_ARCHITECTURE.md` in Phase 2 before introducing the target `docs/ARCHITECTURE.md`.

---

## 2. Git Remotes, Branches & Safety Rules

| Item | Rule / Value |
|---|---|
| `upstream` remote | `https://github.com/RitschyRigz/ritschy-mirror.git` (read/fetch only; `pushurl` set to `no_push` — **NEVER push to `upstream`**) |
| `origin` remote | Must point **only** to verified `https://github.com/Naqex/ritschy-mirror.git` (leave unset until verified) |
| `main` | Untouched upstream baseline pinned at `d9ca2cf` |
| `develop` | Integration branch branched from `d9ca2cf` for verified Naqex Mirror changes |
| Working branches | Dedicated topic/spike branches (e.g., `spike/phase0-2-audit-baseline`) |

**Hard Git prohibitions:**
- **NEVER** force-push (`git push --force` / `--force-with-lease` on shared branches).
- **NEVER** delete existing shared branches (`main`, `develop`, upstream tags).
- **NEVER** push to `RitschyRigz/ritschy-mirror`.
- **NEVER** commit build outputs (`bin/`, `obj/`, `publish/`, `target/`, `installer/out/`), runtime state (`mirror.log`, `app_settings.json`), large binaries, credentials, API tokens, private device serials, or local machine/Windows usernames (sanitize paths as `C:\Users\<USER>`).

---

## 3. Verified Current Stack Status (Upstream `v1.3.2` / `d9ca2cf`)

Everything listed below is verified directly against the repository at `d9ca2cf`:

- **Runtime & Project (`MirrorTool.csproj`):** C# / .NET 9 (`net9.0-windows10.0.22621.0`, `TargetPlatformMinVersion` `10.0.19041.0`, `UseWindowsForms=true`, `AllowUnsafeBlocks=true`, `x64`, `win-x64`).
- **Graphics & Capture:** `Vortice.Direct3D11`, `Vortice.DXGI`, and `Vortice.D3DCompiler` (`3.6.2`).
  - `DuplicationCapture` (`Capture.cs`): DXGI Desktop Duplication via `IDXGIOutput6.DuplicateOutput1` requesting `R16G16B16A16_Float`, plus optional cursor shape/position capture.
  - `WindowCapture` (`WindowCapture.cs`): `Windows.Graphics.Capture` (`Direct3D11CaptureFramePool.CreateFreeThreaded`, `R16G16B16A16Float`) via WinRT/COM interop.
  - `Renderer` (`Renderer.cs`) + `Shaders` (`Shaders.cs`): runtime HLSL compilation (`VSMain`, `PSMain`, `PSCursor`, `vs_5_0`/`ps_5_0`), flip-model swap chain (`SwapEffect.FlipDiscard`, `BufferCount = 2`, `B8G8R8A8_UNorm` or `R10G10B10A2_UNorm`), tone mapping (`bt2390`, `reinhard`, `hable`, `aces`), layout modes (`fit`, `stretch`, `top_strip`, `crop_region`).
- **Windowing, Input Lock & UI:** `Win32Window` (`Win32Window.cs`) with process-wide static `WndProc` and a dedicated `WH_MOUSE_LL` thread for `fullscreen_block`; WinForms tray host (`TrayContext.cs`) and `SettingsForm.cs` (German UI strings); single-instance mutex + named event (`Program.cs`).
- **Control & Packaging:** `ControlAgent` (`ControlAgent.cs`, `HttpListener`, default `agent_bind = "+"`, `agent_port = 8788` with `localhost` fallback) serving embedded `web/dock.html`; `UpdateCheck.cs` querying upstream GitHub releases; `publish.ps1`, `install.ps1`, and Inno Setup 6 (`installer/RitschyMirror.iss`, `installer/build_installer.ps1`).
- **Audio:** **Not implemented** in `v1.3.2`.
- **Target Architecture Status:** Future runtime/graphics/UI/audio choices are under evaluation in Phase 2 (`docs/ADR/`). Do **not** assume or document unmerged ADR proposals as implemented code.

---

## 4. Phase 0–2 Guardrails

1. **No Unapproved Upstream Code Mutation:** During Phase 0–2 (Audit, Baseline Benchmark, Architecture & Spikes), do **not** modify upstream `.cs`, `.csproj`, `.ps1`, `.iss`, `web/*`, `app.manifest`, or `mirror_config.json` files on integration branches. Prototype code belongs strictly under `spikes/` and benchmark scripts/results belong strictly under `benchmarks/`.
2. **Ownership Boundaries (Parallel Workstreams):**
   - **Repo/Governance (`repo-ops`):** `AGENTS.md`, `docs/PROJECT_CHARTER.md`, `docs/RISK_REGISTER.md`, `docs/ROADMAP.md`, `docs/STATUS.md`, Git remote/branch hygiene.
   - **Phase 0 Audit (`auditor`):** `docs/UPSTREAM_AUDIT.md`.
   - **Phase 1 Benchmarks (`perf-bench`):** `benchmarks/**`, `docs/BASELINE_BENCHMARK.md`, `docs/TEST_MATRIX.md`.
   - **Phase 2 Architecture & Spikes (`arch-proto`):** `spikes/**`, `docs/UPSTREAM_ARCHITECTURE.md`, `docs/ARCHITECTURE.md`, `docs/ADR/*`, `docs/PERFORMANCE.md`, `docs/COLOR_PIPELINE.md`, `docs/AUDIO_PIPELINE.md`.
   - **Verification (`verifier`):** Read-only review, command re-execution, and gate sign-off.
3. **Preserve Critical Color Correctness Invariant:** Upstream `v1.3.2` established that both DXGI Desktop Duplication and WGC deliver `R16G16B16A16_Float` in **linear scRGB even when the source monitor is in SDR mode** (`Shaders.cs:94-97`, `Renderer.cs:124-130`). Any color-pipeline change must preserve `SrcIsLinear = 1` / `SrcScale = 1.0` / `SrcPeak = 1.0` for SDR sources so midtones are never double-gamma-crushed.

---

## 5. Documentation Map

| File / Path | Purpose | Status / Owner |
|---|---|---|
| `AGENTS.md` | Project governance, stack status, guardrails, verification rules | Active (`repo-ops`) |
| `docs/PROJECT_CHARTER.md` | Mission, objectives 1–10, hardware context, acceptance gates, non-goals | Active (`repo-ops`) |
| `docs/RISK_REGISTER.md` | Technical & security risk register with mitigations | Active (`repo-ops`) |
| `docs/ROADMAP.md` | Phases 0–10 delivery roadmap (preserving root `ROADMAP.md`) | Active (`repo-ops`) |
| `docs/STATUS.md` | Current baseline SHA, remote/fork state, workstreams, blockers | Active (`repo-ops`) |
| `README.md`, `CHANGELOG.md`, `ROADMAP.md` | Upstream user docs, release history, and `v1.x` roadmap | Upstream preserved |
| `docs/UPSTREAM_AUDIT.md` | Phase 0 line-cited audit & startup diagnostic design | Phase 0 (`auditor`) |
| `docs/BASELINE_BENCHMARK.md`, `docs/TEST_MATRIX.md`, `benchmarks/` | Phase 1 host discovery & Scenarios A–H baseline | Phase 1 (`perf-bench`) |
| `docs/UPSTREAM_ARCHITECTURE.md`, `docs/ARCHITECTURE.md`, `docs/ADR/*`, `docs/COLOR_PIPELINE.md`, `docs/AUDIO_PIPELINE.md`, `docs/PERFORMANCE.md`, `spikes/` | Phase 2 target design, ADRs, pipeline specs, and runnable prototypes | Phase 2 (`arch-proto`) |

---

## 6. Verification & Evidence Rules

1. **Evidence-Only Reporting:** Only report file paths, line numbers, symbols, build outputs, and measurements directly observed in inspected files or command output. Never extrapolate or fabricate metrics.
2. **Audit Traceability:** Every defect in `docs/UPSTREAM_AUDIT.md` must include exact file path, line numbers, relevant code, technical cause, reproduction/measurement method, severity (`P0`–`P3`), and proposed mitigation.
3. **Reproducible Benchmarks:** Every measurement must come from a Release build (`-c Release` / `--release`) with documented scripts, sample count, and variance. Any test/hardware scenario blocked or absent on the host must be recorded explicitly as `NOT RUN` with the observed reason.
4. **Compilable Spikes:** Before Phase 2 gate sign-off, prototypes under `spikes/` must build cleanly and pass the focused checks relevant to the change. Record actual compile time, binary size, and working set for the gate; these measurements are not required on every edit.
5. **No PII or Secrets in Artifacts:** Scrub local user directories (`C:\Users\<USER>`), tokens, private serials, and personal usernames before committing any file or posting verification summaries.
6. **Kiểm thử tối thiểu — áp dụng toàn repo (yêu cầu trực tiếp của chủ repo):** Chỉ chạy lượng kiểm chứng nhỏ nhất đủ xác nhận phần vừa đổi và rủi ro thực tế. Ưu tiên build/check có liên quan và một smoke test hoặc regression tập trung khi cần; thay đổi tài liệu chỉ cần review diff và kiểm tra bắt buộc của tài liệu đó. Không mặc định chạy full suite, benchmark, soak test hoặc nhiều vòng review. Không chạy lại kiểm tra đã đạt nếu code, dependency, môi trường liên quan không đổi và không có lỗi mới. Chỉ mở rộng khi kết quả thất bại, có rủi ro cụ thể chưa được kiểm chứng hoặc có gate bắt buộc; ghi rõ phần chưa chạy, không suy diễn thành đã pass. Quy tắc này thay thế mọi mặc định kiểm thử rộng hơn trong repo, nhưng không bỏ qua build/check bắt buộc hoặc làm yếu test hợp lệ.
