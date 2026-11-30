# Project status — Naqex Mirror

Updated: 2026-12-01. Owner approved executing the Rust/D3D11/WASAPI dual-PC
design, including selected-app return audio over LAN and the existing shared
capture-card/Dell passthrough. Four GPU outputs are occupied. No Computer Use.

Latest owner override: remove LAN encryption/authentication/pairing. Version0.2.0
now uses direct UDP PCM protocolv2, no key or handshake. Both machines must update.
Current checks and codec comparison are in the direct-LAN section of the evidence.

Owner also requested mouse/keyboard sharing and minimal testing throughout the
repo. Root AGENTS.md now scopes verification to the smallest relevant checks.
The native UI integrates Microsoft PowerToys Mouse Without Borders as an external
provider; setup and pairing: [input sharing](../spikes/naqex-mirror/INPUT_SHARING.md).
This does not establish a working two-PC connection or a measured latency win.

## Current checkpoint

**Runnable native prototype implemented; hardware acceptance remains incomplete.**
Source and build entrypoint: [native prototype](../spikes/naqex-mirror/README.md).
Exact checks, measurements, review fixes, limits and resume steps:
[implementation evidence](NATIVE_IMPLEMENTATION.md).
Accepted routing and constraints: [design record](REWRITE_PROPOSAL.md).

| Area | Current evidence / remaining gate |
|---|---|
| Upstream audit | `docs/UPSTREAM_AUDIT.md` integrated; findings remain static evidence |
| Baseline | Unmodified upstream Release build succeeded, hashed; game-workload comparison NOT RUN |
| Rust build/checks | Release build, clippy with warnings denied, 26 current tests passed |
| Video | DXGI/WGC implementation; bounded live display capture/present smoke passed; no receiver colour/performance acceptance |
| Audio Windows | Native process capture smoke passed; default-HDMI duplicate guard exercised; full bridge listening pending |
| Audio LAN | Direct PCM UDP, no pairing; packet/order/stall/restart/localhost tests passed; laptop deployment pending |
| Native UI | Settings/tray lifecycle smoke passed; visual/keyboard/DPI acceptance pending |
| Mouse/keyboard | PowerToys provider launcher and per-user setup; laptop pairing and two-PC control pending |
| Independent review | Initial native revision reviewed; later direct-LAN change has local tests/self-review, not a new independent sign-off |
| Packaging | Portable prototype under ignored `spikes/naqex-mirror/target/release/NaqexMirror-kit`; no installer/release |

Phase0-2 gate verification remains open. Do not claim hotplug recovery, stable
saved identities, HDR correctness, lower game overhead or long-run synchronization
on these results alone. Upstream runtime, license, history and docs are preserved.

## Repository state

- Baseline `d9ca2cf` / `v1.3.2`; root `main` and `develop` remain at baseline.
  Work continues on `spike/phase0-2-audit-baseline`.
- `upstream` is `https://github.com/RitschyRigz/ritschy-mirror.git`, pushurl
  `no_push`. Owner requested publishing to the Naqex organization. The public
  fork `https://github.com/Naqex/ritschy-mirror` was created and verified against
  its upstream parent; `origin` now points only to that verified fork. The remote
  `main` was verified at baseline `d9ca2cf` before publishing the topic branch.
- Earlier Phase2 proposals at `5dcfef7` on `swarm-arch-proto-25f7543b` remain
  reference evidence. Its Accepted headings do not establish a passed hardware
  gate. Old worktree labels are not proof workers are currently running.

## Laptop connectivity

On 2026-12-01, noninteractive authenticated SSH `hostname` succeeded over both
the configured LAN and Tailscale aliases, returning the same laptop identity.
Tailscale initially lacked a trusted host record. Its expected Ed25519 host key
was obtained through authenticated LAN SSH, pinned in local known_hosts, then
verified by a successful Tailscale SSH connection with StrictHostKeyChecking=yes.
No SSH service, firewall or remote configuration was changed. Earlier service
screenshots/timeouts are historical; the current SSH blocker is cleared. This
connectivity check does not establish deployment or two-PC audio/input acceptance.

## Immediate continuation

1. Laptop SSH is available over LAN and Tailscale. Continue portable deployment
   and Mouse Without Borders pairing through the established SSH route; do not
   reinstall or repair the already reachable SSH service based on older screenshots.
2. Confirm OBS uses USB3 digital audio, not Microphone Array. Listening/recording
   recognizable HDMI content is still pending.
3. Put gaming default playback on USB speakers before enabling the bridge; current
   observed default Dell HDMI is deliberately rejected to prevent duplicate audio.
4. Select current displays/apps per session; verify target mode (observed
   1280x720SDR, not1080p60). Complete two-PC/HDR/game/soak gates in the evidence
   document before replacing the old app.
