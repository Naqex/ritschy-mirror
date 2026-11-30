# Naqex Mirror native prototype

Rust/Win32 utility for the dual-PC setup. This is a runnable prototype alongside
the preserved RitschyMirror application, **not a production replacement yet**.
Derived capture/colour approach: RitschyMirror, Copyright (c) 2026 RitschyRigz,
MIT. The repository's original license and attribution remain applicable.

## Build and run

For the portable kit, run `Start-Mirror.ps1` or `naqex-mirror.exe` on each machine.
No installer is required. The Cargo commands below are for the source checkout.

On the current host, use the installed GNU toolchain (no new toolchain required):

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked --offline
./target/release/naqex-mirror.exe
```

The settings window opens without automatically capturing, changing display
modes, starting networking, or changing the system's default playback device.
Settings are per-user in `%LOCALAPPDATA%/NaqexMirror/config.local.json`.
That file includes endpoint identities and a pairing secret; keep it local.
Source displays/windows and secondary audio processes must be selected anew
after reopening the app, because this prototype does not persist stable device/
process identities safely across topology changes or Windows ID reuse.

## PC gaming

1. Select PC gaming. Choose the source screen/window and the capture-card output
   (the existing Dell passthrough output, not the source itself).
2. Select the HDMI audio output and the USB speaker/headphone listening output.
   Keep USB speakers as the Windows default. The app rejects HDMI as default to
   prevent a direct signal plus a duplicate. Apps explicitly routed to HDMI can
   still create duplicate audio; leave game/app playback on the local speakers.
3. Bật mirror starts the picture. Gửi tiếng HDMI starts the process-loopback
   audio bridge, which excludes the app's own output (including LAN playback).
4. To hear the secondary machine, configure the local/peer IP:port addresses and
   a shared 32-byte key, select listening speakers and choose Bật audio LAN.

The card and Dell see the same picture. Stopping mirroring returns the Dell to
the extended desktop, which the card also sees. Use the OBS privacy scene before
showing desktop content. The app does not alter HDR, resolution or refresh rate.

## Laptop / secondary PC

1. Run the same executable and select Laptop / PC phụ. No local video pipeline
   is needed: OBS receives the card directly over USB.
2. Pick Discord (or another original playback application) as the return source.
   OBS and this app are rejected as return sources, avoiding returned game sound.
3. Configure the reverse local/peer IP:port pair and the same pairing key. Start
   the PC gaming receiver before the laptop sender. Use wired LAN first.
4. In OBS, choose **Digital Audio Interface (USB3 Digital Audio)** for the card,
   not the laptop microphone. Capture audio only is independent of monitoring.
   Select laptop headphones/speakers as the monitoring device if you need to
   inspect card sound. Do not leave duplicate card sources enabled. Disable card
   monitoring when its delayed game sound would be heard alongside direct game.

For example, gaming binds `<GAMING_LAN_IP>:48080` and peers to
`<LAPTOP_LAN_IP>:48081`; laptop uses the inverse. Both addresses must be explicit
private/local IPs. The prototype does not edit firewall rules, open Internet
listeners or auto-discover peers. An OS firewall may need an explicit owner-
approved allow rule for these two machines before the cross-PC test.

Tạo khóa generates a random key. Hiện khóa permits selecting/copying it into the
other machine's settings; do not publish it or put it in a tracked config. Lưu
cấu hình saves locally; it never auto-starts workers. Audio defaults to stereo
48 kHz, game and return volume controls are independent. No mic forwarding,
Discord login automation, microphone denoising or echo-cancellation is added.

## Diagnostics

```powershell
./target/release/naqex-mirror.exe --inventory
./target/release/naqex-mirror.exe --ui-smoke
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run process-capture --seconds 3
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run video --source <DISPLAY_LABEL> --target <CAPTURE_LABEL> --seconds 5
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run network --process-id <CURRENT_APP_PID> --seconds 10
```

Diagnostics with a missing/ambiguous selection fail explicitly. Error messages
are retained when a coupled worker stops. Stop buttons and closing the window
request cancellation; the window waits for workers before releasing resources.
Tray opens settings; it does not silently keep workers after Quit/close.

## Implemented boundaries and remaining acceptance

- D3D11 display + WGC window capture, same-GPU SDR target, fit/stretch/top_strip,
  FP16 linear scRGB preservation, extended-Reinhard HDR mapping, cached shaders,
  waitable flip-model presentation. HDR output, desktop cursor composition,
  rotated desktop capture, arbitrary crop and cross-GPU transfer are not supported.
- Process audio include/exclude-self, event-driven WASAPI, bounded rings,
  linear interpolation/drift adjustment. Nominal capture downsampling above
  48 kHz and output downsampling below 48 kHz fail explicitly; configure endpoints
  at 48 kHz for the supported path. This is not a high-end bandlimited resampler.
- Authenticated/encrypted AES-256-GCM UDP, receiver challenge, replay rejection,
  fixed-size PCM16 stereo packets, bounded jitter and rebuffer on sustained clock
  mismatch. Rebuffer may produce gaps. No claim of seamless long-run sync yet.
- Device loss stops the affected job with an error and requires manual restart;
  automatic hotplug/device-loss recovery is not implemented yet.
- Native settings/tray and startup smoke were checked; visual/keyboard/DPI
  acceptance has not been completed (Computer Use is prohibited in this task).
- Real HDR colour fixtures, foreground-game performance comparison, two-PC audio,
  HDMI listening/recording and multi-hour soak remain required. Unit tests and
  internal presentation counters do not establish receiver acceptance.

See [implementation evidence](../../docs/NATIVE_IMPLEMENTATION.md) and the owning
[project status](../../docs/STATUS.md) before treating this as a replacement.
