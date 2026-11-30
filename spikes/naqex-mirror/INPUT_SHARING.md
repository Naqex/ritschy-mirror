# Chuột và bàn phím giữa hai máy

Naqex Mirror mở trang Mouse Without Borders của Microsoft PowerToys bằng nút
**Kết nối → Mở Mouse Without Borders** hoặc `naqex-mirror.exe --input-settings`. PowerToys xử lý
hook chuột/phím và kết nối trực tiếp giữa hai máy. Luồng này độc lập với video,
HDMI và audio UDP; đóng Mirror không dừng PowerToys. Thoát PowerToys từ tray để
dừng chia sẻ input. Đây là tích hợp provider ngoài, không phải engine Rust mới.

## Cài và ghép máy

Chạy trong thư mục bộ portable trên **cả PC chính và laptop**:

```powershell
./Setup-InputSharing.ps1 -Install -OpenSettings
```

Script dùng bản Microsoft ký số, per-user x64, phiên bản 0.102.3101.0.
Với profile mới, chỉ bật Mouse Without Borders; không bật startup, chế độ service,
clipboard hoặc truyền file. Cấu hình PowerToys có sẵn được giữ nguyên.
Installer PowerToys có thể đăng ký exception firewall riêng giới hạn local subnet;
script không tắt firewall hay thêm rule riêng. Gỡ qua Windows Installed apps.

Mouse Without Borders dùng **TCP15101 cho điều khiển**, TCP15100 cho clipboard.
Nếu cần rule thủ công cho profile chỉ chia sẻ chuột/phím, cho phép TCP15101 từ
máy còn lại; giữ clipboard/file sharing tắt theo cấu hình trial.

1. Bật Mouse Without Borders. PC chính chọn **New key**; trên laptop nhập key đó
   và tên PC chính rồi chọn **Connect**. Key do PowerToys quản lý tại máy, Mirror
   không lưu/copy nó. Việc bỏ mã hóa audio trước đây không thay đổi giao thức này.
2. Kéo laptop sang trái/phải đúng vị trí thực. Với bốn màn PC chính, chuột chuyển
   máy ở biên ngoài desktop; không tự coi màn Dell/capture là một máy riêng.
3. Bật **Move mouse relatively** cho nhiều màn/độ phân giải khác nhau. Giữ
   **Disable easy mouse when an application is in fullscreen** để tránh thoát
   chuột khỏi game. Dùng phím chuyển máy khi đang fullscreen.
4. Mặc định dùng `Ctrl+Alt+F1` / `Ctrl+Alt+F2` theo thứ tự máy. Xem lại
   **Shortcut to switch between machines** nếu cấu hình trước đã đổi.
   Nếu hay chuyển nhầm khi chơi cửa sổ/borderless, đặt Easy Mouse cần giữ Ctrl.

Ưu tiên LAN có dây cho hai máy nếu có; Wi-Fi dùng được nhưng độ trễ phụ thuộc
chất lượng mạng. Chưa có số đo độ trễ hoặc nghiệm thu điều khiển hai máy trong
project. Chế độ thường không điều khiển được UAC/lock screen/app elevated.
Suite PowerToys có dung lượng cài lớn hơn một module riêng; không có module khác
được bật trong profile mới nhưng không đồng nghĩa bằng không overhead.

Trên host hiện tại, mở runner lần đầu từ tiến trình Codex mang package identity
có thể làm PowerToys Settings lỗi XAML và ghi preset vào vùng AppData ảo hóa.
Chạy bộ portable/setup từ Explorer hoặc PowerShell thường. Nếu Settings không
hiện, thoát PowerToys rồi mở PowerToys từ Start menu trước khi bấm nút trong Mirror.

Chỉ kiểm chứng tối thiểu: mở đúng trang cấu hình, ghép máy, di chuột/gõ vài ký tự
trên laptop rồi chuyển về PC chính. Không cần benchmark hoặc full test suite.

Nguồn: [Microsoft hướng dẫn Mouse Without Borders](https://learn.microsoft.com/en-us/windows/powertoys/mouse-without-borders),
[hướng dẫn cài PowerToys](https://learn.microsoft.com/en-us/windows/powertoys/install),
[source phiên bản tích hợp](https://github.com/microsoft/PowerToys/tree/v0.102.3101/src/modules/MouseWithoutBorders).
