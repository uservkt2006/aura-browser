//! Chụp màn hình trang: lưu PNG vào Downloads + sao chép vào clipboard.
//! Vùng nhìn thấy/toàn trang do engine chụp (CapturePreview/CDP); chọn vùng
//! dùng lớp phủ toàn vùng nội dung với ảnh đã chụp đóng băng, kéo chọn mượt
//! kiểu Aura Pearl (tối phần ngoài, viền điểm nhấn, nhãn kích thước).
use super::*;
use crate::gfx::{rect, Canvas, Font, Image, Surface, CENTER};
use std::cell::RefCell;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForWindow;

/// Lưu PNG chụp được vào Downloads, tên aura-<host>-<loại>-<ngày giờ>.png,
/// trùng tên thì thêm số. Trả về đường dẫn đã lưu.
pub fn save_shot(png: &[u8], host: &str, kind: &str) -> Result<PathBuf, String> {
    if png.is_empty() {
        return Err("Ảnh chụp trống.".into());
    }
    let dir = crate::crx::downloads_dir();
    let _ = std::fs::create_dir_all(&dir);
    let t = unsafe { GetLocalTime() };
    let host: String = host.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' { c } else { '-' }).collect();
    let host = if host.is_empty() { "trang".to_string() } else { host };
    let base = format!(
        "aura-{host}-{kind}-{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    for n in 0..100 {
        let name = if n == 0 { format!("{base}.png") } else { format!("{base}-{n}.png") };
        let path = dir.join(name);
        if !path.exists() {
            std::fs::write(&path, png).map_err(|e| e.to_string())?;
            return Ok(path);
        }
    }
    Err("Không đặt được tên tệp ảnh.".into())
}

// ---- lớp phủ chọn vùng ----

struct Overlay {
    hwnd: HWND,
    img: Image,
    /// Ảnh đã co giãn đúng kích thước vùng phủ: sáng và tối (ngoài vùng chọn).
    bright: Surface,
    dim: Surface,
    start: Option<(i32, i32)>,
    cur: (i32, i32),
    accent: u32,
    born: Instant,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

const CLASS: PCWSTR = w!("AuraChupVung");

/// Mở lớp phủ chọn vùng trên `area` (tọa độ màn hình của vùng nội dung)
/// với ảnh vùng nhìn thấy đã chụp. Xong/hủy đều báo Ev::ShotDone(2, bytes);
/// bytes rỗng nghĩa là người dùng hủy.
pub fn region_overlay(owner: HWND, area: RECT, png: &[u8], accent: u32) {
    let Some(img) = Image::from_bytes(png) else {
        post(Ev::ShotDone(2, Vec::new()));
        return;
    };
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w < 40 || h < 40 {
        post(Ev::ShotDone(2, Vec::new()));
        return;
    }
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = WNDCLASSW {
            hInstance: inst,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: CLASS,
            lpfnWndProc: Some(shot_proc),
            style: CS_DBLCLKS,
            ..Default::default()
        };
        RegisterClassW(&class); // đăng ký lại lần sau trả 0, không sao
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            None,
            WS_POPUP,
            area.left,
            area.top,
            w,
            h,
            Some(owner),
            None,
            Some(inst),
            None,
        );
        let Ok(hwnd) = hwnd else {
            post(Ev::ShotDone(2, Vec::new()));
            return;
        };
        let dc = GetDC(Some(hwnd));
        let bright = Surface::new(dc, w, h);
        Canvas::hq(bright.dc).image(&img, &rect(0, 0, w, h));
        let dim = Surface::new(dc, w, h);
        let _ = BitBlt(dim.dc, 0, 0, w, h, Some(bright.dc), 0, 0, SRCCOPY);
        Canvas::new(dim.dc).shade(&rect(0, 0, w, h), 0x9900_0000);
        ReleaseDC(Some(hwnd), dc);
        OVERLAY.with(|o| {
            *o.borrow_mut() = Some(Overlay {
                hwnd,
                img,
                bright,
                dim,
                start: None,
                cur: (0, 0),
                accent,
                born: Instant::now(),
            })
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetCapture(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn selection(o: &Overlay) -> Option<RECT> {
    let (x0, y0) = o.start?;
    let (x1, y1) = o.cur;
    let r = RECT {
        left: x0.min(x1),
        top: y0.min(y1),
        right: x0.max(x1),
        bottom: y0.max(y1),
    };
    (r.right - r.left >= 4 && r.bottom - r.top >= 4).then_some(r)
}

fn finish(confirm: bool) {
    let o = OVERLAY.with(|o| o.borrow_mut().take());
    let Some(o) = o else { return };
    unsafe {
        let _ = ReleaseCapture();
        let _ = DestroyWindow(o.hwnd);
    }
    let bytes = if confirm {
        selection(&o).and_then(|r| {
            // Tọa độ lớp phủ -> pixel ảnh gốc (ảnh chụp có thể khác DPI).
            let (iw, ih) = o.img.size();
            let kx = iw as f64 / o.bright.w.max(1) as f64;
            let ky = ih as f64 / o.bright.h.max(1) as f64;
            let x = (r.left as f64 * kx) as i32;
            let y = (r.top as f64 * ky) as i32;
            let w = ((r.right - r.left) as f64 * kx).round() as i32;
            let h = ((r.bottom - r.top) as f64 * ky).round() as i32;
            o.img.crop(x, y, w, h).and_then(|c| c.png_bytes())
        })
    } else {
        None
    };
    post(Ev::ShotDone(2, bytes.unwrap_or_default()));
}

fn paint_overlay(hwnd: HWND, dc: HDC) {
    OVERLAY.with(|o| {
        let o = o.borrow();
        let Some(o) = o.as_ref() else { return };
        let (w, h) = (o.bright.w, o.bright.h);
        // Mờ dần vào 160ms: trộn ảnh sáng -> tối theo ease-out.
        let p = super::ui::ease_out(o.born.elapsed().as_secs_f32() / 0.16);
        let buf = Surface::new(dc, w, h);
        if p < 1.0 {
            let _ = unsafe { BitBlt(buf.dc, 0, 0, w, h, Some(o.bright.dc), 0, 0, SRCCOPY) };
            Canvas::new(buf.dc).shade(&rect(0, 0, w, h), ((p * 0x99 as f32) as u32) << 24);
        } else {
            let _ = unsafe { BitBlt(buf.dc, 0, 0, w, h, Some(o.dim.dc), 0, 0, SRCCOPY) };
        }
        let c = Canvas::new(buf.dc);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        match selection(o) {
            Some(r) => {
                let _ = unsafe {
                    BitBlt(buf.dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(o.bright.dc), r.left, r.top, SRCCOPY)
                };
                c.ring(&r, s(2), s(2).max(1), 0xff00_0000 | o.accent, 0xff00_0000 | o.accent);
                // Nhãn kích thước pixel thật của vùng chọn.
                let (iw, ih) = o.img.size();
                let pw = (r.right - r.left) * iw / w.max(1);
                let ph = (r.bottom - r.top) * ih / h.max(1);
                let label = format!("{pw} × {ph}");
                let font = Font::new(s(13), 600, false);
                let tw = c.text_width(&label, &font) + s(20);
                let ly = if r.top > s(40) { r.top - s(36) } else { r.bottom + s(8) };
                let lr = rect(r.left, ly, tw, s(28));
                c.round(&lr, s(9), 0xe61a_1712);
                c.text(&label, &lr, &font, 0xf3efe6, CENTER);
            }
            None => {
                // Gợi ý ở giữa trên: kéo để chọn vùng, Esc để hủy.
                let font = Font::new(s(14), 600, false);
                let label = "Kéo để chọn vùng chụp · Esc để hủy";
                let tw = c.text_width(label, &font) + s(36);
                let lr = rect((w - tw) / 2, s(18), tw, s(38));
                c.round(&lr, s(19), 0xe61a_1712);
                c.text(label, &lr, &font, 0xf3efe6, CENTER);
            }
        }
        buf.copy_to(dc, 0, 0);
        if p < 1.0 {
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        }
    });
}

unsafe extern "system" fn shot_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = |lp: LPARAM| (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint_overlay(hwnd, dc);
            let _ = EndPaint(hwnd, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => {
            let p = xy(lp);
            OVERLAY.with(|o| {
                if let Some(o) = o.borrow_mut().as_mut() {
                    o.start = Some(p);
                    o.cur = p;
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        WM_MOUSEMOVE => {
            let p = xy(lp);
            let dragging = OVERLAY.with(|o| {
                let mut o = o.borrow_mut();
                match o.as_mut() {
                    Some(o) if o.start.is_some() => {
                        o.cur = p;
                        true
                    }
                    _ => false,
                }
            });
            if dragging {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        WM_LBUTTONUP => {
            let p = xy(lp);
            let ok = OVERLAY.with(|o| {
                let mut o = o.borrow_mut();
                match o.as_mut() {
                    Some(o) => {
                        o.cur = p;
                        selection(o).is_some_and(|r| r.right - r.left >= 8 && r.bottom - r.top >= 8)
                    }
                    None => false,
                }
            });
            finish(ok);
        }
        WM_LBUTTONDBLCLK => finish(true),
        WM_RBUTTONDOWN => finish(false),
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_ESCAPE => finish(false),
            VK_RETURN => finish(true),
            _ => {}
        },
        WM_CAPTURECHANGED => {
            // Mất capture mà chưa xong (Alt+Tab...): hủy, không treo lớp phủ.
            if OVERLAY.with(|o| o.borrow().is_some()) {
                finish(false);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}
