# Project Status — Naqex Mirror

> **Last Updated:** 2026-11-29 (Phase 0–2 Initialization)
> **Upstream Baseline:** `https://github.com/RitschyRigz/ritschy-mirror.git` @ `d9ca2cf` (`v1.3.2`)

---

## 1. Repository, Branch & Remote State

| Item | Current Verified State |
|---|---|
| Upstream repository | `https://github.com/RitschyRigz/ritschy-mirror` |
| Baseline commit SHA | `d9ca2cf` (`tag: v1.3.2`, `fix: v1.3.2 — SDR-Quelle wurde massiv zu dunkel gespiegelt`) |
| `upstream` remote | `https://github.com/RitschyRigz/ritschy-mirror.git` (fetch); `pushurl` set to `no_push` (pushes to upstream disabled) |
| `origin` remote | **Unset** (renamed legacy `origin` → `upstream`; `origin` will be set to `https://github.com/Naqex/ritschy-mirror.git` once fork creation/verification succeeds) |
| `main` branch | `d9ca2cf` (`[upstream/main]`, untouched) |
| `develop` branch | `d9ca2cf` (created at baseline; awaiting Phase 0–2 gate merge) |
| Active governance branch | `spike/phase0-2-audit-baseline` (branched from `d9ca2cf`) |

---

## 2. GitHub Fork Status & Blocker

- **Auth check (`gh auth status`):** Authenticated GitHub CLI session over `https` with scopes `gist`, `read:org`, `repo`, `workflow`.
- **Organization check (`gh api orgs/Naqex`, `gh api user/memberships/orgs/Naqex`):** Organization `Naqex` (`https://github.com/Naqex`) exists and the authenticated account holds `active` `admin` membership.
- **Target fork check (`gh repo view Naqex/ritschy-mirror`):** Repository `Naqex/ritschy-mirror` **does not exist** (`GraphQL: Could not resolve to a Repository with the name 'Naqex/ritschy-mirror'`).
- **Fork creation attempt (`gh repo fork RitschyRigz/ritschy-mirror --org Naqex --clone=false --remote=false`):** **BLOCKED** — unsandboxed command execution requires interactive user permission approval, and the prompt timed out after 60s without user response. Per environment policy, the command was not circumvented or created under a personal owner; work continues cleanly on local branches (`develop`, `spike/phase0-2-audit-baseline`).
- **Required resolution:** Approve `gh repo fork RitschyRigz/ritschy-mirror --org Naqex --clone=false --remote=false` (or create the fork under `Naqex` via GitHub UI with parent `RitschyRigz/ritschy-mirror`), verify `gh repo view Naqex/ritschy-mirror`, and add `origin` pointing to `https://github.com/Naqex/ritschy-mirror.git` before pushing `main`/`develop`/topic branches.

---

## 3. Phase 0–2 Workstream Status

| Workstream | Owner | Owned Paths | Status |
|---|---|---|---|
| Git/GitHub & Governance Docs | `repo-ops` | `AGENTS.md`, `docs/PROJECT_CHARTER.md`, `docs/RISK_REGISTER.md`, `docs/ROADMAP.md`, `docs/STATUS.md` | **Committed** on `spike/phase0-2-audit-baseline` (pending verifier sign-off & merge/push) |
| Phase 0 Upstream Audit | `auditor` | `docs/UPSTREAM_AUDIT.md` | Running in isolated worktree (`swarm-auditor-97a44e58`) |
| Phase 1 Hardware & Baseline Benchmarks | `perf-bench` | `benchmarks/**`, `docs/BASELINE_BENCHMARK.md`, `docs/TEST_MATRIX.md` | Running in isolated worktree (`swarm-perf-bench-0e425bc8`) |
| Phase 2 Architecture, ADRs & Spikes | `arch-proto` | `spikes/**`, `docs/UPSTREAM_ARCHITECTURE.md`, `docs/ARCHITECTURE.md`, `docs/ADR/*`, `docs/COLOR_PIPELINE.md`, `docs/AUDIO_PIPELINE.md`, `docs/PERFORMANCE.md` | Running in isolated worktree (`swarm-arch-proto-25f7543b`) |
| Phase 0–2 Gate Verification | `verifier` | Read-only verification across all deliverables | Pending completion of workstreams |

---

## 4. Open Blockers & Unknowns

1. **Remote Fork Creation (`Naqex/ritschy-mirror`):** Pending interactive approval or manual creation under the `Naqex` organization; local branches (`develop`, `spike/phase0-2-audit-baseline`) remain unpushed until verified.
2. **Host Hardware & Capture Topology (Phase 1 Unknown):** Exact CPU, GPU(s), connected monitors, EDID/HDR state, WASAPI audio endpoints, and availability of profiling tools (PresentMon/WPR/OBS/test workloads) are being discovered by `perf-bench`.
3. **Upstream Startup Behavior & Exact Defect Inventory (Phase 0 Unknown):** Exact code-level cause ranking for apparent "do nothing" launches, memory/COM lifetime hazards, and diagnostic patch design are pending `docs/UPSTREAM_AUDIT.md`.
4. **Target Runtime & Stack Decision (Phase 2 Unknown):** Evidence-based comparison between C#/.NET 9, native Rust (`windows-rs`), and native C++, plus D3D11 vs D3D12, UI framework, and WASAPI audio design are pending Phase 2 prototypes and `docs/ADR/ADR-0001..0005`.
