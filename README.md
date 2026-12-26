<h1 align="center">Aura</h1>

<p align="center"><b>Trình duyệt cá nhân nhẹ cho Windows 10/11, viết bằng Rust, giao diện tiếng Việt.</b></p>

<p align="center">
  <a href="https://github.com/uservkt2006/aura-browser/releases/latest/download/Aura-Setup.exe">
    <img alt="Tải Aura cho Windows" src="https://img.shields.io/badge/T%E1%BA%A3i_Aura_cho_Windows-1.4.0-b98a44?style=for-the-badge">
  </a>
</p>

### ⬇️ [Tải Aura cho Windows](https://github.com/uservkt2006/aura-browser/releases/latest/download/Aura-Setup.exe)

Không cần quyền admin, có nút **Tùy chỉnh** chọn vị trí cài đặt. Bộ cài chưa ký số nên Windows
SmartScreen có thể cảnh báo — chọn **More info → Run anyway** nếu bạn tin tưởng nguồn file.
Aura tự kiểm tra bản mới trên GitHub và hỏi trước khi cài, không tự cài lặng.

**Điểm nổi bật:** tab ngang gọn tối đa diện tích duyệt web · Aura Shields chặn quảng cáo/theo dõi
(EasyList + EasyPrivacy + ABPVN) · tiện ích mở rộng MV2/MV3 kèm side panel · đồng bộ
Aura Sync mã hóa đầu-cuối · quản lý mật khẩu · lưu web thành ứng dụng desktop (PWA) · cá nhân hóa
Aura Pearl với màu nền sáng/tối tùy chỉnh · gợi ý tìm kiếm trực tuyến khi gõ.

Ảnh chụp màn hình (trang chủ, tùy biến giao diện, menu dấu trang, cài đặt) nằm ở
[`docs/screenshots/`](docs/screenshots/) — trong kho GitHub ảnh được lưu dạng `.png.b64`
(kênh đẩy hiện tại chỉ nhận text), giải mã base64 để xem; bản PNG gốc nằm trong gói mã nguồn trên Drive.

Aura là trình duyệt cá nhân hóa: giao diện tiếng Việt, tab ngang gọn để tối đa diện tích duyệt web,
hồ sơ riêng kèm proxy từng hồ sơ, gợi ý tìm kiếm trực tuyến khi gõ, Aura Shields chặn quảng cáo/theo dõi
(EasyList + EasyPrivacy + ABPVN) với panel chỉnh riêng từng trang, chế độ chống nhận diện Chuẩn/Farbling,
tiện ích mở rộng (MV2/MV3, side panel), đồng bộ Aura Sync mã hóa đầu-cuối, quản lý mật khẩu,
chụp màn hình, danh sách đọc sau và nhóm tab.

Tính năng nổi bật (1.4.0):

- **Cử chỉ chuột + kéo thả siêu tốc**: giữ chuột phải kéo để quay lại/tiến/đầu-cuối trang/
  tải lại/đóng-mở tab; kéo liên kết, ảnh hoặc chữ đã chọn thả ra vùng trống để mở tab mới.
  **Tải video/âm thanh trên trang** từ menu chuột phải (tệp trực tiếp, không lách DRM).
- **Quyền riêng tư minh bạch** (`aura://privacy`): không telemetry, không mã định danh;
  liệt kê rõ Aura liên lạc máy chủ nào và tắt ở đâu, gồm công tắc tắt tự cập nhật bộ lọc
  và tắt tự lấy logo dấu trang.
- **RAM đo thật**: trên cùng máy ảo Windows không GPU, hồ sơ mới, Aura dùng 674 MB ở 5 tab
  và 1.167 MB ở 10 tab so với 854 MB / 1.626 MB của trình duyệt phổ biến đi kèm Windows;
  xem video trên máy không GPU tốn CPU hơn vì giải mã bằng CPU. Chi tiết trong ghi chú phát hành.
- **Dấu trang đầy đủ**: chuột phải vào dấu trang/thư mục trên thanh dấu trang và trình quản lý
  để mở, mở tất cả, mở cửa sổ mới/riêng tư/nhóm tab, sửa, cắt/sao chép/dán, xóa, thêm trang/thư mục,
  sắp xếp theo tên, hiện/ẩn thanh dấu trang. Chuột phải vào trang/tab để thêm dấu trang.
- **Lưu web thành ứng dụng desktop (PWA)**: nút cài ứng dụng trên thanh địa chỉ khi trang có manifest,
  lối tắt Desktop + Start Menu mở cửa sổ ứng dụng tối giản, trang quản lý/gỡ ứng dụng, dùng chung dữ liệu hồ sơ.
- **Cá nhân hóa giao diện Aura Pearl**: 18 màu chủ đạo + màu tùy chỉnh, **màu nền riêng cho chế độ
  sáng và tối** (nhập hex, chọn từ bảng màu, đặt lại mặc định; chữ tự đổi sáng/tối cho dễ đọc),
  hình nền chủ đề/chuyển sắc/ảnh riêng (làm mờ, làm tối), mật độ, độ bo góc, cỡ chữ,
  sáng/tối/tự động theo lịch, tiện ích và bố cục tab mới, xuất/nhập giao diện (`aura-theme.json`).
- **Cài đặt đầy đủ**: xóa dữ liệu duyệt web theo khoảng thời gian và loại dữ liệu, hành vi khởi động,
  công cụ tìm kiếm tự thêm, thư mục tải xuống/hỏi nơi lưu, thu phóng trang mặc định, tăng tốc phần cứng,
  chạy nền ở khay hệ thống, đặt lại cài đặt, trình duyệt mặc định, nhập dấu trang/lịch sử từ trình duyệt khác.
- **Tự cập nhật qua GitHub**: Aura kiểm tra bản mới nhất tại
  [github.com/uservkt2006/aura-browser](https://github.com/uservkt2006/aura-browser) khi khởi động và khi
  bấm *Kiểm tra bản cập nhật* trong mục Giới thiệu; tải về kiểm tra SHA-256 rồi hỏi trước khi cài,
  không bao giờ tự cài lặng.

## Cài đặt

Chạy `Aura-Setup.exe`. Màn hình đầu hiện vị trí cài đặt mặc định
`%LOCALAPPDATA%\Programs\Aura` (không cần quyền admin) và nút **Tùy chỉnh** để chọn thư mục khác
(chọn `D:\Apps` sẽ cài vào `D:\Apps\Aura`). Nâng cấp và gỡ cài đặt tôn trọng vị trí đã chọn.
Bộ cài tạo lối tắt Desktop + Start Menu và mục gỡ cài đặt trong Windows Settings.
Dữ liệu hồ sơ nằm ở `%LOCALAPPDATA%\Aura` và được giữ nguyên khi nâng cấp/gỡ cài đặt
(trừ khi chọn xóa dữ liệu lúc gỡ). Cài lặng: `Aura-Setup.exe --silent [--dir=D:\Apps]`.

> Bộ cài chưa ký số nên Windows SmartScreen có thể cảnh báo "Windows protected your PC".
> Chọn **More info → Run anyway** nếu bạn tin tưởng nguồn file.

## Build từ mã nguồn

Cần [Rust](https://rustup.rs/) với toolchain MSVC trên Windows 64-bit:

```powershell
.\build.ps1 -Test
```

Lệnh này chạy test và ghi `Aura.exe` + `Aura-Setup.exe` vào `dist\`.
Chỉ build trình duyệt: `cargo build --release -p aura`.

Từ Linux có thể build chéo bằng `cargo-xwin` (target `x86_64-pc-windows-msvc`):
build `aura` trước, chép exe thành `dist/Aura.exe`, rồi build `aura-setup`
(bộ cài nhúng `dist/Aura.exe` vào trong).

## Cấu trúc dự án

| Đường dẫn | Nội dung |
| --- | --- |
| `src/` | Trình duyệt: cửa sổ, tab, giao diện, cài đặt, trang chủ, tiện ích |
| `src/engine.rs` | Tích hợp thành phần hiển thị web |
| `src/filters.rs` | Bộ lọc quảng cáo/theo dõi (EasyList/EasyPrivacy/ABPVN) |
| `src/crx.rs`, `src/ext.rs` | Tiện ích mở rộng |
| `src/aurasync.rs` | Aura Sync mã hóa đầu-cuối |
| `src/vault.rs`, `src/pw.rs` | Kho mật khẩu |
| `setup/` | Bộ cài đặt và gỡ cài đặt |
| `assets/` | Icon, logo, font Be Vietnam Pro, bảng chuỗi `lang.txt`, danh sách lọc |

Đăng nhập tài khoản trực tuyến (tùy chọn) cần file cấu hình OAuth client riêng (`google.json`), đặt cạnh `Aura.exe`
hoặc thư mục dữ liệu; file này bị git-ignore và không bao giờ được commit.
Không có file này trình duyệt vẫn chạy bình thường, chỉ tắt đăng nhập tài khoản trực tuyến.

Một số file nhị phân (icon, font, QR) trong kho GitHub được lưu dạng base64 ở `assets/binary/*.b64`
để đẩy qua kênh text; xem `assets/binary/README.md` để giải mã về đúng vị trí trước khi build.

Aura Sync mặc định dùng máy chủ `sync.tmtools.io.vn` của nhà phát triển; dữ liệu đồng bộ được
mã hóa đầu-cuối bằng mã đồng bộ của bạn (máy chủ chỉ giữ bản mã). Gợi ý tìm kiếm trực tuyến
khi gõ có thể tắt trong Cài đặt → Chung. Danh sách lọc Shields đóng gói sẵn để chạy ngoại tuyến và
tự cập nhật hằng tuần từ nguồn chính thức (xem NOTICE.md).

## Giấy phép

Mã nguồn Aura theo giấy phép [MIT](LICENSE) © 2026 madriztra (tác giả bản gốc Madify,
Aura là bản fork cá nhân hóa). Xem thêm [NOTICE.md](NOTICE.md) về giấy phép của
danh sách lọc quảng cáo và font chữ đi kèm.

Thành phần hiển thị web tích hợp của hệ điều hành thuộc về nhà cung cấp của nó, theo điều khoản riêng.

## Nhà phát triển & ủng hộ (donate)

**Nhà phát triển: Võ Khắc Tâm**

Nếu Aura hữu ích với bạn, bạn có thể ủng hộ nhà phát triển:

- Ngân hàng: **MB Bank**
- Số tài khoản: **666799979**
- Chủ tài khoản: **VO KHAC TAM**

Mã QR donate nằm trong `assets/binary/donate-qr.png.b64` (giải mã theo `assets/binary/README.md`).
