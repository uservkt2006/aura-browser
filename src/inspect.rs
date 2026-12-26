//! Cửa sổ DevTools (F12, "Inspect") do chính máy web mở. Tại đây cửa sổ và cài đặt ban đầu của nó
//! được đồng bộ với Aura: màu thanh tiêu đề, biểu tượng, chủ đề và không có trang quảng bá Edge.
//! Ngôn ngữ của nó không chỉnh được: WebView2 chỉ kèm văn bản DevTools tiếng Anh.

use crate::gfx::cr;
use std::cell::Cell;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    /// Tối, màu thanh tiêu đề và màu văn bản của nó.
    static COLORS: Cell<(bool, u32, u32)> = const { Cell::new((true, 0, 0xffffff)) };
    static HOOK: Cell<(u32, [HWINEVENTHOOK; 2])> = const { Cell::new((0, [HWINEVENTHOOK(std::ptr::null_mut()); 2])) };
}

pub fn colors(dark: bool, bar: u32, text: u32) {
    COLORS.set((dark, bar, text));
}

/// Trang điểm cửa sổ DevTools do tiến trình máy web `pid` mở.
pub fn watch(pid: u32) {
    let (old, hooks) = HOOK.get();
    if old == pid || pid == 0 {
        return;
    }
    unsafe {
        for h in hooks.into_iter().filter(|h| !h.is_invalid()) {
            let _ = UnhookWinEvent(h);
        }
        // Tiêu đề của nó đôi khi chỉ đầy đủ sau khi cửa sổ hiện ra.
        let on = |e| SetWinEventHook(e, e, None, Some(event), pid, 0, WINEVENT_OUTOFCONTEXT);
        HOOK.set((pid, [on(EVENT_OBJECT_SHOW), on(EVENT_OBJECT_NAMECHANGE)]));
    }
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let mut b = [0u16; 32];
    let n = GetWindowTextW(hwnd, &mut b) as usize;
    if !String::from_utf16_lossy(&b[..n]).starts_with("DevTools - ") || GetAncestor(hwnd, GA_ROOT) != hwnd {
        return;
    }
    let (dark, bar, text) = COLORS.get();
    let set = |what, v: u32| {
        let _ = DwmSetWindowAttribute(hwnd, what, &v as *const _ as *const _, 4);
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32);
    set(DWMWA_CAPTION_COLOR, cr(bar).0);
    set(DWMWA_TEXT_COLOR, cr(text).0);
    set(DWMWA_BORDER_COLOR, 0xffff_fffe);
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
    if let Some(icon) = GetModuleHandleW(None).ok().and_then(|m| LoadIconW(Some(m.into()), PCWSTR(1 as _)).ok()) {
        for size in [ICON_SMALL, ICON_BIG] {
            let _ = PostMessageW(Some(hwnd), WM_SETICON, WPARAM(size as usize), LPARAM(icon.0 as isize));
        }
    }
}

/// Cài đặt ban đầu DevTools. Chủ đề bảng của nó chỉ ghi khi chủ đề Aura thay đổi, nên lựa chọn của người dùng
/// trong DevTools không bị ghi đè. Được gọi trước khi máy web khởi động.
pub fn prepare(root: &Path) {
    let file = root.join("Default").join("Preferences");
    if root.join("lockfile").exists() {
        return; // máy web của nó vẫn đang chạy và sẽ ghi cùng một tệp
    }
    let (dark, bar, _) = COLORS.get();
    let theme = if dark { "dark" } else { "default" };
    let mut v = match std::fs::read(&file) {
        Ok(b) => match serde_json::from_slice::<serde_json::Value>(&b) {
            Ok(v) if v.is_object() => v,
            _ => return, // đừng chạm vào tệp không nhận diện được
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(_) => return,
    };
    let mark = format!("{theme} {bar:06x}");
    let old = v["devtools"]["preferences"]["aura"].as_str().map(String::from);
    if old.as_deref() == Some(&mark) {
        return;
    }
    // Thanh tiêu đề của nó do máy web vẽ bằng màu chủ đề hồ sơ, mặc định là xanh nhấn Windows.
    if !v["browser"].is_object() {
        v["browser"] = serde_json::json!({});
    }
    if !v["browser"]["theme"].is_object() {
        v["browser"]["theme"] = serde_json::json!({});
    }
    let (seed, scheme) = ((0xff00_0000 | bar) as i32, if dark { 2 } else { 1 });
    let t = &mut v["browser"]["theme"];
    for k in ["user_color", "user_color2"] {
        t[k] = seed.into();
    }
    for k in ["color_scheme", "color_scheme2"] {
        t[k] = scheme.into();
    }
    t["color_variant2"] = 1.into();
    t["follows_system_colors"] = false.into();
    if !v["devtools"].is_object() {
        v["devtools"] = serde_json::json!({});
    }
    if !v["devtools"]["preferences"].is_object() {
        v["devtools"]["preferences"] = serde_json::json!({});
    }
    let p = &mut v["devtools"]["preferences"];
    p["aura"] = mark.into();
    // Giá trị của nó tự thân là văn bản JSON.
    if old.as_deref().and_then(|o| o.split(' ').next()) != Some(theme) {
        p["uiTheme"] = format!("\"{theme}\"").into();
    }
    if old.is_none() {
        p["closeable-tabs"] = r#"{"welcome":false,"security":true,"heap-profiler":true,"resources":true,"lighthouse":true,"timeline":true,"network":true}"#.into();
        p["panel-selectedTab"] = "\"elements\"".into();
    }
    let tmp = file.with_extension("aura");
    let _ = std::fs::create_dir_all(root.join("Default"));
    if std::fs::write(&tmp, v.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
}
