# Project status — Naqex Mirror

Updated: 2026-12-12. Owner approved executing the Rust/D3D11/WASAPI dual-PC
design, including selected-app return audio over LAN. After the PC upgrade,
capture card and Dell now use separate outputs; the old passthrough constraint
no longer applies. Current main selection is HDR display3 → SDR HD TO USB
display2. The capture card's Windows display/audio endpoints disappeared and
reappeared during the latest checks. Both PCs now run 0.5.23 hidden; no UI errors
were reported, and the laptop's embedded OBS preview is alive. No Computer Use.

The current native source version is 0.5.23. The executable embeds the upstream
multi-size icon and product/version metadata; window/taskbar/tray icons share that
artwork at the current DPI. Desktop/Start Menu shortcuts reference the app icon,
and the portable kit includes ICO/PNG artwork. Deployment and resource checks
ran in background with the app kept hidden.

Version 0.5.23 adds live pipeline metrics. The gaming PC counts successful HDMI
window presents each second. On the streaming PC, opening Hình ảnh starts a
one-second sampler over the existing OBS WebSocket; it reports configured card
mode, OBS render FPS/drop percentages, canvas/output resolution, OBS CPU/RAM and
encoded bitrate only while streaming or recording. Sampling pauses while the app
is hidden or another page is open. See the implementation evidence for the
distinction between configured and measured rates and the remaining hardware
acceptance limits.

The 0.5.18 audio selector refreshes Windows playback endpoints when opened and
before starting HDMI or LAN audio, and explains when the saved endpoint is
missing. Version 0.5.19 keeps that refresh, shows a missing-device label even
when another HDMI output exists, and re-enables/redraws the two gain sliders on
the audio page and after endpoint refresh. This avoids implying that a different
display's NVIDIA audio output is the capture-card output.

At the 0.5.19 check, both PCs ran hidden. The gaming PC's latest inventory again lists
`HD TO USB` display and audio; the saved HDMI selector resolves to that endpoint,
while USB speakers remain the local listening output. Windows had reported the
endpoint absent earlier in this repair, so the intermittent enumeration remains
the hardware-side cause to watch. The laptop status confirms hidden mode, the
embedded OBS preview alive, and present `USB3 Video` / `USB3 Digital Audio`
capture devices. Its playback-output list shows Realtek only; the USB3 audio pin
is a capture input, not another playback speaker.

Version 0.5.19 Release build and formatting checks passed. The configured bridge
diagnostic returned a specific unavailable-device message during the earlier
endpoint outage. The 0.5.19 runtime snapshots confirmed both versions, hidden windows,
no UI errors, and the restored capture-card selection. The audio bridge remains
stopped; no new audible loopback check was run.

The 0.5.17 status snapshot derives its active/ready text from worker state, so a
hidden app no longer reports "Sẵn sàng" while a video or audio worker is running.

The 0.5.16 PC-upgrade repair refreshed stale monitor identities (HDR source
DISPLAY3 → SDR capture display HD TO USB) and the capture-card audio endpoint.
The UI now labels unnamed displays plainly, and `--audio-status` includes the
current error text. Hidden runtime status confirmed 1920 × 1080 HDR → SDR output,
the selected HD TO USB audio endpoint, no worker error, and the saved gaming-PC
startup preferences. The separate streaming-PC receiver was disconnected during
this check.

The 0.5.14 local monitor profiles are available
in Màn hình and the tray menu: save a Windows arrangement, apply it, then keep or
revert within 20 seconds. Stable monitor identities and a temporary independent
rollback process protect the switch. The initial presets are the current full
layout and primary-display-only; only same-layout keep/revert transactions were
exercised. Windhawk portable and Taskbar multi-tray now supply native tray/control
center controls on secondary gaming-PC taskbars. The owner confirmed they appear
and work. Logging is off; a current-user Startup entry is present. See the native
implementation evidence for scope and verification limits.

The 0.5.13 stale startup display lists now
refresh on Windows display changes and when opening a display selector, retaining
stable source/target identities. The missing HDR display 3 was reproduced as a
cached-list issue and is now present in the running gaming-PC UI inventory.

The 0.5.12 roles are displayed as Máy gaming
and Máy streaming, retaining the existing serialized role values. The streaming
video page fits compact/wide controls above the embedded image. Fullscreen is
excluded at the owner's request. Each machine's fixed footer reports its own
Mirror process CPU/RAM/GPU/dedicated/shared memory;
Settings adds private committed memory. Sampling pauses in tray/minimized state
and excludes OBS, whose resource usage belongs to its own process.

The 0.5.11 HDMI audio selector includes
only endpoints Windows classifies as display audio, so USB speakers cannot be
selected as the capture HDMI destination. The local repair reselected the current
HD TO USB endpoint and retained USB listening, gain and startup preferences.

The 0.5.10 update keeps the HDMI FPS label aligned
with its selector, startup status names missing devices, and an idle LAN receiver
shows that it is waiting for the secondary PC. The local PC-upgrade repair
reselected capture HDMI audio, restored USB default playback, and replaced a
stale local IP bind. The 0.5.12 deployment also corrected the laptop's saved return
destination to the current gaming PC address; the receiver now gets packets.
Fresh listening acceptance was not repeated.

The 0.5.9 hardening pass preserves causal
worker errors, waits for saved audio apps at startup, limits multi-app mix peaks,
discards stale source PCM after sender stalls, and preserves remaining mute
recovery work without overwriting outputs already restored. Configuration I/O is
bounded and atomic; missing saved OBS sources survive refresh. Preview loss and
multiple OBS processes are handled, and HDMI teardown restores only resolution
while retaining later Windows display layout/format changes. Focused evidence
and explicit remaining limits are in `docs/NATIVE_IMPLEMENTATION.md`.
Audio transport/mixing now uses scoped MMCSS and the sender's high-resolution
5ms clock. The final short receiver window had zero drops, concealment,
rebuffering and playback underruns; this is not multi-hour acceptance. The same
0.5.9 executable was deployed on both PCs with saved preferences retained.
The laptop retained 0.5.9 until this 0.5.12 update; main was on 0.5.11.

The 0.5.8 update puts capture presets above preview,
explicit input/HDMI resolution and OBS-configured resolution/FPS are shown,
image filter presets no longer overwrite HDMI FPS, and stopped audio status is
visible. WGC borderless permission is requested without blocking capture; the
host initially returned DeniedByUser; after the owner enabled Windows permission,
it returned Allowed and the owner confirmed the yellow border was gone and
receiver presets visible. Main now has a separate supported HDMI resolution
selector; a real 720p switch/stream/restore trial passed, default remains native.

The 0.5.7 audio update adds 1ms loss/recovery fades,
a linked stereo boost limiter and visible/on-demand counters. PCM16 UDP, manual
30ms jitter setting and renderer scheduling remain unchanged; no Opus/adaptive
jitter is claimed. Focused tests and a short real two-PC trial completed; see
the evidence for observed skips, drops and idle-tail counter limits.

The 0.5.6 capture presets include
720p60, 1080p30 and 1080p60 (plus legacy 720p30/keep); all three were exercised
on the actual receiver, with source screenshots and OBS mode logs, then restored
to the original 1080p60. Preset preferences autosave; HDMI/Dell and OBS stream
output settings are independent.

The 0.5.5 update adds a single-pass HDR highlight shoulder
that preserves lower/mid tones and brighter diffuse whites; GPU readback and a
bounded display3→display4 run passed. The main profile selects the new mode;
legacy operators remain available. No game-FPS or calibrated card-range claim
is made. The return-audio application picker
now shows friendly application names and window titles, prioritizes visible apps,
and supports search without dropping hidden selections. Playback gain now reaches
300%; preview on/off is remembered; the secondary sender can temporarily mute
its local playback outputs while preserving process-loopback capture. Release build and UI
smoke passed on both PCs; the same binary is deployed to each.

Return-audio scheduling/burst handling
is corrected; a real two-source2007packet trial had0drops/invalid/rebuffers, and
the owner confirmed clear USB-speaker sound. Embedded OBS preview is restored,
and the active laptop Simple profile now uses QSV H.264 for streaming/recording.
The owner paused the experimental
per-monitor MWB edges after keyboard problems in the live trial. The controls
are hidden and the worker cannot start, even from saved enabled state. Standard
MWB is restored. It retains
automatic saving/restoration, image controls,
multi-app/system audio and embedded OBS preview, alongside Windows startup,
hidden startup and close-to-tray preferences. It retains the owner-requested direct
UDP PCM protocolv2 from0.2.0, without an audio key or handshake.
The0.4.1 update prevents wheel input from changing closed field values, refreshes
the complete child tree after layout and skips unchanged OBS preview sizes.
Scrollbar dragging batches child movement without recalculating layout/range;
the owner confirmed the white flashes are gone.
Current checks and codec comparison are in the direct-LAN section of the evidence.

Owner also requested mouse/keyboard sharing and minimal testing throughout the
repo. Root AGENTS.md now scopes verification to the smallest relevant checks.
The native UI integrates Microsoft PowerToys Mouse Without Borders as an external
provider; setup and pairing: [input sharing](../spikes/naqex-mirror/INPUT_SHARING.md).
Two-PC input connections are established; hands-on pointer/keyboard acceptance
and any latency/performance comparison remain pending owner feedback.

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
| Rust build/checks | v0.5.2 Release build,10focused transport tests and desktop smoke; earlier results are historical |
| Video | Physical inventory corrected for DPI: source3/output4 both1920x1080, HDR→SDR path; bounded live smoke passed, no HDR chart/game performance acceptance |
| Audio Windows | USB is now console/media default; three-second HDMI bridge startup/shutdown passed; receiver HDMI listening pending |
| Audio LAN | Same v0.5.2 binary deployed; two-source live trial received2007, drops0, invalid0, rebuffered0; owner confirmed clear USB sound |
| Native UI | v0.4 autosave, stable selections, desired-state restoration; embedded OBS preview verified on laptop and owner confirmed normal picture; focused layout/lifecycle smoke passed on both PCs |
| Mouse/keyboard | Existing PowerToys paired, bidirectional TCP15101 established; hands-on control/smoothness pending owner feedback |
| Independent review | Initial native revision reviewed; later direct-LAN change has local tests/self-review, not a new independent sign-off |
| Packaging | Portable prototype under ignored `spikes/naqex-mirror/target/release/NaqexMirror-kit`; no installer/release |

Phase0-2 gate verification remains open. Do not claim hotplug recovery,
HDR correctness, lower game overhead or long-run synchronization
on these results alone. Upstream runtime, license, history and docs are preserved.

For the0.5 iteration the owner switched off the laptop and authorized continuing
local work. Geometry/packet/provider-restore checks passed (3focused tests), and
local UI lifecycle/scroll smoke passed. The prepared main config selects below
display4/right of display3 but keeps custom edges disabled, leaving MWB unchanged.
Current diagnostic execution exposes only `WinDisc` to WinForms and no DXGI
display/audio outputs, including through the temporary interactive task. The
saved identities are retained. Physical edge resolution and the read-only DDC
probe cannot complete here; this is not evidence that the card lacks DDC/CI.
Laptop deployment, UDP handoff/positioning, pointer feel and hardware power tests
are NOT RUN for this iteration. No laptop polling, firmware, driver, encoder,
display-mode or broad system configuration changes were made after it shut down.

The subsequent online trial connected SSH, MWB TCP and control UDP, but two-way
edge acceptance failed and the owner reported keyboard symptoms. Both desktops
now have custom edges disabled/hidden and standard Easy Mouse restored to1.
Key-up recovery left Ctrl/Alt/Shift/Win released on both desktops; no UDP48082
endpoint remained. Other image/audio settings and enabled states were preserved.
OBS was not restarted/reconfigured during rollback. Live handoff is not accepted.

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
initial connectivity check preceded the deployment trial below.

## Deployment trial — 2026-12-01

The portable native executable was transferred through SSH/SCP and its SHA256
verified on laptop against the local build. Laptop location is per-user under
`%LOCALAPPDATA%/Programs/NaqexMirrorPortable/0.2.0-199EBC19/NaqexMirror-kit`.
Both desktops now have a Naqex Mirror shortcut with explicit local role/network/
audio configuration. Configs, keys, logs and endpoint identities remain local.
Neither desktop app auto-starts mirror or audio. No recurring task/service added;
temporary interactive deployment tasks were removed after use.

SSH runs outside the interactive desktop: DXGI inventory there failed with
0x887A0022. A temporary task using the already logged-in user's Interactive token
resolved this; desktop inventory/UI smoke passed. The normal-start launcher now
shows settings instead of inheriting a hidden-window startup flag.

The owner approved UAC for peer-scoped Private-network firewall rules. The final
input rule uses TCP15101 (control); the initial TCP15100 rule was corrected on
both PCs after inspecting upstream source. Clipboard/file sharing remains off.
Audio receive uses UDP48080 on the gaming PC. Existing laptop PowerToys was
preserved; SameSubnetOnly was disabled because its old setting rejected the peer
despite the explicit LAN mappings. Input sockets are established in both directions.
See the [trial evidence](NATIVE_IMPLEMENTATION.md#deployment-trial--2026-12-01).

## Immediate continuation

Daily-use paths are deployed; current image/audio enabled states are preserved.
Custom MWB edges remain paused and must not be retried without a new owner request.
Remaining acceptance is hardware/workload-specific: HDR chart comparison, physical
HDMI sound/A-V offset, a real Discord call and longer sync/game-load measurement.
The short LAN listening trial and encoder-profile verification do not establish
those gates. Dell-only software power is unavailable through the tested DDC path;
use its physical button and verify HDMI continuity separately if needed.
