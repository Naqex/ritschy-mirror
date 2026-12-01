# Chuột và bàn phím giữa hai máy

Naqex Mirror mở trang Mouse Without Borders của Microsoft PowerToys bằng nút
**Kết nối → Mở Mouse Without Borders** hoặc `naqex-mirror.exe --input-settings`. PowerToys xử lý
hook chuột/phím và kết nối trực tiếp giữa hai máy. Luồng này độc lập với video,
HDMI và audio UDP; đóng Mirror không dừng PowerToys. Thoát PowerToys từ tray để
dừng chia sẻ input. Đây là tích hợp provider ngoài, không phải engine Rust mới.

## Chuyển theo từng màn hình — 0.5.0 thử nghiệm

**Tạm dừng từ0.5.1 theo yêu cầu chủ repo:** lượt thử thực tế chưa đạt và gây lỗi
phím. Các control bị ẩn, worker bị chặn khởi chạy kể cả config cũ đang bật. Đã
khôi phục Easy Mouse chuẩn trên cả hai máy; chưa tiếp tục debug hay bật lại phần
này. Mô tả dưới đây chỉ ghi lại thiết kế thử nghiệm để có thể xem xét sau.

Phần Rust bổ sung việc chọn biên và đặt vị trí con trỏ; MWB tiếp tục truyền chuột,
phím qua kết nối đã ghép. Cấu hình này hiện **tắt**, chờ kiểm tra hai máy vì laptop
đã tắt. Đã có code và kiểm tra cục bộ, chưa có nghiệm thu chuyển chuột thực tế.

Trên máy chính, trong **Kết nối**:

- **Máy phụ nằm dưới:** chọn màn 4 để đi qua cạnh dưới của màn capture/Dell.
- **Máy phụ ở bên phải:** chọn màn 3 để đi qua cạnh phải màn đó.
- **Không dùng cạnh này:** bỏ một kết nối. Các số trong danh sách lấy từ tên màn
  của Windows, thay cho thứ tự liệt kê GPU.

Khi kiểm tra thực tế, cả hai máy phải chạy cùng bản và bật **Chuyển chuột theo màn
hình**. Cạnh trên của màn chính laptop trở về cạnh dưới đã chọn; cạnh trái trở về
cạnh phải đã chọn. Vị trí dọc biên được đổi theo tỉ lệ độ phân giải. Chỉ nối phần
biên không sát một màn khác của cùng PC; chừa góc 24px và có thời gian chống chuyển
lặp. Đây là hai kết nối biên, không phải biến laptop thành màn Windows thứ năm.

Giới hạn hiện tại: đúng hai máy MWB đã ghép, chuột/phím vật lý ở PC chính, màn
chính của máy phụ và địa chỉ IPv4 rõ ràng. Không chuyển khi foreground fullscreen,
giữ nút chuột hoặc phím bổ trợ. Chưa hỗ trợ kéo-thả đang giữ nút qua biên, UAC hay
desktop khóa. Đổi topology/ghép máy/phím chuyển MWB thì tắt/bật lại tính năng.

Khi cả Mirror và MWB bên kia sẵn sàng, app tạm tắt Easy Mouse chuẩn để hai bộ
chuyển biên không tranh nhau. Nó dùng phím chuyển máy hiện có của MWB và một kênh
UDP48082 chỉ điều phối vị trí/trạng thái chuyển, dùng IP từ cấu hình hai máy.
Phần này không gửi toàn bộ chuyển động hay bàn phím lần hai. Không tự thêm rule
firewall, service, clipboard hay file sharing. Nếu firewall chặn, cần cho phép
đúng executable/cổng/peer khi kiểm tra kết nối thực tế.

Mất peer hoặc tắt tính năng sẽ nhả quyền quản lý biên và khôi phục lựa chọn Easy
Mouse trước đó. Bản khôi phục cục bộ cạnh file settings của MWB giữ giá trị cũ nếu
app bị dừng đột ngột; lần bật lại sẽ đọc giá trị đó. Nếu tiến trình crash khi đang
điều khiển laptop, dùng phím MWB đã ghép (ở bố trí hiện tại là Ctrl+Alt+F1) để về
PC chính, rồi mở lại Mirror. **Về máy chính** yêu cầu chính bộ điều phối trả quyền
về PC chính. Không coi đây là cơ chế phục hồi đã nghiệm thu trên hai máy.

`--edge-check --config <LOCAL_CONFIG>` chỉ đọc cấu hình/geometry và kết nối TCP
MWB; không cài hook, chuyển chuột hoặc sửa MWB. Khi chẩn đoán phải chạy trong
desktop có các màn thật. Không đưa file settings, pairing key hoặc config riêng
của hai máy vào Git/bộ portable.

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
