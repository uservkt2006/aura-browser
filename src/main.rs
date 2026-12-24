#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Aura: trình duyệt cá nhân nhẹ cho Windows. Cửa sổ, tab và mọi trang nội bộ
//! vẽ trực tiếp bằng Rust; WebView2 chỉ bật khi mở trang web thật.
/// Aura phát triển từ Aura (madriztra), giấy phép MIT — xem mục Giới thiệu.
mod app;
mod crx;
mod engine;
mod filters;
mod gfx;
mod google;
mod icon;
mod inspeksi;
mod lang;
mod scene;
mod shell;
mod store;
mod translate;
mod update;

use app::{dispatch, drain, key_to_cmd, App, Ev, APP, MAIN, SETTING_TEXT, WM_DRAIN, WM_TRAY};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE,
    BIF_RETURNONLYFSDIRS, BROWSEINFOW, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// Tên class/mutex nội bộ giữ nguyên thời Aura để bản Aura vẫn nhận diện
// cửa sổ đang chạy và chuyển link sang đúng instance; không hiện với người dùng.
const CLASS: PCWSTR = w!("AuraJendela");
const POPUP: PCWSTR = w!("AuraSaran");
const MENU: PCWSTR = w!("AuraMenu");
pub const EXTWIN: PCWSTR = w!("AuraEkstensi");
const TOAST: PCWSTR = w!("AuraToast");
const COPY_ID: usize = 0x4d414459;

fn main() {
    let mut private = false;
    let mut window = false;
    let mut app_url: Option<String> = None;
    let mut app_name: Option<String> = None;
    let mut urls: Vec<String> = Vec::new();
    let mut profile: Option<String> = None;
    for a in std::env::args().skip(1) {
        if a == "--private" {
            private = true;
        } else if a == "--window" {
            window = true;
        } else if let Some(u) = a.strip_prefix("--app=") {
            app_url = Some(u.to_string());
        } else if let Some(n) = a.strip_prefix("--app-name=") {
            // Lối tắt ứng dụng mã hóa khoảng trắng thành NBSP để không vỡ đối số.
            app_name = Some(n.replace('\u{00a0}', " "));
        } else if let Some(p) = a.strip_prefix("--profile=") {
            if !p.is_empty() {
                profile = Some(p.to_string());
            }
        } else if !a.starts_with("--") {
            urls.push(a);
        }
    }
    if let Some(u) = app_url.clone() {
        urls = vec![u];
    }
    let secondary = window || app_url.is_some();
    let url = urls.first().cloned();
    let dir = store::data_dir_for(profile.as_deref());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            fatal(&format!("Folder data tidak bisa dibuat:\n{}\n\n{e}", dir.display()));
            return;
        }
        // Satu jendela biasa per folder data, supaya riwayat tidak saling menimpa.
        let mut h = DefaultHasher::new();
        dir.hash(&mut h);
        let tag = HSTRING::from(format!("Aura-{:016x}", h.finish()));
        if !private && !secondary {
            let _mutex = CreateMutexW(None, false, &tag); // sengaja dibiarkan hidup sampai proses selesai
            if GetLastError() == ERROR_ALREADY_EXISTS {
                hand_over(&tag, url);
                return;
            }
        }
        if let Err(e) = run(dir, private, urls, &tag, app_name, secondary) {
            fatal(&format!("Aura gagal dibuka.\n\n{e}"));
        }
    }
}

fn fatal(t: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(t), w!("Aura"), MB_OK | MB_ICONERROR) };
}

/// Serahkan alamat ke jendela yang sudah terbuka.
unsafe fn hand_over(tag: &HSTRING, url: Option<String>) {
    let mut after = None;
    while let Ok(hwnd) = FindWindowExW(None, after, CLASS, PCWSTR::null()) {
        after = Some(hwnd);
        if GetPropW(hwnd, tag).is_invalid() {
            continue;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
        if let Some(u) = &url {
            let c = COPYDATASTRUCT { dwData: COPY_ID, cbData: u.len() as u32, lpData: u.as_ptr() as *mut _ };
            SendMessageW(hwnd, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
        }
        return;
    }
}

/// Benar bila Windows memakai mode gelap untuk aplikasi.
pub fn system_dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut _ as *mut _),
            Some(&mut n),
        )
    };
    v == 0
}

/// Samakan bingkai jendela dengan tema aplikasi (warna judul: Windows 11 saja).
pub unsafe fn frame_mode(hwnd: HWND, dark: bool, bar: u32) {
    let (on, cap) = (BOOL::from(dark), gfx::cr(bar));
    let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as *const _, 4);
    let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cap as *const _ as *const _, 4);
    // Tampilan bezelless: hilangkan garis border jendela (DWMWA_COLOR_NONE).
    // Bingkai resize tetap ada tapi tak terlihat, jadi window bisa tetap diubah ukurannya.
    let none: u32 = 0xFFFF_FFFE;
    let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &none as *const _ as *const _, 4);
}

unsafe fn run(dir: PathBuf, private: bool, urls: Vec<String>, tag: &HSTRING, app_name: Option<String>, secondary: bool) -> windows::core::Result<()> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    gfx::startup();
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let base = WNDCLASSW {
        hInstance: inst,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
        lpszClassName: CLASS,
        lpfnWndProc: Some(main_proc),
        style: CS_DBLCLKS,
        ..Default::default()
    };
    RegisterClassW(&base);
    RegisterClassW(&WNDCLASSW { lpszClassName: POPUP, lpfnWndProc: Some(popup_proc), style: CS_DROPSHADOW, ..base });
    RegisterClassW(&WNDCLASSW { lpszClassName: MENU, lpfnWndProc: Some(menu_proc), style: CS_DROPSHADOW, ..base });
    RegisterClassW(&WNDCLASSW { lpszClassName: EXTWIN, lpfnWndProc: Some(ext_proc), style: CS_DROPSHADOW, ..base });
    RegisterClassW(&WNDCLASSW { lpszClassName: TOAST, lpfnWndProc: Some(toast_proc), ..base });

    let dpi = GetDpiForSystem() as i32;
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0), CLASS, w!("Aura"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT, CW_USEDEFAULT, 1200 * dpi / 96, 780 * dpi / 96, None, None, Some(inst), None,
    )?;
    MAIN.set(hwnd);
    unsafe { DragAcceptFiles(hwnd, true) };
    if !private && !secondary {
        let _ = SetPropW(hwnd, tag, Some(HANDLE(1 as _)));
    }
    let edit = CreateWindowExW(
        WINDOW_EX_STYLE(0), w!("EDIT"), None, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        0, 0, 10, 10, Some(hwnd), Some(HMENU(1 as _)), Some(inst), None,
    )?;
    let popup = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, POPUP, None, WS_POPUP, 0, 0, 10, 10, Some(hwnd), None, Some(inst), None,
    )?;
    let menu = CreateWindowExW(
        WS_EX_TOOLWINDOW, MENU, None, WS_POPUP, 0, 0, 10, 10, Some(hwnd), None, Some(inst), None,
    )?;
    let round = DWMWCP_ROUND;
    for w in [popup, menu] {
        let _ = DwmSetWindowAttribute(w, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const _, 4);
    }
    let app = App::new(hwnd, edit, popup, menu, dir, private, GetDpiForWindow(hwnd), app_name, secondary);
    APP.set(Some(app));
    // Tab harus ada lebih dulu: ShowWindow langsung memicu WM_SIZE.
    APP.with_borrow_mut(|a| a.as_mut().unwrap().start_urls(urls));
    let big = !secondary && APP.with_borrow_mut(|a| a.as_mut().unwrap().saved_place()).is_some_and(|p| {
        let r = RECT { left: p.0, top: p.1, right: p.2, bottom: p.3 };
        // Monitornya bisa saja sudah dicabut: bilah atas harus tetap terjangkau.
        let bar = RECT { bottom: r.top + 40, ..r };
        if r.right - r.left < 200 || r.bottom - r.top < 200 || MonitorFromRect(&bar, MONITOR_DEFAULTTONULL).is_invalid() {
            return false;
        }
        let wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: r, ..Default::default() };
        let _ = SetWindowPlacement(hwnd, &wp);
        p.4
    });
    // Terapkan WM_NCCALCSIZE: bar judul bawaan hilang, bar tab naik ke atas.
    let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    let _ = ShowWindow(hwnd, if big { SW_SHOWMAXIMIZED } else { SW_SHOWDEFAULT });
    drain();
    SetTimer(Some(hwnd), 1, 5000, None);

    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        if !pre_translate(&m, hwnd, edit) {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

/// Pintasan keyboard dan tombol khusus kotak alamat. Benar bila pesan sudah ditangani.
unsafe fn pre_translate(m: &MSG, hwnd: HWND, edit: HWND) -> bool {
    if m.hwnd != hwnd && m.hwnd != edit {
        if m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN {
            return false;
        }
        let vk = m.wParam.0 as u16;
        // Ô tìm kiếm trang Mật khẩu/Đọc sau: phím tắt vẫn chạy, Esc trả fokus.
        if app::is_search_edit(m.hwnd) {
            if let Some(c) = key_to_cmd(vk) {
                dispatch(Ev::Cmd(c));
                return true;
            }
            match VIRTUAL_KEY(vk) {
                VK_ESCAPE => {
                    let _ = SetFocus(Some(hwnd));
                    return true;
                }
                VK_RETURN => return true,
                VK_A if GetKeyState(VK_CONTROL.0 as i32) < 0 => {
                    SendMessageW(m.hwnd, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
                    return true;
                }
                _ => return false,
            }
        }
        // Ô nhập trong hộp thoại Aura: Enter/Esc/Tab đi qua pop_key.
        let menu = app::MENU_HWND.get();
        if !menu.is_invalid() && IsChild(menu, m.hwnd).as_bool() {
            match VIRTUAL_KEY(vk) {
                VK_RETURN | VK_ESCAPE | VK_TAB => {
                    dispatch(Ev::PopKey(vk));
                    return true;
                }
                _ => return false,
            }
        }
        return false;
    }
    if m.message == WM_LBUTTONDOWN && m.hwnd == edit && GetFocus() != edit {
        dispatch(Ev::Cmd(app::Cmd::FocusUrl));
        return true;
    }
    if m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN {
        return false;
    }
    let vk = m.wParam.0 as u16;
    if let Some(c) = key_to_cmd(vk) {
        dispatch(Ev::Cmd(c));
        return true;
    }
    if m.hwnd == edit {
        // Ctrl+A: pilih semua teks di kotak alamat. EDIT bawaan Win32 tidak
        // melakukannya sendiri, jadi kita kirim EM_SETSEL(0, -1) manual.
        if VIRTUAL_KEY(vk) == VK_A && GetKeyState(VK_CONTROL.0 as i32) < 0 {
            SendMessageW(edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(0)), Some(LPARAM(-1)));
            return true;
        }
        let ev = match VIRTUAL_KEY(vk) {
            VK_RETURN => Ev::UrlEnter,
            VK_ESCAPE => Ev::UrlEsc,
            VK_DOWN => Ev::UrlArrow(1),
            VK_UP => Ev::UrlArrow(-1),
            _ => return false,
        };
        dispatch(ev);
        return true;
    }
    false
}

fn xy(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}

fn client_xy(hwnd: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = xy(l);
    let mut p = POINT { x, y };
    let _ = unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

/// Tebal bingkai yang tidak terlihat di tepi jendela.
unsafe fn frame_px(hwnd: HWND) -> i32 {
    let d = GetDpiForWindow(hwnd).max(96);
    GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
}

unsafe fn hit_test(hwnd: HWND, lp: LPARAM) -> u32 {
    let (x, y) = client_xy(hwnd, lp);
    let at = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.strip_at(x, y)))).unwrap_or(0);
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    let edge = frame_px(hwnd);
    if at != 0 && y < edge * 2 / 3 && !IsZoomed(hwnd).as_bool() {
        return if x < edge * 2 { HTTOPLEFT } else if x > r.right - edge * 2 { HTTOPRIGHT } else { HTTOP };
    }
    match at {
        1 => HTCAPTION,
        2 => HTMAXBUTTON, // membuat Windows 11 menampilkan pilihan Snap
        _ => HTCLIENT,
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DRAIN => drain(),
        app::WM_SCENE => dispatch(Ev::SceneReady),
        app::WM_LOGIN => dispatch(Ev::LoginDone),
        app::WM_EXT => dispatch(Ev::ExtMsg),
        app::WM_TRANSLATE => dispatch(Ev::TrMsg),
        app::WM_SYNC => dispatch(Ev::SyncDone),
        app::WM_UPDATE => dispatch(Ev::Update),
        WM_KEYDOWN => dispatch(Ev::Key(wp.0 as u16)),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut() {
                    if let Some(a) = a.as_mut() {
                        a.paint(dc);
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT => return edit_colors(hwnd, msg, wp, lp),
        WM_COMMAND if lp.0 != 0 => match ((wp.0 >> 16) as u32, wp.0 & 0xffff) {
            // id 1 = ô địa chỉ, id 2 = ô tìm kiếm trang Mật khẩu/Đọc sau.
            (EN_CHANGE, 2) if !SETTING_TEXT.get() => dispatch(Ev::SearchTyped),
            (EN_CHANGE, _) if !SETTING_TEXT.get() => dispatch(Ev::UrlTyped),
            (EN_KILLFOCUS, 1) => dispatch(Ev::UrlBlur),
            _ => {}
        },
        WM_SIZE => dispatch(Ev::Size(wp.0 as u32 == SIZE_MINIMIZED)),
        WM_MOVE => dispatch(Ev::Moved),
        WM_SETFOCUS => dispatch(Ev::Focus),
        WM_TIMER => dispatch(match wp.0 {
            2 => Ev::Anim,
            3 => Ev::DlTick,
            4 => Ev::Peek,
            5 => Ev::SideTick,
            6 => Ev::ToastTick,
            7 => Ev::PwTick,
            _ => Ev::Tick,
        }),
        WM_SETTINGCHANGE => dispatch(Ev::Theme),
        WM_NCCALCSIZE if wp.0 != 0 => {
            // Bingkai kiri, kanan, dan bawah tetap milik Windows; bagian atas dipakai bar tab.
            let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
            let top = p.rgrc[0].top;
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            let framed = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            p.rgrc[0].top = top + if framed && IsZoomed(hwnd).as_bool() { frame_px(hwnd) } else { 0 };
            return r;
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            return if r.0 as u32 == HTCLIENT { LRESULT(hit_test(hwnd, lp) as isize) } else { r };
        }
        WM_NCMOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::MouseMove(x, y, false));
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_NCMOUSELEAVE => {
            dispatch(Ev::MouseLeave);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp.0 as u32 == HTMAXBUTTON => {
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::MouseDown(x, y, 0));
        }
        WM_NCLBUTTONUP if wp.0 as u32 == HTMAXBUTTON => {
            let (x, y) = client_xy(hwnd, lp);
            dispatch(Ev::MouseUp(x, y));
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(hwnd);
            let (x, y) = xy(lp);
            dispatch(Ev::MouseDown(x, y, 0));
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let (x, y) = xy(lp);
            dispatch(Ev::MouseUp(x, y));
        }
        WM_MBUTTONDOWN => {
            let (x, y) = xy(lp);
            dispatch(Ev::MouseDown(x, y, 1));
        }
        WM_RBUTTONUP => {
            let (x, y) = xy(lp);
            dispatch(Ev::MouseDown(x, y, 2));
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            let (x, y) = xy(lp);
            dispatch(Ev::MouseMove(x, y, wp.0 & 1 != 0));
        }
        WM_MOUSELEAVE => dispatch(Ev::MouseLeave),
        WM_MOUSEWHEEL => dispatch(Ev::Wheel((wp.0 >> 16) as i16 as i32)),
        // Windows mengabari jendela induk saat tombol mouse ditekan di atas halaman web.
        WM_PARENTNOTIFY if wp.0 & 0xffff == WM_XBUTTONDOWN as usize && (wp.0 >> 16) & 1 != 0 => {
            let (x, y) = xy(lp);
            dispatch(Ev::WebBack(x, y));
        }
        WM_XBUTTONUP => {
            dispatch(Ev::Cmd(if (wp.0 >> 16) & 1 != 0 { app::Cmd::Back } else { app::Cmd::Forward }));
            return LRESULT(1);
        }
        WM_DPICHANGED => {
            let r = *(lp.0 as *const RECT);
            dispatch(Ev::Dpi(wp.0 as u32 & 0xffff));
            let _ = SetWindowPos(
                hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_GETMINMAXINFO => {
            let d = GetDpiForWindow(hwnd).max(96) as i32;
            (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 480 * d / 96, y: 360 * d / 96 };
        }
        WM_COPYDATA => {
            let c = &*(lp.0 as *const COPYDATASTRUCT);
            if c.dwData == COPY_ID && !c.lpData.is_null() && c.cbData < 8192 {
                let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                app::post(Ev::Go(String::from_utf8_lossy(b).into_owned()));
            }
            return LRESULT(1);
        }
        WM_DROPFILES => {
            // Kéo-thả file .crx vào cửa sổ: cài tiện ích; file khác mở như trang.
            let drop = HDROP(wp.0 as _);
            let n = DragQueryFileW(drop, u32::MAX, None);
            for i in 0..n {
                let mut buf = vec![0u16; 1024];
                let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                if len == 0 {
                    continue;
                }
                let path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
                if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("crx")) {
                    dispatch(Ev::CrxPicked(path));
                    break;
                } else if i == 0 {
                    dispatch(Ev::Go(path.to_string_lossy().into_owned()));
                }
            }
            DragFinish(drop);
        }
        WM_ENDSESSION => dispatch(Ev::Save),
        WM_CLOSE => dispatch(Ev::Cmd(app::Cmd::Quit)),
        WM_TRAY => dispatch(Ev::Tray(lp.0 as u32)),
        WM_DESTROY => {
            let app = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take()));
            drop(app);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            APP.with(|a| {
                if let Ok(a) = a.try_borrow() {
                    if let Some(a) = a.as_ref() {
                        a.paint_suggest(dc);
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            dispatch(Ev::SuggestClick(xy(lp).1));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Jendela menu dan dialog buatan sendiri.
/// Ô nhập dùng màu chủ đề Aura, di jendela utama maupun di dialog.
unsafe fn edit_colors(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (fg, bg, brush) = app::EDIT_COLORS.get();
    if brush.is_invalid() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let dc = HDC(wp.0 as _);
    SetTextColor(dc, fg);
    SetBkColor(dc, bg);
    LRESULT(brush.0 as isize)
}

unsafe extern "system" fn menu_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            APP.with(|a| {
                if let Ok(a) = a.try_borrow() {
                    if let Some(a) = a.as_ref() {
                        a.paint_pop(dc);
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT => return edit_colors(hwnd, msg, wp, lp),
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            dispatch(Ev::PopMove(x, y));
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lp);
            dispatch(Ev::PopClick(x, y));
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // Dengan tangkapan tetikus, klik di luar menu menutupnya (seperti menu asli Windows).
            let (x, y) = xy(lp);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            if x < 0 || y < 0 || x >= rc.right || y >= rc.bottom {
                dispatch(Ev::PopKey(VK_ESCAPE.0));
            }
        }
        WM_CAPTURECHANGED => dispatch(Ev::PopKey(VK_ESCAPE.0)),
        WM_KEYDOWN => dispatch(Ev::PopKey(wp.0 as u16)),
        WM_ACTIVATE if wp.0 & 0xffff == 0 => dispatch(Ev::PopBlur),
        WM_CLOSE => dispatch(Ev::PopKey(VK_ESCAPE.0)),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

/// Cửa sổ thông báo nổi: chỉ vẽ, chuột xuyên qua (WS_EX_TRANSPARENT).
unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            APP.with(|a| {
                if let Ok(a) = a.try_borrow() {
                    if let Some(a) = a.as_ref() {
                        a.paint_toast_window(dc);
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Jendela kecil ekstensi: isinya milik mesin web, dan tertutup saat ditinggalkan.
unsafe extern "system" fn ext_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_ACTIVATE && wp.0 & 0xffff == 0 || msg == WM_CLOSE {
        app::post(Ev::Ext(app::ExtEv::Blur(hwnd.0 as isize)));
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Dialog pilih gambar untuk wallpaper.
pub fn pick_image(owner: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let title = HSTRING::from(lang::tr("Pilih wallpaper"));
    let filter: Vec<u16> = "JPG, PNG, BMP\0*.jpg;*.jpeg;*.png;*.bmp\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

/// Dialog berkas bookmark HTML, untuk dibuka atau disimpan.
fn marks_dialog(owner: HWND, title: &str, save: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    if save {
        for (d, c) in buf.iter_mut().zip("bookmarks.html".encode_utf16()) {
            *d = c;
        }
    }
    let title = HSTRING::from(title);
    let filter: Vec<u16> = "HTML\0*.html;*.htm\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: w!("html"),
        Flags: OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save { OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    if !unsafe { if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

pub fn pick_marks(owner: HWND) -> Option<PathBuf> {
    marks_dialog(owner, lang::tr("Impor bookmark"), false)
}

pub fn save_marks_as(owner: HWND) -> Option<PathBuf> {
    marks_dialog(owner, lang::tr("Ekspor bookmark"), true)
}

/// Dialog tệp CSV mật khẩu (nhập/xuất, định dạng Chrome).
fn csv_dialog(owner: HWND, title: &str, save: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    if save {
        for (d, c) in buf.iter_mut().zip("aura-mat-khau.csv".encode_utf16()) {
            *d = c;
        }
    }
    let title = HSTRING::from(title);
    let filter: Vec<u16> = "CSV\0*.csv\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: w!("csv"),
        Flags: OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save { OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    if !unsafe { if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

pub fn pick_csv(owner: HWND) -> Option<PathBuf> {
    csv_dialog(owner, "Nhập mật khẩu từ CSV", false)
}

pub fn save_csv_as(owner: HWND) -> Option<PathBuf> {
    csv_dialog(owner, "Xuất mật khẩu ra CSV (chứa mật khẩu dạng rõ)", true)
}

/// Dialog pilih berkas ekstensi `.crx` untuk dipasang manual.
/// Dialog chọn file giao diện Aura (.json) để nhập.
pub fn pick_theme(owner: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let title = HSTRING::from(lang::tr("Nhập giao diện"));
    let filter: Vec<u16> = "Aura theme\0*.json\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

pub fn pick_crx(owner: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let title = HSTRING::from(lang::tr("Pilih berkas ekstensi (.crx)"));
    let filter: Vec<u16> = "Ekstensi Chrome (.crx)\0*.crx\0\0".encode_utf16().collect();
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

/// Dialog pilih folder (ekstensi belum dikemas / folder yang akan dikemas).
pub fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let title = HSTRING::from(title);
    let mut display = [0u16; 1024];
    let mut info = BROWSEINFOW {
        hwndOwner: owner,
        pszDisplayName: PWSTR(display.as_mut_ptr()),
        lpszTitle: PCWSTR(title.as_ptr()),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    let pidl = unsafe { SHBrowseForFolderW(&mut info) };
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, &mut buf) }.as_bool();
    unsafe {
        windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const _));
    }
    if !ok {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..n]).into())
}
