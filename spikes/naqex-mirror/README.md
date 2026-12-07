# Naqex Mirror native prototype

Rust/Win32 utility for the dual-PC setup. This is a runnable prototype alongside
the preserved RitschyMirror application, **not a production replacement yet**.
Derived capture/colour approach: RitschyMirror, Copyright (c) 2026 RitschyRigz,
MIT. The repository's original license and attribution remain applicable.

Version 0.4.0 adds automatic saving/restoration, image controls, multi-app/system
return audio and an embedded OBS capture preview.
Version 0.4.1 routes wheel input over closed fields to page scrolling, repaints
after moving controls and avoids resizing the OBS projector when only scrolling.
Version 0.5.0 adds experimental per-monitor mouse edges backed by the paired MWB
provider. It is off by default; two-machine handoff has not been accepted yet.
Version 0.5.1 pauses and hides that experiment after a failed live keyboard/mouse
trial. It cannot start from saved configuration. Use standard MWB as before;
capture, audio and preview remain available.
Version 0.5.2 fixes burst/clock pacing in return audio using nonblocking receive
events and per-worker timers. Display inventory now reports physical pixel sizes
consistently with capture, including when Windows scaling is enabled.
Version 0.5.3 makes the return-audio app picker searchable by friendly name,
window title or executable. Apps with visible windows appear first. Filtering
preserves hidden selections; multiple-app mode shows the total selected count.
Version 0.5.4 extends playback gain to 300%, remembers the preview on/off choice,
and adds temporary local-output muting while the secondary PC sends audio.
Version 0.5.5 adds a lightweight highlight shoulder for HDR→SDR with preserved
midtones and brighter diffuse whites, alongside the existing tone operators.
Version 0.5.6 adds 720p60 alongside 1080p30, 1080p60 and the retained 720p30
capture presets, with exact enabled FPS validation and rollback on failure.
Version 0.5.7 softens missing-packet boundaries, limits playback boost peaks, and
adds live audio counters plus on-demand `--audio-status` JSON snapshots.
Version 0.5.8 adds a supported HDMI resolution selector, moves capture presets
above preview, shows configured resolution, separates HDMI FPS from image filters,
and requests borderless WGC asynchronously.
Version 0.5.9 hardens worker failures, startup source waiting, mute recovery,
config writes and OBS preview lifecycle. Multi-app mixing uses a linked peak
limiter; sender stalls discard the corresponding old PCM instead of replaying it.
Version 0.5.10 fixes the HDMI FPS label alignment and identifies missing startup
devices individually. A running receiver without its sender shows that it is
waiting for the secondary PC.
Version 0.5.11 restricts the HDMI audio picker to Windows HDMI/DisplayPort
endpoints, preserves the filtered endpoint identity on save, and reports duplicate
HDMI/listening selections before the default-output warning.
Version 0.5.12 gives the streaming-PC preview compact responsive controls,
reusing the same embedded OBS projector. Roles are named Máy gaming and Máy
streaming. Each machine's fixed footer shows its own Mirror process CPU, RAM,
GPU, dedicated GPU memory and shared GPU memory. Sampling
runs once per second while visible; OBS resource use is separate. Missing GPU
data is shown as a dash, not zero. Settings adds private committed memory detail.
Version 0.5.13 refreshes display selectors on Windows display changes and before
opening their dropdowns, retaining stable source/target identities when screens
arrive after startup. It does not continuously poll or change Windows topology.
Version 0.5.14 adds local monitor profiles on the Màn hình page and tray menu.
Automation can launch with `--background` to stay in the tray without changing
the saved startup preferences or activating an already running settings window.
Use Cấu hình Windows to arrange/enable/disable displays, enter a profile name and
choose Lưu hiện tại. Áp dụng previews a saved layout; Giữ bố cục saves it in Windows,
or Hoàn tác/20 seconds without confirmation restores the previous layout. Profiles
remember monitor identities, position, primary display, orientation, resolution
and refresh timing; they do not save DPI, HDR settings or application-window
positions. Only Extend layouts are supported. Taskbar · Windhawk opens the
separately installed optional native taskbar/tray extension on the local machine.
Version 0.5.15 embeds the upstream multi-size application icon and Windows file
version metadata. The same icon appears on the window, taskbar and tray; the kit
also includes assets/app.ico and assets/icon.png. Building requires Windows SDK
rc.exe; GNU builds also use .NET Framework cvtres.exe (RC/CVTRES can override paths).
Audio keeps direct UDP protocol v2 from 0.2.0; earlier encrypted audio remains
unsupported. New preference fields are compatible with old configuration files,
but a saved 0.5.0 config should not be reopened using an older executable. Keep
the previous config together with its executable for rollback.

## Build and run

For the portable kit, run `Start-Mirror.ps1` to always show settings, or
`naqex-mirror.exe` to respect the saved hidden-start preference.
No installer is required. The Cargo commands below are for the source checkout.

On the current host, use the installed GNU toolchain (no new toolchain required):

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --locked --offline
./target/release/naqex-mirror.exe
```

New configurations start with all capture/audio jobs stopped. When enabled in
settings, reopening restores jobs that were previously enabled. The app does not
change display modes or the system's default playback device.
Settings are per-user in `%LOCALAPPDATA%/NaqexMirror/config.local.json`.
That file stores local endpoint selections; no pairing key is needed.
Display device paths, playback endpoint IDs, application paths and window
identities are remembered. Raw HWND/PID/GDI identifiers are never trusted after
reopening. Missing sources wait for a match; ambiguous windows require selection.

## Preset capture trên máy phụ

Trong **Hình ảnh → Độ phân giải / FPS**, chọn **720p60**, **1080p30** hoặc
**1080p60**; vẫn có **720p30** và **Giữ thiết lập OBS**. Lựa chọn tự lưu. Đóng rồi
mở lại xem trước để áp dụng; app kiểm tra độ phân giải/FPS card công bố và trả
lại thiết lập trước nếu bị từ chối. Khi OBS đang stream/ghi hình, thay đổi capture
sẽ bị chặn tới khi đầu ra dừng; mở preview với thiết lập không đổi vẫn được.

Các preset chỉ chỉnh nguồn USB capture. Chúng không tự thay đổi độ phân giải
màn HDMI/Dell, canvas hoặc độ phân giải/FPS xuất stream trong OBS. Định dạng nén,
màu sắc, âm thanh và bộ mã hóa OBS giữ nguyên. Chọn 720p60 khi ưu tiên giảm số
pixel capture mà vẫn giữ chuyển động 60fps; mức giảm tải thực tế cần đo trên card.

PC chính có **Độ phân giải HDMI**: giữ độ phân giải Windows, 1280×720 hoặc
1920×1080 nếu driver liệt kê và chấp nhận chế độ ở tần số quét hiện tại. Dừng
truyền hình để chọn, rồi bắt đầu lại. App đổi riêng màn đích trong phiên, không
lưu mode vào registry Windows; khi dừng/thoát bình thường sẽ trả mode trước đó.
Nếu bạn đổi mode bằng app khác trong lúc truyền, app giữ lựa chọn mới đó.
Thoát bất thường có thể để lại mode tạm tới khi Windows/app đặt lại. Vì Dell dùng
chung passthrough, lựa chọn HDMI này đổi cả Dell. Mặc định giữ nguyên Windows.

PC chính hiện độ phân giải nguồn → HDMI đang chạy, với một ô **FPS xuất HDMI**.
**Bộ lọc nhanh** chỉ chọn bộ lọc/tăng nét, không tự thay FPS. Trên laptop, preset
và bộ đệm nằm trước preview; dòng **OBS đang đặt** đọc cấu hình nguồn từ OBS khi
mở trang Hình ảnh hoặc sau khi mở preview. Đây là FPS được cấu hình, không phải
phép đo số frame thực tế mỗi giây. Chọn lại trang để cập nhật sau khi đổi ở OBS.

## Con trỏ và viền capture

Hiện con trỏ khi ghi màn hình hiện dùng Windows Graphics Capture; không bật con
trỏ dùng DXGI Desktop Duplication. WGC có thể tạo viền vàng trên nguồn. App yêu
cầu quyền Borderless và đặt `IsBorderRequired=false`, nhưng không bỏ qua quyền
hoặc policy Windows. Việc xin quyền không chặn capture. Nếu Windows từ chối, mở
**Settings → Privacy & security → Screenshot borders** và bật quyền cho desktop
apps tắt viền; sau đó dừng/bật lại truyền hình. App không sửa registry/policy.
Viền do ứng dụng capture khác yêu cầu vẫn có thể xuất hiện.

## HDR → SDR

**Giữ trắng · nhẹ** là chế độ tone mapping mặc định cho cấu hình mới. Nó giữ
độ sáng tuyến tính tới mức 0,75 so với trắng tham chiếu, sau đó nén mềm highlight
để đỉnh HDR đã khai báo về trắng SDR. Đây là đường cong tùy chỉnh, không phải
BT.2390. Cấu hình cũ giữ operator đã lưu; vẫn chọn được Reinhard, Hable và ACES.

Hệ số nén tính trên CPU, áp dụng trong lượt pixel shader hiện có, không thêm lần
lấy mẫu ảnh, frame readback hoặc LUT. Mặc định dùng 8 bit, bilinear và không tăng
nét. Không cần bộ lọc màu bổ sung trên laptop. Độ trắng tham chiếu và đỉnh HDR vẫn
có thể chỉnh theo nội dung; nguồn SDR FP16 giữ scale 1 và chỉ mã hóa sRGB một lần.

Color range của nguồn USB capture và color range của video OBS là hai thiết lập
khác nhau. Giữ tự nhận diện khi chưa có mẫu chuẩn đo dải màu của card; ép Full
hoặc Partial chỉ theo cảm giác có thể làm xám đen hoặc mất chi tiết sáng/tối.

## Giao diện và chạy nền

- **Hình ảnh:** chọn **Màn hình**, **Cửa sổ** hoặc **Ứng dụng toàn màn hình**,
  sau đó chọn nguồn và **Màn hình xuất** riêng. Chế độ toàn màn hình lọc những cửa
  sổ đang phủ hết màn hình và dùng WGC; không phải game hook, không tự chuyển game
  sang fullscreen hoặc theo cửa sổ foreground. Nếu game độc quyền không hiện trong
  danh sách, dùng nguồn Màn hình. Đầu ra vẫn phủ màn capture như trước.
- **Âm thanh:** **Truyền qua HDMI** và **Nhận âm thanh** trên máy chính;
  máy phụ chọn một ứng dụng, nhiều ứng dụng hoặc toàn máy rồi **Gửi âm thanh**.
  Chế độ toàn máy mặc định loại OBS để tránh gửi ngược tiếng capture.
  Âm lượng HDMI và tiếng nhận từ máy phụ chỉnh được từ 0–300%, mặc định 100%.
  Mức trên 100% có bộ giới hạn đỉnh stereo để giảm hard clipping, không thêm
  lookahead/bộ đệm. Nó không sửa được tiếng đã rè từ nguồn; giảm mức tăng nếu cần.
  **Tắt tiếng máy phụ khi gửi** tạm mute các đầu ra Windows đang hoạt động,
  bao gồm cả âm thanh ngoài ứng dụng được chọn. Âm thanh gửi vẫn lấy bằng process
  loopback. Dừng gửi, thoát app hoặc bỏ chọn sẽ trả lại trạng thái mute ban đầu.
  Thiết bị đầu ra mới cắm trong khi đang gửi cần tắt/bật lại tùy chọn này.
- **Kết nối:** địa chỉ hai máy, bộ đệm âm thanh và **Mở Mouse Without Borders**.
- **Cài đặt:** khởi động cùng Windows, khởi động ẩn, khôi phục luồng và hành vi nút X.
  Thay đổi hợp lệ tự lưu sau khoảng 500 ms; nhập sai giữ cấu hình hợp lệ trước đó.
  Đóng xuống khay giữ các luồng đang chạy; **Thoát ứng dụng**
  trong menu chuột phải biểu tượng khay sẽ dừng luồng và thoát hẳn.

Xem trước mặc định dừng. Mở/dừng xem trước tự lưu; lần mở app sau khôi phục
trạng thái đã bật nếu **Khôi phục luồng khi mở** đang bật. `--preview` chỉ mở
trang Hình ảnh, không ép mở preview đã dừng. Dừng preview không dừng OBS hoặc
stream/ghi hình. Nếu app thoát bất thường khi đang mute, lần mở lại khôi phục
trạng thái loa từ nhật ký tạm trước khi chạy luồng mới.

Mặc định X thu xuống khay; khởi động cùng Windows và khởi động ẩn đều tắt.
Khởi động cùng Windows chỉ đăng ký `NaqexMirror` trong HKCU Run của người dùng
hiện tại, kèm đường dẫn cấu hình; không cần quyền admin hay service. Tắt tùy chọn
này để xóa đăng ký. Khi bật khôi phục, đăng nhập Windows có thể chạy lại luồng
đã bật ở lần trước. Bấm nút **Dừng** để lưu trạng thái tắt; **Thoát ứng dụng** giữ
trạng thái mong muốn cho lần mở sau.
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
2. Pick Discord or multiple original playback applications as return sources,
   or select system audio. OBS and Mirror are rejected as explicit app sources;
   system mode excludes OBS by default. Keep this exclusion enabled when OBS
   monitors the card. App paths remain selected when a process restarts.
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

Settings save automatically. Audio defaults to stereo
48 kHz, game and return volume controls are independent. No mic forwarding,
Discord login automation, microphone denoising or echo-cancellation is added.

## Hình ảnh và preview

Trên máy chính, trang **Hình ảnh** có preset 30/60 fps, nhận diện SDR/HDR,
tone mapping theo độ sáng/Reinhard RGB/Hable/ACES, paper white và đỉnh HDR,
phơi sáng, bão hòa, tương phản, gamma, lọc point/linear/làm nét, crop theo tỉ lệ,
VSync và đầu ra SDR 8/10 bit. Đổi độ sâu màu cần dừng/chạy lại luồng.
Các chỉnh màu, FPS và con trỏ áp dụng trong lúc truyền. Bật **Hiện con trỏ chuột**
chuyển nguồn màn hình từ DXGI sang WGC để Windows ghép con trỏ; tắt dùng DXGI.
Nguồn cửa sổ luôn dùng WGC. Windows vẫn có thể hiện viền báo capture.

Card hiện tại nhận SDR: HDR→SDR phải xử lý trên PC chính trước HDMI. Preset nhẹ
giảm nhịp render; không giảm độ phân giải bề mặt FP16 và chưa có số đo FPS game.
10 bit là định dạng xuất của app, không bảo đảm card USB giữ được 10 bit.
Thuật toán theo độ sáng kế thừa cách tiếp cận upstream; không phải BT.2390 chuẩn.

Trên máy phụ, chọn nguồn OBS rồi **Mở xem trước OBS**: hình nằm ngay trong app.
**Phóng to khi xem trước** phóng to cửa sổ Mirror. OBS vẫn giữ card và làm nhiệm
vụ stream/record; app không mở card lần hai hoặc chép preview qua CPU.
Preset capture và bộ đệm được áp dụng khi mở preview; **Giữ nguyên** không đổi
thiết lập đó. Cấu hình nguồn OBS cũ được sao lưu cục bộ trước lần đổi đầu tiên.
Đóng preview chỉ đóng projector được nhúng, không tắt OBS. Hai ứng dụng cần dùng
cùng chế độ DPI; app báo lỗi nếu khác để tránh Windows đặt lại DPI của OBS.

## Chuột/phím hai máy

Nút **Mở Mouse Without Borders** trong **Kết nối** mở Microsoft PowerToys.
Chạy `./Setup-InputSharing.ps1 -Install -OpenSettings` trên mỗi máy để cài và
ghép máy. Profile mới chỉ bật module này, chặn chuyển ở fullscreen và bật
relative mouse cho nhiều màn. Xem [cách ghép và chuyển máy](INPUT_SHARING.md).
Provider chạy độc lập với Mirror/audio; chưa nghiệm thu độ trễ hai máy.
Phần chuyển biên theo từng màn hình đang tạm dừng và ẩn theo yêu cầu của chủ repo;
MWB chuẩn tiếp tục dùng như trước.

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
  FP16 linear scRGB preservation, tone mapping/image controls, normalized crop,
  WGC cursor option, cached shaders and waitable flip-model presentation.
  HDR output, rotated desktop capture and cross-GPU transfer are not supported.
- Process audio include/exclude-self, event-driven WASAPI, bounded rings,
  linear interpolation/drift adjustment. Nominal capture downsampling above
  48 kHz and output downsampling below 48 kHz fail explicitly; configure endpoints
  at 48 kHz for the supported path. This is not a high-end bandlimited resampler.
- Direct UDP with fixed-size PCM16 stereo packets: no encryption, authentication,
  handshake or key. Sequence/order, bounded jitter and clock rebuffer remain for
  playback correctness. Rebuffer may produce gaps; long-run sync is unverified.
- Device loss stops the affected job with an error and requires manual restart;
  automatic hotplug/device-loss recovery is not implemented yet.
- Multi-app mode opens a capture per independent process tree and mixes one UDP
  stream; it costs more than one app. System mode uses one capture. No comparative
  CPU/latency benchmark has been run. OBS start/stop exclusion is polled each second;
  a transition can briefly return monitored sound. Prefer selected apps for calls.
- A short real two-app LAN trial accepted2007packets without drops/invalid packets
  or rebuffering; the owner confirmed clear sound on gaming USB speakers. This
  does not establish multi-hour sync or general Wi-Fi latency guarantees.
- Native settings/tray and startup smoke were checked; visual/keyboard/DPI
  acceptance has not been completed (Computer Use is prohibited in this task).
- Real HDR colour fixtures, foreground-game performance comparison,
  multi-app listening/echo acceptance and multi-hour soak remain open. Earlier
  single-app LAN audio was heard through gaming USB speakers. Unit tests and
  internal presentation counters do not establish receiver acceptance.

See [implementation evidence](../../docs/NATIVE_IMPLEMENTATION.md) and the owning
[project status](../../docs/STATUS.md) before treating this as a replacement.

## Theo dõi audio

Trang Âm thanh luôn hiện trạng thái/định dạng kể cả khi dừng; khi chạy có bộ đếm theo phiên: gói gửi/nhận, bỏ/trễ, bù thiếu gói,
nạp lại, đệm phát, thời gian hụt và thời gian giới hạn đỉnh. Đây là bộ đếm tích
lũy, không phải tỷ lệ mất gói hay độ trễ từ nguồn đến loa. Thời gian chưa có nguồn,
khởi tạo hoặc sau khi máy gửi dừng có thể tăng hụt/bù tiếng.

Trong cùng phiên đăng nhập Windows, chạy `naqex-mirror.exe --audio-status` để
lấy JSON từ app đang chạy, kể cả đang ẩn. Lệnh không dừng luồng, không ghi PCM,
không cần mở cổng mạng hay ghi log định kỳ. Snapshot tạm được xóa sau khi đọc.
`max_arrival_gap_us` tính khoảng giữa các gói hợp lệ tới receiver, gồm cả ảnh hưởng
lịch chạy máy gửi; nó không phải độ trễ một chiều. `sender_empty_frames` đếm frame
bị thiếu tại nhịp gửi, có thể gồm cả lúc nguồn chưa khởi tạo.

Khi hụt gói, receiver giảm về im lặng trong 1ms và tăng lại trong 1ms đầu gói
hợp lệ kế tiếp. Không phát lặp gói cũ, không thêm thời gian chờ; phần âm thanh
đã mất không được tái tạo. PCM stereo 48kHz/16-bit và bộ đệm mạng cấu hình thủ
công vẫn giữ nguyên. Chưa có Opus hoặc bộ đệm mạng tự điều chỉnh trong bản này.
