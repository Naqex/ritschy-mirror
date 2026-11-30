# Naqex Mirror native prototype

Rust/Win32 utility for the dual-PC setup. This is a runnable prototype alongside
the preserved RitschyMirror application, **not a production replacement yet**.
Derived capture/colour approach: RitschyMirror, Copyright (c) 2026 RitschyRigz,
MIT. The repository's original license and attribution remain applicable.

Version 0.3.0 adds the redesigned desktop UI and startup/tray preferences.
Audio keeps direct UDP protocol v2 from 0.2.0; earlier encrypted audio remains
unsupported. New preference fields are compatible with old configuration files,
but a saved 0.3.0 config should not be reopened using the old 0.2.0 executable.

## Build and run

For the portable kit, run `Start-Mirror.ps1` to always show settings, or
`naqex-mirror.exe` to respect the saved hidden-start preference.
No installer is required. The Cargo commands below are for the source checkout.

On the current host, use the installed GNU toolchain (no new toolchain required):

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked --offline
./target/release/naqex-mirror.exe
```

The settings window opens without automatically capturing, changing display
modes, starting networking, or changing the system's default playback device.
Settings are per-user in `%LOCALAPPDATA%/NaqexMirror/config.local.json`.
That file stores local endpoint selections; no pairing key is needed.
Source displays/windows and secondary audio processes must be selected anew
after reopening the app, because this prototype does not persist stable device/
process identities safely across topology changes or Windows ID reuse.

## Giao diện và chạy nền

- **Hình ảnh:** chọn **Màn hình**, **Cửa sổ** hoặc **Ứng dụng toàn màn hình**,
  sau đó chọn nguồn và **Màn hình xuất** riêng. Chế độ toàn màn hình lọc những cửa
  sổ đang phủ hết màn hình và dùng WGC; không phải game hook, không tự chuyển game
  sang fullscreen hoặc theo cửa sổ foreground. Nếu game độc quyền không hiện trong
  danh sách, dùng nguồn Màn hình. Đầu ra vẫn phủ màn capture như trước.
- **Âm thanh:** **Truyền qua HDMI** và **Nhận âm thanh** trên máy chính;
  máy phụ chọn ứng dụng rồi **Gửi âm thanh**. Thanh âm lượng áp dụng ngay.
- **Kết nối:** địa chỉ hai máy, bộ đệm âm thanh và **Mở Mouse Without Borders**.
- **Cài đặt:** khởi động cùng Windows, khởi động ẩn và hành vi nút X. Bấm
  **Lưu cài đặt** để lưu. Đóng xuống khay giữ các luồng đang chạy; **Thoát ứng dụng**
  trong menu chuột phải biểu tượng khay sẽ dừng luồng và thoát hẳn.

Mặc định X thu xuống khay; khởi động cùng Windows và khởi động ẩn đều tắt.
Khởi động cùng Windows chỉ đăng ký `NaqexMirror` trong HKCU Run của người dùng
hiện tại, kèm đường dẫn cấu hình; không cần quyền admin hay service. Tắt tùy chọn
này rồi lưu để xóa đăng ký. Đăng nhập Windows không tự bắt đầu truyền hình/âm thanh.
Nếu Windows không tạo được biểu tượng khay, app giữ cửa sổ hiện để không bị kẹt ẩn.
Mở app lần nữa gọi lại cửa sổ đang chạy; khi Windows gọi startup lần hai, app không
làm bật cửa sổ ẩn. Cửa sổ co giãn theo DPI và cuộn khi thiếu chiều cao.

## PC gaming

1. Select **Máy chính**. Choose the source type, screen/window and capture-card output
   (the existing Dell passthrough output, not the source itself).
2. Select the HDMI audio output and the USB speaker/headphone listening output.
   Keep USB speakers as the Windows default. The app rejects HDMI as default to
   prevent a direct signal plus a duplicate. Apps explicitly routed to HDMI can
   still create duplicate audio; leave game/app playback on the local speakers.
3. **Bắt đầu truyền hình** starts the picture. **Truyền qua HDMI** starts the process-loopback
   audio bridge, which excludes the app's own output (including LAN playback).
4. To hear the secondary machine, configure the local/peer IP:port addresses,
   select listening speakers and choose **Nhận âm thanh**.

The card and Dell see the same picture. Stopping mirroring returns the Dell to
the extended desktop, which the card also sees. Use the OBS privacy scene before
showing desktop content. The app does not alter HDR, resolution or refresh rate.

## Laptop / secondary PC

1. Run the same executable and select **Máy phụ**. No local video pipeline
   is needed: OBS receives the card directly over USB.
2. Pick Discord (or another original playback application) as the return source.
   OBS and this app are rejected as return sources, avoiding returned game sound.
3. Configure the reverse local/peer IP:port pair. Either side can start first;
   no handshake or key exchange is required. Use wired LAN first.
4. In OBS, choose **Digital Audio Interface (USB3 Digital Audio)** for the card,
   not the laptop microphone. Capture audio only is independent of monitoring.
   Select laptop headphones/speakers as the monitoring device if you need to
   inspect card sound. Do not leave duplicate card sources enabled. Disable card
   monitoring when its delayed game sound would be heard alongside direct game.

For example, gaming binds `<GAMING_LAN_IP>:48080` and peers to
`<LAPTOP_LAN_IP>:48081`; laptop uses the inverse. The app sends plain PCM UDP
directly to the configured peer. It does not edit firewall rules or auto-discover
peers. An OS firewall may need an explicit allow rule before the cross-PC test.

**Lưu cài đặt** saves locally; it never auto-starts workers. Audio defaults to stereo
48 kHz, game and return volume controls are independent. No mic forwarding,
Discord login automation, microphone denoising or echo-cancellation is added.

## Chuột/phím hai máy

Nút **Mở Mouse Without Borders** trong **Kết nối** mở Microsoft PowerToys.
Chạy `./Setup-InputSharing.ps1 -Install -OpenSettings` trên mỗi máy để cài và
ghép máy. Profile mới chỉ bật module này, chặn chuyển ở fullscreen và bật
relative mouse cho nhiều màn. Xem [cách ghép và chuyển máy](INPUT_SHARING.md).
Provider chạy độc lập với Mirror/audio; chưa nghiệm thu độ trễ hai máy.

## Diagnostics

```powershell
./target/release/naqex-mirror.exe --inventory
./target/release/naqex-mirror.exe --ui-smoke
./target/release/naqex-mirror.exe --show
./target/release/naqex-mirror.exe --quit
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run process-capture --seconds 3
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run video --source <DISPLAY_LABEL> --target <CAPTURE_LABEL> --seconds 5
./target/release/naqex-mirror.exe --config <LOCAL_CONFIG> --run network --process-id <CURRENT_APP_PID> --seconds 10
```

Diagnostics with a missing/ambiguous selection fail explicitly. Error messages
are retained when a coupled worker stops. Stop buttons and closing the window
request cancellation; the window waits for workers before releasing resources.
Tray opens settings. X follows the saved close preference; explicit Quit stops
workers and exits. Release builds use the Windows subsystem, so normal launch
does not create a console; CLI diagnostics can attach the invoking console.

## Implemented boundaries and remaining acceptance

- D3D11 display + WGC window capture, same-GPU SDR target, fit/stretch/top_strip,
  FP16 linear scRGB preservation, extended-Reinhard HDR mapping, cached shaders,
  waitable flip-model presentation. HDR output, desktop cursor composition,
  rotated desktop capture, arbitrary crop and cross-GPU transfer are not supported.
- Process audio include/exclude-self, event-driven WASAPI, bounded rings,
  linear interpolation/drift adjustment. Nominal capture downsampling above
  48 kHz and output downsampling below 48 kHz fail explicitly; configure endpoints
  at 48 kHz for the supported path. This is not a high-end bandlimited resampler.
- Direct UDP with fixed-size PCM16 stereo packets: no encryption, authentication,
  handshake or key. Sequence/order, bounded jitter and clock rebuffer remain for
  playback correctness. Rebuffer may produce gaps; long-run sync is unverified.
- Device loss stops the affected job with an error and requires manual restart;
  automatic hotplug/device-loss recovery is not implemented yet.
- Native settings/tray and startup smoke were checked; visual/keyboard/DPI
  acceptance has not been completed (Computer Use is prohibited in this task).
- Real HDR colour fixtures, foreground-game performance comparison, two-PC audio,
  HDMI listening/recording and multi-hour soak remain required. Unit tests and
  internal presentation counters do not establish receiver acceptance.

See [implementation evidence](../../docs/NATIVE_IMPLEMENTATION.md) and the owning
[project status](../../docs/STATUS.md) before treating this as a replacement.
