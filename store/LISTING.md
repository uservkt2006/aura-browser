# Microsoft Store listing

## Before uploading

1. Partner Center > Apps and games > New product > MSIX or PWA app. Reserve the name.
2. Open Product identity and copy these into `store/identity.json`:
   - Package/Identity/Name -> `Name`
   - Package/Identity/Publisher -> `Publisher`
   - Package/Properties/PublisherDisplayName -> `PublisherDisplayName`
   - the reserved name -> `DisplayName`
3. Run `.\build-msix.ps1` and upload `dist\Aura-<version>.msix`.

## Fields

- Category: Utilities & tools
- Privacy policy: privacy.html
- Website: https://github.com/uservkt2006/aura-browser
- Price: Free
- Screenshots: `store/screenshots`

## Reason for runFullTrust

Aura is a native Win32 desktop browser written in Rust. It draws its own
window, uses WebView2 to display web pages, and saves downloads where the
user chooses.

## Short description

A light, private web browser for Windows, written in Rust. No telemetry,
no ads, open source.

## Description

Aura is a light web browser with its own Pearl interface, built in Rust
for Windows. It blocks ads and trackers out of the box, keeps your data
on your own machine, and has no telemetry and no user identifier.

- Aura Shields: ad/tracker blocking (EasyList + EasyPrivacy + ABPVN),
  per-site controls, third-party cookie blocking, HTTPS upgrade
- Tab sleeping and memory saver with live memory meter
- Mouse gestures and super drag; direct media download from the page menu
- Extensions (MV2/MV3) with side panel
- End-to-end encrypted Aura Sync (optional, off by default)
- Password manager with encrypted vault and PIN
- Themes, custom light/dark background colors, wallpapers
- Screenshot, reading list, tab groups, install web apps (PWA)
- Privacy page (`aura://privacy`) listing every server Aura contacts
  and how to turn each one off
- English, Indonesia, Español, 中文, العربية, Tiếng Việt

Web pages are displayed by Microsoft WebView2. Source code is open
(MIT) at https://github.com/uservkt2006/aura-browser.

## Mô tả (Tiếng Việt)

Aura là trình duyệt nhẹ viết bằng Rust cho Windows, giao diện Aura
Pearl riêng, chặn quảng cáo/theo dõi sẵn, dữ liệu ở lại máy của bạn,
không telemetry, không mã định danh người dùng.

- Aura Shields: chặn quảng cáo/theo dõi (EasyList + EasyPrivacy +
  ABPVN), chỉnh riêng từng trang, chặn cookie bên thứ ba, nâng HTTPS
- Tab ngủ tiết kiệm RAM kèm đồng hồ bộ nhớ trực tiếp
- Cử chỉ chuột, kéo thả siêu tốc, tải video/âm thanh trực tiếp
- Tiện ích mở rộng (MV2/MV3) kèm side panel
- Đồng bộ Aura Sync mã hóa đầu cuối (tùy chọn, mặc định tắt)
- Quản lý mật khẩu, kho mã hóa, mã PIN
- Chủ đề, màu nền sáng/tối tùy chỉnh, hình nền
- Chụp màn hình, danh sách đọc sau, nhóm tab, cài web thành ứng dụng
- Trang quyền riêng tư (`aura://privacy`) liệt kê mọi máy chủ Aura
  liên lạc và cách tắt từng mục
- Tiếng Việt, English, Indonesia, Español, 中文, العربية

Trang web hiển thị bằng Microsoft WebView2. Mã nguồn mở (MIT) tại
https://github.com/uservkt2006/aura-browser.

## Search terms

browser, web browser, lightweight browser, private browser, rust,
ad blocker
