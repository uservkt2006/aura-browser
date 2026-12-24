//! Pembungkus tipis GDI/GDI+ untuk menggambar antarmuka tanpa HTML.
use crate::lang::rtl;
use std::ptr::null_mut;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Shell::SHCreateMemStream;

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn hit(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 0xRRGGBB menjadi COLORREF (0xBBGGRR).
pub fn cr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16 & 0xff)
}

pub fn startup() {
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
    embed_fonts();
}

/// Be Vietnam Pro (SIL OFL 1.1, xem assets/fonts/OFL.txt): nhúng 4 trọng lượng
/// vào tiến trình, không cài vào Windows. Google Sans không có giấy phép tự do
/// nên không dùng; Be Vietnam Pro đủ dấu tiếng Việt và gần cảm giác Apple/Google.
fn embed_fonts() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for raw in [
            include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf").as_slice(),
            include_bytes!("../assets/fonts/BeVietnamPro-Medium.ttf").as_slice(),
            include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf").as_slice(),
            include_bytes!("../assets/fonts/BeVietnamPro-Bold.ttf").as_slice(),
        ] {
            let n = 0u32;
            unsafe { AddFontMemResourceEx(raw.as_ptr() as *const _, raw.len() as u32, None, &n) };
        }
    });
}

/// `1`: gambarnya nyaris hitam, jadi hilang di latar gelap.
pub struct Image(*mut GpBitmap, bool);

impl Image {
    pub fn from_stream(s: &IStream) -> Option<Self> {
        let mut b = null_mut();
        unsafe { GdipCreateBitmapFromStream(s, &mut b) };
        (!b.is_null()).then(|| Self(b, black(b)))
    }
    /// Tidak seperti `from_file`, berkas asalnya tidak terkunci selama gambarnya dipakai.
    pub fn from_bytes(raw: &[u8]) -> Option<Self> {
        Self::from_stream(&unsafe { SHCreateMemStream(Some(raw)) }?)
    }
    pub fn is_black(&self) -> bool {
        self.1
    }
    pub fn from_file(path: &std::path::Path) -> Option<Self> {
        let mut b = null_mut();
        unsafe { GdipCreateBitmapFromFile(&HSTRING::from(path), &mut b) };
        (!b.is_null()).then_some(Self(b, false))
    }
    pub fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        unsafe {
            GdipGetImageWidth(self.0 as _, &mut w);
            GdipGetImageHeight(self.0 as _, &mut h);
        }
        (w.max(1) as i32, h.max(1) as i32)
    }

    /// Lưu ảnh thành PNG (bộ mã hóa PNG của GDI+). Cho chụp màn hình vùng chọn.
    pub fn save_png(&self, path: &std::path::Path) -> bool {
        // CLSID bộ mã hóa PNG của GDI+.
        let png = windows::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let wide = HSTRING::from(path);
        unsafe { GdipSaveImageToFile(self.0 as _, &wide, &png, std::ptr::null()).0 == 0 }
    }

    /// Cắt một vùng chữ nhật (tọa độ pixel của ảnh) thành ảnh mới.
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Option<Self> {
        let (iw, ih) = self.size();
        let x = x.clamp(0, iw - 1);
        let y = y.clamp(0, ih - 1);
        let w = w.clamp(1, iw - x);
        let h = h.clamp(1, ih - y);
        let mut b = null_mut();
        // PixelFormat32bppARGB = 0x26200A.
        let st = unsafe { GdipCloneBitmapAreaI(x, y, w, h, 0x26200A, self.0, &mut b) };
        (st.0 == 0 && !b.is_null()).then(|| Self(b, false))
    }

    /// Byte PNG của ảnh (mã hóa trong bộ nhớ).
    pub fn png_bytes(&self) -> Option<Vec<u8>> {
        use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
        let png = windows::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let stream = unsafe { CreateStreamOnHGlobal(Default::default(), true) }.ok()?;
        let st = unsafe { GdipSaveImageToStream(self.0 as _, &stream, &png, std::ptr::null()) };
        if st.0 != 0 {
            return None;
        }
        let mut out = Vec::new();
        unsafe {
            let _ = stream.Seek(0, windows::Win32::System::Com::STREAM_SEEK_SET, None);
            let mut buf = [0u8; 65536];
            loop {
                let mut got = 0u32;
                let _ = stream.Read(buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len() as u32, Some(&mut got));
                if got == 0 || out.len() > 64_000_000 {
                    break;
                }
                out.extend_from_slice(&buf[..got as usize]);
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// HBITMAP cho clipboard (CF_BITMAP). Người gọi sở hữu và phải tự xóa
    /// nếu không trao cho clipboard.
    pub fn to_hbitmap(&self) -> Option<HBITMAP> {
        let mut bmp = HBITMAP::default();
        let st = unsafe { GdipCreateHBITMAPFromBitmap(self.0, &mut bmp, 0xffffffff) };
        (st.0 == 0 && !bmp.is_invalid()).then_some(bmp)
    }
}

/// Hanya untuk ikon kecil: bagian yang terlihat hampir seluruhnya gelap.
fn black(b: *mut GpBitmap) -> bool {
    let (mut w, mut h) = (0, 0);
    unsafe {
        GdipGetImageWidth(b as _, &mut w);
        GdipGetImageHeight(b as _, &mut h);
    }
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return false;
    }
    let (mut seen, mut dark) = (0, 0);
    for i in 0..400u32 {
        let mut c = 0u32;
        unsafe { GdipBitmapGetPixel(b, ((i % 20 * 2 + 1) * w / 40) as i32, ((i / 20 * 2 + 1) * h / 40) as i32, &mut c) };
        if c >> 24 > 128 {
            seen += 1;
            dark += ((c >> 16 & 255).max(c >> 8 & 255).max(c & 255) < 72) as i32;
        }
    }
    seen > 0 && dark * 10 > seen * 9
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0 as _) };
    }
}

/// Bitmap layar di memori, dipakai untuk double-buffer dan cache wallpaper.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(reference: HDC, w: i32, h: i32) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(Some(reference));
            let bmp = CreateCompatibleBitmap(reference, w.max(1), h.max(1));
            let old = SelectObject(dc, bmp.into());
            Self { dc, bmp, old, w, h }
        }
    }
    pub fn from_pixels(reference: HDC, px: &[u32], w: i32, h: i32) -> Self {
        let s = Self::new(reference, w, h);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        if px.len() == (w * h) as usize {
            unsafe {
                SetDIBitsToDevice(s.dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, px.as_ptr() as *const _, &info, DIB_RGB_COLORS);
            }
        }
        s
    }
    /// Tampilkan memenuhi ukuran lain (dipakai sebentar saat jendela diubah ukurannya).
    pub fn stretch_to(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            SetStretchBltMode(dc, HALFTONE);
            let _ = StretchBlt(dc, x, y, w, h, Some(self.dc), 0, 0, self.w, self.h, SRCCOPY);
        }
    }
    pub fn copy_to(&self, dc: HDC, x: i32, y: i32) {
        unsafe {
            let _ = BitBlt(dc, x, y, self.w, self.h, Some(self.dc), 0, 0, SRCCOPY);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Font(pub HFONT);

impl Font {
    pub fn new(px: i32, weight: i32, icon: bool) -> Self {
        // Ikon Windows 11 bila ada; di Windows 10 pakai pendahulunya.
        let has = |f: &str| {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            std::path::Path::new(&root).join("Fonts").join(f).exists()
        };
        if icon {
            let face = if has("SegoeIcons.ttf") { w!("Segoe Fluent Icons") } else { w!("Segoe MDL2 Assets") };
            return Self(unsafe {
                CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face)
            });
        }
        embed_fonts();
        // Vai chữ cũ truyền weight gần như luôn 400 (semi/bold phân biệt bằng cỡ),
        // nên suy trọng lượng thật từ cỡ đã chuẩn hoá theo DPI hệ thống:
        // <=12 regular 400, 13 medium 500, 14/18 semibold 600,
        // 26/350 semibold 600, 42/300 medium 500, đồng hồ 96/300 regular 400.
        // Weight tường minh 500/600/700 luôn được tôn trọng.
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96) as i32;
        let base = px * 96 / dpi;
        let w = match weight {
            500..=599 => 500,
            600..=699 => 600,
            700.. => 700,
            301..=399 => 600,
            ..=300 if base >= 80 => 400,
            ..=300 => 500,
            _ if base <= 12 => 400,
            _ if base == 13 => 500,
            _ if base == 14 => 600,
            _ => 600,
        };
        // Tên family legacy (name ID 1) của Medium/SemiBold có hậu tố riêng;
        // GDI khớp theo tên đó, nên chọn face theo trọng lượng và để weight=400
        // cho hai mặt ấy (subfamily của chúng là Regular). Regular/Bold chung
        // family "Be Vietnam Pro" với weight 400/700.
        let (face, fw) = match w {
            500 => (w!("Be Vietnam Pro Medium"), 400),
            600 => (w!("Be Vietnam Pro SemiBold"), 400),
            700 => (w!("Be Vietnam Pro"), 700),
            _ => (w!("Be Vietnam Pro"), 400),
        };
        Self(unsafe {
            CreateFontW(-px, 0, 0, 0, fw, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face)
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

fn add_round(path: *mut GpPath, r: &RECT, radius: i32) {
    let d = (radius * 2).min(r.right - r.left).min(r.bottom - r.top);
    if d <= 0 {
        return;
    }
    unsafe {
        GdipStartPathFigure(path);
        GdipAddPathArcI(path, r.left, r.top, d, d, 180.0, 90.0);
        GdipAddPathArcI(path, r.right - d, r.top, d, d, 270.0, 90.0);
        GdipAddPathArcI(path, r.right - d, r.bottom - d, d, d, 0.0, 90.0);
        GdipAddPathArcI(path, r.left, r.bottom - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
}

pub const LEFT: DRAW_TEXT_FORMAT = DT_LEFT;
pub const CENTER: DRAW_TEXT_FORMAT = DT_CENTER;
pub const RIGHT: DRAW_TEXT_FORMAT = DT_RIGHT;

/// Urutan baca teks: huruf Arab dan Ibrani disusun dari kanan ke kiri, termasuk angka dan tanda bacanya.
fn reading(s: &str) -> DRAW_TEXT_FORMAT {
    let arabic = |c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}');
    if rtl() && s.chars().any(arabic) { DT_RTLREADING } else { DT_LEFT }
}

pub struct Canvas {
    pub dc: HDC,
    g: *mut GpGraphics,
}

impl Canvas {
    fn with_mode(dc: HDC, mode: InterpolationMode) -> Self {
        let mut g = null_mut();
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetInterpolationMode(g, mode);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        }
        Self { dc, g }
    }

    /// Kanvas untuk bingkai langsung: interpolasi bilinear yang ringan.
    /// Dipakai tiap frame, jadi dipilih yang murah; untuk ikon kecil dan foto
    /// mungil bedanya tak terlihat.
    pub fn new(dc: HDC) -> Self {
        Self::with_mode(dc, InterpolationModeBilinear)
    }

    /// Kanvas mutu tinggi untuk gambar yang di-cache sekali (wallpaper, thumbnail).
    pub fn hq(dc: HDC) -> Self {
        Self::with_mode(dc, InterpolationModeHighQualityBicubic)
    }

    pub fn fill(&self, r: &RECT, rgb: u32) {
        unsafe {
            let b = CreateSolidBrush(cr(rgb));
            FillRect(self.dc, r, b);
            let _ = DeleteObject(b.into());
        }
    }

    /// Lapisan warna tembus pandang di atas satu area.
    pub fn shade(&self, r: &RECT, argb: u32) {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(argb, &mut b);
            GdipFillRectangleI(self.g, b as _, r.left, r.top, r.right - r.left, r.bottom - r.top);
            GdipDeleteBrush(b as _);
        }
    }

    /// Kotak bersudut bulat; warna 0xAARRGGBB.
    pub fn round(&self, r: &RECT, radius: i32, argb: u32) {
        self.round2(r, radius, argb, argb);
    }

    /// Kotak bersudut bulat dengan gradasi warna dari kiri ke kanan.
    pub fn round2(&self, r: &RECT, radius: i32, argb: u32, argb2: u32) {
        self.shape(r, argb, argb2, |p| add_round(p, r, radius));
    }

    /// Bingkai bersudut bulat setebal `t`, digambar di dalam `r`.
    pub fn ring(&self, r: &RECT, radius: i32, t: i32, argb: u32, argb2: u32) {
        let inner = RECT { left: r.left + t, top: r.top + t, right: r.right - t, bottom: r.bottom - t };
        self.shape(r, argb, argb2, |p| {
            add_round(p, r, radius);
            add_round(p, &inner, radius - t);
        });
    }

    /// Tutup keempat sudut `r` dengan warna latar, supaya gambar di dalamnya tampak bersudut bulat.
    pub fn corners(&self, r: &RECT, radius: i32, argb: u32) {
        self.shape(r, argb, argb, |p| {
            unsafe { GdipAddPathRectangleI(p, r.left - 1, r.top - 1, r.right - r.left + 2, r.bottom - r.top + 2) };
            add_round(p, r, radius);
        });
    }

    fn shape(&self, r: &RECT, argb: u32, argb2: u32, build: impl FnOnce(*mut GpPath)) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            let (mut brush, mut path): (*mut GpSolidFill, _) = (null_mut(), null_mut());
            if argb == argb2 {
                GdipCreateSolidFill(argb, &mut brush);
            } else {
                let gr = Rect { X: r.left - 1, Y: r.top - 1, Width: w + 2, Height: h + 2 };
                let mut grad = null_mut();
                GdipCreateLineBrushFromRectI(&gr, argb, argb2, LinearGradientModeHorizontal, WrapModeTileFlipXY, &mut grad);
                brush = grad as _;
            }
            GdipCreatePath(FillModeAlternate, &mut path);
            build(path);
            GdipFillPath(self.g, brush as _, path);
            GdipDeletePath(path);
            GdipDeleteBrush(brush as _);
        }
    }

    /// Busur setebal `t` di dalam `r`; sudut dalam derajat, 0 = kanan.
    pub fn arc(&self, r: &RECT, t: i32, argb: u32, start: f32, sweep: f32) {
        let i = t / 2;
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(argb, t.max(1) as f32, UnitPixel, &mut pen);
            if sweep < 360.0 {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
            }
            GdipDrawArcI(self.g, pen, r.left + i, r.top + i, r.right - r.left - t, r.bottom - r.top - t, start, sweep);
            GdipDeletePen(pen);
        }
    }

    /// Logo Aura Pearl: vòng hào quang vàng sâm panh trầm ôm chữ A.
    /// Vẽ vector nên nét ở mọi cỡ, từ favicon tab tới màn hình chào.
    pub fn logo(&self, x: i32, y: i32, size: i32) {
        let k = size as f32 / 100.0;
        let at = |v: f32| (v * k) as i32;
        // Vòng: ba cung màu nối nhau, hở một khe nhỏ ở góc trên-phải.
        let ring = rect(x + at(6.0), y + at(6.0), at(88.0), at(88.0));
        let t = at(9.0).max(1);
        self.arc(&ring, t, 0xffb9_8a44, -38.0, 128.0); // sâm panh đậm, phải -> dưới
        self.arc(&ring, t, 0xffd3_b578, 90.0, 128.0); // sâm panh, dưới -> trái-trên
        self.arc(&ring, t, 0xffe9_d9ae, 218.0, 104.0); // ngọc trai, trái-trên -> khe hở
        // Chữ A: đa giác ngoài + lỗ tam giác (FillModeAlternate), gradient dọc.
        let outer: [(f32, f32); 7] =
            [(50.0, 24.0), (71.0, 76.0), (60.5, 76.0), (56.5, 64.0), (43.5, 64.0), (39.5, 76.0), (29.0, 76.0)];
        let hole: [(f32, f32); 3] = [(50.0, 44.0), (53.5, 56.0), (46.5, 56.0)];
        let pts = |v: &[(f32, f32)]| -> Vec<PointF> {
            v.iter().map(|c| PointF { X: x as f32 + c.0 * k, Y: y as f32 + c.1 * k }).collect()
        };
        let (o, h) = (pts(&outer), pts(&hole));
        let (p1, p2) = (PointF { X: 0.0, Y: y as f32 + 20.0 * k }, PointF { X: 0.0, Y: y as f32 + 80.0 * k });
        unsafe {
            let (mut path, mut brush) = (null_mut(), null_mut());
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathPolygon(path, o.as_ptr(), o.len() as i32);
            GdipAddPathPolygon(path, h.as_ptr(), h.len() as i32);
            GdipCreateLineBrush(&p1, &p2, 0xffe3_c88f, 0xffb9_8a44, WrapModeTileFlipXY, &mut brush);
            GdipFillPath(self.g, brush as _, path);
            GdipDeleteBrush(brush as _);
            GdipDeletePath(path);
        }
    }

    pub fn image(&self, img: &Image, r: &RECT) {
        unsafe {
            GdipDrawImageRectI(self.g, img.0 as _, r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
    }

    /// Gambar yang dipotong menjadi bersudut bulat.
    pub fn image_round(&self, img: &Image, r: &RECT, radius: i32) {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeAlternate, &mut p);
            add_round(p, r, radius);
            GdipSetClipPath(self.g, p, CombineModeReplace);
            self.image(img, r);
            GdipResetClip(self.g);
            GdipDeletePath(p);
        }
    }

    /// Gambar memenuhi area tanpa mengubah rasio (seperti "cover").
    pub fn cover(&self, img: &Image, w: i32, h: i32) {
        let (iw, ih) = img.size();
        let k = (w as f64 / iw as f64).max(h as f64 / ih as f64);
        let (dw, dh) = ((iw as f64 * k).ceil() as i32, (ih as f64 * k).ceil() as i32);
        self.image(img, &rect((w - dw) / 2, (h - dh) / 2, dw, dh));
    }

    pub fn text(&self, s: &str, r: &RECT, font: &Font, rgb: u32, align: DRAW_TEXT_FORMAT) {
        let mut buf: Vec<u16> = s.encode_utf16().take(400).collect();
        if buf.is_empty() {
            return;
        }
        let mut r = *r;
        unsafe {
            SelectObject(self.dc, font.0.into());
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, cr(rgb));
            DrawTextW(self.dc, &mut buf, &mut r, align | reading(s) | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
    }

    /// Teks beberapa baris.
    pub fn para(&self, s: &str, r: &RECT, font: &Font, rgb: u32) {
        let mut buf: Vec<u16> = s.encode_utf16().take(1000).collect();
        let mut r = *r;
        unsafe {
            SelectObject(self.dc, font.0.into());
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, cr(rgb));
            // Paragraf Arab rata kanan, karena barisnya dimulai dari sana.
            let side = if reading(s) == DT_LEFT { DT_LEFT } else { DT_RIGHT | DT_RTLREADING };
            DrawTextW(self.dc, &mut buf, &mut r, side | DT_WORDBREAK | DT_NOPREFIX);
        }
    }

    pub fn para_height(&self, s: &str, w: i32, font: &Font) -> i32 {
        let mut buf: Vec<u16> = s.encode_utf16().take(1000).collect();
        let mut r = rect(0, 0, w, 0);
        unsafe {
            SelectObject(self.dc, font.0.into());
            DrawTextW(self.dc, &mut buf, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        }
        r.bottom
    }

    pub fn text_width(&self, s: &str, font: &Font) -> i32 {
        let mut buf: Vec<u16> = s.encode_utf16().take(200).collect();
        if buf.is_empty() {
            return 0;
        }
        let mut r = RECT::default();
        unsafe {
            SelectObject(self.dc, font.0.into());
            DrawTextW(self.dc, &mut buf, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        }
        r.right
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.g) };
    }
}
