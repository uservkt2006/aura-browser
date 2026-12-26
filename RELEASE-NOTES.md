# Aura 1.4.0

Nhà phát triển: Võ Khắc Tâm

Bản này trả lời thẳng các góp ý cộng đồng sau 1.3.2: đo RAM/CPU thật và
tối ưu, dọn sạch tiếng Indonesia còn sót trong mã nguồn, minh bạch quyền
riêng tư, và thêm cử chỉ chuột, kéo thả siêu tốc, tải video/âm thanh.

## RAM/CPU: số đo thật, không quảng cáo

Đo trên cùng một máy ảo Windows Server 2022 (6 vCPU, không GPU thật),
hồ sơ mới tinh hai bên, cửa sổ 1280×800, RAM tính theo Private Bytes
của cả cây tiến trình, CPU theo % một nhân lúc để yên 60 giây:

| Trường hợp | Aura 1.3.2 | Trình duyệt phổ biến đi kèm Windows |
|---|---|---|
| Trang chủ trống | 59 MB · CPU 0,1% | 142 MB · CPU 2,9% |
| 1 tab trang tin tức | 213 MB · CPU 9,7% | 335 MB · CPU 5,4% |
| 5 tab đã tải thật | 674 MB · CPU 6,4% | 854 MB · CPU 9,9% |
| 10 tab đã tải thật | 1.167 MB · CPU 6,5% | 1.626 MB · CPU 13,3% |
| 1 tab xem video | 492 MB · CPU 40–60% | 313 MB · CPU ~3% |

Nói thẳng: Aura nhẹ RAM hơn ở đa tab nhờ tab ngủ và dùng chung tiến
trình theo trang, nhưng xem video trên máy không GPU thì tốn CPU hơn
hẳn vì giải mã video bằng CPU. Trên máy có GPU thật khoảng cách này
nhỏ hơn nhiều. Tắt Shields trên trang tin tức làm RAM tăng gần gấp đôi
và CPU tăng hơn mười lần (quảng cáo tự tải), nên Shields đang tiết
kiệm ròng rất lớn.

Tối ưu trong 1.4.0: tab ngủ lâu tự giải phóng khỏi bộ nhớ sau 15 phút
(mặc định mới, chỉnh được), bộ đệm video giảm một nửa, script phát
hiện biểu mẫu đăng nhập và script dọn quảng cáo chạy thưa hơn, script
ẩn quảng cáo bỏ qua bước lọc thừa.

## Mã nguồn sạch tiếng Indonesia

- Toàn bộ chú thích tiếng Indonesia đã dịch sang tiếng Việt.
- Khóa dịch giao diện chuyển từ tiếng Indonesia sang tiếng Anh
  (662 chuỗi, 6 ngôn ngữ giữ nguyên thứ tự).
- Script nhúng trong mã Rust tách thành tệp riêng ở `assets/js/`.
- Tệp dữ liệu hồ sơ đổi tên tiếng Anh (`settings.json`, `history.json`,
  `vault.json`…) với cơ chế đọc cả tên cũ, ghi tên mới: nâng cấp không
  mất dữ liệu, đồng bộ vẫn đọc được gói từ bản cũ.

## Quyền riêng tư minh bạch

- Trang mới `aura://privacy`: Aura không có telemetry, không mã định
  danh; liệt kê rõ Aura liên lạc máy chủ nào (cập nhật, bộ lọc, gợi ý
  tìm kiếm, logo dấu trang, đồng bộ khi bạn bật) và tắt ở đâu.
- Thêm công tắc tắt tự cập nhật bộ lọc và tắt tự lấy logo dấu trang.
- Bộ cài vẫn chưa ký số: tải từ trang phát hành chính thức và đối
  chiếu SHA-256 đính kèm. Mã nguồn mở MIT để kiểm chứng.

## Tính năng mới

- **Cử chỉ chuột**: giữ chuột phải kéo — trái quay lại, phải tiến, lên
  đầu trang, xuống cuối trang, lên-xuống tải lại, xuống-lên tab mới,
  xuống-phải đóng tab, lên-trái mở lại tab. Tắt được trong Cài đặt.
- **Kéo thả siêu tốc**: kéo liên kết, ảnh hoặc chữ đã chọn thả ra vùng
  trống để mở tab mới / tìm kiếm.
- **Tải video/âm thanh trên trang** (menu chuột phải): tải tệp trực
  tiếp mà trang cung cấp. Luồng chia đoạn và nội dung có DRM không hỗ
  trợ và không lách.
- Chặn quảng cáo video và reCAPTCHA đã kiểm chứng lại: không hiện
  quảng cáo, không bị nhắc tắt trình chặn, reCAPTCHA tải và hoạt động
  bình thường ở chế độ Chuẩn.

## Cài đặt

Tải `Aura-Setup.exe` đính kèm. Bộ cài chưa ký số, SmartScreen có thể
cảnh báo: More info → Run anyway. Dữ liệu hồ sơ `%LOCALAPPDATA%\Aura`
được giữ nguyên khi nâng cấp.
