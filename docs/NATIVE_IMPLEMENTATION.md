# Native prototype implementation and verification

## Version 0.5.15 — executable, window and tray identity, 2026-12-07

The Rust executable now embeds the existing upstream `assets/app.ico` rather than
using Windows' generic application icon. The icon group contains 16, 32, 48, 64,
128 and 256px images. Native window/taskbar icons and the tray use the same artwork,
with owned large/small handles sized for the window's DPI. On a DPI change the
window/tray references are replaced before old handles are destroyed. This adds
no timer, worker, network request or work to the capture/audio frame paths.

A standard Windows resource build step adds ProductName, FileDescription and
Cargo-derived file/product version metadata, retaining RitschyRigz and MIT credit.
It uses Windows SDK `rc.exe`; GNU linking additionally converts the resource with
the installed .NET Framework `cvtres.exe`. `RC`/`CVTRES` overrides are supported;
no Rust crate or runtime dependency was added. The portable kit includes the
original ICO and PNG under assets/. Existing upstream assets are unchanged.

Verification: GNU Release build passed in 35.86s. Windows resource inspection
confirmed all six embedded icon sizes and product version 0.5.15; the running
hidden window exposes 20px/40px icons at its current DPI. The app reports no UI or
audio-worker error, and saved monitor profiles remain intact. The gaming PC was
updated in background; its desktop shortcut now references the executable icon,
and a current-user Start Menu shortcut was added. Shell change notifications
target only these files; Explorer was not restarted and the global icon cache was
not cleared. No visible UI smoke, graphics benchmark or laptop update was run.

## Version 0.5.14 — display profiles and native taskbar tray integration, 2026-12-07

The new Màn hình page stores up to eight named local monitor profiles in the
existing atomic config file. A profile captures the active Windows display set,
desktop positions (including the primary source at 0,0), orientation, source
resolution, refresh rational and target signal timing. Applying a profile enables
only its listed screens; other outputs are logically disabled on the Windows
desktop, not physically powered off. This first version captures an existing
Extend arrangement rather than adding a second drag-and-drop display editor;
Cấu hình Windows opens the native editor, then Lưu hiện tại captures it. Duplicate
layouts are rejected. DPI, HDR toggles and application-window positions are not
captured or modified by this feature.

Profiles use monitor device identities, not persisted GDI display numbers or
adapter LUIDs. Each apply resolves the currently available paths, reserves active
sources before inactive outputs, reconstructs source/target modes and calls
SetDisplayConfig with SDC_VALIDATE before any change. Missing devices or an
unsupported mode fail without disabling the rest of the desktop. The Windows
settings database is updated only after Giữ bố cục. Current identity still depends
on the physical connection; moving a monitor to another port may require saving
the profile again. API behavior is described in Microsoft's
[SetDisplayConfig reference](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setdisplayconfig).

A short-lived independent instance of the same Rust executable owns the original
CCD topology while applying a profile. It reverts after 20 seconds without
confirmation, on explicit Hoàn tác or when the parent's pipe closes. Broken
stdout during initial confirmation also causes rollback. Mirror exposes the
confirmation window on the new primary screen. Video and HDMI bridge jobs stop
before switching and resume afterward if their saved endpoints are available;
LAN audio is not stopped. The tray menu lists saved profiles for quick switching.
No new permanent polling worker or service is added for monitor profiles.

On the gaming PC, the approved taskbar integration uses signed Windhawk 1.7.3
portable plus the MIT-licensed Taskbar multi-tray 1.4.0 by EDM115. The upstream
mod source at `f6470005e136cc0a0aec0119553f48ef2b7d313f` was compiled locally with
Windhawk's bundled native compiler. It targets only Explorer and ShellHost, with
`monitorMode=all`, `components=all`, `componentsScope=copiedTaskbars`; the primary
tray remains native. Windows multi-monitor taskbars show all application windows
and inherit the primary grouping setting. The portable app is under the current
user's Programs directory, with a current-user Startup shortcut. No service,
replacement taskbar or mod source/binary is bundled in Mirror's portable kit.
The page's Taskbar · Windhawk button opens its controls. See the official
[mod description](https://windhawk.net/mods/taskbar-multi-tray) and
[engine release](https://github.com/ramensoftware/windhawk/releases/tag/v1.7.3).

Verification: GNU Release build and the app-owned UI smoke passed, including
saving/reloading/deleting a real current profile using a temporary config without
changing Windows topology. Current five-display CCD reconstruction passed Windows
validation. Two same-layout watchdog transactions exercised explicit keep and
parent-pipe closure/revert, with desktop identities, positions and dimensions
unchanged afterward. Initial local presets are Đầy đủ (hiện tại) and Chỉ màn chính.
The latter has not been applied during testing, to avoid moving the owner's open
windows. A physical disable/re-enable, missing-cable rollback, new login after
adding the Windhawk shortcut and gaming FPS/latency benchmark were not run.

On Windows build 26300.9974, diagnostic mod output showed successful initialization
in Explorer/ShellHost, tray/control-center layout and hit testing on primary and
secondary taskbars. After a host reboot during implementation, the portable app
was started again and its user Startup entry was added. The owner subsequently
confirmed tray icons/hidden-icons/control-center availability and working menus
on secondary taskbars. Mod diagnostic logging is disabled for normal use. Its
separate process had about 14 MiB working set in one snapshot; this excludes mod
cost inside Explorer and is not a performance comparison.

Backups of the previous executable/config and prior multi-monitor registry values
are local and excluded from Git. To undo taskbar mirroring, disable Taskbar
multi-tray in Windhawk; exiting Windhawk also unloads it. Remove its own Startup
shortcut to stop future launches. Downgrading Mirror also requires restoring its
matching config backup, because earlier versions reject the new profile field.
Profiles and taskbar integration were deployed only to the gaming PC in this pass.
The owner's subsequent workflow preference requires background build/test/update
runs. The new `--background` launch override starts in the tray without altering
saved startup preferences and does not activate an already-running instance.
On-demand UI status exposes actual window visibility. Future routine deployment
uses this override and redirected logs; visible UI smoke is reserved for explicit
interactive verification, rather than run during ordinary updates.
Final background-start and repeated-instance probes both reported
`window_visible=false`, `usage_sampling=false` and no UI/audio worker error.
The final Release build completed in 26.00s; executable size is 1,551,360 bytes,
SHA-256 `6B896C2B2482821962A6619AA1A857D13C681CC84890FE5B3320F18BAE55002B`.

## Version 0.5.13 — refresh stale display selectors, 2026-12-07

Reproduced on the gaming PC: the live UI listed four outputs, omitting the HDR
display 3 and retaining stale Dell dimensions, while a fresh DXGI inventory and
Windows monitor inventory both reported five active screens. The existing Refresh
action immediately restored display 3 and current dimensions. The UI cached its
startup inventory without handling subsequent Windows display changes.

Display selectors now re-enumerate just the displays before their dropdown opens.
WM_DISPLAYCHANGE also schedules a coalesced refresh after 750ms, deferred while a
display dropdown is open. An unchanged inventory does not rebuild the controls.
Pending source/target selections are captured against the old rows and restored
by stable monitor identity before rendering the new rows. This does not change
Windows display configuration, restart workers, poll the inventory continuously
or refresh audio/application catalogs. On-demand status now includes the cached
display names, labels, dimensions and HDR flags, without private monitor IDs.

GNU Release build passed. The app-owned UI smoke passed, including a focused
regression that removes a real display from the cached inventory, opens the
source dropdown and verifies recovery of its saved identity, retention of the
target and an unchanged selection on reopening. Version 0.5.13 was deployed to the
gaming PC; its running status lists all five displays, including HDR display 3,
with no UI error. No physical disconnect/reconnect or laptop deployment was run
for this fix; laptop remains on the previously deployed version.

## Version 0.5.12 — responsive embedded preview and process usage, 2026-12-06

The secondary video page now lays out source, resolution/FPS and buffering in
three columns when wide, or two compact rows when narrow. Preview start/stop is
immediately above a projector that fills the remaining viewport.
The earlier fixed 240px top area and bottom margin are removed. A small viewport
may still need scrolling when controls plus the minimum preview cannot fit.

There is no new fullscreen button or borderless preview mode, per the owner's
revised scope. The existing legacy maximize-window preference is preserved.
Preview keeps the same embedded OBS projector, without a new window, video copy
or codec. Roles are displayed as Máy gaming / Máy streaming, while configuration
values remain `gaming` / `secondary` for compatibility.

Each machine's fixed resource footer measures only its local Mirror process;
no peer-usage telemetry is sent over LAN. CPU is the delta of
kernel+user process time, normalized across active logical processors. RAM is
working set; Settings also shows private committed bytes. GPU is the busiest
reported process engine across adapters; dedicated and shared GPU bytes are sums
of that PID's GPU Process Memory counters. This follows the Windows process GPU
counter model, not a vendor overlay:
[GPU counter semantics](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/),
[wildcard PDH results](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhgetformattedcounterarrayw).

PDH runs on one worker at 1Hz, with exact-PID wildcard queries, bounded/aligned
result buffers and a single pending snapshot. It blocks without sampling while
the app is hidden/minimized; resuming primes new CPU/GPU intervals. No system
timer, process-priority, driver, external service or additional crate is installed.
Unavailable GPU samples remain null/`—`; an actual zero stays zero. The on-demand
JSON includes the numeric resource snapshot and sampling-active state. OBS is a
separate process and is explicitly excluded from Mirror's figures. These metrics
are observations, not a claim that instrumentation or preview has no cost.

Verification: final GNU Release build completed in 22.32s; executable size
1,342,976 bytes, SHA-256
`A0B2EDE9935675C0F7FDEC345CEEE687E240A81B15118B079E004CB6077B954A`.
The focused CPU-normalization/missing-GPU unit test passed. Final app-owned UI
smoke passed on both PCs, including actual compact/wide window rectangles,
preview bounds, scrolling, selectors and tray lifecycle. Both installations now
run the matching 0.5.12 executable. Laptop preview is alive with OBS configured
at 1920x1080/60; main video presents frames and LAN audio receives packets without
a reported worker failure. The laptop's saved return destination was corrected
to the gaming PC's current address; gains and startup preferences were retained.

Local CPU/RAM samples are numeric on both PCs. Main process GPU/memory counters
are numeric; laptop Windows GPU providers exist but return no samples for the
Mirror PID, shown as null/dashes. Hidden-startup sampling was checked during this
update before the final fullscreen removal; sampler code was unchanged afterward.
No new listening acceptance, game frame-time comparison, cross-GPU trial or soak
test was run. OBS usage is not included in these process counters.

## Version 0.5.11 — prevent USB-speaker selection as capture HDMI, 2026-12-06

The error screenshot had USB speakers selected for both HDMI destination and
direct listening. The saved local config confirmed the identical endpoint IDs.
The old guard checked whether the selected HDMI endpoint was the default before
checking whether it equaled the listening endpoint, giving a misleading message
to change the default even though USB speakers were already the default.

The bridge now reports identical endpoints first, then requires a Windows display
audio endpoint. Device inventory reads `PKEY_AudioEndpoint_FormFactor` and marks
`DigitalAudioDisplayDevice` (HDMI/DisplayPort). The HDMI picker filters by that
metadata, with a separate row-to-device-index mapping when reading the selected
value. Listening output keeps its full list. A missing/unknown display-audio
classification is not guessed from a friendly name or replaced with USB speakers.
This is a hardware HDMI bridge constraint; no codec, routing engine or gain was
changed. On-demand status now reports the two visible output labels.

The local repair backed up the config, stopped the app through its own quit
command, selected the unique active HD TO USB endpoint and restarted the app.
USB listening and the owner's160%HDMI/50%return gain were retained. The capture
endpoint ID had changed since the previous repair; no private IDs were committed.
Before the UI update, the repaired running bridge reported5113919captured and
5114400rendered frames without worker/UI failure; this verifies the main-PC
pipeline, not audible reception on the secondary PC.

Focused regression `bridge_reports_same_output_before_default_device_warning`
passed. Native UI smoke passed, including USB exclusion, filtered-row save mapping,
no guessed replacement for an invalid saved HDMI ID and the existing lifecycle
checks. Final Release build34.39s, executable1298944bytes, SHA256
`E58C2C801864254C24513B47ECF67F4DC21773646CF981603C2641B0756CAEB2`.
Deployed0.5.11 reported visible HDMI label `HD TO USB (2- NVIDIA High Definition
Audio)`, default USB listening, gain1.6/0.5,798719captured/798720rendered frames
and no UI/worker error. Main video remained active at1920x1080. Receiver-side
audio was not listened to in this pass. No unchanged full suite or benchmark.

## Version 0.5.10 — PC-upgrade selections and video controls, 2026-12-06

The screenshot showed a displaced HDMI FPS label and a generic saved-source wait
while both video selectors were valid. These were separate causes. The video-page
offset shifted the FPS label at y313 but left its selector at y308; the offset is
now restricted to the lower image controls and the video start/state/cursor group.
Native UI smoke checks the actual label/selector rectangles at96/144/192DPI.

Startup readiness and its visible missing-source list now use the same function.
Missing HDMI, listening output, source display/window, target display and selected
audio apps are named individually; missing outputs in different jobs are deduped.
Disabled jobs do not show a wait. A running gaming receiver without current packets
shows `Đang chờ máy phụ`. The on-demand snapshot adds UI status/has_error fields.
No automatic reassignment by similar device names was introduced.

On the upgraded main PC, display3 was1920x1080HDR and display2 was the separate
1920x1080SDR `HD TO USB` capture output. Dell no longer shares its output.
The saved capture-audio endpoint no longer existed, default playback was a Dell
endpoint, and the saved UDP bind referenced the previous local IPv4 address.
The repair backed up config/executable, remembered the selected display pair,
selected the unique active `HD TO USB` audio endpoint, restored the already saved
USB speakers as console/media default, and bound the receiver to0.0.0.0 at its
existing port so a future local DHCP change does not invalidate the bind. The
configured sender address/port filter and existing firewall rule were retained.
All machine IDs and address values remain in ignored local deployment files.

A 3s Release video diagnostic on the current display3→display2 pair presented
85frames/67idle checks at1920x1080; WGC borderless permission returned Allowed.
A separate3s HDMI bridge diagnostic captured142079frames and rendered143520,
with zero capture-queue drops. Its1920underrun frames include startup; these
counters are API progress evidence, not human listening or receiver acceptance.
After restoring the desktop app, video, HDMI audio and LAN receiver jobs were
present and reported no failure. The laptop was off by owner confirmation, so
receiver-side picture/audio and the laptop's stored gaming-PC peer address could
not be checked or changed. No Computer Use, input-sharing or driver changes.

Final Release build passed in1m08s; executable1293312bytes, SHA256
`C3312DDC7DD9F1E7778100149ECEB9B776A89D7DAECFCB1FDDA95ECA40907477`.
Native UI smoke passed, including missing-HDMI/listening-output recovery labels,
disabled-job handling, actual FPS label alignment at96/144/192DPI and the existing
autosave/scroll/tray checks. The deployed0.5.10 snapshot reported no UI/worker
failure,1011presented frames at1920x1080,1818719captured audio frames and1819680
rendered frames. The UDP receiver was bound to its configured port and waiting
without a sender; no LAN packet delivery was claimed. Startup/hidden preferences
were preserved. No unchanged audio suite, benchmark or reboot was repeated.

## Version 0.5.9 — native lifecycle and audio hardening, 2026-12-02

The pass covered the active Rust capture/render, WASAPI, UDP, configuration,
supervisor and desktop/OBS lifecycle paths. The paused per-monitor input feature
and preserved upstream application were not changed.

- Worker cancellation is distinguished from a sibling-triggered stop. A source
  error is retained even if a disconnected sink reports first; an unexpected
  successful worker exit is now a failure instead of silently stopping the job.
- Saved app capture can start before that process exists, then wait/rebind using
  the saved executable identity. Each newly found PID is revalidated. Gaming
  startup waits for the saved listening endpoint rather than consuming its only
  startup attempt while that endpoint is unavailable. Device loss during an
  established session still requires manual restart.
- Multi-app summation no longer hard-clips samples. The existing linked stereo
  limiter now also handles the mixer output with instantaneous attack and 50ms
  release, preserving stereo ratios. Single-app audio and playback gain at or
  below 100% retain their bypass. No additional audio buffer or codec was added.
- When sender cadence skips slots, the corresponding source PCM is discarded,
  including partial/carry blocks, instead of retaining a stale FIFO backlog.
  This trades that already-late sound for bounded latency. Receive/render queue
  limits and the UDP packet format remain unchanged. Sender assembly now drains
  available PCM at each high-resolution 5ms deadline. It no longer depends on a
  timed channel wait, or wakes separately for input and packet transmission.
- Sender, receiver and timed multi-app mixer now register with the same scoped
  Pro Audio MMCSS guard already used by WASAPI workers. Registration is reverted
  on worker exit; no global timer or process-priority setting is changed.
  Renderer underrun counters are accumulated once per buffer instead of doing
  an atomic update per silent sample frame.
- Partial mute recovery removes successfully restored endpoints from the pending
  journal. A disconnected endpoint no longer causes a later recovery attempt to
  overwrite the user's subsequent mute edits on outputs already restored.
  Remaining entries are atomically rewritten. Windows end-session requests
  restore mute leases before returning, and State drop cancels all jobs first.
- Config reads stop at 64KiB + 1; saves enforce the matching size limit before
  touching the previous file. Temporary names distinguish writer processes and
  failed saves clean up their temporary file. A configuration that cannot be
  loaded on next launch cannot replace the previous valid save.
- Missing saved OBS source names survive refresh/autosave. Projector discovery
  considers all running OBS processes rather than assuming the first owns the
  WebSocket connection. A dead embedded preview is cleared and can be reopened.
  Existing stopped-preview preferences remain stopped after deployment.
- Stable monitor restoration clears stale GDI display names when the selected
  identity is absent. HDMI teardown restores only width/height; it retains later
  display position edits and skips restoration if size, refresh, bit depth,
  orientation or scan flags changed externally. Forced termination can still
  leave the temporary mode until Windows/the app resets it.

Focused checks: eight hardening regressions plus five relevant existing checks
passed (13 distinct tests): source-start waiting/bounded stop, causal error races,
unexpected exit, partial mute retry, mix limiting, stale PCM skip, config size,
display-mode comparison, unity/boost limiter, direct sender/loopback UDP shutdown and existing
supervisor gain/error behavior. Native UI smoke passed on both PCs, including
missing-source autosave and existing scroll/DPI/tray checks. A 3s real main HDMI
720p trial presented33frames/69idle checks and restored1080p; WGC permission
remained Allowed. Embedded receiver preview became alive with two existing OBS
processes. The final 10s real speech-source sender trial captured478799frames,
sent2005packets with zero skipped send slots, capture-queue drops or invalid packets.
Main continued receiving/rendering; this pass did not obtain a new human listening
confirmation or establish long-run quality.

The extra audio scheduling work followed a concrete diagnostic failure: an
uninterrupted initial receiver window reported194drops,11rebuffers and228792
underrun frames, while10pings returned1–3ms with no timeout. Ping does not exclude
network jitter. After scoped MMCSS priority, a short receiver window had zero
drops/rebuffers/underruns but14concealed blocks, matching sender skips. After
replacing the timed channel wait with the high-resolution send deadline, the
final approximately10s receiver window accepted2018packets with zero drops,
concealment, rebuffering and underrun frames. A separate approximately10s sender
window sent2011packets with zero skipped slots. That sender window captured no
app frames (waiting for the saved app), so it verifies cadence, not audible
quality. These are short diagnostic observations, not a controlled throughput,
CPU, latency, Wi-Fi or multi-hour benchmark.

Final Release build completed in36.16s, executable1286656bytes, SHA256
`38A4C25B884F1AC52BE0E979386C1592640D15CAA7A530D9EC2B2B9E03A8B88F`.
The same executable is deployed on both PCs and both respond. Laptop source,
gain, capture, preview, mute and networking preferences were compared with the
pre-update saved configuration and retained. Preview is stopped as saved; LAN
audio is enabled. Temporary interactive deployment/test tasks were removed.

The initial strict clippy probe found five existing style lints (manual div-ceil
in paused edges, chunk syntax, two UI helper argument counts and a collapsible
if). It was not a successful lint gate and did not establish a correctness
defect. No unrelated refactor was made to silence those lints. No full suite,
soak, reboot/logout, physical unplug matrix, game-FPS benchmark or calibrated
colour comparison was run. Per-endpoint hotplug mute still requires toggling the
mute option; persistent crash-mode recovery is not implemented.

## Version 0.5.8 — visible resolution controls and cursor border, 2026-12-02

The secondary capture preset/buffering controls previously followed a large
preview, hiding them below the fold. They now appear before it, with full pixel
dimensions in preset names and a separate OBS-configured resolution/FPS summary.
That summary is read asynchronously on video-page visits/source changes/preview
completion, not polled continuously. It is a configuration report, not measured
unique-frame cadence. Stopped audio shows its state/format rather than blank text.
Main has source→active HDMI dimensions; image filter presets no longer change FPS,
and FPS has one dedicated control. Initial window height is720logical pixels.

The owner also requested selectable resolution on main, not only USB presets.
`output_resolution` defaults to native Windows mode. The HDMI dropdown offers
native, 1280x720 and 1920x1080 when enumerated at current refresh/bitdepth/flags and
accepted by CDS_TEST. Stop video to change it. Starting video applies the request
to the target display before enumerating DXGI outputs/creating the swapchain.
It does not set CDS_UPDATEREGISTRY or change other outputs. A scoped guard restores
the original mode at normal video teardown/error, unless another application has
since selected a different size/refresh. A crash can leave the session mode until
Windows/app resets it. Main's physical HDMI mode affects the shared Dell passthrough;
USB capture preset and OBS stream output remain independent. Worker actual dimensions
are used in the summary while video is active; requested choice auto-saves.

Cursor-enabled desktop capture uses WGC, whereas cursor-disabled desktop uses
DXGI duplication. The old WGC path deliberately retained Windows' capture border.
It now requests Borderless access and sets IsBorderRequired=false. The asynchronous
request is held/polled by the WGC source without blocking capture and canceled on
teardown. A first synchronous implementation timed out during the permission wait;
it was corrected before final deployment. Denial/policy is still honored: no
registry/policy edit or bypass was added. Official behavior and settings URI:
[border property](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired),
[Windows Settings URI](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings).

On this host, the bounded cursor test returned DeniedByUser. The owner enabled
permission in Windows Settings; subsequent live WGC capture returned Allowed,
property setting succeeded, and the owner confirmed no yellow border and correct
receiver preset placement. Cursor remains enabled in the main local profile.

Focused validation: Release build passed, final incremental23.73s, executable
1269760bytes, SHA256
`98EE2EFA533BACE8C5F3F0C5EFBAF5936E8A66E958B86189D9C96EFF0DF02719`.
Config round-trip test passed including saved720p HDMI choice. Native UI smoke
passed on both PCs, including preset placement before preview, no HDMI FPS change
from filter selection, resolution selector presence, stopped audio state, existing
autosave/DPI/layout/scroll/tray checks. Live app-owned status verified exact UTF-8
receiver text `OBS đang đặt: 1920 × 1080 · 60 fps`, stopped PCM audio state and
Video page, and main source1920x1080HDR→HDMI1920x1080SDR. Same binary deployed to
both PCs and both processes respond.

A three-second actual main display3→display4 run with requested1280x720 completed:
12presented frames/83idle checks, reported output1280x720; WGC permission Allowed.
Subsequent inventory confirmed output4 restored1920x1080, source3 still1920x1080HDR,
other output resolutions unchanged. Local requested mode remains native. This is
mode-switch/restore and API progress evidence, not a game-FPS or latency benchmark.
No unchanged audio/full suite/color-fixture benchmark was repeated. Prior package
and local config backups remain available for rollback.

## Version 0.5.7 — audio boundary handling and observability, 2026-12-02

PCM16/48kHz/stereo protocol v2, packet sizes, 5ms packet cadence, manual jitter
setting, 20ms renderer prebuffer and linear clock-drift resampler remain unchanged.
No codec dependency, adaptive jitter or low-period WASAPI mode was introduced.

Receiver packet-loss concealment now fades the final sample to zero over the
first 48frames (1ms) of a missing block. Consecutive missing blocks stay silent;
the next real block fades in over 48frames. Stream resets/rebuffers/long-stall
discard clear the saved boundary state. No missing waveform is reconstructed,
old packet repeated, new buffer introduced or latency reduction claimed.

Playback above 100% gain now has a linked-stereo peak limiter: immediate reduction
to prevent sample peaks exceeding unity with approximately 50ms release constant,
no lookahead. Unity/lower gain bypasses it exactly. Existing final sample clamps
remain. The limiter does not restore clipped source/multi-app input or guarantee
inaudible distortion; it reduces the hard clipping from software boost. Both HDMI
bridge playback and received-LAN playback use this renderer.

The audio page shows cumulative network and playback counters. `--audio-status`
requests a JSON snapshot from the UI using a bounded local Windows message and
numeric-PID temporary file, removed by the caller afterward. It reads worker
atomics without stopping jobs or opening a network listener. No background status
file polling/log writer was added. Snapshots include gaps between arrivals,
sender empty-frame count, render buffer/underrun, limiter frames and drift state;
these are not end-to-end latency, acoustic quality or network-only loss measures.

Focused checks: all 11transport tests passed, including one new loss/recovery
boundary test, existing reorder/duplicate/clock-skew/stall/stream restart/direct
localhost/bounded shutdown tests. One limiter test passed for stereo ratio,
bounded output, release, nonfinite input and exact <=100% bypass. Release build
passed (22.42s final incremental build), executable 1233408bytes, SHA256
`6B8C6294DDA3D69A90615CC325C9D00DFF52E4700200BFE891E82B16FFF59552`.
Same binary deployed on both PCs; native UI smoke passed on both. Live snapshot
CLI passed with active HDMI/LAN jobs on main and stopped network job on laptop;
the main PID remained the same across live requests.

Real short trial used a temporary selected-app SAPI sender config on laptop,
local mute enabled, and the already-running main USB receiver at saved 50% gain.
No main worker restart was needed. Sender captured479759frames and sent2005packets,
reported2skipped send slots, empty source2641frames and audio queue drops0. Receiver
accepted2004packets and dropped1, invalid0, rebuffered0, audio queue drops0; maximum
arrival gap33684us. Mid-trial it was connected with629received/1concealed, buffer
1208frames. A later snapshot after sender shutdown contained395concealed blocks
and2654673underrun frames, including the long pre-test waiting period and timeout
tail. Those totals are not a loss rate during the spoken signal. The observed
sender skips/receiver drop mean this was not a zero-loss run. The owner confirmed
the spoken test was clear without audible distortion or interruption. No new CPU, game-FPS,
latency, boost-fidelity benchmark or full suite was run.

The temporary speech process/task was removed; laptop returned to saved Discord
selection with network stopped, local-mute preference enabled and preview stopped.
Main kept the preexisting desired jobs. All temporary deployment/status tasks were
removed. No input hook, display or OBS source setting changed in this iteration.

## Version 0.5.6 — capture presets, 2026-12-02

The secondary capture selector now includes 720p60, 1080p30 and 1080p60, alongside
keep and the previous 720p30. UI labels and config keys share one ordered preset
catalog; legacy saved string keys retain their meaning. All choices use the
existing 500ms autosave and are applied when preview is opened/reopened. A status
message explains that selection is saved pending reopening. No source setting is
changed merely by selecting a preset or deploying this version.

The source settings transaction is extracted from preview creation. It checks
that the resolution is enabled, applies the candidate, queries the FPS choices
for that resolution/format, rejects disabled or nonmatching intervals, and reads
settings back. Any failure restores the prior source settings; rollback failure
is reported. Changes are blocked while OBS stream/record output is active;
unchanged settings are not reapplied. This avoids silently accepting a listed
but disabled FPS, as OBS can list the selected unsupported value too. Reference:
[OBS DirectShow source](https://github.com/obsproject/obs-studio/blob/master/plugins/win-dshow/win-dshow.cpp).

These presets affect USB capture input only. Native HDMI/Dell display mode,
OBS canvas/output size and stream FPS, codec, color and audio settings remain
independent. No audio codec/transport or per-application mute behavior changed.

Focused verification: preset mapping/enabled-exact-mode test passed. UI smoke
passed on both PCs, including saving/reloading every preset through the native
combobox, existing gain/preview/mute autosave and layout/scroll/tray checks.
GNU Release build passed (22.32s final incremental build), executable 1221120 bytes,
SHA256 `E7C4EB269C95E9180802E23EEAA25714F7FA38B4BA99FBF66DCFE8F2697572C7`.
The same executable is deployed to both PCs; UI processes are responding.

Receiver hardware test initially could not connect because OBS was closed and
then waiting for crash recovery. The owner chose Run Normally. The opted-in
native test then passed in 4.86s: applied 720p60, 1080p30 and 1080p60 through the
production settings function, checked exact enabled intervals/settings, saved and
read source PNG dimensions, then restored prior capture settings. OBS log confirmed
1280x720/60, 1920x1080/30 and 1920x1080/60, all MJPEG. Final source state is again
1920x1080/60; app preference remains keep, preview remains stopped. No stream or
record output was started. Mode setup and source-size checks do not measure unique
frame cadence, game latency or CPU/GPU savings. No benchmark/full suite was run.

## Version 0.5.5 — HDR diffuse-white preservation, 2026-12-02

The previously selected extended-Reinhard luminance operator compresses the whole
linear range: neutral paper white becomes about 0.748 sRGB at the saved 200/1000
nit configuration. This was a concrete contributor to gray-looking diffuse whites,
not proof that every perceived capture difference came from this curve.

New `shoulder` operator, shown as **Giữ trắng · nhẹ**, keeps linear luminance
unchanged up to knee k=0.75. Above it, with t=L-k and configured peak P>=1, the
mapping is `k + t / (1 + t * (1/(1-k) - 1/(P-k)))`. It is continuous with unit
slope at the knee and maps P to 1. CPU computes the two shoulder constants; the
existing pixel shader applies them. RGB gamut compression toward the mapped
neutral uses channel extrema instead of six channel branches. It remains a
single draw/pass with the same texture reads and no LUT, readback or new filter
in production. This is a custom curve, not certified BT.2390/BT.2446 mapping.

New profiles default to shoulder; saved legacy operator strings still round-trip
and the UI retains all four earlier choices. Only the local main profile was
switched from luminance to shoulder, with previous config/executable backed up.
Exposure/saturation/contrast/gamma, 8-bit output, bilinear and 60fps remain unchanged.
Both FP16 SDR capture paths retain scale=1, peak=1 and linear=1; HDR scRGB retains
the 80-nit reference scaling described by
[Microsoft Advanced Color](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range).

Focused verification: two existing SDR/HDR scaling tests and one explicitly
opted-in offscreen D3D11 readback fixture passed. Actual shader output: mid-gray
0.4614, neutral HDR paper white 0.9447 (legacy 0.7484), HDR peak 1.0000, SDR white
1.0000. Every gray/highlight step remained distinct; neutral channels matched,
colored samples remained finite/bounded, and the CPU/HLSL constant-buffer layout
was checked through rendering. The fixture is compiled only for tests.

GNU Release build passed, final incremental build 21.25s; executable 1208832 bytes,
SHA256 `462C3D1CD7D9861ABD75CB6BCF288353D345E5FA62215BC96CF07A318D58A1B2`.
UI smoke passed on both PCs. A three-second real display3→display4 diagnostic
completed (1 presented frame, 157 idle checks on a static desktop). This proves
progress through the actual FP16 capture/shader/output path, not game FPS.
The same executable is deployed to both PCs, with both UI processes responding.

Before/after PNGs were acquired directly from OBS's `Video Capture Device` source
via its WebSocket API and kept only in ignored local deployment artifacts. They
confirm the card path is delivering the changed output; they are uncalibrated
wallpaper captures, not a colorimeter result. The live source remains Rec.709,
MJPEG, auto range, hardware decode on, buffering off. No source-range or OBS
video-output-range setting was changed. Card range calibration, HDR test scenes,
physical monitor appearance and game frame-time/performance comparison were
NOT RUN; owner visual acceptance remains pending. No audio/input suite was rerun.

## Version 0.5.4 — gain, remembered preview and local sender mute, 2026-12-02

HDMI and return-audio playback gain now accept 0–300% through configuration,
trackbars, live Job gain and WASAPI rendering. Defaults remain 100%. Existing
finite sample clipping stays in the renderer; boosting a loud source may distort.
No loudness normalization, compressor or new audio-processing worker was added.

`preview_enabled` remembers the user's open/stop choice using the existing
500ms autosave. New/missing preferences default to stopped. Reopening restores an
enabled secondary preview when resume-on-launch is on. The older `--preview`
argument now selects the video page without forcing a stopped preview to open.
Exiting preserves the preference; stopping preview closes only its OBS projector.

`mute_local_on_send` defaults off and can be changed while sending. A secondary
network Job owns a temporary mute guard for all playback endpoints active when
enabled, covering all local apps; microphones are untouched. It snapshots and
persists original mute flags before applying endpoint mute. Stop, worker failure,
normal exit or disabling the option restores those flags. Reopening recovers an
exited owner's lease; PID plus process creation time prevent mistaking a reused
PID for the live owner. No new timer, polling thread or virtual audio driver is
required. Newly connected playback devices require toggling the option again;
unavailable endpoints can leave recovery pending and report an error.

Focused checks: three config/live-gain tests passed (new preferences and boost
round-trip, invalid/upper-bound gain, live boost and non-finite handling). Release
build passed, final incremental build 20.43s, executable 1208320 bytes, SHA256
`3D9A0CF78F75344979AA508624AAA656D76B27C7DFFF51138A2A59A7F59BAB35`.
The same binary is deployed on both PCs; UI smoke passed on both, including
250% gain plus preview on/off/mute autosave, and the existing selector, scroll,
DPI/layout/tray checks. Both UI processes are responding.

An explicitly opted-in interactive laptop hardware test passed in 2.15s: it muted
all currently active playback outputs, rendered a generated signal at 300% gain,
and received nonzero process-loopback PCM (peak 0.736). It also verified original
mute flags after normal restore and simulated stale-owner recovery, and verified
that recovery does not unmute a live owner. No recovery journal remained afterward.
The peak establishes signal presence, not calibrated gain, fidelity or latency.
No full audio suite, network benchmark, physical reboot, exclusive/offload-app or
hot-plug test was run. Full OBS preview restart acceptance was not repeated;
preview preference persistence was verified by UI autosave and config checks.

## Version 0.5.3 — searchable audio application picker, 2026-12-02

The old return-audio selector listed deduplicated executable filenames from all
accessible processes. It now reads FileDescription/ProductName from each file's
Windows version resource, falling back to the executable stem, and adds a visible
window title when available. Visible applications sort first, then names
alphabetically. Background applications remain searchable. No dependency or audio
worker was added. Metadata is read when the catalog refreshes, not per audio block.

Both single-app and multiple-app modes share a search field matching name, window
title or executable path. Filtered rows map back to the full catalog; configuration
still stores executable paths. Searching preserves selections outside the filter,
and multiple-app mode displays the total selected count. Search text is temporary;
actual source choices continue to use the existing automatic saving mechanism.

Focused verification: GNU Release build passed (19.82s final incremental build),
executable 1180160 bytes, SHA256
`559155D8808D080EF6052501CAE8899997B72390715423E56B6E6E6AC2648FDA`.
UI smoke passed on both PCs, including case-insensitive filtering, correct filtered
single-app PID/path, deselecting a visible multiple-app row while retaining hidden
choices, no-match selection retention, and existing wheel/scroll/layout/tray checks.
The identical binary was deployed on both PCs; the laptop reported embedded preview
parent verification and visibility. No new end-to-end audio test, benchmark, reboot
or owner visual acceptance was performed for this picker change. Audio transport,
OBS configuration and paused custom MWB edges were not changed.

## Version0.5.2 — audio pacing and receiver completion

Scope: complete the return-audio fix and restore the receiver preview/profile.
The paused custom MWB edges remain hidden and blocked. No input hook, shortcut or
PowerToys configuration was changed in this iteration.

Root cause: the old receiver performed one blocking socket read per iteration,
discarded every full5ms scheduling delay, then emitted at most one block. A burst
already waiting in the socket could therefore become stale before it was drained.
The multi-app mixer also reset its next deadline to each actual wake time,
accumulating ordinary scheduler delays.

The receiver now uses WSAEventSelect with a nonblocking bounded drain, then emits
all due blocks within its bounded window. A short scheduling delay up to the
configured jitter delay (minimum20ms) drains queued sound; a longer stall still
discards stale audio instead of building an unbounded delay. The sender and mixer
use per-worker high-resolution waitable timers; the mixer retains its cadence.
Receive waits wake on either the socket event or the next deadline. No global
timer-resolution or process-priority change was made. Handles are released and
the event detached at worker shutdown; inactive audio does not keep these timers.

Focused transport checks:10passed, including a new short-scheduler-delay case,
existing reorder/conceal/long-stall/clock-skew/stream-restart cases and localhost
send/receive with bounded shutdown. UI/scroll/tray smoke passed on both desktops.
The final candidate also completed a3second display3→display4 video diagnostic,
exit0 (1presented frame/150idle checks on a mostly static source). This is API
progress, not a game FPS or color-fixture measurement.

Real two-source SAPI trial over the existing LAN/Wi-Fi path: laptop10second sender,
PC14second receiver including startup/tail. Sender captured952798frames across
the two sources and sent2007packets, sender drops0. Receiver accepted2007packets,
dropped0, invalid0, rebuffered0; audio ring drops0. Whole-window counters still
include112concealed packets and166560underrun frames, including intervals outside
active sending; they are not claimed as a clean multi-hour signal. The owner
confirmed hearing the sentence through PC USB speakers clearly without breaks.
The earlier trial had2007received/273drops; the results establish the targeted
fix in this short run, not a general latency/performance benchmark.

OBS was waiting for its crash/unclean-shutdown choice. The owner selected Run
Normally, restoring WebSocket. The embedded projector again reported verified
parent/visibility after deployment. Connection errors now explain the recovery
choice and that Safe Mode disables WebSocket. No automatic crash-dialog bypass
or forced OBS restart was introduced.

The active laptop OBS Simple profile was backed up locally, then its stream
encoder changed x264→qsv via the local API after checking stream/record outputs
were inactive and the current OBS log advertised QSV H.264. Recording was already
qsv. API and persisted profile confirmed the stream setting. Existing1080p60,
NV12/Rec.709/Partial and capture buffering off were retained. No recording/stream
was started to benchmark encoder throughput. Current status snapshot reported
renderSkippedFrames0; this is not sustained-load acceptance.

Inventory correction: display enumeration now temporarily uses per-monitor-aware
coordinates and restores its caller's DPI context. CLI previously showed scaled
logical sizes (1536x864 and1280x720). Actual pixel inventory reports source3
1920x1080/HDR and output4 1920x1080/SDR. The capture worker already used that DPI
context, so this fixes reporting and selection consistency without changing modes.
The read-only Dell power VCP D6 query failed through the current card/adapter path
(error-1071241854); no power command was sent and no Dell-only toggle is offered.

Final Release executable1147904bytes, SHA256
`1942FBD13135C52E67A92289A815BAEF054881E9BD97A72C7EEA0D813F6D4EA4`.
Both deployed files match. Final build reported33.58s including waiting for the
preceding build lock. Private trial logs/configs/backups remain ignored; temporary
deployment tasks are removed. No full suite, soak, game benchmark or HDR chart
acceptance was added. These and physical A/V offset calibration remain open.

References: [Winsock event re-arming/nonblocking behavior](https://learn.microsoft.com/en-us/windows/win32/api/winsock2/nf-winsock2-wsaeventselect),
[per-object high-resolution timers](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw).

## Version0.5.1 — pause monitor-edge experiment

The online two-PC trial did not pass acceptance. SSH, MWB TCP and the coordination
UDP channel connected, but the owner reported sticking/wrong return positions and
keyboard problems. Seeing the laptop cursor and successful position API calls did
not establish correct user behavior. An investigation also found that MWB's pinned
settings watcher listens for LastWrite/Changed rather than replacement/rename;
the attempted reload fix and shortcut-sync diagnostics are not kept active.

At the owner's request the monitor-edge experiment is paused, its controls hidden
and Job::start blocked. UI startup clears its enabled state even when an older
config requested it. This prevents restoring the custom input hook/channel after
relaunch; capture, audio, OBS integration and standard MWB remain available.
The pre-investigation engine is preserved as dormant code for later review.

Both desktops had their native edge workers stopped and MWB restarted with the
previous standard Easy Mouse=1. Recovery sent key-up events for the modifiers and
F1/F2 while MWB was stopped so it could not swallow or forward those releases.
Both desktops reported Ctrl/Alt/Shift/Win released afterward. Native UI and MWB
were responding, and no UDP48082 endpoint remained. Existing image/audio settings
and desired states were preserved. OBS was not restarted/reconfigured in rollback.
Temporary deployment tasks and trial rollback journals are cleaned up; private
configuration/backups remain ignored. No CUA was used.

Verification: focused regression confirmed a saved enabled configuration cannot
start the paused worker. Release build passed (26.06s); binary1143296bytes, SHA256
`A5D50C2E9EFC976383446DCBEC3ED3528006C64EE7A2F33DA4C10212486FF61A`.
Both deployed files match that hash. No broad suite or further edge trial was run.
Keyboard usability confirmation remains separate from the observed released-key
state; the owner was asked to verify normal typing after recovery.

## Version 0.5.0 — experimental monitor edges

Owner authorized the monitor-edge extension while retaining MWB for input
transport, then switched the laptop off and authorized local/offline work.
The feature is implemented but **disabled pending a real two-machine trial**.
It is not a replacement keyboard/mouse transport and does not modify upstream
PowerToys binaries, pairing keys, clipboard/file-transfer choices or service mode.

Data/state ownership: a dedicated native thread owns its WH_MOUSE_LL hook and UDP
socket. The hook records only a candidate boundary crossing and always calls the
next hook; I/O and MWB switching stay outside the hook callback. The worker pumps
Windows messages while waiting for control traffic. Stable monitor IDs select the
exposed bottom/right edges; coordinates along each edge map proportionally to the
secondary machine's primary monitor. Local neighboring monitors and24px corner
zones do not become portals. Cooldown prevents immediate return loops.

The paired MWB configuration supplies the machine slots and existing Ctrl+Alt
switch shortcuts. A small UDP48082 channel carries only heartbeat, handoff,
acknowledgement and entry position; MWB carries continuous input. Packets are
bounded and accepted only from the configured peer address/port. This is plain
LAN traffic, consistent with the owner's transport preference. It does not create
a firewall rule or add encryption/keys. Fullscreen foreground windows and held
mouse/modifier keys prevent a new outward handoff.

The worker leases MWB's standard Easy Mouse setting only while both applications
and the MWB peer are available, avoiding competing edge detection. It restores
that one setting on disconnect/disable/exit; a small local rollback journal
recovers the old value after an interrupted lease. Other MWB settings are read
again before restoration so unrelated edits survive. The new Home action requests
return to the gaming PC. This uses MWB's existing shortcut behavior, including a
bootstrap mouse packet before receiver positioning; actual ordering,80ms placement
settling, Wi-Fi behavior and perceived continuity remain unverified on hardware.
Manual MWB switching remains the recovery path if the coordinator crashes.

UI exposes enable, below-monitor/right-monitor selection and Home. Display labels
now follow the Windows GDI display-number suffix, not GPU enumeration order.
The prepared main profile retains display3 as video source and display4 as output,
and separately preselects those identities for right/below mouse edges. Edges are
off and current video/audio enabled states are preserved, not forced on.

Focused Release tests:3passed (edge geometry/occupied neighbors/proportional return,
packet framing and provider rollback including an interrupted-lease fixture).
Local native UI smoke passed: autosave, pages, DPI layout, wheel field protection,
scroll geometry and tray lifecycle, including the final desktop candidate.
No full suite, game benchmark or live input injection test was run for this feature.
Final Release build20.21s, executable1236480bytes, SHA256
`59F744953659D6D6AAB036A82D7BE670D5122A8FC0FF956170A2AB9F706C0D42`.
The main deployed file and portable manifest identify that binary. The actual MWB
profile still reports standard Easy Mouse=1, while custom edges remain disabled.

Current diagnostics through both command execution and a temporary interactive
task expose WinForms `WinDisc` and zero DXGI display/audio entries. `--edge-check`
therefore refuses to resolve the saved physical edges; the read-only DDC probe
reports display4 absent. No conclusion about the actual Dell/card DDC capability
can be drawn. No monitor mode/power, graphics driver/firmware or encoder setting
was changed. Laptop deployment, UDP coordination and two-way cursor positioning
are **NOT RUN** because the owner shut the laptop down. Existing live capture,
preview and audio acceptance from0.4 remain historical evidence.

References inspected: [MWB pinned switch/edge implementation](https://github.com/microsoft/PowerToys/tree/v0.102.3101/src/modules/MouseWithoutBorders/App),
[native hook contract](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw),
[SendInput integrity/key-state constraints](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput).

## Version 0.4.1 — wheel and scroll correction

The owner reported stale/flickering content during scrolling and wheel input
changing a closed field's selection. Controls now route wheel input to the page
before native value-changing behavior runs. Explicitly opened dropdown menus and
the multi-app list retain their own scrolling. Forwarded wheel messages are queued
to avoid reentering the mutable UI state from a control callback.

Layout moves controls without immediate per-control repaint, then invalidates
the complete child tree for a combined repaint, including text and empty areas.
Dragging the scrollbar uses a separate path: retain its range/page size, update
only its position, batch child movement with DeferWindowPos and synchronously
repaint the pane during the native modal drag. It no longer recalculates the full
layout for each thumb event. This addresses the remaining white flashes reported
after the first wheel-input correction.
Embedded OBS receives a frame-style update only when attached; scrolling no
longer resizes its projector when the client size is unchanged.

Focused regression sends wheel messages to a focused closed combo, an edit and
a gain slider. It verifies the page scrolls while their values remain unchanged,
positions follow the scroll offset and top/bottom movement restores the original
geometry without drift. These checks and the existing layout/autosave/tray smoke passed on both desktops,
exit0. Real embedded preview attachment also succeeded after the update. The
owner confirmed dragging no longer flashes white. No Computer Use was performed.

Release build19.26s, executable1112576bytes, SHA256
`08E8BCB5E1B87FBAAD13DB389BB6EF5ED71AFAAD5D141EAC34826A8660331863`.
Both deployed files match. The source selection was saved for Windows display3
while retaining display4 as the capture/Dell output. A3second run of that source
completed, exit0 (1presented frame,157idle checks on static content); this is not
color or frame-rate acceptance. The current local video state is enabled for
restoration. Temporary deployment tasks are removed after use.

## Version 0.4.0 — 2026-12-01

This section supersedes earlier descriptions of manual saving, source reselection,
image controls and return-audio selection. Older measurements below remain
historical checkpoints.

- Valid UI changes save after a 500ms debounce, with an atomic file replacement.
  Invalid partial input keeps the last valid configuration. Startup registry
  changes happen only when that preference changes and roll back on save failure.
- Configuration keeps monitor device paths, endpoint IDs, executable paths and
  window image/class/title. Reopening resolves these into current GDI/HWND/PID
  values. Missing selections wait; ambiguous windows are not chosen arbitrarily.
  Desired video/HDMI/network states survive Quit and can resume after launch;
  explicit Stop saves the disabled state. Unplug recovery after a job fails is
  still manual. Preview is opened separately with its saved source/settings.
- Native image UI and HLSL support HDR→SDR, luminance/Reinhard RGB/Hable/ACES,
  exposure/saturation/contrast/gamma, point/linear/sharpen filtering, normalized
  crop, 30/60/120fps, VSync and SDR 8/10bit output. FP16 SDR remains linear scRGB,
  scale=peak=1, with one output transfer function. The luminance operator is
  extended Reinhard, not certified BT.2390. Target HDR remains unsupported.
- Color/cadence/cursor changes update the running worker; bit depth requires
  restarting it. Static sources redraw when tuning changes. Shaders compile once
  per process. Presets alter cadence/filtering, not FP16 texture resolution.
- The cursor checkbox selects WGC monitor capture with Windows cursor composition;
  cursor-off monitor capture uses DXGI. Window/fullscreen-window sources use WGC
  with the same cursor flag. WGC's normal capture border is retained.
- Secondary audio offers one app, multiple apps or system audio. Independent
  process roots prevent capturing a selected parent/child twice. Per-app captures
  feed bounded queues and a 5ms mixer, then one UDP stream. System capture excludes
  OBS by default; process changes are polled each second. OBS transitions can
  briefly return monitored sound; selected apps are preferable for calls. A mix
  clamps at unity and can clip when several loud sources overlap. No new mic
  denoising/echo cancellation is implied.
- OBS keeps ownership of the USB card. The app controls its existing source via
  localhost WebSocket and embeds the newly opened source projector in a child
  host. Closing preview/app closes that projector, preserving OBS. Parent identity,
  process ownership and DPI context are checked before attaching. Different DPI
  contexts produce an error rather than resetting OBS's DPI mode. The optional
  maximize setting applies to Mirror, not a separate projector window.
  Capture resolution/FPS presets require an advertised resolution; buffering can
  be kept/auto/off/on. Settings are backed up locally before the first change.
  Streaming/recording remain OBS tasks. New base64/SHA256 dependencies implement
  OBS authentication only; LAN audio stays unencrypted protocolv2.

Focused checks already run for this change: config7, mixer2, process-root1 and
shader compilation passed. Internal UI smoke (including autosave valid/invalid
input) passed on both desktops. The final embedded-preview UI smoke passed on
laptop, exit0, tray=true; the real preview reported `parent verified, visible=true`.
The owner confirmed the capture picture is inside the app and updates normally.
The preview fits the available pane height, with capture options below it; a
focused layout assertion and final desktop smoke passed on both machines.

Live WGC cursor smoke initially stopped after one frame because the empty pool
was incorrectly interpreted as E_POINTER. In windows-rs0.58 a nullable successful
return becomes `Error::empty()` (HRESULT0). Handling that as idle fixed the run:
3seconds, exit0, 2presented frames and154idle checks on mostly static content.
These counters are not a frame-rate benchmark or visual cursor acceptance.
Final Release build:17.16s, executable1106432bytes, SHA256
`5B236D78B18FAC08A71FCE91D0BCB21D53DF94F9D045C61F9D2DDE11641D04AA`.
Both deployed executables match that hash. The earlier WGC cursor diagnostic
used the same video implementation before the final UI layout adjustment.

A two-source speech trial sent2007 UDP packets with sender-drop0; the main receiver
received2007, invalid0, but reported273playback drops and133concealed packets.
Receiver startup/silence contributed549780underrun frames. This establishes
multi-source API/network progress, **not clean playback or latency acceptance**.
System capture excluding OBS completed a3second run (143759captured frames,
599sent packets,3sender drops). A misleading error during deliberate cancellation
was corrected to Stopped. Earlier single-app LAN speech was heard through USB
speakers by the owner. Multi-app listening, echo transitions, HDR test patterns
and game overhead comparisons remain unverified. No broad suite or benchmark was
added for this UI iteration, following the repository's minimum-testing rule.

Primary references: [WGC nullable next-frame result](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframepool.trygetnextframe),
[WGC cursor switch](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.iscursorcaptureenabled),
[SetParent styles and DPI behavior](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setparent),
[OBS WebSocket protocol](https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md),
[OBS DirectShow settings](https://github.com/obsproject/obs-studio/blob/master/plugins/win-dshow/win-dshow.cpp).

Date: 2026-11-30. Owner authorized execution of the agreed design. Implementation
is isolated under `spikes/naqex-mirror/`; upstream C#/build/config/installer files,
root roadmap/changelog/license and upstream history are preserved. This is a
checkpoint for a runnable native prototype, not full-product acceptance.

**Current transport:** owner requested removing encryption/authentication and
pairing after the initial checkpoint. Version0.2.0 uses direct PCM UDP protocolv2;
see the direct-LAN delta below. Original build/review measurements are retained
as historical evidence, not claims about the revised transport.

## Implemented

- A single Rust executable with PC gaming and secondary-PC roles; no autostart
  workers, service, driver or firewall changes. Native Win32 settings and tray.
- D3D11 Desktop Duplication and WGC window capture, linear FP16 scRGB processing,
  same-GPU SDR target, fit/stretch/top-strip, extended-Reinhard HDR mapping,
  cached HLSL, bounded target cadence and waitable flip chain, maximum latency 1.
- WASAPI shared-mode event-driven process capture with exclude-self mix-minus,
  selected application capture for return audio, native endpoint render, bounded
  PCM buffers, gain, silence handling, drift feedback and cancellation.
- Direct PCM16 stereo48k/5ms UDP packets, configured peer binding, fixed-size
  packet codec, sequence ordering, bounded reorder/jitter and rebuffer on clock
  mismatch. No encryption/authentication, pairing key, handshake or discovery.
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

## Initial checkpoint Release verification (3b56162)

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

## Initial checkpoint independent review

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
system services were modified. A network config can be prepared in the app,
but no real two-PC stream has been enabled in this checkpoint.

Still NOT RUN / incomplete:

- Full HDMI sender/OBS receiver listening/recording confirmation, including the
  corrected USB3 digital input (earlier photo selected laptop microphone).
- Native two-PC audio deployment, LAN/Wi-Fi latency, dropout and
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
same executable in the secondary role. Do not transfer local settings into
Git. Confirm USB speakers are the gaming default before bridging. Select the
current source/card outputs in the app and start bounded checks before a stream.
Keep OBS card audio and Discord separate; preserve microphones and Krisp settings.
Continue the remaining hardware gates above before promoting a runtime replacement.

## Direct-LAN delta — owner performance/simplicity override

Owner explicitly requested removing app-level security/encryption/pairing; this
does not authorize changing Windows/SSH/firewall settings. Both endpoints now
send/receive plain PCM16 UDP protocolv2. No cryptographic dependency, handshake,
key field, generate/reveal controls, session-key derivation or cryptographic
replay window remains in the product. Legacy local configs discard network_key
on load and do not write it back. Use the same0.2.0 build on both machines.

Retained for audio correctness: stream IDs distinguish sender restarts; sequence
numbers prevent duplicate/old packets from being played twice; a64-slot buffer
reorders and conceals gaps, rebuffer handles clock mismatch, sender sequence
accounts for missed5ms slots, bounded socket/channel waits permit stopping.
These operations are not authentication. Audio is not encrypted on the wire.

Receiver now blocks up to5ms for packets instead of polling with1ms sleeps.
Sender begins without waiting for any receiver acknowledgement. The UI needs
only IP:port settings and the selected application/output. Rendering, mix-minus,
microphone handling and game audio paths are unchanged.

Checks on the revised code: Release26/26 passed,0 failed/ignored (0.14s), clippy
all-targets with warnings denied passed. Tests cover PCM header/length/conversion,
gap/reordering/duplicates, missed send slots, simulated +/-5000ppm clocks, stale
receiver data, new stream IDs, direct send without handshake, sender restart
with delayed old packets, localhost audio and bounded shutdown. Tests for removed
crypto behavior were retired because the owner changed the contract; the prior
28-test total is historical. No new independent review is claimed for this delta.

Reproducible Release codec microbenchmark:

```powershell
./benchmarks/audio/compare-packet-codec.ps1 -Packets 100000
```

The script reads committed encrypted baseline3b56162 and current direct transport,
builds an ignored standalone harness, warms1000 pairs, and alternates old/new
order over3 trials of100000 fixed240-frame stereo blocks each. No network, disk
or audio device is involved in timed loops; key setup is outside timing.

| Encode+decode pair | Trial1 us | Trial2 us | Trial3 us | Mean us | Sample SD us |
|---|---|---|---|---|---|
| Prior encrypted codec |3.296967|3.197037|3.172184|3.222063|0.066049|
| Direct PCM codec |2.159107|2.144270|2.151170|2.151516|0.007425|

Direct codec time was33.23% lower in this fixture. At200 packets/s the measured
difference is about0.214ms CPU/s for a combined encode+decode path, or0.0214% of
one core: **this is not a measured game-FPS or end-to-end latency improvement**.
Audio datagrams decreased1064->992 bytes (-6.77%), excluding IP/UDP headers.
Removing pairing/controls reduces setup work independently of the small absolute
CPU saving. Packet codec is allocation-free; real LAN latency remains unmeasured.

The0.2.0 native settings/tray smoke exited0. The packaged executable is728064
bytes, SHA256 `E6A86DBBF21F23D04667F89896F36F1C03DED8E459333A10C46C987A461B4F0A`.
Source packet code and UI were self-reviewed; no live laptop session or system
settings changed. Previous encrypted executable hashes above remain historical.

## Mouse/keyboard provider integration

Owner requested Mouse Without Borders behavior and minimum necessary testing.
The native UI now opens the installed Microsoft PowerToys runner with
`--open-settings=MouseWithoutBorders`; `--input-status` only reports installation.
No input hooks, forwarding protocol or input polling were added to the Rust
video/audio workers. The provider owns hooks, keyboard/mouse forwarding and its
own pairing protocol. Audio remains direct PCM UDP without a key. Closing Mirror
does not close PowerToys. Input sharing is an external provider integration, not
a Rust implementation or a claim of equivalent performance.

The portable kit includes a per-user x64 setup script pinned to signed Microsoft
PowerToys0.102.3101.0 (323951160-byte installer; SHA256
`4B4C49A31E8B7E6A36647CCD3033ACB0AD56C306595A9409E59865C3C27D1CF2`).
Fresh profiles enable only MouseWithoutBorders, relative movement and fullscreen
edge blocking; disable startup, optional SYSTEM service, clipboard/file sharing
and unrelated modules. Existing profiles are preserved. Vendor setup includes a
local-subnet firewall exception; the script does not add a separate rule.

Focused verification on this host: final Release build passed in11.50s; native
settings smoke exited0; provider discovery and launch exited0; setup script AST
parse and installed-provider detection passed. PowerToys installed successfully.
The initial Codex-inherited runner started default modules and Settings crashed
in Microsoft.UI.Xaml.dll (XAML parse error). Package AppData virtualization was
confirmed against the actual desktop profile. The desktop profile was corrected
and the runner restarted from Explorer; only MouseWithoutBorders and its helper
remained alongside the runner/Settings. The desktop profile was checked directly:
startup/service/clipboard/file=false, relative movement/fullscreen blocking=true.
No Computer Use or UI automation was used. Settings process/window startup is
observed; actual pairing/input behavior is NOT RUN because laptop SSHport22 still
times out. See INPUT_SHARING.md for normal desktop launch instructions.

Final native executable:785408bytes, SHA256
`199EBC191740EBF903CE1012AF4283E4533C96DE5133C9D354D1072BD3A3000D`.
No unchanged audio/video tests, clippy suite or benchmarks were rerun. Root
AGENTS.md audit passed with0 errors/warnings (project9555/65536bytes,
reserve55981bytes). This is not a new Phase2 hardware acceptance sign-off.

## Deployment trial — 2026-12-01

Owner authorized trying deployment. The same785408-byte native executable and
SHA256 `199EBC191740EBF903CE1012AF4283E4533C96DE5133C9D354D1072BD3A3000D`
were verified after SCP transfer to the laptop. No Rust source/dependency changed,
so no rebuild, unchanged test suite or benchmark was repeated.

Direct SSH-session display inventory failed with DXGI0x887A0022. Launching through
a temporary Task Scheduler action with the logged-in user's Interactive token
resolved desktop access: inventory and native UI smoke exited0. The app is now
launched in session1 on both PCs; desktop shortcuts select explicit local configs.
Deployment actions have no recurring trigger or startup registration; completed
tasks were removed. The portable launcher previously requested WindowStyle Hidden,
which conflicts with its purpose of opening settings; it now requests Normal.
An interactive-session probe confirmed a titled, responding settings window on
laptop (WindowPresent=true). SSH-session process title queries cannot establish
window visibility across desktops. No Computer Use was used.

The laptop speech-process probe sent2009 packets. The gaming receiver overlapped
part of that run and received1033 packets, invalid0, dropped19; played864000 frames
over its18-second diagnostic. These counters include startup waiting/silence and
different sender/receiver run windows; they are not a packet-loss or latency
benchmark. **Owner confirmed hearing the spoken sentence through gaming USB
speakers.** This establishes selected-process capture, live two-PC UDP transfer
and playback for this trial. Discord/OBS were not running; no Discord call,
microphone, echo or capture-card monitoring acceptance is inferred.

Gaming console/media default playback was switched from Dell HDMI to USB speakers
and verified by native inventory. Communications playback and microphone defaults
were not changed. A subsequent three-second HDMI bridge run captured143519 frames,
played140160 frames, underrun0, dropped0, then stopped normally. This proves startup,
render and shutdown, not sound recorded/listened to on the capture-card receiver.
The narrow default-playback selection used the PolicyConfig declaration from
[EarTrumpet's primary source](https://github.com/File-New-Project/EarTrumpet/blob/master/EarTrumpet/Interop/MMDeviceAPI/IPolicyConfig.cs);
no extra audio driver or downloaded utility was installed.

Existing PowerToys versions were retained: main0.102.3101.0, laptop0.102.3001.0.
Matching pairing key, two-machine layout and LAN name mappings were written while
providers were stopped, preserving pre-trial backups locally and never printing
the key. The laptop's old SameSubnetOnly=true rejected the peer; disabling that
provider option allowed bidirectional TCP15101 Established sockets. TCP15101 is
the message/control channel; TCP15100 is clipboard, as verified in upstream
SocketStuff.cs. Initial manually scoped15100 firewall rules were corrected to15101.
Gaming UAC was explicitly approved by owner; final Private-profile rules allow
only the configured other machine and executable, plus gaming UDP48080 for audio.
No firewall was disabled. Hands-on mouse/keyboard switching and smoothness remain
pending owner feedback; established sockets alone do not prove those behaviors.

At handoff, both settings apps are open with no mirror/audio job running. Input
providers remain connected. No new service, recurring deployment task or auto-start
setting was added. HDMI receiver acceptance, actual Discord routing and video
source selection remain separate next actions, not reasons to rerun broad checks.

## Desktop UI redesign — 0.3.0

Owner requested a complete, simpler Vietnamese UI with separate source selectors,
optional Windows startup, hidden startup and configurable close behavior. This
revision changes desktop presentation/lifecycle; D3D/WGC, PCM and network protocol
implementations remain unchanged.

Four pages now separate Hình ảnh, Âm thanh, Kết nối and Cài đặt. Display capture,
window capture and fullscreen-window capture are separate source modes with
separate output selection. Fullscreen mode filters visible windows whose bounds
cover a monitor, then passes their HWND to the existing WGC backend; it does not
hook games, automatically follow foreground windows or add exclusive-fullscreen
support. Output remains the existing borderless fullscreen render target. Layout
and FPS controls now expose existing runtime settings; audio gains use sliders.
Secondary role hides video controls and shows only the sending audio source.
Verbose descriptions/counters were removed from normal UI; retained worker errors
remain available through Xem lỗi. Attribution remains in Cài đặt and original MIT
license/metadata are preserved.

The native window uses Segoe UI, system-themed v6 common controls, plain white
surface, resizable layout, per-monitor DPI handling and a vertically scrolling
content pane. Keyboard navigation reveals the focused control when scrolled.
The v6 activation manifest is embedded as bytes and cached under the current-user
NaqexMirror directory. Static comctl32 initialization initially failed; loading its
v6 entrypoint after activating the context resolved it, confirmed by live smoke.
Release GUI now uses the Windows subsystem (no extra console window); diagnostic
CLI requests attach the invoking console and redirected output still works.

`startup.rs` owns only HKCU Run/NaqexMirror. Lưu cài đặt updates that value with
the current executable and explicit config, then saves JSON; on JSON write error
it restores the previous Run command. Command quoting preserves spaces/Vietnamese,
and command lengths above the Windows Run260-character limit are rejected.
Existing configs load through serde defaults; saved0.3 preferences must not be
reopened with the0.2 executable that rejects unknown fields. Existing HWND/PID/
display reselection behavior is preserved; Windows login never starts workers.
Sources: [Windows Run keys](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys),
[v6 visual styles](https://learn.microsoft.com/en-us/windows/win32/controls/cookbook-overview).

Default X now hides to tray while retaining active jobs; Cài đặt can instead make
X quit. Tray has Open, Stop all and Quit; explicit Quit requests cancellation and
waits for workers. If tray creation fails, hidden startup is suppressed and X exits
instead of hiding an unreachable app. Taskbar recreation re-registers the icon.
A named event lets a second manual launch reopen the existing process; a repeated
`--startup` invocation does not reveal an already hidden app. `--show` overrides
hidden startup; the portable launcher and updated desktop shortcuts use it.

Focused verification:

- Release build passed; final incremental build11.29s, executable813056bytes,
  SHA256 `FDD4138FE321ABA29A166788459B464B88ACF03F2816C6B9CD1E70E9A8AFCC62`.
- Five config tests passed, including old-key migration, ephemeral selector reset
  and new desktop preferences round-trip. One startup command quoting/length test
  passed. One explicitly opted-in registry test enabled/removed the app's Run
  value and restored its exact previous state using a Drop guard; passed.
- Live UI smoke passed with tray=true on both PCs: page/source-mode transitions,
  secondary-role visibility, synthetic DPI96/144/192 layout/font refresh,
  X-to-tray, reopen via named event and explicit quit. These are lifecycle/layout
  checks, not screenshot or human visual/keyboard/DPI acceptance.
- Separate native-process check passed: hidden startup had no visible main window;
  second `--show` invocation reopened the same app; `--quit` stopped it. Startup
  registry write/remove was verified, but an actual Windows logout/reboot was NOT
  RUN. No unchanged audio/video suite, full clippy run or benchmark was repeated.

Same final executable deployed on laptop under `%LOCALAPPDATA%/Programs/NaqexMirror`
with default per-user config; its older trial config was preserved/copied rather
than discarded. The shorter location also keeps the startup command within the
Run limit. Main continues using its existing deployment config. Both desktop
shortcuts now open0.3 settings. Laptop deployment used a temporary Interactive
task (removed after completion). PowerShell5.1's process exit-code handling in the
deployment wrapper was corrected to Start-Process -Wait; UI itself had already
reported successful smoke. New startup/hidden options remain off on both machines;
no video/audio worker is started by this update. No Computer Use was used.

## Live image pipeline metrics — 0.5.23

The gaming role increments a counter only after a successful D3D swap-chain
Present, then publishes its measured rate over a one-second window alongside
the selected target FPS and source/output dimensions. This measures Mirror's
HDMI display presents, not whether every frame was accepted by the physical
capture card. HDMI video is a raw display signal here, so there is no encoded
HDMI bitrate to report.

The streaming role reuses the configured OBS WebSocket while Hình ảnh is open.
Its background sampler polls once per second for the selected DirectShow
source's requested resolution, frame interval, pixel format, color space/range
and buffering, plus OBS's active render FPS, render/output skipped-frame ratios,
base/output resolutions, CPU and memory. OBS's own memory counter is in MB and
is labelled in those units. The source frame interval is labelled
“đặt”: OBS exposes the requested capture mode through this path, not a reliable
measured USB ingress rate. OBS's active FPS is the OBS render rate. The bitrate
is derived from OBS output-byte deltas only while streaming or recording; when
idle the UI says so instead of presenting a configured encoder target as a
measured rate. The local Mirror resource line remains process-specific, and no
metrics are sent over LAN. Sampling blocks while the app is hidden or another
page is open. The OBS WebSocket statistics request does not provide OBS GPU
utilization, so its GPU is not inferred from the Mirror process counter.

Quick image presets now select distinct paths: Nhẹ uses point sampling,
Cân bằng uses hardware bilinear sampling, and Tăng nét uses bilinear plus four
neighbor samples in the pixel shader. Resolution has the largest predictable
pixel-work impact: 1280×720 is 44.4% of 1920×1080's pixels at the same FPS;
60 FPS schedules about twice as many frame updates as 30 FPS. Resolution also
changes surface memory; FPS mostly changes throughput and work rate. The point
filter's lower sampling cost is small on a 1:1 1080p path, while it can look
rougher during scaling. Tone mapping remains a per-pixel GPU operation. These
are workload relationships from the pipeline, not a measured game-FPS gain.

For this HDR gaming display → SDR capture-card path, try 720p60 first if the
laptop preview stutters and the card actually offers that input mode; it keeps
motion cadence while reducing pixel work. Use 1080p60 if OBS's active FPS stays
near target and its render-skip ratio remains low. Use 1080p30 when detail matters
more than motion. OBS capture buffering can smooth an uneven device feed at the
cost of added delay. First separate OBS rendering skips from source/USB capture
stalls in OBS Stats; then test the card on a direct USB 3 port without a hub. The
exact card/controller link speed has not been measured on these machines.

For color, the card is SDR-only, so HDR highlights must be mapped into SDR before
the card receives them. A washed or silver look can also come from a mismatch in
Rec.709 color space or limited/full range. Keep the capture source on its device
default/Rec.709 range until the card's expected range is known; forcing Full can
crush blacks or clip whites. The new source line exposes OBS's selected format
and color settings for diagnosis, but no automatic saturation or tone-map change
was made without a live reference image.

Research references: OBS's [video capture source guide](https://obsproject.com/kb/video-capture-sources/)
documents supported device modes and buffering; its [HDR capture guide](https://obsproject.com/kb/video-capture-devices-with-hdr-support)
notes the 10-bit capture requirement for HDR; the [OBS WebSocket protocol](https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md)
defines render stats, video settings and output byte counters. OBS community
[status-indicator guidance](https://obsproject.com/forum/resources/status-indicators-and-what-they-mean.957/)
distinguishes rendering skips from output/network issues. Other capture-card
vendors report washed HDR-to-SDR output and USB-port stutter as common diagnoses;
these are useful checks, not proof of the generic HD TO USB card's exact fault:
[AVerMedia color guidance](https://www.avermedia.com/za/support/faq/AY5VY7vg),
[Elgato USB 3 guidance](https://help.elgato.com/hc/en-us/articles/360036243851-Elgato-Game-Capture-HD60-S-OBS-Studio-Setup).

Focused verification: Rust formatting check and `git diff --check` passed; the
0.5.23 GNU Release build passed in 25.49 seconds. The executable is 1,625,088
bytes with SHA256
`5BB55211104EE5E802ED00CADAC9711E56885AE54CFC2F10C33622B5560AF17D`. Hidden
runtime status on both PCs reports 0.5.23 and no UI error; laptop reports its
embedded OBS preview alive. These checks did not open the UI, capture a visual
color reference, measure game FPS, or run an active stream/recording, so hardware
smoothness, color preference and live bitrate display remain owner/workload
acceptance items.
