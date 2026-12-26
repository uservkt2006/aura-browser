//! Mọi thứ nhìn thấy được của Aura: thanh tab, thanh công cụ, trang tab mới,
//! cài đặt, danh sách, menu và hộp thoại. Không dùng widget Windows nào ngoài
//! ô nhập địa chỉ; mọi thứ vẽ tay bằng GDI/GDI+ cho mượt và nhẹ.
use super::*;

/// Dấu hiệu `group` trên popup Rename nghĩa là "tạo hồ sơ mới", không phải đổi tên nhóm.
const PROFILE_NEW: u8 = 255;
pub(super) const FOLDER_NEW: u8 = 254;
pub(super) const FOLDER_NAME: u8 = 253;
pub(super) const FOLDER_CREATE: u8 = 252;
/// Nội dung thư mục tới mức này hiện trong menu của nó; phần còn lại qua trang Dấu trang.
const FOLDER_SHOW: usize = 14;

/// Bảng màu Aura Pearl: tên, hai đầu chuyển sắc trầm, màu chủ đạo.
/// Mọi tông đều giảm bão hòa kiểu ngọc trai/sâm panh — không còn gradient
/// neon bão hòa của Aura. Thứ tự giữ nguyên họ màu cũ để lựa chọn đã lưu
/// của người dùng tự chuyển sang tông trầm gần nhất, không bị đặt lại.
pub const THEMES: [(&str, u32, u32, u32); 18] = [
    ("Sâm panh", 0xb98a44, 0xe3c88f, 0xc19a55),
    ("Mận chín", 0x7d5a72, 0xc4a3b5, 0x8f6b83),
    ("Sương ngọc", 0x4f8577, 0xa8c8b8, 0x5d9687),
    ("Biển lặng", 0x4a6b8a, 0x9db8cc, 0x597d9e),
    ("Đất nung", 0xa85f45, 0xdba583, 0xb96f52),
    ("Hồng tro", 0xb0707e, 0xe0b7bc, 0xbe828f),
    ("Đá phiến", 0x6b7f8f, 0xb9c9d4, 0x7d92a3),
    ("Oải hương", 0x7a7396, 0xbcb6d4, 0x8a84a8),
    ("Mật ong", 0xb07f2e, 0xe8cd8f, 0xbf8f3d),
    ("Rêu non", 0x718355, 0xbcc9a3, 0x7f9162),
    ("Cà phê sữa", 0x8a6a52, 0xd6bfa5, 0x9a7a60),
    ("Than ấm", 0x5c564c, 0xb5aa99, 0x6e675c),
    ("Rose pearl", 0xc08a94, 0xeccfd2, 0xcfa0a8),
    ("Milky mint", 0x6fae9c, 0xc4e2d4, 0x7fb8a6),
    ("Smoky violet", 0x8478a0, 0xc9c2dc, 0x9488ae),
    ("Sand gold", 0xc2a15c, 0xe9d9ae, 0xcdb06e),
    ("Brick red", 0xa85a4e, 0xdfb3a6, 0xb96a5c),
    ("Jade grey", 0x7d8a84, 0xc6d0ca, 0x8b9991),
];

/// Máy chủ DNS mã hóa (DoH): tên, mô tả, địa chỉ. Mục đầu tiên là mặc định của hệ thống, mục cuối là địa chỉ tự nhập.
pub const DNS: [(&str, &str, &str); 8] = [
    ("System", "Follows Windows settings", ""),
    ("Google", "8.8.8.8", "https://dns.google/dns-query"),
    ("Cloudflare", "1.1.1.1", "https://cloudflare-dns.com/dns-query"),
    ("Quad9", "Blocks harmful sites", "https://dns.quad9.net/dns-query"),
    ("AdGuard", "Blocks ads", "https://dns.adguard-dns.com/dns-query"),
    ("OpenDNS", "208.67.222.222", "https://doh.opendns.com/dns-query"),
    ("CleanBrowsing", "Family friendly", "https://doh.cleanbrowsing.org/doh/family-filter/"),
    ("Custom", "", ""),
];

const SECTIONS: [(&str, &str, &str); 11] = [
    ("Appearance", "Themes, wallpaper, and colors", "\u{E790}"),
    ("Only in Aura", "Features born in Aura", "\u{E72E}"),
    ("Performance", "Memory and sleeping tabs", "\u{EC4A}"),
    ("Privacy", "Ads, trackers, and traces", "\u{EA18}"),
    ("General", "Language, search, and storage", "\u{E713}"),
    ("Shortcuts", "Every keyboard shortcut", "\u{E765}"),
    ("Account", "Your Aura profile", "\u{E77B}"),
    ("DNS", "The address server Aura uses", "\u{E774}"),
    ("Proxy", "Proxy for this profile", "\u{E753}"),
    ("About", "Version and engine", "\u{E946}"),
    ("Hệ thống", "Khởi động, tải xuống, đặt lại", "\u{E713}"),
];

// Khóa cài đặt mà Hit::Set mang theo.
const WALL: u8 = 0;
const ACCENT: u8 = 1;
const MODE: u8 = 2;
const SLEEP: u8 = 3;
const DISCARD: u8 = 4;
pub(super) const ENGINE: u8 = 5;
const TOGGLE: u8 = 6;
const BUTTON: u8 = 7;
const LIMIT: u8 = 8;
const BURN: u8 = 9;
pub(super) const LANG: u8 = 10;
const DNSKEY: u8 = 11;
const PROXYKEY: u8 = 12;
/// Công tắc Aura (online_suggest, riêng tư, widget...): tách khỏi TOGGLE cũ vì
/// mảng hoạt hình `tog` trong app.rs cố định 10 phần tử. Chỉ số:
/// 0 online_suggest, 1 privacy_shield, 2 block_3p_cookies, 3 https_upgrade,
/// 4 fingerprint_guard, 5 widget_clock, 6 widget_shortcuts, 7 widget_tasks,
/// 8 widget_notes, 9 widget_news, 10 auto_time_mode.
const TOGGLE2: u8 = 13;
/// Chọn chế độ Aura Shield: 0 Chuẩn (giá trị thật), 1 Farbling (nhiễu kiểu Brave).
const SHIELDMODE: u8 = 14;
/// Cá nhân hóa + hệ thống (1.3.0): mật độ/bo góc/cỡ chữ/làm tối/mờ nền,
/// bố cục tab mới, giờ sáng-tối, khởi động, zoom trang.
const DENSITY: u8 = 15;
const CORNERK: u8 = 16;
const FONTK: u8 = 17;
const WALLDIM: u8 = 18;
const WALLBLUR: u8 = 19;
const HOMELAYOUT: u8 = 20;
const AUTOSTART: u8 = 21;
const AUTOEND: u8 = 22;
const STARTUP: u8 = 23;
const PAGEZOOM: u8 = 24;

thread_local! {
    /// Vị trí 0..1 của từng công tắc TOGGLE2, để trượt mượt như công tắc cũ.
    static TOG2: RefCell<HashMap<u8, f32>> = RefCell::new(HashMap::new());
    /// URL các ô lối tắt trang chủ (bookmark dùng Hit riêng, còn lại tra ở đây).
    static HOME_LINKS: RefCell<Vec<String>> = RefCell::new(Vec::new());
    /// Khóa + mốc bắt đầu hoạt hình trượt/mờ của danh sách gợi ý.
    static SUGG_ANIM: RefCell<(String, Instant)> = RefCell::new((String::new(), Instant::now()));
}

/// Ease-out quint: nhanh lúc đầu, đáp nhẹ ở cuối, không giật.
pub(super) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

/// Hệ số làm mượt theo thời gian thật: cùng một chuyển động ở mọi tốc độ
/// khung hình (tau = hằng số thời gian, giây).
pub(super) fn smooth_alpha(dt: f32, tau: f32) -> f32 {
    1.0 - (-dt.max(0.0) / tau).exp()
}

/// Tiến độ 0..1 của danh sách gợi ý. Gõ tiếp không chạy lại từ đầu
/// (ngắt giữa chừng vẫn mượt); chỉ mở mới sau khi đã đóng mới chạy lại.
fn sugg_progress(key: &str) -> f32 {
    SUGG_ANIM.with(|a| {
        let mut a = a.borrow_mut();
        let elapsed = a.1.elapsed().as_secs_f32();
        if a.0 != key && (a.0.is_empty() || elapsed > 0.30) {
            *a = (key.to_string(), Instant::now());
        } else if a.0 != key {
            a.0 = key.to_string();
        }
        ease_out(elapsed / 0.22)
    })
}

const SLEEPS: [u64; 4] = [15, 30, 60, 300];
const DISCARDS: [u64; 4] = [0, 5, 15, 30];
const LIMITS: [u64; 4] = [0, 500, 800, 1500];
const BURNS: [u64; 4] = [5, 10, 30, 60];

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Row,
    /// Dải chuyển sắc ở đỉnh menu chính.
    Banner,
    /// Ô nhanh; các ô liên tiếp dùng chung một hàng.
    Tile,
    /// Nút zoom; các nút liên tiếp dùng chung một hàng và không đóng menu.
    Zoom,
}

pub struct Item {
    look: Look,
    glyph: &'static str,
    text: String,
    key: &'static str,
    on: bool,
    ev: Option<Ev>,
}

enum Kind {
    Menu(Vec<Item>),
    /// Chữ, nhãn nút chính, hành động, và có nút Hủy hay không.
    Ask(String, &'static str, Option<Ev>, bool),
    /// Hộp thoại thêm dấu trang thủ công, với hai ô nhập.
    AddMark { title: HWND, url: HWND, edit: Option<usize>, folder: String },
    /// Hộp xóa dữ liệu duyệt web kiểu Brave (khoảng thời gian + mục chọn).
    ClearData,
    /// Hộp thoại đổi tên nhóm tab, với một ô nhập.
    Rename { edit: HWND, group: u8 },
    /// Hộp thoại danh sách trang web được phép cho một tiện ích (quyền truy cập trang web nhất định).
    ExtSites { edit: HWND, id: String },
    /// Hộp thoại biểu mẫu dùng chung (mật khẩu/PIN/xác nhận): mã hộp, tiêu đề,
    /// mô tả, các ô nhập (nhãn, ô EDIT, che mật khẩu), các nút trái->phải
    /// (nút cuối là nút chính). Xong báo Ev::FormDone(mã, chỉ số nút, giá trị).
    Form { code: u8, title: String, sub: String, fields: Vec<(String, HWND, bool)>, buttons: Vec<&'static str> },
    /// Bong bóng đề nghị lưu/cập nhật mật khẩu kiểu Chrome: neo góc trên
    /// phải dưới thanh công cụ, không cướp focus, không chặn trang.
    /// Nút: 0 Không bao giờ, 1 đóng (X/tự hết hạn), 2 Lưu, 3 hiện/ẩn mật khẩu.
    PwBubble { update: bool, host: String, user: HWND, pass: HWND, show: bool },
    /// Popup thông tin trang kiểu Brave (bấm biểu tượng khóa): domain + X,
    /// kết nối / cookie / cài đặt trang, mở rộng tại chỗ (view 0..3).
    SiteInfo { host: String, secure: bool, view: u8, cookies: Option<usize> },
}

pub struct Pop {
    kind: Kind,
    sel: i32,
    tag: u8,
    w: i32,
    h: i32,
    /// Mốc mở, cho hiệu ứng mờ/trượt vào.
    born: Instant,
    /// Vị trí đích trên màn hình (bong bóng mật khẩu trượt về đây).
    anchor: POINT,
}

pub fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t.clamp(0.0, 1.0)) as u32) << s
    };
    f(16) | f(8) | f(0)
}

pub(super) const fn op(c: u32) -> u32 {
    0xff00_0000 | c
}

/// Độ sáng cảm nhận 0..1 (tuyến tính hoá sRGB rút gọn).
pub(super) fn luminance(c: u32) -> f32 {
    let f = |v: u32| {
        let x = v as f32 / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c >> 16 & 255) + 0.7152 * f(c >> 8 & 255) + 0.0722 * f(c & 255)
}

/// Chữ đọc rõ nhất trên nền `bg`: nâu đen ấm hoặc kem, chọn theo tương phản.
pub(super) fn readable_on(bg: u32) -> u32 {
    let l = luminance(bg);
    let dark = (l + 0.05) / (luminance(0x2a2114) + 0.05);
    let light = (luminance(0xf7f3ea) + 0.05) / (l + 0.05);
    if dark >= light { 0x2a2114 } else { 0xf7f3ea }
}

/// Làm dịu màu nhấn bão hoà về tông Aura Pearl: giảm bão hoà, pha chút ấm,
/// kéo độ sáng về vùng êm. Màu người dùng chọn vẫn giữ sắc, hết chói gắt
/// (xanh lá tươi thành xanh rêu ngọc, đỏ tươi thành đất nung...).
pub(super) fn soften(c: u32, dark: bool) -> u32 {
    let (r, g, b) = ((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32);
    let gray = (r + g + b) / 3.0;
    // Màu càng bão hoà càng giảm mạnh; màu Pearl sẵn chỉ chạm nhẹ.
    let sat = (r.max(g).max(b) - r.min(g).min(b)) / 255.0;
    let t = if sat > 0.45 { 0.64 } else if sat > 0.25 { 0.42 } else { 0.18 };
    let mix = |v: f32| v + (gray - v) * t;
    let (r, g, b) = (mix(r), mix(g), mix(b));
    // Pha ấm Pearl rất nhẹ.
    let (r, g, b) = (r * 0.94 + 185.0 * 0.06, g * 0.94 + 138.0 * 0.06, b * 0.94 + 68.0 * 0.06);
    let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
    let target = if dark { 0.62 } else { 0.50 };
    let f = if lum > 0.01 { (target / lum).clamp(0.55, 1.65) } else { 1.0 };
    let ch = |v: f32| ((v * f).clamp(0.0, 255.0)) as u32;
    ch(r) << 16 | ch(g) << 8 | ch(b)
}

pub(super) fn inset(r: &RECT, d: i32) -> RECT {
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}

impl App {
    pub(super) fn grad(&self) -> (u32, u32) {
        if self.set.accent >= THEMES.len() && self.set.custom_accent != 0 {
            let c = self.set.custom_accent;
            return (op(lerp(c, 0x2a2114, 0.25)), op(lerp(c, 0xffffff, 0.35)));
        }
        let a = THEMES[self.set.accent.min(THEMES.len() - 1)];
        (op(a.1), op(a.2))
    }
    /// Màu nhấn trơn cho chữ và biểu tượng.
    pub(super) fn ac(&self) -> u32 {
        let (a, b) = self.grad();
        soften(lerp(a & 0xffffff, b & 0xffffff, if self.dark { 0.7 } else { 0.15 }), self.dark)
    }
    /// Màu chữ đặt trên nền màu nhấn (nút chính, công tắc, đoạn chọn).
    pub(super) fn on_ac(&self) -> u32 {
        readable_on(self.ac())
    }
    pub(super) fn glow(&self, h: Hit) -> f32 {
        self.anim.get(&h).copied().unwrap_or(0.0)
    }

    // ---- hoạt hình ----

    fn toggles(&self) -> [bool; 10] {
        [self.set.adblock, self.set.bookmark_bar, self.set.restore, self.set.live_wall, self.set.updates, self.set.side_tabs, self.set.ram_cache, self.set.drive_sync, self.set.bar_home, self.set.side_slim]
    }

    pub(super) fn moving(&self) -> bool {
        !self.minimized && (self.easing() || self.intro.is_some() || self.tabs.iter().any(|t| t.loading))
    }
    /// Có nút hoặc công tắc đang thay đổi.
    pub(super) fn easing(&self) -> bool {
        self.intro_moving()
            || self.hover.is_some_and(|h| self.glow(h) < 1.0)
            || self.anim.keys().any(|h| Some(*h) != self.hover)
            || self.toggles().iter().zip(self.tog).any(|(t, v)| v != *t as u8 as f32)
            || TOG2.with(|m| m.borrow().iter().any(|(i, v)| *v != self.toggle2_on(*i) as u8 as f32))
            || (!self.sugg.is_empty() && SUGG_ANIM.with(|a| a.borrow().1.elapsed() < Duration::from_millis(220)))
            || self.pop.as_ref().is_some_and(|p| p.born.elapsed() < Duration::from_millis(240))
            || (self.ext_panel.is_some() && (self.panel_anim - if self.panel_closing { 0.0 } else { 1.0 }).abs() > 0.01)
            // Trang tiện ích: thẻ/chi tiết trượt vào, thanh nhà phát triển mở ra,
            // và từng công tắc bật/tắt trượt theo trạng thái của nó.
            || (self.tabs[self.active].page == Page::Extensions && self.ext_born.elapsed() < Duration::from_millis(420))
            || (self.ext_dev_anim - self.set.ext_dev as u8 as f32).abs() > 0.01
            || self.exts.iter().any(|e| (e.tog - e.on as u8 as f32).abs() > 0.01)
    }

    /// Một bước hoạt hình. Timer chỉ sống trong khi có thứ đang chuyển động.
    pub(super) fn step(&mut self) {
        // Bước theo thời gian thật giữa hai khung hình: máy chậm không làm
        // chuyển động chậm theo, máy nhanh không làm nó giật cục.
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.016, |t| now.duration_since(t).as_secs_f32().clamp(0.001, 0.05));
        self.last_frame = Some(now);
        self.frame_ms.push(dt * 1000.0);
        if self.frame_ms.len() >= 60 {
            if std::env::var_os("AURA_ANIM_LOG").is_some() {
                let mut v = self.frame_ms.clone();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let avg = v.iter().sum::<f32>() / v.len() as f32;
                let p95 = v[(v.len() as f32 * 0.95) as usize];
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join("anim.log")) {
                    use std::io::Write;
                    let _ = writeln!(f, "frame avg {avg:.1}ms p95 {p95:.1}ms n={}", v.len());
                }
            }
            self.frame_ms.clear();
        }
        if let Some(h) = self.hover {
            self.anim.entry(h).or_insert(0.0);
        }
        let hover = self.hover;
        let a_hover = smooth_alpha(dt, 0.045);
        self.anim.retain(|h, v| {
            let to = if Some(*h) == hover { 1.0 } else { 0.0 };
            *v += (to - *v) * a_hover;
            if (to - *v).abs() < 0.02 {
                *v = to;
            }
            *v > 0.0
        });
        let a_tog = smooth_alpha(dt, 0.060);
        let on = self.toggles();
        for (v, t) in self.tog.iter_mut().zip(on) {
            let to = t as u8 as f32;
            *v += (to - *v) * a_tog;
            if (to - *v).abs() < 0.02 {
                *v = to;
            }
        }
        let on2: Vec<(u8, bool)> = TOG2.with(|m| m.borrow().keys().map(|i| (*i, self.toggle2_on(*i))).collect());
        TOG2.with(|m| {
            for (i, v) in m.borrow_mut().iter_mut() {
                let to = on2.iter().find(|(j, _)| j == i).map_or(0.0, |(_, b)| *b as u8 as f32);
                *v += (to - *v) * a_tog;
                if (to - *v).abs() < 0.02 {
                    *v = to;
                }
            }
        });
        // Panel bên trượt vào/ra; đóng giữa chừng thì đảo chiều mượt.
        if self.ext_panel.is_some() {
            let to = if self.panel_closing { 0.0 } else { 1.0 };
            self.panel_anim += (to - self.panel_anim) * smooth_alpha(dt, 0.075);
            if (to - self.panel_anim).abs() < 0.01 {
                self.panel_anim = to;
                if self.panel_closing {
                    self.ext_panel = None;
                    self.panel_closing = false;
                    self.sync();
                    self.focus_content();
                }
            } else {
                self.sync();
            }
        }
        // Công tắc tiện ích và thanh nhà phát triển trượt mượt như công tắc cài đặt.
        for e in &mut self.exts {
            let to = e.on as u8 as f32;
            e.tog += (to - e.tog) * a_tog;
            if (to - e.tog).abs() < 0.02 {
                e.tog = to;
            }
        }
        let dev_to = self.set.ext_dev as u8 as f32;
        self.ext_dev_anim += (dev_to - self.ext_dev_anim) * smooth_alpha(dt, 0.070);
        if (dev_to - self.ext_dev_anim).abs() < 0.01 {
            self.ext_dev_anim = dev_to;
        }
        if !self.sugg.is_empty() {
            let _ = unsafe { InvalidateRect(Some(self.popup), None, false) };
        }
        if let Some(p) = &self.pop {
            if p.born.elapsed() < Duration::from_millis(240) {
                // Bong bóng mật khẩu trượt xuống nhẹ về vị trí neo ở góc phải.
                if matches!(p.kind, Kind::PwBubble { .. }) {
                    let e = ease_out(p.born.elapsed().as_secs_f32() / 0.24);
                    let dy = (self.s(14) as f32 * (1.0 - e)) as i32;
                    let _ = unsafe {
                        SetWindowPos(self.menu, Some(HWND_TOP), p.anchor.x, p.anchor.y - dy, p.w, p.h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW)
                    };
                }
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
            }
        }
        self.spin = (self.spin + dt * 420.0) % 360.0;
    }

    // ---- thành phần ----

    /// Chiều rộng thanh công cụ. Với tab dọc, nút cửa sổ và khoảng trống để kéo cũng nằm trên hàng này.
    fn bar_w(&self, w: i32) -> i32 {
        if self.set.side_tabs { w - self.s(138 + 32) } else { w }
    }

    pub(super) fn omni_rect(&self, w: i32) -> RECT {
        // Nhịp Brave: hàng tab 34 + hàng công cụ 40; khung địa chỉ cao 30,
        // lề trên/dưới đều 5 trong hàng công cụ (tâm 54).
        let x = self.s(150);
        let w = self.bar_w(w);
        rect(x, self.s(39) - self.lift(), (w - x - self.s(188) - self.dl_pill_w(w) - self.ext_w()).max(self.s(60)), self.s(30))
    }

    pub(super) fn button(&mut self, c: &Canvas, r: RECT, glyph: &str, h: Hit, enabled: bool, color: Option<u32>) {
        let k = self.col();
        if enabled {
            let g = self.glow(h);
            if g > 0.0 {
                let press = if self.pressed == Some(h) { self.s(2) } else { 0 };
                c.round(&inset(&r, press), self.s(11), ((g * 255.0) as u32) << 24 | k.hover);
            }
            self.hits.push((r, h));
        }
        let fg = if enabled { lerp(color.unwrap_or(k.text), self.ac(), self.glow(h) * 0.55) } else { lerp(k.bar, k.dim, 0.45) };
        c.text(glyph, &r, &self.fonts.icon, fg, CENTER);
    }

    /// Biểu tượng của một tiện ích đã ghim trên thanh công cụ: nền khi được rê chuột, rồi biểu tượng gốc của nó.
    pub(super) fn paint_ext_pin(&mut self, c: &Canvas, r: RECT, i: usize, on: bool) {
        let k = self.col();
        let hit = Hit::Ext(i, super::ext::OPEN);
        let g = self.glow(hit);
        if g > 0.0 {
            let press = if self.pressed == Some(hit) { self.s(2) } else { 0 };
            c.round(&inset(&r, press), self.s(11), ((g * 255.0) as u32) << 24 | k.hover);
        }
        self.hits.push((r, hit));
        let cy = (r.top + r.bottom) / 2;
        let d = self.s(20);
        let ir = rect(r.left + (r.right - r.left - d) / 2, cy - d / 2, d, d);
        match self.ext_icon(i) {
            Some(m) => c.image_round(m, &ir, self.s(5)),
            None => c.text("\u{EA86}", &r, &self.fonts.icon, if on { k.text } else { k.dim }, CENTER),
        }
        // Tiện ích đã tắt hiện mờ.
        if !on {
            c.round(&ir, self.s(5), 0x9e << 24 | (k.bar & 0xffffff));
        }
    }

    /// Nút viên thuốc. `main` dùng chuyển sắc màu nhấn.
    pub(super) fn pill(&mut self, c: &Canvas, r: RECT, glyph: &str, text: &str, h: Hit, main: bool) {
        let text = tr(text);
        let k = self.col();
        let g = self.glow(h);
        let rad = (r.bottom - r.top) / 2;
        let r = if self.pressed == Some(h) { inset(&r, self.s(1)) } else { r };
        if main {
            // Nút chính kiểu Pearl: nền nhuộm nhấn nhẹ + viền nhấn, không
            // đổ đặc màu bão hoà. Hover đậm dần, vẫn êm.
            if g > 0.0 {
                let e = self.s(3);
                c.round(&inset(&r, -e), rad + e, ((g * 46.0) as u32) << 24 | self.ac() & 0xffffff);
            }
            c.round(&r, rad, op(lerp(k.field, self.ac(), 0.34 + g * 0.18)));
            c.ring(&r, rad, 1, op(lerp(k.hover, self.ac(), 0.55 + g * 0.45)), op(lerp(k.hover, self.ac(), 0.55 + g * 0.45)));
        } else {
            c.round(&r, rad, op(lerp(k.hover, self.ac(), g * 0.35)));
            c.round(&inset(&r, 1), rad, op(lerp(lerp(k.field, k.hover, 0.5), k.hover, g)));
        }
        let fg = k.text;
        let tw = c.text_width(text, &self.fonts.semi);
        let gw = if glyph.is_empty() { 0 } else { self.s(24) };
        let x = (r.left + r.right - tw - gw) / 2;
        if gw > 0 {
            c.text(glyph, &rect(x, r.top, self.s(16), r.bottom - r.top), &self.fonts.icon, fg, CENTER);
        }
        c.text(text, &rect(x + gw, r.top, tw + self.s(4), r.bottom - r.top), &self.fonts.semi, fg, LEFT);
        self.hits.push((r, h));
    }

    pub(super) fn toggle(&self, c: &Canvas, right: i32, cy: i32, i: usize) {
        let k = self.col();
        let (s, v) = (|n: i32| self.s(n), self.tog[i]);
        let r = rect(right - s(46), cy - s(13), s(46), s(26));
        c.round(&r, s(13), op(lerp(k.hover, k.dim, 0.35)));
        let al = ((v * 255.0) as u32) << 24;
        c.round(&r, s(13), al | self.ac() & 0xffffff);
        let x = r.left + s(3) + (s(20) as f32 * v) as i32;
        c.round(&rect(x, r.top + s(4), s(20), s(20)), s(10), 0x33000000);
        c.round(&rect(x, r.top + s(3), s(20), s(20)), s(10), 0xffff_ffff);
    }

    /// Trạng thái hiện tại của công tắc Aura theo chỉ số TOGGLE2.
    pub(super) fn toggle2_on(&self, i: u8) -> bool {
        match i {
            0 => self.set.online_suggest,
            1 => self.set.privacy_shield,
            2 => self.set.block_3p_cookies,
            3 => self.set.https_upgrade,
            4 => self.set.fingerprint_guard,
            5 => self.set.widget_clock,
            6 => self.set.widget_shortcuts,
            7 => self.set.widget_tasks,
            8 => self.set.widget_notes,
            9 => self.set.widget_news,
            10 => self.set.auto_time_mode,
            11 => self.set.clear_on_close,
            12 => self.set.pw_offer,
            13 => self.set.pw_autofill,
            15 => self.set.widget_greeting,
            16 => self.set.widget_search,
            17 => self.set.dl_ask,
            18 => self.set.hw_accel,
            19 => self.set.bg_mode,
            20 => self.set.filter_update,
            21 => self.set.favicon_fetch,
            22 => self.set.mouse_gestures,
            23 => self.set.super_drag,
            _ => self.set.pw_sync,
        }
    }

    /// Công tắc Aura: cùng hình dáng công tắc cũ, vị trí lấy từ TOG2 (trượt mượt).
    pub(super) fn toggle2(&self, c: &Canvas, right: i32, cy: i32, i: u8) {
        let k = self.col();
        let on = self.toggle2_on(i) as u8 as f32;
        let v = TOG2.with(|m| *m.borrow_mut().entry(i).or_insert(on));
        let (s, r) = (|n: i32| self.s(n), rect(right - self.s(46), cy - self.s(13), self.s(46), self.s(26)));
        c.round(&r, s(13), op(lerp(k.hover, k.dim, 0.35)));
        let al = ((v * 255.0) as u32) << 24;
        c.round(&r, s(13), al | self.ac() & 0xffffff);
        let x = r.left + s(3) + (s(20) as f32 * v) as i32;
        c.round(&rect(x, r.top + s(4), s(20), s(20)), s(10), 0x33000000);
        c.round(&rect(x, r.top + s(3), s(20), s(20)), s(10), 0xffff_ffff);
    }

    /// Hàng công tắc Aura trong Cài đặt.
    pub(super) fn toggle2_row(&mut self, c: &Canvas, r: RECT, glyph: &str, title: &str, sub: &str, i: u8) {
        let hit = Hit::Set(TOGGLE2, i);
        let right = r.right - self.s(18);
        self.row_card(c, r, glyph, title, sub, right - self.s(50), self.glow(hit));
        self.toggle2(c, right, (r.top + r.bottom) / 2, i);
        self.hits.push((r, hit));
    }

    /// Lựa chọn dạng đoạn. Trả về mép trái của nó.
    pub(super) fn segments(&mut self, c: &Canvas, right: i32, cy: i32, labels: &[&str], sel: usize, key: u8) -> i32 {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let ws: Vec<i32> = labels.iter().map(|l| c.text_width(tr(l), &self.fonts.semi) + s(26)).collect();
        let total: i32 = ws.iter().sum::<i32>() + s(8);
        let r = rect(right - total, cy - s(18), total, s(36));
        c.round(&r, s(18), op(k.page));
        let mut x = r.left + s(4);
        for (i, l) in labels.iter().enumerate() {
            let h = Hit::Set(key, i as u8);
            let p = rect(x, r.top + s(4), ws[i], s(28));
            let g = self.glow(h);
            if i == sel {
                c.round(&p, s(14), op(self.ac()));
            } else if g > 0.0 {
                c.round(&p, s(14), ((g * 255.0) as u32) << 24 | k.hover);
            }
            c.text(tr(l), &p, &self.fonts.semi, if i == sel { self.on_ac() } else { lerp(k.dim, k.text, g) }, CENTER);
            self.hits.push((p, h));
            x += ws[i];
        }
        r.left
    }

    pub(super) fn card(&self, c: &Canvas, r: &RECT, g: f32) {
        let k = self.col();
        c.round(r, self.corner(self.s(16)), op(lerp(k.hover, self.ac(), g * 0.4)));
        c.round(&inset(r, 1), self.corner(self.s(15)), op(lerp(k.field, k.hover, g * 0.35)));
    }

    /// Biểu tượng trong hộp tròn màu nhấn trong suốt.
    pub(super) fn chip(&self, c: &Canvas, x: i32, cy: i32, d: i32, glyph: &str) {
        let r = rect(x, cy - d / 2, d, d);
        c.round(&r, d / 3, 0x30 << 24 | self.ac() & 0xffffff);
        c.text(glyph, &r, &self.fonts.icon, self.ac(), CENTER);
    }

    /// Thẻ hàng cài đặt: biểu tượng, tiêu đề, mô tả. `end` = giới hạn phải của chữ.
    pub(super) fn row_card(&self, c: &Canvas, r: RECT, glyph: &str, title: &str, sub: &str, end: i32, g: f32) {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        self.card(c, &r, g);
        let cy = (r.top + r.bottom) / 2;
        self.chip(c, r.left + s(16), cy, s(38), glyph);
        let l = r.left + s(68);
        c.text(tr(title), &RECT { left: l, top: cy - s(21), right: end - s(12), bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
        c.text(tr(sub), &RECT { left: l, top: cy, right: end - s(12), bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
    }

    pub(super) fn badge(&self, c: &Canvas, url: &str, title: &str, x: i32, y: i32, d: i32, icon: Option<&Rc<Image>>) {
        let r = rect(x, y, d, d);
        if let Some(i) = icon {
            if i.is_black() {
                c.round(&inset(&r, -(d / 12).max(1)), d / 4, op(0xf2f0f6));
            }
            c.image(i, &r);
            return;
        }
        let sum: usize = host_of(url).bytes().map(usize::from).sum();
        let (_, a, b, _) = THEMES[sum % THEMES.len()];
        c.round2(&r, d / 3, op(a), op(lerp(a, b, 0.6)));
        let ch: String = title.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
        c.text(&ch, &r, if d >= self.s(48) { &self.fonts.head } else if d > self.s(24) { &self.fonts.bold } else { &self.fonts.small }, 0xffffff, CENTER);
    }

    /// Chiều rộng một mục trên thanh dấu trang, gồm khoảng cách tới mục tiếp theo.
    fn mark_w(&self, c: &Canvas, e: &Entry) -> i32 {
        let name = match *e {
            Entry::Folder(i, _) => &self.marks[i].folder,
            Entry::Mark(i) => &self.marks[i].title,
            Entry::Up => return 0,
        };
        (c.text_width(name, &self.fonts.small) + self.s(40)).min(self.s(180)) + self.s(4)
    }

    /// Logo trang web, hoặc biểu tượng thư mục.
    fn mark_badge(&self, c: &Canvas, e: Entry, x: i32, y: i32, d: i32) {
        match e {
            Entry::Mark(i) => {
                let m = &self.marks[i];
                self.badge(c, &m.url, &m.title, x, y, d, self.icons.get(host_of(&m.url)));
            }
            _ => {
                let r = rect(x, y, d, d);
                c.round(&r, d / 3, op(self.ac()));
                // Biểu tượng của nó được tự vẽ để vẫn sắc nét ở mọi kích thước.
                let u = |n: i32| (d * n + 15) / 30;
                if e == Entry::Up {
                    c.text("\u{E72B}", &r, &self.fonts.icon, 0xffffff, CENTER);
                } else {
                    c.round(&rect(x + u(7), y + u(8), u(8), u(6)), u(2), op(0xffffff));
                    c.round(&rect(x + u(7), y + u(10), u(16), u(12)), u(2), op(0xffffff));
                }
            }
        }
    }

    // ---- vẽ chính ----

    pub fn paint(&mut self, dc: HDC) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        if self.intro.is_some() {
            let buf = Surface::new(dc, r.right, r.bottom);
            self.hits.clear();
            self.paint_intro(&buf);
            buf.copy_to(dc, 0, 0);
            return;
        }
        // Giao diện theo giờ: sáng 6h-18h, tối còn lại. Kiểm tra mỗi lần vẽ
        // (đồng hồ trang chủ vẽ lại mỗi phút nên đổi đúng lúc).
        if self.set.auto_time_mode {
            let hour = unsafe { GetLocalTime() }.wHour;
            let want = if (self.set.auto_start_hour..self.set.auto_end_hour.max(self.set.auto_start_hour + 1)).contains(&(hour as u8)) { 2 } else { 1 };
            if self.set.mode != want {
                self.set.mode = want;
                self.apply_mode();
                self.save_settings();
            }
        }
        let web = self.tabs[self.active].shown;
        let top = self.chrome_h();
        let h = if web { top } else { r.bottom };
        if h == 0 {
            return;
        }
        let buf = Surface::new(dc, r.right, h);
        self.hits.clear();
        let side = self.content.left;
        if !web {
            self.scroll_max = 0;
            // Trang luôn được vẽ bắt đầu từ trái bằng không, rồi dịch sang phải thanh tab bên.
            let real = self.content;
            let part = (side > 0).then(|| Surface::new(dc, real.right - side, h));
            let whole = &buf;
            let buf = part.as_ref().unwrap_or(whole);
            self.content = RECT { left: 0, right: real.right - side, ..real };
            match self.tabs[self.active].page {
                Page::Home => self.paint_home(buf),
                Page::Settings => self.paint_settings(buf),
                Page::Downloads => self.paint_downloads(buf),
                Page::Extensions => self.paint_exts(buf),
                Page::Passwords => self.paint_passwords(buf),
                Page::Reading => self.paint_reading(buf),
                Page::Apps => self.paint_apps(buf),
                Page::Privacy => self.paint_privacy(buf),
                Page::Web if self.tabs[self.active].err.is_some() => {
                    let (t, u) = self.tabs[self.active].err.unwrap_or_default();
                    self.paint_error(&Canvas::new(buf.dc), t, u);
                }
                Page::Web => {
                    let c = Canvas::new(buf.dc);
                    let a = self.content;
                    c.fill(&a, self.col().page);
                    let (cx, cy, d) = (a.right / 2, (a.top + a.bottom) / 2, self.s(76));
                    c.logo(cx - self.s(19), cy - self.s(20), self.s(38));
                    c.arc(&rect(cx - d / 2, cy - d / 2, d, d), self.s(3), op(self.ac()), self.spin, 100.0);
                }
                _ => self.paint_list(buf),
            }
            self.content = real;
            if let Some(p) = &part {
                self.hits.iter_mut().for_each(|(r, _)| (r.left, r.right) = (r.left + side, r.right + side));
                p.copy_to(whole.dc, side, 0);
            }
        }
        if top > 0 {
            // Phần trang đã cuộn xuống dưới thanh công cụ không được bắt cú nhấp.
            self.hits.iter_mut().for_each(|(r, _)| r.top = r.top.max(top));
            self.paint_chrome(&buf, r.right);
        }
        if side > 0 {
            let bar = Surface::new(dc, side, r.bottom - top);
            self.paint_side(&bar, top);
            bar.copy_to(if web { dc } else { buf.dc }, 0, top);
        }
        buf.copy_to(dc, 0, 0);
        self.paint_panel_head(dc, r, top);
        if self.scroll > self.scroll_max {
            // Nội dung trang ngắn lại (hàng bị xóa, cửa sổ lớn hơn): vẽ lại ở vị trí hợp lệ.
            self.scroll = self.scroll_max;
            post(Ev::Anim);
        }
    }

    /// Đầu panel bên của tiện ích: tên + nút đóng, trên dải bên phải
    /// mà bố cục dành sẵn. Nội dung panel là cửa sổ con bên dưới nó.
    fn paint_panel_head(&mut self, dc: HDC, r: RECT, top: i32) {
        let w = self.panel_w(r.right);
        let Some(name) = self.panel_name() else { return };
        if w <= 0 {
            return;
        }
        let c = Canvas::new(dc);
        let k = self.col();
        let head = rect(r.right - w, top, w, self.s(super::ext::PANEL_HEAD));
        c.fill(&head, k.bar);
        c.fill(&rect(head.left, top, 1, r.bottom - top), k.hover);
        c.text(
            &name,
            &RECT { left: head.left + self.s(14), top: head.top, right: head.right - self.s(44), bottom: head.bottom },
            &self.fonts.semi,
            k.text,
            LEFT,
        );
        self.button(&c, rect(head.right - self.s(40), head.top + self.s(4), self.s(32), self.s(32)), "\u{E711}", Hit::PanelClose, true, Some(k.dim));
    }

    /// Trang Quyền riêng tư (aura://privacy): nói rõ dữ liệu nào ở lại máy,
    /// Aura liên lạc máy chủ nào và tắt ở đâu. Không hứa quá sự thật.
    pub(super) fn paint_privacy(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(860).min(area.right - s(40)).max(s(200));
        let x = (area.right - w) / 2;
        let mut y = area.top + s(20) - self.scroll;
        self.hero(&c, rect(x, y, w, s(104)), "Quyền riêng tư và dữ liệu",
            "Dữ liệu của bạn ở lại máy này. Aura không có quảng cáo, không đo lường người dùng.", "\u{E72E}");
        y += s(104) + s(14);
        const ROWS: [(&str, &str, &str); 9] = [
            ("\u{E72E}", "Không telemetry, không mã định danh",
             "Aura không có analytics, báo cáo sự cố hay mã định danh người dùng/thiết bị. Không có máy chủ nào của Aura nhận lịch sử duyệt web của bạn."),
            ("\u{E8B7}", "Dữ liệu ở lại máy này",
             "Dấu trang, lịch sử, mật khẩu (kho mã hóa, xem cần mã PIN), cookie và phiên đăng nhập nằm trong thư mục dữ liệu của hồ sơ trên máy này. Đăng nhập ngân hàng hay tài khoản cá nhân đi thẳng tới trang web đó như mọi trình duyệt."),
            ("\u{E895}", "Kiểm tra bản cập nhật",
             "Aura hỏi GitHub bản mới nhất (tối đa 6 giờ một lần) và chỉ cài khi bạn đồng ý, sau khi kiểm tra SHA-256. Tắt ở Cài đặt → Giới thiệu → Báo khi có bản mới."),
            ("\u{E72E}", "Bộ lọc quảng cáo",
             "Mỗi tuần Aura tải danh sách lọc mới từ máy chủ của các dự án bộ lọc. Tắt ở Cài đặt → Quyền riêng tư → Tự cập nhật bộ lọc quảng cáo; khi tắt, Aura dùng bản đóng gói sẵn và không gọi đi."),
            ("\u{E721}", "Gợi ý tìm kiếm trực tuyến",
             "Khi bạn gõ ở thanh địa chỉ, chữ đang gõ được gửi tới công cụ tìm kiếm để lấy gợi ý (không gửi trong cửa sổ riêng tư). Tắt ở Cài đặt → Chung → Gợi ý tìm kiếm trực tuyến."),
            ("\u{E8B7}", "Logo dấu trang",
             "Aura hỏi chính trang web của dấu trang để lấy logo, không qua dịch vụ trung gian. Tắt ở Cài đặt → Quyền riêng tư → Lấy logo dấu trang tự động."),
            ("\u{E895}", "Đồng bộ (chỉ khi bạn bật)",
             "Aura Sync mã hóa đầu cuối bằng mã đồng bộ do máy bạn tạo: máy chủ chỉ giữ bản mã, không đọc được nội dung. Mật khẩu chỉ đồng bộ khi bạn bật riêng. Đồng bộ qua Google Drive dùng tài khoản của chính bạn."),
            ("\u{E774}", "Trang web và tiện ích",
             "Trang web bạn mở và tiện ích bạn cài vẫn liên lạc mạng theo chính sách của chúng, như trên mọi trình duyệt. Aura Shields chặn quảng cáo/theo dõi và cookie bên thứ ba theo cài đặt của bạn."),
            ("\u{E8A7}", "Mã nguồn mở và chữ ký số",
             "Toàn bộ mã nguồn Aura công khai trên GitHub (MIT) để ai cũng kiểm chứng được các điều trên. Bộ cài hiện chưa ký số nên Windows SmartScreen có thể cảnh báo; hãy tải từ trang phát hành chính thức và đối chiếu SHA-256 đính kèm."),
        ];
        for (glyph, title, body) in ROWS {
            let bh = c.para_height(body, w - s(96), &self.fonts.ui);
            let h = (bh + s(58)).max(s(84));
            let r = rect(x, y, w, h);
            self.card(&c, &r, 0.0);
            self.chip(&c, r.left + s(16), r.top + s(34), s(38), glyph);
            c.text(title, &rect(r.left + s(68), r.top + s(12), w - s(96), s(26)), &self.fonts.bold, k.text, LEFT);
            c.para(body, &rect(r.left + s(68), r.top + s(40), w - s(96), bh), &self.fonts.ui, k.dim);
            y += h + s(10);
        }
        self.scroll_max = (y + self.scroll + s(14) - area.bottom).max(0);
    }

    pub(super) fn paint_apps(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(860).min(area.right - s(40)).max(s(200));
        let x = (area.right - w) / 2;
        let y0 = area.top + s(20) - self.scroll;
        let sub = format!("{} ứng dụng · mở như app máy tính, dùng chung dữ liệu hồ sơ Aura", self.apps.len());
        self.hero(&c, rect(x, y0, w, s(104)), "Ứng dụng web", &sub, "\u{E71D}");
        let rh = s(72);
        let y1 = y0 + s(120);
        self.scroll_max = (s(140) + self.apps.len().max(1) as i32 * rh + s(20) - (area.bottom - area.top)).max(0);
        if self.apps.is_empty() {
            self.empty(&c, rect(x, y1, w, s(170)), "\u{E71D}", "Chưa cài ứng dụng nào. Mở trang web rồi bấm biểu tượng cài ứng dụng trên thanh địa chỉ.");
            return;
        }
        let apps = self.apps.clone();
        for (i, app) in apps.iter().enumerate() {
            let y = y1 + i as i32 * rh;
            if y > area.bottom { break; }
            if y + rh < area.top { continue; }
            let r = rect(x, y, w, rh - s(8));
            let g = self.glow(Hit::AppRow(i));
            self.card(&c, &r, g);
            self.hits.push((r, Hit::AppRow(i)));
            let cy = (r.top + r.bottom) / 2;
            let png = self.dir.join("apps").join(format!("{}.png", super::pwa::safe_name(&app.name)));
            match Image::from_file(&png) {
                Some(img) => c.image_round(&img, &rect(x + s(16), cy - s(20), s(40), s(40)), s(10)),
                None => self.badge(&c, &app.url, &app.name, x + s(16), cy - s(20), s(40), self.icons.get(host_of(&app.url))),
            }
            let mut end = r.right - s(12);
            let bw = c.text_width("Gỡ cài đặt", &self.fonts.semi) + s(52);
            end -= bw;
            self.pill(&c, rect(end, cy - s(17), bw, s(34)), "\u{E74D}", "Gỡ cài đặt", Hit::AppAct(i, 1), false);
            let bw2 = c.text_width("Mở ứng dụng", &self.fonts.semi) + s(52);
            end -= bw2 + s(8);
            self.pill(&c, rect(end, cy - s(17), bw2, s(34)), "\u{E8A7}", "Mở ứng dụng", Hit::AppAct(i, 0), true);
            c.text(&app.name, &rect(x + s(70), r.top + s(8), end - x - s(82), s(24)), &self.fonts.bold, k.text, LEFT);
            c.text(&app.url, &rect(x + s(70), r.top + s(34), end - x - s(82), s(20)), &self.fonts.small, k.dim, LEFT);
        }
    }

    fn paint_app_chrome(&mut self, buf: &Surface, w: i32) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let h = self.chrome_h();
        let base = k.bar;
        c.fill(&rect(0, 0, w, h), base);
        let name = self.app_mode.clone().unwrap_or_else(|| "Ứng dụng web".into());
        let (turl, ticon, tloading, can_back, can_fwd) = {
            let t = &self.tabs[self.active];
            (t.url.clone(), t.icon.clone(), t.loading, t.back, t.fwd)
        };
        self.button(&c, rect(s(8), s(6), s(32), s(32)), "\u{E72B}", Hit::Back, can_back, None);
        self.button(&c, rect(s(42), s(6), s(32), s(32)), "\u{E72A}", Hit::Forward, can_fwd, None);
        self.button(&c, rect(s(76), s(6), s(32), s(32)), if tloading { "\u{E711}" } else { "\u{E72C}" }, Hit::Reload, true, None);
        self.badge(&c, &turl, &name, s(118), s(10), s(24), ticon.as_ref());
        c.text(&name, &rect(s(150), s(4), s(320), s(22)), &self.fonts.bold, k.text, LEFT);
        c.text(host_of(&turl), &rect(s(150), s(24), s(320), s(18)), &self.fonts.small, k.dim, LEFT);
        let starred = self.marks.iter().any(|m| m.url == turl && !store::is_placeholder(m));
        self.button(&c, rect(w - s(46) * 3 - s(76), s(6), s(32), s(32)), if starred { "\u{E735}" } else { "\u{E734}" }, Hit::Star, true, Some(if starred { self.ac() } else { k.dim }));
        self.button(&c, rect(w - s(46) * 3 - s(40), s(6), s(32), s(32)), "\u{E712}", Hit::Menu, true, None);
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for (i, (g, hit)) in [("\u{E8BB}", Hit::Close), (if zoomed { "\u{E923}" } else { "\u{E922}" }, Hit::Max), ("\u{E921}", Hit::Min)].into_iter().enumerate() {
            let r = rect(w - s(46) * (i as i32 + 1), 0, s(46), s(36));
            let v = self.glow(hit);
            if v > 0.0 {
                c.fill(&r, lerp(base, if hit == Hit::Close { 0xb3543f } else { k.hover }, v));
            }
            c.text(g, &r, &self.fonts.tiny, k.text, CENTER);
            self.hits.push((r, hit));
        }
        c.fill(&rect(0, h - 1, w, 1), k.hover);
    }

    fn paint_chrome(&mut self, buf: &Surface, w: i32) {
        if self.app_mode.is_some() {
            self.paint_app_chrome(buf, w);
            return;
        }
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let h = self.chrome_h();
        let ac = self.ac();
        let base = if self.private { lerp(k.bar, 0x241c12, 0.55) } else { k.bar };
        c.fill(&rect(0, 0, w, h), base);
        // Hàng công cụ + dấu trang sáng hơn hàng tab (kiểu Brave): tab đang mở
        // cùng màu này và chạm đáy hàng tab nên nối liền, không trôi thành viên thuốc.
        let tool = if self.private { lerp(k.hover, 0x241c12, 0.45) } else { lerp(k.bar, k.field, 0.55) };
        let tool_y = s(34) - self.lift();
        c.fill(&rect(0, tool_y, w, (h - tool_y).max(0)), tool);

        // thẻ thông báo phiên bản mới
        if let Some(v) = self.news.as_ref().map(|n| n.version.clone()) {
            let r = rect(s(10), h - s(NOTICE) + s(4), w - s(20), s(NOTICE - 12));
            c.round(&r, s(14), op(lerp(k.field, ac, 0.18)));
            c.round(&inset(&r, s(1)), s(13), op(k.field));
            c.logo(r.left + s(16), r.top + s(11), s(32));
            let close = rect(r.right - s(42), r.top + s(11), s(32), s(32));
            self.button(&c, close, "\u{E8BB}", Hit::NoNews, true, Some(k.dim));
            let label = if self.fetching { "Downloading…" } else { "Update" };
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(62);
            let b = rect(close.left - s(8) - bw, r.top + s(9), bw, s(36));
            self.pill(&c, b, "\u{E896}", label, Hit::Upgrade, !self.fetching);
            let l = r.left + s(62);
            c.text(&trf("Aura {} is available", &[&v]), &RECT { left: l, top: r.top + s(8), right: b.left - s(10), bottom: r.top + s(29) }, &self.fonts.bold, k.text, LEFT);
            let sub = tr("Aura reopens after updating, and your tabs stay");
            c.text(sub, &RECT { left: l, top: r.top + s(28), right: b.left - s(10), bottom: r.top + s(47) }, &self.fonts.small, k.dim, LEFT);
        }

        // nút cửa sổ
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for (i, (g, hit)) in [("\u{E8BB}", Hit::Close), (if zoomed || self.full() { "\u{E923}" } else { "\u{E922}" }, Hit::Max), ("\u{E921}", Hit::Min)].into_iter().enumerate() {
            let r = rect(w - s(46) * (i as i32 + 1), 0, s(46), s(34));
            let v = self.glow(hit);
            if v > 0.0 {
                c.fill(&r, lerp(base, if hit == Hit::Close { 0xb3543f } else { k.hover }, v));
            }
            c.text(g, &r, &self.fonts.tiny, k.text, CENTER);
            self.hits.push((r, hit));
        }

        if !self.set.side_tabs {
            let avail = w - s(10 + 44 + 138 + 24);
            let pin_w = s(44);
            enum Slot { Head(u8), Tab(usize) }
            let mut slots: Vec<Slot> = Vec::new();
            let (mut headw, mut vis, mut prev) = (0, 0, 0u8);
            for i in 0..self.tabs.len() {
                let g = self.tabs[i].group;
                if g != 0 && g != prev {
                    headw += self.head_w(&c, g);
                    slots.push(Slot::Head(g));
                }
                prev = g;
                if g != 0 && self.groups.get(g as usize - 1).is_some_and(|gr| gr.collapsed) {
                    continue;
                }
                if !self.tabs[i].pinned {
                    vis += 1;
                }
                slots.push(Slot::Tab(i));
            }
            let pins = slots.iter().filter(|sl| matches!(sl, Slot::Tab(i) if self.tabs[*i].pinned)).count() as i32;
            self.tab_w = ((avail - pins * pin_w - headw) / vis.max(1)).clamp(1, s(224));
            let mut x = s(10);
            for sl in &slots {
                match *sl {
                    Slot::Head(g) => {
                        let hw = self.head_w(&c, g);
                        self.paint_group_head(&c, g, rect(x, s(4), hw - s(4), s(27)), 0);
                        x += hw;
                    }
                    Slot::Tab(i) => {
                        let tw = if self.tabs[i].pinned { pin_w } else { self.tab_w };
                        self.paint_tab(&c, i, rect(x, s(3), (tw - s(4)).max(1), s(31)), tw, 0);
                        x += tw;
                    }
                }
            }
            self.button(&c, rect(x + s(3), s(4), s(27), s(27)), "\u{E710}", Hit::NewTab, true, None);
        }

        let t = &self.tabs[self.active];
        let (page, loading, burn) = (t.page, t.loading, t.burn.is_some());
        let back = page != Page::Home;
        let fwd = if page == Page::Web { t.fwd } else { !t.url.is_empty() };
        let url = t.url.clone();
        // Với tab dọc, thanh công cụ chiếm hàng trên cùng, ở bên trái nút cửa sổ.
        let (full_w, w, y) = (w, self.bar_w(w), s(38) - self.lift());
        self.button(&c, rect(s(8), y, s(32), s(32)), "\u{E72B}", Hit::Back, back, None);
        self.button(&c, rect(s(42), y, s(32), s(32)), "\u{E72A}", Hit::Forward, fwd, None);
        let g = if loading && page == Page::Web { "\u{E711}" } else { "\u{E72C}" };
        self.button(&c, rect(s(76), y, s(32), s(32)), g, Hit::Reload, true, None);
        self.button(&c, rect(s(110), y, s(32), s(32)), "\u{E80F}", Hit::Home, true, None);

        let o = self.omni_rect(full_w);
        let focused = unsafe { GetFocus() } == self.edit;
        if focused {
            c.round(&inset(&o, -s(4)), self.corner(s(16)), 0x2e << 24 | ac & 0xffffff);
            c.round(&inset(&o, -s(1)), self.corner(s(13)), op(ac));
        } else {
            let g = self.glow(Hit::Omni);
            c.round(&inset(&o, -1), self.corner(s(13)), op(lerp(k.hover, ac, g * 0.6)));
        }
        c.round(&o, self.corner(s(12)), op(k.field));
        self.hits.push((o, Hit::Omni));
        let (g, fg) = match page {
            Page::Web if burn => ("\u{E916}", 0xc19a55),
            Page::Web if url.starts_with("https://") => ("\u{E72E}", ac),
            Page::Web => ("\u{E7BA}", 0xb07f2e),
            _ => ("\u{E721}", k.dim),
        };
        // Biểu tượng khóa/trang: bấm mở popup thông tin trang kiểu Brave.
        if page == Page::Web {
            let lr = rect(o.left + s(3), o.top + s(2), s(26), s(26));
            let lg = self.glow(Hit::SiteInfo);
            if lg > 0.0 {
                c.round(&lr, s(13), ((lg * 255.0) as u32) << 24 | k.hover);
            }
            c.text(g, &lr, &self.fonts.icon, fg, CENTER);
            self.hits.push((lr, Hit::SiteInfo));
        } else {
            c.text(g, &rect(o.left + s(5), o.top, s(22), s(30)), &self.fonts.icon, fg, CENTER);
        }
        if page == Page::Web {
            // Nút Shields + huy hiệu số quảng cáo/theo dõi đã chặn ở trang này.
            let n = engine::blocked_for(self.tabs[self.active].id);
            let host = store::host_of(&url).to_ascii_lowercase();
            let eff = engine::effective_shield(&host);
            let label = if n > 0 { n.to_string() } else { String::new() };
            let pw = s(30) + if label.is_empty() { 0 } else { c.text_width(&label, &self.fonts.small) + s(4) };
            let right = o.right - s(if self.private { 64 } else { 94 }) - if self.install_shown() { s(30) } else { 0 };
            let pill = rect(right - pw, o.top + s(3), pw, s(24));
            let g = self.glow(Hit::ShieldPanel);
            let on = eff.0 && eff.1;
            if on {
                c.round(&pill, s(13), op(lerp(k.field, ac, 0.28 + g * 0.15)));
            } else {
                c.round(&pill, s(13), op(lerp(k.hover, k.dim, 0.35 + g * 0.3)));
            }
            c.text("\u{EA18}", &rect(pill.left + s(2), pill.top, s(26), s(24)), &self.fonts.icon,
                   if on { ac } else { k.dim }, CENTER);
            if !label.is_empty() {
                c.text(&label, &rect(pill.left + s(26), pill.top, pw - s(28), s(24)), &self.fonts.semi,
                       if on { k.text } else { k.text }, LEFT);
            }
            self.hits.push((pill, Hit::ShieldPanel));
            let x = o.right - s(if self.private { 34 } else { 64 }) - if self.install_shown() { s(30) } else { 0 };
            let on = self.tabs[self.active].translated || self.tabs[self.active].translating;
            self.button(&c, rect(x, o.top + s(2), s(26), s(26)), "\u{F2B7}", Hit::Translate, true, Some(if on { ac } else { k.dim }));
            // Chìa khóa mật khẩu: chỉ hiện khi có đăng nhập đã lưu khớp trang này.
            if self.pw_key_shown() {
                self.button(&c, rect(o.right - s(94) - if self.install_shown() { s(30) } else { 0 }, o.top + s(2), s(26), s(26)), "\u{E8D7}", Hit::PwKey, true, Some(ac));
            }
            // Nút cài ứng dụng (PWA): đậm màu nhấn khi trang có manifest.
            if self.install_shown() {
                let has_manifest = self.pwa.contains_key(&self.tabs[self.active].id);
                self.button(&c, rect(o.right - s(64), o.top + s(2), s(26), s(26)), "\u{E896}", Hit::InstallApp, true, Some(if has_manifest { ac } else { k.dim }));
            }
        }
        if page == Page::Web && !self.private {
            let marked = self.marks.iter().any(|m| m.url == url);
            let (g, col) = if marked { ("\u{E735}", ac) } else { ("\u{E734}", k.dim) };
            self.button(&c, rect(o.right - s(34), o.top + s(2), s(26), s(26)), g, Hit::Star, true, Some(col));
        }

        let offer = std::mem::take(&mut self.offer_w);
        if let Some(label) = self.ext_offer() {
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(28);
            // Trong cửa sổ hẹp, địa chỉ quan trọng hơn nút của nó.
            if o.right - o.left > bw + s(170) {
                let key_w = if self.pw_key_shown() { s(30) } else { 0 } + if self.install_shown() { s(30) } else { 0 };
                let r = rect(o.right - s(68) - key_w - bw, o.top + s(3), bw, s(24));
                let hit = Hit::Ext(0, super::ext::INSTALL);
                let main = label != "Installed";
                if main {
                    c.round(&inset(&r, -(s(2) as f32 * self.glow(hit)) as i32), s(14), op(ac));
                } else {
                    c.round(&r, s(13), op(k.hover));
                }
                c.text(tr(label), &r, &self.fonts.semi, if main { self.on_ac() } else { k.text }, CENTER);
                self.hits.push((r, hit));
                self.offer_w = bw + s(8);
            }
        }
        if offer != self.offer_w {
            post(Ev::Anim); // ô địa chỉ cũng điều chỉnh chiều rộng theo
        }

        // Đồng hồ bộ nhớ: viên thuốc đầy theo mức RAM đang dùng
        let pw = self.dl_pill_w(w);
        if self.ext_w() > 0 {
            let px = w - s(188) - pw - s(38);
            let bar = self.ext_bar();
            let n = bar.len() as i32;
            for (idx, (i, on)) in bar.into_iter().enumerate() {
                let bx = px - (n - idx as i32) * s(34);
                self.paint_ext_pin(&c, rect(bx, y, s(32), s(32)), i, on);
            }
            self.button(&c, rect(px, y, s(32), s(32)), "\u{EA86}", Hit::Ext(0, super::ext::PUZZLE), true, None);
        }
        if pw > 0 {
            self.paint_dl_pill(&c, rect(w - s(188) - pw, y + s(1), pw - s(8), s(30)));
        }
        let m = rect(w - s(188), y + s(1), s(98), s(30));
        let g = self.glow(Hit::Meter);
        c.round(&m, s(16), op(lerp(k.hover, ac, g * 0.6)));
        c.round(&inset(&m, 1), s(15), op(lerp(k.field, k.hover, g)));
        let heat = self.heat();
        let hot = lerp(0x7f9162, 0xc19a55, heat * 2.0);
        let hot = if heat > 0.5 { lerp(0xc19a55, 0xb3543f, heat * 2.0 - 1.0) } else { hot };
        let d = rect(m.left + s(7), m.top + s(5), s(20), s(20));
        c.arc(&d, s(2), op(k.hover), 0.0, 360.0);
        c.arc(&d, s(2), op(hot), -90.0, (360.0 * heat).max(8.0));
        c.text("\u{E950}", &d, &self.fonts.tiny, hot, CENTER);
        let label = match &self.doused {
            Some((_, Some(mb), _)) if *mb > 0 => format!("−{mb} MB"),
            Some((_, Some(_), _)) => tr("Already lean").into(),
            Some(_) => tr("Sleeping…").into(),
            None => format!("{} MB", self.mem_total()),
        };
        c.text(&label, &rect(m.left + s(32), m.top, s(64), s(30)), &self.fonts.small, k.text, LEFT);
        self.hits.push((m, Hit::Meter));
        // Ảnh hồ sơ + chấm xanh khi proxy của hồ sơ đang bật; bấm mở menu hồ sơ.
        let av = rect(w - s(82), y + s(1), s(30), s(30));
        let ahit = Hit::Set(BUTTON, 12);
        let ag = self.glow(ahit);
        if ag > 0.0 {
            c.round(&inset(&av, -s(2)), s(17), ((ag * 160.0) as u32) << 24 | ac & 0xffffff);
        }
        self.avatar(&c, &av);
        if !self.set.proxy_url().is_empty() {
            let dot = rect(av.right - s(9), av.bottom - s(9), s(9), s(9));
            c.round(&inset(&dot, -s(2)), s(6), op(k.bar));
            c.round(&dot, s(4), 0xff7f_9162);
        }
        self.hits.push((av, ahit));
        self.button(&c, rect(w - s(42), y, s(34), s(32)), "\u{E712}", Hit::Menu, true, None);

        let w = full_w;
        if self.bar_on() {
            let mut x = s(12);
            let all = entries(&self.marks, "");
            let mut left: i32 = all.iter().map(|e| self.mark_w(&c, e)).sum();
            for (n, e) in all.into_iter().enumerate() {
                let (name, hit) = match e {
                    Entry::Folder(i, _) => (&self.marks[i].folder, Hit::Folder(i)),
                    Entry::Mark(i) => (&self.marks[i].title, Hit::Mark(i)),
                    Entry::Up => continue,
                };
                let bw = self.mark_w(&c, &e) - s(4);
                // Để dành chỗ cho mũi tên nếu phần còn lại không vừa.
                if x + bw > w - s(8) || x + left - s(4) > w - s(8) && x + bw > w - s(46) {
                    let r = rect(w - s(42), s(77) - self.lift(), s(32), s(26));
                    self.button(&c, r, "\u{E76C}", Hit::MoreMarks(n), true, None);
                    break;
                }
                left -= bw + s(4);
                let r = rect(x, s(77) - self.lift(), bw, s(26));
                let g = self.glow(hit);
                if g > 0.0 {
                    c.round(&r, s(9), ((g * 255.0) as u32) << 24 | k.hover);
                }
                self.mark_badge(&c, e, x + s(8), r.top + s(5), s(16));
                c.text(name, &rect(x + s(30), r.top, bw - s(36), s(26)), &self.fonts.small, lerp(k.dim, k.text, 0.5 + g * 0.5), LEFT);
                self.hits.push((r, hit));
                x += bw + s(6);
            }
        }
        if loading && page == Page::Web {
            // đường tải đang chạy
            let seg = w / 3;
            let x = ((self.spin / 360.0) * (w + seg) as f32) as i32 - seg;
            c.fill(&rect(0, h - s(3), w, s(3)), k.hover);
            c.round(&rect(x, h - s(3), seg, s(3)), s(1), op(ac));
        } else if page != Page::Home {
            c.fill(&rect(0, h - 1, w, 1), k.field);
        }
    }

    fn group_label(&self, g: u8) -> String {
        match self.groups.get(g as usize - 1) {
            Some(info) if info.collapsed => {
                let n = self.tabs.iter().filter(|t| t.group == g).count();
                format!("{} {}", info.name, n)
            }
            Some(info) => info.name.clone(),
            None => String::new(),
        }
    }

    fn head_w(&self, c: &Canvas, g: u8) -> i32 {
        self.s(34) + c.text_width(&self.group_label(g), &self.fonts.ui)
    }

    /// Đầu nhóm trên thanh tab: chấm màu + tên, nhấp để gấp/mở.
    fn paint_group_head(&mut self, c: &Canvas, g: u8, r: RECT, dy: i32) {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let k = self.col();
        let Some(col) = self.groups.get(g as usize - 1).map(|g| Self::GROUP_COLS[(g.color as usize - 1) % 6]) else { return };
        let label = self.group_label(g);
        c.round(&r, s(9), 0x3300_0000 | (col & 0xff_ffff));
        c.round(&rect(r.left + s(9), r.top + (r.bottom - r.top - s(9)) / 2, s(9), s(9)), s(4), 0xff00_0000 | col);
        c.text(&label, &RECT { left: r.left + s(24), top: r.top, right: r.right - s(6), bottom: r.bottom }, &self.fonts.ui, k.text, LEFT);
        self.hits.push((RECT { top: r.top + dy, bottom: r.bottom + dy, ..r }, Hit::Group(g)));
    }

    /// Màu dải cho nhóm tab 1..=6.
    const GROUP_COLS: [u32; 6] = [0x00b3_543f, 0x00b9_6f52, 0x00bf_8f3d, 0x007f_9162, 0x0059_7d9e, 0x008a_84a8];

    /// Một tab trong `r`. `tw` = chiều rộng được cấp; `dy` = khoảng cách canvas từ đỉnh cửa sổ (không cho thanh tab trên).
    fn paint_tab(&mut self, c: &Canvas, i: usize, r: RECT, tw: i32, dy: i32) {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let ac = self.ac();
        let down = |r: RECT| RECT { top: r.top + dy, bottom: r.bottom + dy, ..r };
        let t = &self.tabs[i];
        let (id, on) = (t.id, i == self.active);
        let v = self.glow(Hit::Tab(id)).max(self.glow(Hit::TabClose(id))).max(self.glow(Hit::TabAudio(id)));
        if on && dy == 0 {
            // Tab đang mở nối liền hàng công cụ: cùng màu, bo góc trên, đáy
            // vuông chạm đáy hàng tab; hai vai cong nhỏ kiểu Brave.
            let tool = lerp(k.bar, k.field, 0.55);
            c.round(&rect(r.left, r.top, r.right - r.left, r.bottom - r.top + s(8)), s(9), op(tool));
            c.fill(&rect(r.left, r.bottom - s(8), r.right - r.left, s(8)), tool);
            c.fill(&rect(r.left - s(6), r.bottom - s(6), s(6), s(6)), tool);
            c.fill(&rect(r.right, r.bottom - s(6), s(6), s(6)), tool);
        } else if on {
            c.round(&r, s(9), op(lerp(k.bar, k.field, 0.55)));
        } else if v > 0.0 {
            c.round(&rect(r.left, r.top + s(2), r.right - r.left, r.bottom - r.top - s(5)), s(8), ((v * 200.0) as u32) << 24 | k.field);
        } else if dy == 0 && i + 1 < self.tabs.len() && i + 1 != self.active {
            c.fill(&rect(r.right + s(1), r.top + s(9), 1, s(13)), k.hover);
        }
        if let Some(end) = t.burn {
            // Thanh đếm ngược Tab Tạm: ngắn dần tới lúc tab tự đóng
            let total = (self.set.burn_min * 60).max(1) as f32;
            let left = (end.saturating_duration_since(Instant::now()).as_secs_f32() / total).clamp(0.0, 1.0);
            let full = r.right - r.left - s(20);
            let len = ((full as f32 * left) as i32).max(s(4));
            c.round(&rect(r.left + s(10), r.bottom - s(3), full, s(2)), s(1), op(k.field));
            c.round(&rect(r.left + s(10), r.bottom - s(3), len, s(2)), s(1), op(ac));
            c.round(&rect(r.left + s(8) + len, r.bottom - s(5), s(6), s(6)), s(3), op(ac));
        }
        if t.group != 0 {
            if let Some(col) = self.groups.get(t.group as usize - 1).map(|g| g.color) {
                let gc = 0xff00_0000 | Self::GROUP_COLS[(col as usize - 1) % 6];
                c.round(&rect(r.left + s(7), r.top + s(2), (r.right - r.left - s(14)).max(s(4)), s(3)), s(2), gc);
            }
        }
        self.hits.push((down(r), Hit::Tab(id)));
        let mut x = r.left + s(11);
        let mut right = r.right - s(6);
        if tw >= s(40) {
            let iy = r.top + (r.bottom - r.top - s(16)) / 2;
            let ir = rect(x, iy, s(16), s(16));
            if t.loading {
                c.arc(&ir, s(2), op(ac), self.spin, 260.0);
            } else if t.burn.is_some() && t.page != Page::Web {
                c.text("\u{E916}", &ir, &self.fonts.icon, 0xc19a55, CENTER);
            } else if t.page == Page::Web {
                self.badge(c, &t.url, t.label(), x, iy, s(16), t.icon.as_ref());
            } else {
                let g = match t.page {
                    Page::History => "\u{E81C}",
                    Page::Bookmarks => "\u{E734}",
                    Page::Settings => "\u{E713}",
                    Page::Memory => "\u{E950}",
                    Page::Downloads => "\u{E896}",
                    Page::Apps => "\u{E71D}",
                    Page::Extensions => "\u{EA86}",
                    Page::Passwords => "\u{E72E}",
                    Page::Reading => "\u{E736}",
                    _ => "",
                };
                if g.is_empty() {
                    c.logo(x - s(1), iy - s(1), s(18));
                } else {
                    c.text(g, &ir, &self.fonts.icon, ac, CENTER);
                }
            }
            x += s(25);
        }
        let close = tw >= s(90) || (on && tw >= s(64));
        let sleeping = t.page == Page::Web && t.view.as_ref().is_none_or(|v| v.suspended) && !t.creating;
        let audio = (t.audio || t.muted).then_some(t.muted);
        if close {
            let cr = rect(right - s(21), r.top + (r.bottom - r.top - s(21)) / 2, s(21), s(21));
            if on || v > 0.0 {
                let g = self.glow(Hit::TabClose(id));
                if g > 0.0 {
                    c.round(&cr, s(7), ((g * 255.0) as u32) << 24 | 0xb3543f);
                }
                c.text("\u{E8BB}", &cr, &self.fonts.tiny, lerp(k.dim, 0xffffff, g), CENTER);
            }
            self.hits.push((down(cr), Hit::TabClose(id)));
            right -= s(25);
        }
        if let (Some(m), true) = (audio, tw >= s(110)) {
            let ar = rect(right - s(20), r.top + (r.bottom - r.top - s(21)) / 2, s(20), s(21));
            c.text(if m { "\u{E74F}" } else { "\u{E767}" }, &ar, &self.fonts.icon, ac, CENTER);
            self.hits.push((down(ar), Hit::TabAudio(id)));
            right -= s(24);
        }
        if right > x + s(12) {
            let fg = if on { k.text } else if sleeping { lerp(k.bar, k.dim, 0.6) } else { lerp(k.dim, k.text, v) };
            c.text(t.label(), &RECT { left: x, top: r.top, right, bottom: r.bottom }, &self.fonts.ui, fg, LEFT);
        }
    }

    /// Thanh tab bên, vẽ trên canvas riêng của nó bắt đầu tại `dy`.
    fn paint_side(&mut self, buf: &Surface, dy: i32) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let base = if self.private { lerp(k.bar, 0x241c12, 0.55) } else { k.bar };
        c.fill(&rect(0, 0, buf.w, buf.h), base);
        let (w, step, top) = (buf.w - s(16), s(37), s(46));
        enum Slot { Head(u8), Tab(usize) }
        let mut slots: Vec<Slot> = Vec::new();
        let mut prev = 0u8;
        for i in 0..self.tabs.len() {
            let g = self.tabs[i].group;
            if g != 0 && g != prev {
                slots.push(Slot::Head(g));
            }
            prev = g;
            if g != 0 && self.groups.get(g as usize - 1).is_some_and(|gr| gr.collapsed) {
                continue;
            }
            slots.push(Slot::Tab(i));
        }
        let n = slots.len() as i32;
        let act = slots.iter().position(|sl| matches!(sl, Slot::Tab(i) if *i == self.active)).unwrap_or(0) as i32;
        let view = (buf.h - top - s(6)).max(step);
        let id = self.tabs[self.active].id;
        if id != self.side_seen {
            self.side_seen = id;
            let y = act * step;
            self.side_scroll = self.side_scroll.min(y).max(y + step - view);
        }
        self.side_scroll = self.side_scroll.clamp(0, (n * step - view).max(0));
        for (si, sl) in slots.iter().enumerate() {
            let y = top + si as i32 * step - self.side_scroll;
            if y + step > top && y < buf.h {
                match *sl {
                    Slot::Head(g) => self.paint_group_head(&c, g, rect(s(8), y, w, s(33)), dy),
                    Slot::Tab(i) => self.paint_tab(&c, i, rect(s(8), y, w, s(33)), w + s(4), dy),
                }
            }
        }
        // Đầu được vẽ cuối cùng để tab đã cuộn không xuyên qua nó.
        c.fill(&rect(0, 0, buf.w, top), base);
        let r = rect(s(8), s(6), w, s(33));
        let real = RECT { top: r.top + dy, bottom: r.bottom + dy, ..r };
        self.hits.iter_mut().filter(|(_, h)| matches!(h, Hit::Tab(_) | Hit::TabClose(_) | Hit::TabAudio(_) | Hit::Group(_))).for_each(|(r, _)| r.top = r.top.max(dy + top));
        let g = self.glow(Hit::NewTab);
        c.round(&r, s(11), op(lerp(lerp(k.field, base, 0.35), k.hover, g)));
        let wide = w > s(100);
        c.text("\u{E710}", &rect(r.left + if wide { s(9) } else { (w - s(20)) / 2 }, r.top, s(20), s(33)), &self.fonts.icon, self.ac(), CENTER);
        if wide {
            c.text(tr("New tab"), &RECT { left: r.left + s(36), right: r.right - s(8), ..r }, &self.fonts.semi, k.text, LEFT);
        }
        self.hits.push((real, Hit::NewTab));
        c.fill(&rect(buf.w - 1, 0, 1, buf.h), k.field);
    }

    // ---- home ----

    /// Khóa hình nền; Aura sống đổi theo bộ nhớ và buổi trong ngày.
    fn wall_key(&self) -> String {
        let base = if self.set.wallpaper == "theme:0" && self.set.live_wall {
            let hour = unsafe { GetLocalTime() }.wHour;
            format!("theme:0|{}|{}", self.lava, scene::phase(hour))
        } else {
            self.set.wallpaper.clone()
        };
        format!("{base}#d{}b{}a{}c{}", self.set.wall_dim, self.set.wall_blur, self.set.accent, self.set.custom_accent)
    }

    /// Chuẩn bị bitmap hình nền. Chủ đề mặc định được vẽ ở thread khác để giao diện không bị khựng.
    pub(super) fn prepare_wall(&mut self, dc: HDC, w: i32, h: i32) {
        let key = self.wall_key();
        if self.wall.as_ref().is_some_and(|(k, s)| *k == key && s.w == w && s.h == h) {
            return;
        }
        let dim_alpha = [0x2e_u32, 0x59, 0x85, 0xb3][self.set.wall_dim.min(3) as usize];
        let finish = |sf: Surface| -> Surface {
            // Mờ nền: thu nhỏ rồi phóng lại (HALFTONE) theo mức 0..3.
            let blur = self.set.wall_blur.min(3);
            let sf = if blur == 0 {
                sf
            } else {
                let f = [1, 6, 14, 28][blur as usize];
                let small = Surface::new(dc, (w / f).max(1), (h / f).max(1));
                sf.stretch_to(small.dc, 0, 0, small.w, small.h);
                let back = Surface::new(dc, w, h);
                small.stretch_to(back.dc, 0, 0, w, h);
                back
            };
            let c = Canvas::new(sf.dc);
            c.round(&rect(-9, -9, w + 18, h + 18), 1, dim_alpha << 24);
            sf
        };
        if self.set.wallpaper == "grad" {
            // Nền chuyển sắc theo màu chủ đạo Aura Pearl.
            let sf = Surface::new(dc, w, h);
            let c = Canvas::hq(sf.dc);
            let (a, b) = self.grad();
            c.round2(&rect(-4, -4, w + 8, h + 8), 1, op(lerp(a & 0xffffff, 0x171512, 0.55)), op(lerp(b & 0xffffff, 0x171512, 0.25)));
            drop(c);
            self.wall = Some((key, finish(sf)));
        } else if let Some(i) = self.set.wallpaper.strip_prefix("file:").and_then(|n| Image::from_file(&self.dir.join(n))) {
            let sf = Surface::new(dc, w, h);
            let c = Canvas::hq(sf.dc);
            c.cover(&i, w, h);
            drop(c);
            self.wall = Some((key, finish(sf)));
        } else if self.painting.is_none() {
            let mut p = self.set.wallpaper.strip_prefix("theme:").unwrap_or("0").split('|').map(|n| n.parse::<usize>().unwrap_or(0));
            let (n, heat, phase) = (p.next().unwrap_or(0), p.next().unwrap_or(2), p.next().unwrap_or(3));
            if self.wall.is_none() {
                let (sw, sh) = ((w / 8).max(1), (h / 8).max(1));
                let px = scene::render(n, heat as f32 / 4.0, phase, sw as usize, sh as usize);
                self.wall = Some(("kecil".into(), Surface::from_pixels(dc, &px, sw, sh)));
            }
            let (tx, rx) = std::sync::mpsc::channel();
            self.painting = Some(rx);
            let hwnd = self.hwnd.0 as isize;
            std::thread::spawn(move || {
                let px = scene::render(n, heat as f32 / 4.0, phase, w as usize, h as usize);
                let _ = tx.send((key, w, h, px));
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_SCENE, WPARAM(0), LPARAM(0)) };
            });
        }
    }

    fn paint_home(&mut self, buf: &Surface) {
        let (w, h) = (self.content.right.max(1), (self.content.bottom - self.content.top).max(1));
        let top = self.content.top;
        self.prepare_wall(buf.dc, w, h);
        let c = Canvas::new(buf.dc);
        match &self.wall {
            Some((_, sf)) if sf.w == w && sf.h == h => sf.copy_to(buf.dc, 0, top),
            Some((_, sf)) => sf.stretch_to(buf.dc, 0, top, w, h),
            None => c.fill(&self.content, 0x171512),
        }
        // Nền chủ đề vẽ ở thread khác: làm tối thêm tại đây theo cài đặt.
        if self.set.wallpaper.starts_with("theme:") && self.set.wall_dim > 0 {
            let a = [0_u32, 0x33, 0x59, 0x85][self.set.wall_dim.min(3) as usize];
            c.shade(&rect(0, top, w, h), a << 24);
        }
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        // Chữ trắng có bóng nhẹ, đọc được trên mọi hình nền.
        let shadow = |t: &str, r: RECT, f: &Font, align: DRAW_TEXT_FORMAT| {
            let d = s(1);
            c.text(t, &RECT { top: r.top + d, bottom: r.bottom + d, ..r }, f, 0x1a1409, align);
            c.text(t, &r, f, 0xffffff, align);
        };
        let t = unsafe { GetLocalTime() };
        let layout = self.set.home_layout.min(2);
        let wide = w >= s(1020) && layout == 0;
        let col_w = s(680).min(w - s(48));
        let lx = if wide { s(72) } else { (w - col_w) / 2 };
        let mut y = top + if wide { s(64) } else { s(36) };
        let burn = self.tabs[self.active].burn;

        if self.set.widget_clock || burn.is_some() {
            if self.set.widget_clock || burn.is_some() {
                shadow(&format!("{:02}:{:02}", t.wHour, t.wMinute), rect(lx, y, col_w, s(104)), &self.fonts.clock, LEFT);
                y += s(104);
            }
            let line = match burn {
                Some(end) => {
                    let left = end.saturating_duration_since(Instant::now()).as_secs();
                    trf("Temporary tab  ·  closes in {} min  ·  no history", &[&left.div_ceil(60)])
                }
                None => {
                    let hello = match t.wHour {
                        4..=10 => tr("Good morning"),
                        11..=14 => tr("Good midday"),
                        15..=17 => tr("Good afternoon"),
                        _ => tr("Good evening"),
                    };
                    match self.first_name() {
                        Some(n) => format!("{hello}, {n}"),
                        None => hello.to_string(),
                    }
                }
            };
            if self.set.widget_greeting || burn.is_some() {
                shadow(&line, rect(lx, y, col_w, s(52)), &self.fonts.hello, LEFT);
                y += s(52);
            }
            shadow(&date(&t, false), rect(lx, y, col_w, s(24)), &self.fonts.bold, LEFT);
            y += s(40);
        } else if self.set.widget_greeting {
            let hello = match t.wHour {
                4..=10 => tr("Good morning"),
                11..=14 => tr("Good midday"),
                15..=17 => tr("Good afternoon"),
                _ => tr("Good evening"),
            };
            let line = match self.first_name() {
                Some(n) => format!("{hello}, {n}"),
                None => hello.to_string(),
            };
            shadow(&line, rect(lx, y, col_w, s(52)), &self.fonts.hello, LEFT);
            y += s(66);
        }

        // Pill tìm kiếm kính mờ, viền gradient khi rê chuột.
        let bw = col_w.min(s(640));
        if self.set.widget_search {
        let b = rect(lx, y, bw, s(56));
        let v = self.glow(Hit::Omni);
        let al = |lo: f32, hi: f32| ((lo + (hi - lo) * v) as u32) << 24;
        c.round(&inset(&b, -s(6)), s(34), al(0.0, 56.0) | self.ac() & 0xffffff);
        c.round(&rect(b.left - s(3), b.top + s(3), bw + s(6), s(59)), s(30), 0x40000000);
        c.round(&inset(&b, -s(1)), s(29), 0x59f3efe6);
        c.round(&b, s(28), 0xe61d1a15);
        c.logo(b.left + s(15), b.top + s(13), s(30));
        c.text(tr("Search the web or type an address"), &rect(b.left + s(58), b.top, bw - s(120), s(56)), &self.fonts.bold, lerp(0xd8d0bf, 0xffffff, v), LEFT);
        let go = rect(b.right - s(48), b.top + s(8), s(40), s(40));
        c.round(&go, s(20), op(self.ac()));
        c.text("\u{E721}", &go, &self.fonts.icon, self.on_ac(), CENTER);
        self.hits.push((b, Hit::Omni));
        y = b.bottom + s(34);
        }

        // Lối tắt: bookmark trước, thiếu thì bù trang hay vào nhất, cuối là mặc định.
        if self.set.widget_shortcuts && layout != 2 {
            let mut tiles: Vec<(String, String, Option<Entry>)> = Vec::new();
            for e in entries(&self.marks, "") {
                let (name, url) = match e {
                    Entry::Folder(i, _) => (self.marks[i].folder.clone(), String::new()),
                    Entry::Mark(i) => (self.marks[i].title.clone(), self.marks[i].url.clone()),
                    Entry::Up => continue,
                };
                tiles.push((name, url, Some(e)));
                if tiles.len() >= 8 {
                    break;
                }
            }
            if tiles.len() < 8 {
                let mut seen: Vec<String> = tiles.iter().map(|t| host_of(&t.1).to_string()).collect();
                let mut freq: Vec<(usize, String, String)> = Vec::new();
                for v in &self.history {
                    let host = host_of(&v.url).to_string();
                    if host.is_empty() || seen.contains(&host) {
                        continue;
                    }
                    match freq.iter_mut().find(|f| f.1 == host) {
                        Some(f) => f.0 += 1,
                        None => freq.push((1, host, v.url.clone())),
                    }
                }
                freq.sort_by_key(|f| std::cmp::Reverse(f.0));
                for (_, host, url) in freq {
                    if tiles.len() >= 8 {
                        break;
                    }
                    seen.push(host.clone());
                    let name = host.strip_prefix("www.").unwrap_or(&host).split('.').next().unwrap_or(&host).to_string();
                    tiles.push((name, url, None));
                }
            }
            const DEFAULTS: [(&str, &str); 6] = [
                ("YouTube", "https://www.youtube.com"), ("Facebook", "https://www.facebook.com"),
                ("Gmail", "https://mail.google.com"), ("GitHub", "https://github.com"),
                ("Spotify", "https://open.spotify.com"), ("Muse AI", "https://claude.ai"),
            ];
            for (name, url) in DEFAULTS {
                if tiles.len() >= 7 {
                    break;
                }
                if !tiles.iter().any(|t| host_of(&t.1) == host_of(url)) {
                    tiles.push((name.into(), url.into(), None));
                }
            }
            HOME_LINKS.with(|l| *l.borrow_mut() = tiles.iter().map(|t| t.1.clone()).collect());
            let per = ((bw + s(16)) / s(108)).clamp(1, 7) as usize;
            for (i, (name, url, entry)) in tiles.iter().enumerate() {
                let (col, row) = ((i % per) as i32, (i / per) as i32);
                let x = lx + col * s(108);
                let r = rect(x, y + row * s(104), s(92), s(96));
                if r.bottom > top + h - s(64) {
                    break;
                }
                let hit = match entry {
                    Some(Entry::Folder(fi, _)) => Hit::Folder(*fi),
                    Some(Entry::Mark(mi)) => Hit::Mark(*mi),
                    _ => Hit::Set(BUTTON, 20 + i as u8),
                };
                let v = self.glow(hit);
                let lift = (s(4) as f32 * v) as i32;
                let tile = rect(x + s(16), r.top + s(4) - lift, s(60), s(60));
                c.round(&rect(tile.left, tile.top + s(5) + lift, s(60), s(60)), s(19), 0x40000000);
                if v > 0.0 {
                    let a = ((v * 255.0) as u32) << 24;
                    c.round(&inset(&tile, -s(2)), s(21), a | self.ac() & 0xffffff);
                }
                match entry {
                    Some(e) => {
                        c.round(&tile, s(19), 0xe61d1a15);
                        self.mark_badge(&c, *e, tile.left + s(15), tile.top + s(15), s(30));
                    }
                    None => self.badge(&c, url, name, tile.left, tile.top, s(60), self.icons.get(host_of(url))),
                }
                shadow(name, rect(x - s(8), r.top + s(70), s(108), s(22)), &self.fonts.small, CENTER);
                self.hits.push((r, hit));
            }
            // Ô Thêm mở trang Dấu trang để ghim trang mới.
            let i = tiles.len();
            let (col, row) = ((i % per) as i32, (i / per) as i32);
            let r = rect(lx + col * s(108), y + row * s(104), s(92), s(96));
            if r.bottom <= top + h - s(64) {
                let hit = Hit::Set(BUTTON, 13);
                let v = self.glow(hit);
                let tile = rect(r.left + s(16), r.top + s(4) - (s(4) as f32 * v) as i32, s(60), s(60));
                c.round(&tile, s(19), 0x59ffffff);
                c.text("\u{E710}", &tile, &self.fonts.big, 0xffffff, CENTER);
                shadow(tr("Add"), rect(r.left - s(8), r.top + s(70), s(108), s(22)), &self.fonts.small, CENTER);
                self.hits.push((r, hit));
            }
        }

        // Widget bên phải (cửa sổ rộng): việc hôm nay, ghi chú, tin tức.
        let widgets: Vec<(&str, &str, Vec<String>)> = {
            let mut v = Vec::new();
            if self.set.widget_tasks {
                let lines: Vec<String> = self.set.tasks_text.lines().filter(|l| !l.trim().is_empty()).take(4).map(str::to_string).collect();
                v.push(("\u{E73E}", "Today's tasks", lines));
            }
            if self.set.widget_notes {
                let lines: Vec<String> = self.set.note_text.lines().filter(|l| !l.trim().is_empty()).take(3).map(str::to_string).collect();
                v.push(("\u{E70F}", "Quick notes", lines));
            }
            if self.set.widget_news {
                v.push(("\u{E774}", "News", Vec::new()));
            }
            v
        };
        if wide && layout == 0 && !widgets.is_empty() {
            let wx = w - s(372);
            let mut wy = top + s(64);
            for (glyph, title, lines) in &widgets {
                let rows = lines.len().max(2) as i32;
                let card = rect(wx, wy, s(320), s(58) + rows * s(30));
                if card.bottom > top + h - s(64) {
                    break;
                }
                c.round(&rect(card.left, card.top + s(4), s(320), card.bottom - card.top), s(20), 0x33000000);
                c.round(&card, s(20), 0x2effffff);
                c.ring(&card, s(20), 1, 0x40ffffff, 0x40ffffff);
                c.text(glyph, &rect(card.left + s(18), card.top + s(14), s(22), s(22)), &self.fonts.icon, self.ac(), CENTER);
                c.text(tr(title), &rect(card.left + s(46), card.top + s(12), s(250), s(24)), &self.fonts.bold, 0xffffff, LEFT);
                if lines.is_empty() {
                    let hint = match *title {
                        "Today's tasks" => tr("No tasks yet. Add them in Settings, Appearance."),
                        "Quick notes" => tr("No notes yet."),
                        _ => tr("News will appear here once a source is set."),
                    };
                    c.para(hint, &RECT { left: card.left + s(20), top: card.top + s(46), right: card.right - s(20), bottom: card.bottom - s(12) }, &self.fonts.ui, 0xe6dfd0);
                } else {
                    for (i, line) in lines.iter().enumerate() {
                        let ly = card.top + s(48) + i as i32 * s(30);
                        if *title == "Today's tasks" {
                            c.ring(&rect(card.left + s(20), ly + s(3), s(16), s(16)), s(5), s(2), 0x99ffffff, 0x99ffffff);
                            c.text(line, &rect(card.left + s(46), ly, s(254), s(24)), &self.fonts.ui, 0xffffff, LEFT);
                        } else {
                            c.text(line, &rect(card.left + s(20), ly, s(280), s(24)), &self.fonts.ui, 0xffffff, LEFT);
                        }
                    }
                }
                wy = card.bottom + s(16);
            }
        }

        // Hàng dưới: Tab Tạm + khiên chặn bên trái, Tùy chỉnh bên phải, chữ AURA.
        let by = top + h - s(54);
        shadow("A U R A", rect(s(20), by - s(30), s(140), s(22)), &self.fonts.semi, LEFT);
        let count = engine::BLOCK_COUNT.get();
        let mut chips: Vec<(&str, String, Hit)> = vec![("\u{E916}", tr("Temporary tab").into(), Hit::Burn)];
        if count > 0 {
            chips.push(("\u{EA18}", trf("{} ads and trackers blocked", &[&count]), Hit::Shield));
        }
        let mut x = s(16);
        for (g, text, hit) in chips {
            let tw = c.text_width(&text, &self.fonts.semi);
            let cw = tw + s(54);
            let r = rect(x, by, cw, s(38));
            let v = self.glow(hit);
            c.round(&inset(&r, -1), s(20), 0x38ffffff);
            if v > 0.0 {
                let a = ((v * 255.0) as u32) << 24;
                c.round(&inset(&r, -s(2)), s(21), a | self.ac() & 0xffffff);
            }
            c.round(&r, s(19), 0xd91d1a15);
            c.text(g, &rect(r.left + s(14), r.top, s(20), s(38)), &self.fonts.icon, self.ac(), CENTER);
            c.text(&text, &rect(r.left + s(40), r.top, tw + s(6), s(38)), &self.fonts.semi, 0xffffff, LEFT);
            self.hits.push((r, hit));
            x += cw + s(10);
        }
        let label = tr("Customize this page");
        let cw = c.text_width(label, &self.fonts.semi) + s(62);
        let r = rect(w - cw - s(16), by, cw, s(38));
        let hit = Hit::Set(BUTTON, 14);
        let v = self.glow(hit);
        c.round(&inset(&r, -1), s(20), 0x38ffffff);
        if v > 0.0 {
            let a = ((v * 255.0) as u32) << 24;
            c.round(&inset(&r, -s(2)), s(21), a | self.ac() & 0xffffff);
        }
        c.round(&r, s(19), 0xd91d1a15);
        c.text("\u{E790}", &rect(r.left + s(14), r.top, s(20), s(38)), &self.fonts.icon, self.ac(), CENTER);
        c.text(label, &rect(r.left + s(40), r.top, cw - s(46), s(38)), &self.fonts.semi, 0xffffff, LEFT);
        self.hits.push((r, hit));
    }

    // ---- cài đặt ----

    fn paint_settings(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        let ac = self.ac();
        c.fill(&area, k.page);

        let wide = area.right >= s(820);
        let nw = if wide { s(226) } else { s(64) };
        let x = s(16) + nw + s(26);
        let w = (area.right - x - s(26)).clamp(s(200), s(860));
        let sec = self.section.min(SECTIONS.len() - 1);
        let (title, sub, glyph) = SECTIONS[sec];
        let y0 = area.top + s(20) - self.scroll;

        // dải tiêu đề chuyển sắc
        self.hero(&c, rect(x, y0, w, s(104)), tr(title), tr(sub), glyph);
        let mut y = y0 + s(120);
        let rh = s(68);
        let gap = s(10);
        let right = x + w - s(18);
        let row = move |y: i32| rect(x, y, w, rh);

        match sec {
            0 => {
                y += self.theme_card(&c, x, y, w) + gap;
                // thư viện hình nền
                let cols = if w >= s(560) { 3 } else { 2 };
                let tw = (w - s(36) - (cols - 1) * s(14)) / cols;
                let th = tw * 9 / 16;
                let count = scene::NAMES.len() as i32 + 2;
                let rows = (count + cols - 1) / cols;
                let card = rect(x, y, w, s(60) + rows * (th + s(38)));
                self.card(&c, &card, 0.0);
                self.chip(&c, x + s(16), y + s(30), s(34), "\u{E790}");
                c.text(tr("Home page wallpaper"), &rect(x + s(62), y + s(8), w - s(80), s(44)), &self.fonts.bold, k.text, LEFT);
                self.make_thumbs(buf.dc, tw, th);
                let own = self.set.wallpaper.strip_prefix("file:").map(str::to_string);
                if own.is_some() && self.own_thumb.as_ref().is_none_or(|(n, t)| Some(n) != own.as_ref() || t.w != tw) {
                    let sf = Surface::new(buf.dc, tw, th);
                    let name = own.clone().unwrap_or_default();
                    if let Some(i) = Image::from_file(&self.dir.join(&name)) {
                        Canvas::hq(sf.dc).cover(&i, tw, th);
                    }
                    self.own_thumb = Some((name, sf));
                }
                for i in 0..count {
                    let tx = x + s(18) + (i % cols) * (tw + s(14));
                    let ty = y + s(56) + (i / cols) * (th + s(38));
                    self.wall_tile(&c, buf, rect(tx, ty, tw, th), i as usize, k.field);
                }
                y = card.bottom + gap;

                self.mode_row(&c, row(y));
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E916}", "Follow the clock", &format!("Sáng từ {}h đến {}h, tối còn lại. Mọi thay đổi áp dụng ngay", self.set.auto_start_hour, self.set.auto_end_hour), 10);
                y += rh + gap;
                if self.set.auto_time_mode {
                    let labels = ["5h", "6h", "7h", "8h"];
                    let l = self.probe(&c, right, &labels);
                    self.row_card(&c, row(y), "\u{E706}", "Giờ bắt đầu sáng", "Aura chuyển giao diện sáng từ giờ này", l, 0.0);
                    self.segments(&c, right, y + rh / 2, &labels, (self.set.auto_start_hour.saturating_sub(5)).min(3) as usize, AUTOSTART);
                    y += rh + gap;
                    let labels = ["17h", "18h", "19h", "20h"];
                    let l = self.probe(&c, right, &labels);
                    self.row_card(&c, row(y), "\u{E708}", "Giờ bắt đầu tối", "Aura chuyển giao diện tối từ giờ này", l, 0.0);
                    self.segments(&c, right, y + rh / 2, &labels, (self.set.auto_end_hour.saturating_sub(17)).min(3) as usize, AUTOEND);
                    y += rh + gap;
                }
                // Mật độ, góc bo, cỡ chữ giao diện.
                for (glyph, title, sub, labels, sel, key) in [
                    ("\u{E8A9}", "Mật độ giao diện", "Gọn để thấy nhiều nội dung hơn, thoáng dễ bấm hơn", ["Gọn", "Vừa", "Thoáng"], self.set.density.min(2) as usize, DENSITY),
                    ("\u{E790}", "Độ bo góc", "Góc bo của thanh địa chỉ, thẻ và menu", ["Ít", "Vừa", "Nhiều"], self.set.corner.min(2) as usize, CORNERK),
                    ("\u{E8D2}", "Cỡ chữ giao diện", "Cỡ chữ của menu, cài đặt và thanh tab", ["Nhỏ", "Vừa", "Lớn"], self.set.font_scale.min(2) as usize, FONTK),
                    ("\u{E706}", "Làm tối hình nền", "Làm tối nền tab mới để chữ dễ đọc", ["Ít", "Vừa", "Nhiều"], (self.set.wall_dim.min(2)) as usize, WALLDIM),
                    ("\u{E790}", "Làm mờ hình nền", "Mờ dần nền tab mới, hợp với ảnh riêng", ["Turn off", "Nhẹ", "Vừa"], (self.set.wall_blur.min(2)) as usize, WALLBLUR),
                    ("\u{E80F}", "Bố cục tab mới", "Cột phải có tiện ích, căn giữa gọn, tối giản chỉ đồng hồ và tìm kiếm", ["Cột phải", "Căn giữa", "Tối giản"], self.set.home_layout.min(2) as usize, HOMELAYOUT),
                ] {
                    let l = self.probe(&c, right, &labels);
                    self.row_card(&c, row(y), glyph, title, sub, l, 0.0);
                    self.segments(&c, right, y + rh / 2, &labels, sel, key);
                    y += rh + gap;
                }
                self.button_row(&c, row(y), "\u{E790}", "Màu chủ đạo tùy chỉnh", &if self.set.accent >= THEMES.len() && self.set.custom_accent != 0 { format!("Đang dùng màu #{:06X}", self.set.custom_accent) } else { "Chọn bất kỳ màu nào ngoài 18 màu Aura Pearl".into() }, "Chọn màu", 44, true);
                y += rh + gap;
                for (dark_bg, title, id) in [(false, "Màu nền sáng", 57u8), (true, "Màu nền tối", 58u8)] {
                    let sub = match self.custom_bg(dark_bg) {
                        Some(c) => format!("Đang dùng #{c:06X} cho thanh tab, thanh công cụ, cài đặt và nền tab mới"),
                        None => "Mặc định Aura Pearl. Chọn màu riêng hoặc nhập mã hex".into(),
                    };
                    self.button_row(&c, row(y), "\u{E771}", title, &sub, "Customize", id, false);
                    y += rh + gap;
                }
                self.button_row(&c, row(y), "\u{E72C}", "Đặt lại màu nền", "Trở về nền sứ ấm và than ấm mặc định của Aura Pearl", "Mặc định", 59, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{EDE1}", "Xuất giao diện", "Lưu màu, hình nền và bố cục thành tệp aura-theme.json", "Xuất", 45, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E8B5}", "Nhập giao diện", "Áp dụng giao diện từ tệp aura-theme.json đã xuất", "Nhập", 46, false);
                y += rh + gap;
                self.toggle_row(&c, row(y), "\u{E734}", "Bookmarks bar", "Your bookmarks below the address bar", 1);
                y += rh + gap;
                if self.set.bookmark_bar {
                    self.toggle_row(&c, row(y), "\u{E80F}", "Bookmarks bar only on new tab", "Hidden while you browse websites", 8);
                    y += rh + gap;
                }
                // Widget trang tab mới (mockup tùy chỉnh trang tab mới).
                for (glyph, title, sub, i) in [
                    ("\u{E916}", "Clock and greeting", "Đồng hồ lớn trên tab mới", 5u8),
                    ("\u{E77B}", "Lời chào theo buổi", "Chào buổi sáng, chiều, tối kèm tên anh", 15),
                    ("\u{E721}", "Ô tìm kiếm tab mới", "Ô tìm kiếm kính mờ ở giữa tab mới", 16),
                    ("\u{E734}", "Favorite site shortcuts", "Lưới lối tắt trang yêu thích trên tab mới", 6),
                    ("\u{E73E}", "Today's tasks", "Thẻ việc hôm nay ở cột phải tab mới", 7),
                    ("\u{E70F}", "Quick notes", "Thẻ ghi chú nhanh ở cột phải tab mới", 8),
                    ("\u{E774}", "News", "Chỉ hiện khi anh bật", 9),
                ] {
                    self.toggle2_row(&c, row(y), glyph, title, sub, i);
                    y += rh + gap;
                }
            }
            1 => {
                self.toggle_row(&c, row(y), "\u{E72E}", "Living Aura", "Hào quang nền Aura sáng hơn khi bộ nhớ tăng, bầu trời theo buổi", 3);
                y += rh + gap;
                let labels = ["5 min", "10 min", "30 min", "1 hour"];
                let l = self.probe(&c, right, &labels);
                self.row_card(&c, row(y), "\u{E916}", "Temporary tab: close time", "Tab riêng tư tự đóng sau thời gian đã chọn", l, 0.0);
                let sel = BURNS.iter().position(|v| *v == self.set.burn_min).unwrap_or(1);
                self.segments(&c, right, y + rh / 2, &labels, sel, BURN);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E710}", "Open a temporary tab", "Không lưu lịch sử và cookie. Ctrl+Shift+E", "Open", 4, true);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E708}", "Sleep other tabs", "Cho mọi tab khác ngủ ngay, không đóng chúng", "Sleep", 5, true);
                y += rh + gap;
            }
            2 => {
                let total = self.mem_total();
                let card = rect(x, y, w, s(132));
                self.card(&c, &card, 0.0);
                let ring = rect(x + s(24), y + s(20), s(92), s(92));
                c.arc(&ring, s(9), op(k.hover), 0.0, 360.0);
                c.arc(&ring, s(9), op(ac), -90.0, (360.0 * self.heat()).max(4.0));
                c.text(&format!("{:.0}%", self.heat() * 100.0), &ring, &self.fonts.bold, k.text, CENTER);
                c.text(&format!("{total} MB"), &rect(x + s(140), y + s(24), w - s(320), s(40)), &self.fonts.head, k.text, LEFT);
                let asleep = self.tabs.iter().filter(|t| t.view.as_ref().is_some_and(|v| v.suspended)).count();
                let unloaded = self.tabs.iter().filter(|t| t.page == Page::Web && t.view.is_none()).count();
                let own = self.mem.first().map_or(0.0, |m| m.1 as f64 / 1048576.0);
                c.text(&trf("Aura app {} MB, the rest is the web engine", &[&format!("{own:.1}")]), &rect(x + s(140), y + s(64), w - s(320), s(22)), &self.fonts.ui, k.dim, LEFT);
                c.text(&trf("{} tabs asleep  ·  {} tabs not loaded", &[&asleep, &unloaded]), &rect(x + s(140), y + s(86), w - s(320), s(22)), &self.fonts.ui, k.dim, LEFT);
                self.pill(&c, rect(right - s(132), y + s(48), s(132), s(38)), "\u{E950}", "Details", Hit::Set(BUTTON, 2), false);
                y = card.bottom + gap;
                self.limit_row(&c, row(y));
                y += rh + gap;
                let labels = ["15 s", "30 s", "1 min", "5 min"];
                let l = self.probe(&c, right, &labels);
                self.row_card(&c, row(y), "\u{E708}", "Put tabs to sleep", "Except tabs with sound or downloads", l, 0.0);
                let sel = SLEEPS.iter().position(|v| *v == self.set.sleep_secs).unwrap_or(1);
                self.segments(&c, right, y + rh / 2, &labels, sel, SLEEP);
                y += rh + gap;
                let labels = ["Never", "5 min", "15 min", "30 min"];
                let l = self.probe(&c, right, &labels);
                self.row_card(&c, row(y), "\u{E74D}", "Unload from memory", "Saves the most, but form input is lost", l, 0.0);
                let sel = DISCARDS.iter().position(|v| *v == self.set.discard_min).unwrap_or(0);
                self.segments(&c, right, y + rh / 2, &labels, sel, DISCARD);
                y += rh + gap;
                self.toggle_row(&c, row(y), "\u{EDA2}", "Reduce SSD writes", "Web cache stays in memory only. Pages you visited before may load more slowly", 6);
                y += rh + gap;
            }
            3 => {
                let n = engine::BLOCK_COUNT.get();
                self.toggle_row(&c, row(y), "\u{EA18}", "Block ads and trackers", &trf("{} requests blocked since Aura opened", &[&n]), 0);
                y += rh + gap;
                for (glyph, title, sub, i) in [
                    ("\u{E72E}", "Aura Shield", "Lớp bảo vệ riêng tư tổng thể của Aura", 1u8),
                    ("\u{E894}", "Block third-party cookies", "Chặn cookie theo dõi từ trang khác", 2),
                    ("\u{E72E}", "Upgrade to HTTPS", "Tự chuyển http sang https khi trang hỗ trợ", 3),
                    ("\u{E77B}", "Anti-fingerprinting", "Giảm dấu vân tay để trang khó nhận diện anh", 4),
                ] {
                    self.toggle2_row(&c, row(y), glyph, title, sub, i);
                    y += rh + gap;
                }
                {
                    let labels = ["Chuẩn", "Farbling"];
                    let l = self.probe(&c, right, &labels);
                    let sub = if self.set.shield_mode == 1 {
                        "Farbling: nhiễu vân tay kiểu Brave, khó theo dõi chéo trang hơn, điểm trust thấp hơn"
                    } else {
                        "Chuẩn: giá trị thật, nhất quán mọi bề mặt, điểm trust xanh nhất (khuyên dùng)"
                    };
                    self.row_card(&c, row(y), "\u{E72E}", "Chế độ chống nhận diện", sub, l, 0.0);
                    self.segments(&c, right, y + rh / 2, &labels, self.set.shield_mode.min(1) as usize, SHIELDMODE);
                    y += rh + gap;
                }
                {
                    let (net, cos, versions) = engine::filters_info().unwrap_or_default();
                    let ver = versions.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(" · ");
                    let sub = trf("{} network rules · {} cosmetic rules · {}", &[&net, &cos, &ver]);
                    let label = if self.filters_busy { "Updating…" } else { "Update filters" };
                    self.button_row(&c, row(y), "\u{EA18}", "Ad filters", &sub, label, 15, false);
                    y += rh + gap;
                }
                self.toggle2_row(&c, row(y), "\u{E895}", "Tự cập nhật bộ lọc quảng cáo", "Mỗi tuần Aura tải danh sách lọc mới. Tắt thì dùng bản đóng gói sẵn", 20);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E8B7}", "Lấy logo dấu trang tự động", "Aura hỏi chính trang web đó để lấy logo. Tắt thì không hỏi", 21);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E72E}", "Quyền riêng tư và dữ liệu", "Aura liên lạc máy chủ nào, dữ liệu nào ở lại máy này", "Xem chi tiết", 60, false);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E72E}", "Đề nghị lưu mật khẩu", "Khi đăng nhập, Aura hỏi lưu vào kho mã hóa trên máy này", 12);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E8D7}", "Tự điền mật khẩu đã lưu", "Chỉ đúng trang đã lưu và chỉ trên https", 13);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E895}", "Đồng bộ mật khẩu qua Aura Sync", "Mã hóa đầu cuối, mặc định tắt. Không bao giờ qua Google Drive", 14);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E72E}", "Kho mật khẩu", &format!("{} mục đã lưu, xem cần mã PIN", self.vault.entries.len()), "Mở kho", 40, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E736}", "Danh sách đọc sau", &format!("{} trang, {} chưa đọc", self.reading.len(), self.reading.iter().filter(|i| !i.read).count()), "Mở danh sách", 41, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E722}", "Chụp màn hình trang", "Vùng nhìn thấy, toàn trang hoặc chọn vùng. Lưu PNG vào Downloads", "Chụp", 42, false);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E894}", "Clear data on close", "Closing Aura deletes this profile's cookies, cache and history", 11);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E74D}", "Clear browsing data", &format!("Chọn khoảng thời gian và loại dữ liệu · {} trang trong lịch sử", self.history.len()), "Xóa dữ liệu…", 47, true);
                y += rh + gap;
            }
            4 => {
                self.pick_row(&c, row(y), "\u{F2B7}", "Language", "Websites follow after Aura restarts", &lang::LANGS.map(|l| l.0), self.set.lang, LANG);
                y += rh + gap;
                {
                    let mut names: Vec<String> = ENGINES.iter().map(|e| e.0.to_string()).collect();
                    names.extend(self.set.custom_engines.iter().map(|e| e.0.clone()));
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    self.pick_row(&c, row(y), "\u{E721}", "Search engine", "Used when what you type is not an address", &refs, self.set.engine, ENGINE);
                    y += rh + gap;
                }
                self.button_row(&c, row(y), "\u{E710}", "Thêm công cụ tìm kiếm", "Tên và địa chỉ tìm kiếm, dùng {} cho từ khóa", "Thêm", 48, false);
                y += rh + gap;
                if self.set.engine >= ENGINES.len() {
                    self.button_row(&c, row(y), "\u{E74D}", "Xóa công cụ tìm kiếm đang chọn", "Chỉ xóa công cụ anh tự thêm, Aura về Google", "Xóa", 49, false);
                    y += rh + gap;
                }
                self.row_card(&c, row(y), "\u{F2B7}", "Dịch trang", "Bấm biểu tượng dịch trên thanh địa chỉ hoặc Alt+T, chọn ngôn ngữ đích trong menu", right, 0.0);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E721}", "Google search suggestions", "Gợi ý trực tuyến khi gõ ở thanh địa chỉ. Tắt thì chỉ gợi ý trên máy", 0);
                y += rh + gap;
                self.row_card(&c, row(y), "\u{E721}", "Search shortcuts", "Type @youtube, @github, !yt, !gh, !w, @maps, @shopee… then keywords in the address box", right, 0.0);
                y += rh + gap;
                self.toggle_row(&c, row(y), "\u{E81C}", "Restore tabs when Aura opens", "Pages load only when you click their tab", 2);
                y += rh + gap;
                if crate::store::package().is_none() {
                    if self.is_default {
                        self.row_card(&c, row(y), "\u{E73E}", "Default browser", "Links from other apps open in Aura", right, 0.0);
                    } else {
                        self.button_row(&c, row(y), "\u{E774}", "Default browser", "Opens Windows settings, where you choose Aura", "Make default", 8, false);
                    }
                    y += rh + gap;
                }
                self.button_row(&c, row(y), "\u{E8B5}", "Import bookmarks and history", "From another browser on this computer, or from an HTML file", "Import", 9, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{EDE1}", "Export bookmarks", "An HTML file that other browsers can open", "Export", 10, false);
                y += rh + gap;
                let dir = self.dir.display().to_string();
                self.button_row(&c, row(y), "\u{E8B7}", "Data folder", &dir, "Open folder", 3, false);
                y += rh + gap;
            }
            5 => {
                const KEYS: [(&str, &str); 22] = [
                    ("New tab", "Ctrl+T"), ("Temporary tab", "Ctrl+Shift+E"), ("Close tab", "Ctrl+W"),
                    ("Reopen closed tab", "Ctrl+Shift+T"), ("Switch tab", "Ctrl+Tab"), ("Address bar", "Ctrl+L"),
                    ("Bookmark this page", "Ctrl+D"), ("History", "Ctrl+H"), ("Downloads", "Ctrl+J"), ("Find in page", "Ctrl+F"),
                    ("Private window", "Ctrl+Shift+N"), ("Reload", "F5"), ("Full screen", "F11"), ("Home page", "Alt+Home"),
                    ("Picture-in-picture", "Alt+P"), ("Copy clean link", "Ctrl+Shift+C"),
                    ("Chụp vùng chọn", "Ctrl+Shift+S"), ("Lưu để đọc sau", "Ctrl+Shift+L"),
                    ("Nhóm tab hiện tại", "Ctrl+Shift+G"), ("Tìm tab đang mở", "Ctrl+Shift+A"),
                    ("Đóng tab trùng", "Ctrl+Shift+D"), ("Dịch trang", "Alt+T"),
                ];
                let cols = if w >= s(620) { 2 } else { 1 };
                let cw = (w - (cols - 1) * gap) / cols;
                for (i, (name, keys)) in KEYS.iter().enumerate() {
                    let r = rect(x + (i as i32 % cols) * (cw + gap), y + (i as i32 / cols) * s(58), cw, s(50));
                    self.card(&c, &r, 0.0);
                    let mut kx = r.right - s(12);
                    for key in keys.split('+').rev() {
                        let kw = (c.text_width(key, &self.fonts.semi) + s(18)).max(s(30));
                        let kr = rect(kx - kw, r.top + s(11), kw, s(27));
                        c.round(&RECT { bottom: kr.bottom + s(2), ..kr }, s(7), op(lerp(k.hover, ac, 0.35)));
                        c.round(&kr, s(7), op(k.hover));
                        c.text(key, &kr, &self.fonts.semi, k.text, CENTER);
                        kx -= kw + s(6);
                    }
                    c.text(tr(name), &RECT { left: r.left + s(18), top: r.top, right: kx, bottom: r.bottom }, &self.fonts.bold, k.text, LEFT);
                }
                y += (KEYS.len() as i32 + cols - 1) / cols * s(58);
            }
            6 => {
                self.account_card(&c, rect(x, y, w, s(104)));
                y += s(104) + gap;
                self.row_card(&c, row(y), "\u{EA18}", "Account privacy", "Only your name, email, and photo are kept, on this computer only", right, 0.0);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E8B5}", "Import from Chrome or another browser", "Bookmarks and history from a profile on this computer", "Import", 9, true);
                y += rh + gap;
                self.toggle_row(&c, row(y), "\u{E753}", "Sync across devices (optional)", "Copies bookmarks, history, and settings to your own Google Drive", 7);
                y += rh + gap;
                // Aura Sync: mã hóa đầu cuối bằng mã đồng bộ, không cần tài khoản.
                let aura_sub = if self.aura_code.is_none() {
                    "Aura Sync: end-to-end encrypted, no account needed"
                } else {
                    match self.aura_state {
                        1 => "Aura Sync: syncing…",
                        2 => "Aura Sync: synced, end-to-end encrypted",
                        3 => "Aura Sync: could not sync yet, will retry",
                        _ => "Aura Sync: on, end-to-end encrypted",
                    }
                };
                self.row_card(&c, row(y), "\u{E72E}", "Aura Sync", aura_sub, right, 0.0);
                y += rh + gap;
                if self.aura_code.is_none() {
                    self.button_row(&c, row(y), "\u{E710}", "Create a new sync code", "First device: create a code, then enter it on your other device", "Create code", 30, true);
                    y += rh + gap;
                    self.button_row(&c, row(y), "\u{E8AC}", "Enter an existing sync code", "Type in the address bar: sync:XXXX-XXXX-...", "Enter code", 31, false);
                    y += rh + gap;
                } else {
                    self.button_row(&c, row(y), "\u{E895}", "Sync now", "Bookmarks, history, settings and open tabs", "Sync", 32, true);
                    y += rh + gap;
                    self.button_row(&c, row(y), "\u{E8C8}", "View sync code", "The code is copied to the clipboard to paste on another device", "View code", 33, false);
                    y += rh + gap;
                    self.button_row(&c, row(y), "\u{E711}", "Turn off Aura Sync", "Turns off on this device only; server data stays encrypted", "Turn off", 34, false);
                    y += rh + gap;
                }
            }
            7 => y = self.paint_dns(&c, x, y, w),
            8 => y = self.paint_proxy(&c, x, y, w),
            10 => {
                let labels = ["Khôi phục phiên", "Tab mới", "Trang chỉ định"];
                let l = self.probe(&c, right, &labels);
                self.row_card(&c, row(y), "\u{E768}", "Khi khởi động", "Aura mở gì khi anh bật trình duyệt", l, 0.0);
                self.segments(&c, right, y + rh / 2, &labels, self.set.startup_mode.min(2) as usize, STARTUP);
                y += rh + gap;
                if self.set.startup_mode == 2 {
                    let sub = if self.set.startup_url.is_empty() { "Chưa đặt trang khởi động".to_string() } else { self.set.startup_url.clone() };
                    self.button_row(&c, row(y), "\u{E774}", "Trang khởi động", &sub, "Đặt trang", 50, false);
                    y += rh + gap;
                }
                let dl_sub = if self.set.download_dir.is_empty() { "Thư mục Downloads của Windows".to_string() } else { self.set.download_dir.clone() };
                self.button_row(&c, row(y), "\u{E896}", "Thư mục tải xuống", &dl_sub, "Chọn thư mục", 51, false);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E896}", "Hỏi nơi lưu mỗi lần tải", "Hiện hộp chọn tên và thư mục trước khi tải", 17);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E896}", "Tệp đã tải xuống", "Xem và mở lại các tệp đã tải", "Mở danh sách", 52, false);
                y += rh + gap;
                let labels = ["80%", "90%", "100%", "110%", "125%"];
                let l = self.probe(&c, right, &labels);
                self.row_card(&c, row(y), "\u{E8A3}", "Thu phóng trang mặc định", "Mức phóng cho trang chưa đặt riêng. Ctrl + và Ctrl - vẫn chỉnh từng trang", l, 0.0);
                let sel = [0.8, 0.9, 1.0, 1.1, 1.25].iter().position(|v| (*v - self.set.page_zoom).abs() < 0.01).unwrap_or(2);
                self.segments(&c, right, y + rh / 2, &labels, sel, PAGEZOOM);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E950}", "Tăng tốc phần cứng", "Dùng GPU vẽ trang. Đổi xong Aura khởi động lại máy web", 18);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E708}", "Chạy nền khi đóng cửa sổ", "Đóng cửa sổ chính là thu xuống khay hệ thống, bấm biểu tượng Aura để mở lại", 19);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E71D}", "Ứng dụng web đã cài", &format!("{} ứng dụng chạy như app máy tính", self.apps.len()), "Quản lý", 53, false);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E8B0}", "Cử chỉ chuột", "Giữ chuột phải kéo: trái quay lại, phải tiến, lên đầu trang, xuống cuối trang, xuống-phải đóng tab", 22);
                y += rh + gap;
                self.toggle2_row(&c, row(y), "\u{E8B0}", "Kéo thả siêu tốc", "Kéo liên kết, ảnh hoặc chữ đã chọn thả ra vùng trống để mở tab mới", 23);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E72C}", "Đặt lại cài đặt", "Về mặc định ban đầu. Dấu trang, lịch sử và mật khẩu được giữ nguyên", "Đặt lại…", 54, false);
                y += rh + gap;
            }
            _ => {
                let card = rect(x, y, w, s(348));
                self.card(&c, &card, 0.0);
                let cx = x + w / 2;
                c.logo(cx - s(46), y + s(24), s(92));
                c.text("Aura", &rect(x, y + s(126), w, s(40)), &self.fonts.head, k.text, CENTER);
                c.text(&trf("Version {}", &[&env!("CARGO_PKG_VERSION")]), &rect(x, y + s(166), w, s(24)), &self.fonts.bold, ac, CENTER);
                let e = trf("App written in Rust  ·  Web engine: WebView2 {}", &[&engine::version()]);
                c.text(&e, &rect(x + s(16), y + s(196), w - s(32), s(24)), &self.fonts.ui, k.dim, CENTER);
                c.text(tr("Built on open source by madriztra, MIT license"), &rect(x + s(16), y + s(224), w - s(32), s(24)), &self.fonts.small, k.dim, CENTER);
                c.text(tr("Be Vietnam Pro font, SIL OFL 1.1 license"), &rect(x + s(16), y + s(248), w - s(32), s(24)), &self.fonts.small, k.dim, CENTER);
                c.text("Nhà phát triển: Võ Khắc Tâm", &rect(x + s(16), y + s(280), w - s(32), s(26)), &self.fonts.bold, k.text, CENTER);
                c.text("Ủng hộ phát triển (donate): MB Bank · 666799979 · VO KHAC TAM", &rect(x + s(16), y + s(308), w - s(32), s(24)), &self.fonts.small, k.dim, CENTER);
                y = card.bottom + gap;
                if crate::store::package().is_none() {
                    self.toggle_row(&c, row(y), "\u{E895}", "Tell me about new versions", "Aura asks GitHub for the latest release", 4);
                    y += rh + gap;
                }
                self.button_row(&c, row(y), "\u{E768}", "Replay the welcome tour", "Opening animation and first choices", "Play", 6, false);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E8C8}", "Sao chép số tài khoản donate", "MB Bank · 666799979 · VO KHAC TAM", "Sao chép", 43, true);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E895}", "Kiểm tra bản cập nhật", "Aura hỏi bản mới nhất trên GitHub, anh duyệt rồi mới cài", "Kiểm tra", 55, true);
                y += rh + gap;
                self.button_row(&c, row(y), "\u{E774}", "Aura trên GitHub", "github.com/uservkt2006/aura-browser · mã nguồn mở MIT", "Mở GitHub", 56, false);
                y += rh + gap;
            }
        }
        let max = (y + self.scroll + s(14) - area.bottom).max(0);
        self.scroll_max = max;

        // thanh bên, vẽ cuối cùng để luôn ở trên
        let nav = rect(s(16), area.top + s(20), nw, area.bottom - area.top - s(40));
        self.card(&c, &nav, 0.0);
        c.logo(nav.left + s(15), nav.top + s(16), s(34));
        if wide {
            c.text("Aura", &rect(nav.left + s(60), nav.top + s(14), nw - s(70), s(38)), &self.fonts.title, k.text, LEFT);
        }
        // Trong cửa sổ thấp, khoảng cách được thu hẹp để mọi menu vẫn nhìn thấy.
        let step = ((nav.bottom - nav.top - s(76)) / SECTIONS.len() as i32).clamp(s(20), s(46));
        for (i, (name, _, g)) in SECTIONS.iter().enumerate() {
            let hit = Hit::Nav(i);
            let r = rect(nav.left + s(9), nav.top + s(66) + i as i32 * step, nw - s(18), step - s(4).min(step / 8));
            if r.bottom > nav.bottom {
                break;
            }
            let v = self.glow(hit);
            let on = i == sec;
            if on {
                c.round(&r, s(12), op(lerp(k.field, ac, 0.20)));
                c.round(&rect(r.left, (r.top + r.bottom) / 2 - step / 4, s(4), step / 2), s(2), op(ac));
            } else if v > 0.0 {
                c.round(&r, s(12), ((v * 255.0) as u32) << 24 | k.hover);
            }
            let slide = if on { 0 } else { (v * s(3) as f32) as i32 };
            let fg = if on { k.text } else { lerp(k.dim, k.text, v) };
            c.text(g, &rect(r.left + s(12) + slide, r.top, s(22), r.bottom - r.top), &self.fonts.icon, if on { ac } else { fg }, CENTER);
            if wide {
                c.text(tr(name), &rect(r.left + s(46) + slide, r.top, nw - s(74), r.bottom - r.top), &self.fonts.bold, fg, LEFT);
            }
            self.hits.push((r, hit));
        }
    }

    /// Đầu mục Aura Pearl: mặt phẳng ấm, viền tóc, chip biểu tượng điểm nhấn.
    /// Không còn dải gradient bão hòa kiểu Aura.
    pub(super) fn hero(&self, c: &Canvas, r: RECT, title: &str, sub: &str, glyph: &str) {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let k = self.col();
        self.card(c, &r, 0.0);
        c.round(&rect(r.left + s(26), r.bottom - s(14), s(44), s(3)), s(2), op(self.ac()));
        let chip = rect(r.right - s(96), r.top + s(22), s(60), s(60));
        c.round(&chip, s(18), 0x30 << 24 | self.ac() & 0xffffff);
        c.text(glyph, &chip, &self.fonts.big, self.ac(), CENTER);
        let w = r.right - r.left - s(190);
        c.text(title, &rect(r.left + s(26), r.top + s(16), w, s(40)), &self.fonts.head, k.text, LEFT);
        c.text(sub, &rect(r.left + s(26), r.top + s(54), w, s(24)), &self.fonts.bold, k.dim, LEFT);
    }

    /// Thẻ cho danh sách vẫn còn trống.
    pub(super) fn empty(&self, c: &Canvas, r: RECT, glyph: &str, text: &str) {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        self.card(c, &r, 0.0);
        self.chip(c, (r.left + r.right) / 2 - s(26), r.top + s(56), s(52), glyph);
        c.text(text, &rect(r.left + s(16), r.top + s(94), r.right - r.left - s(32), s(32)), &self.fonts.bold, self.col().dim, CENTER);
    }

    /// Hình thu nhỏ của mọi chủ đề, tạo lại nếu kích thước của chúng thay đổi.
    pub(super) fn make_thumbs(&mut self, dc: HDC, w: i32, h: i32) {
        if self.thumbs.first().is_none_or(|t| t.w != w || t.h != h) {
            self.thumbs = (0..scene::NAMES.len())
                .map(|i| Surface::from_pixels(dc, &scene::render(i, 0.5, 3, w as usize, h as usize), w, h))
                .collect();
        }
    }

    /// Một ô hình nền; chỉ số sau chủ đề cuối cùng nghĩa là ảnh tự chọn. `bg` = màu phía sau nó.
    pub(super) fn wall_tile(&mut self, c: &Canvas, buf: &Surface, r: RECT, i: usize, bg: u32) {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let ac = self.ac();
        let hit = Hit::Set(WALL, i as u8);
        let last = i == scene::NAMES.len() + 1;
        let grad_tile = i == scene::NAMES.len();
        let own = self.set.wallpaper.starts_with("file:");
        let on = if last { own } else if grad_tile { self.set.wallpaper == "grad" } else { self.set.wallpaper == format!("theme:{i}") };
        let g = self.glow(hit);
        if grad_tile {
            let (ga, gb) = self.grad();
            c.round2(&r, s(14), op(lerp(ga & 0xffffff, 0x171512, 0.45)), op(lerp(gb & 0xffffff, 0x171512, 0.15)));
        } else if last && !own {
            c.fill(&r, k.page);
            c.text("\u{E710}", &r, &self.fonts.big, lerp(k.dim, ac, g), CENTER);
        } else if last {
            if let Some((_, t)) = &self.own_thumb {
                t.copy_to(buf.dc, r.left, r.top);
            }
        } else {
            self.thumbs[i].copy_to(buf.dc, r.left, r.top);
        }
        c.corners(&r, s(14), op(bg));
        if on {
            c.ring(&inset(&r, -s(3)), s(17), s(3), op(ac), op(ac));
            let b = rect(r.right - s(32), r.top + s(8), s(24), s(24));
            c.round(&b, s(12), op(ac));
            c.text("\u{E73E}", &b, &self.fonts.tiny, self.on_ac(), CENTER);
        } else if g > 0.0 {
            let a = ((g * 255.0) as u32) << 24;
            c.ring(&inset(&r, -s(2)), s(16), s(2), a | ac & 0xffffff, a | ac & 0xffffff);
        }
        let name = if last { "Your own image" } else if grad_tile { "Pearl gradient" } else { scene::NAMES[i] };
        c.text(tr(name), &rect(r.left + s(4), r.bottom + s(5), r.right - r.left - s(8), s(24)), &self.fonts.semi, if on { ac } else { lerp(k.dim, k.text, g) }, LEFT);
        self.hits.push((RECT { bottom: r.bottom + s(28), ..r }, hit));
    }

    pub(super) fn accent_row(&mut self, c: &Canvas, r: RECT) {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let left = r.right - s(14) - THEMES.len() as i32 * s(37);
        let sub_owned;
        let sub: &str = if self.set.accent >= THEMES.len() && self.set.custom_accent != 0 {
            sub_owned = format!("Màu tùy chỉnh #{:06X}", self.set.custom_accent);
            &sub_owned
        } else {
            THEMES[self.set.accent.min(THEMES.len() - 1)].0
        };
        self.row_card(c, r, "\u{E771}", "Accent color", sub, left, 0.0);
        for (i, a) in THEMES.iter().enumerate() {
            let hit = Hit::Set(ACCENT, i as u8);
            let d = rect(left + i as i32 * s(37) + s(5), r.top + s(20), s(28), s(28));
            let g = self.glow(hit);
            if self.set.accent == i {
                c.ring(&inset(&d, -s(4)), s(18), s(2), op(a.1), op(a.1));
            }
            let p = inset(&d, s(2) - (g * s(2) as f32) as i32);
            c.round2(&p, (p.right - p.left) / 2, op(a.1), op(a.2));
            if self.set.accent == i {
                c.text("\u{E73E}", &d, &self.fonts.icon, 0xffffff, CENTER);
            }
            self.hits.push((d, hit));
        }
    }

    /// Lựa chọn chủ đề dưới dạng cửa sổ thu nhỏ. Trả về chiều cao thẻ của nó.
    fn theme_card(&mut self, c: &Canvas, x: i32, y: i32, w: i32) -> i32 {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let n = THEMES.len() as i32;
        let cols = if w >= s(700) { 6 } else if w >= s(460) { 4 } else { 3 };
        let tw = (w - s(36) - (cols - 1) * s(12)) / cols;
        let th = s(72);
        let h = s(60) + (n + cols - 1) / cols * (th + s(32)) + s(4);
        self.card(c, &rect(x, y, w, h), 0.0);
        self.chip(c, x + s(16), y + s(30), s(34), "\u{E771}");
        c.text(tr("Accent color"), &rect(x + s(62), y + s(8), w - s(80), s(44)), &self.fonts.bold, k.text, LEFT);
        for (i, t) in THEMES.iter().enumerate() {
            let r = rect(x + s(18) + (i as i32 % cols) * (tw + s(12)), y + s(56) + (i as i32 / cols) * (th + s(32)), tw, th);
            let hit = Hit::Set(ACCENT, i as u8);
            let on = self.set.accent == i;
            let m = colors(i, self.dark);
            let a = op(t.1);
            let g = self.glow(hit);
            if on {
                c.round(&inset(&r, -s(3)), s(15), a);
            } else {
                c.round(&inset(&r, -s(2)), s(14), op(lerp(k.hover, t.1, g)));
            }
            // cửa sổ thu nhỏ: thanh, ô địa chỉ, thẻ
            c.round(&r, s(12), op(m.page));
            c.round(&rect(r.left, r.top, tw, s(26)), s(12), op(m.bar));
            c.round(&rect(r.left + s(8), r.top + s(9), s(8), s(8)), s(4), a);
            c.round(&rect(r.left + s(22), r.top + s(7), tw - s(32), s(12)), s(6), op(m.field));
            c.round(&rect(r.left + s(8), r.top + s(34), tw - s(16), s(14)), s(6), a);
            c.round(&rect(r.left + s(8), r.top + s(54), (tw - s(22)) / 2, s(11)), s(5), op(m.field));
            c.round(&rect(r.left + s(14) + (tw - s(22)) / 2, r.top + s(54), (tw - s(22)) / 2, s(11)), s(5), op(m.hover));
            c.text(tr(t.0), &rect(r.left, r.bottom + s(5), tw, s(20)), &self.fonts.semi, if on { self.ac() } else { k.text }, CENTER);
            self.hits.push((r, hit));
        }
        h
    }

    // ---- DNS ----

    /// Địa chỉ DoH đã chọn; trống nghĩa là theo hệ thống.
    pub(super) fn dns_url(&self) -> String {
        match self.set.dns {
            0 => String::new(),
            i if i < DNS.len() - 1 => DNS[i].2.into(),
            _ => self.set.dns_own.clone(),
        }
    }

    fn pick_dns(&mut self, i: usize) {
        let own = DNS.len() - 1;
        if i >= own && (self.set.dns_own.is_empty() || self.set.dns == own) {
            // Địa chỉ gõ ở thanh địa chỉ, ô nhập duy nhất của Aura.
            self.set_edit("dns:https://");
            self.typed = true;
            unsafe {
                let _ = SetFocus(Some(self.edit));
                SendMessageW(self.edit, 0x00B1, Some(WPARAM(99)), Some(LPARAM(99))); // EM_SETSEL: con trỏ ở cuối
            }
            return;
        }
        self.set.dns = i.min(own);
    }

    /// Xử lý nội dung gõ "dns:https://…". Đúng nếu đó thật sự là lệnh DNS.
    pub(super) fn typed_dns(&mut self, t: &str) -> bool {
        let Some(v) = t.trim().strip_prefix("dns:") else { return false };
        match store::doh_url(v) {
            Some(u) => {
                self.set.dns_own = u;
                self.set.dns = DNS.len() - 1;
                self.save_settings();
            }
            None => self.modals.push(Modal::Msg(tr("A DNS address must be a DoH server, for example dns:https://dns.google/dns-query").into())),
        }
        self.typed = false;
        self.shown_url.1 = "\0".into();
        self.section = 7;
        self.open_page(Page::Settings);
        true
    }

    fn paint_dns(&mut self, c: &Canvas, x: i32, mut y: i32, w: i32) -> i32 {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let gap = s(12);
        let cols = if w >= s(640) { 4 } else { 2 };
        let tw = (w - (cols - 1) * gap) / cols;
        for (i, d) in DNS.iter().enumerate() {
            let r = rect(x + (i as i32 % cols) * (tw + gap), y + (i as i32 / cols) * (s(100) + gap), tw, s(100));
            let hit = Hit::Set(DNSKEY, i as u8);
            let on = self.set.dns == i;
            let g = self.glow(hit);
            if on {
                c.round(&inset(&r, -s(2)), s(18), op(self.ac()));
                c.round(&r, s(16), op(lerp(k.field, k.hover, g * 0.35)));
            } else {
                self.card(c, &r, g);
            }
            let glyph = match i { 0 => "\u{E7F8}", 3 => "\u{EA18}", 4 => "\u{E733}", 6 => "\u{E716}", 7 => "\u{E70F}", _ => "\u{E774}" };
            self.chip(c, r.left + s(14), r.top + s(30), s(34), glyph);
            if on {
                c.text("\u{E73E}", &rect(r.right - s(38), r.top + s(16), s(28), s(28)), &self.fonts.icon, self.ac(), CENTER);
            }
            let sub = if i + 1 < DNS.len() { tr(d.1) } else if self.set.dns_own.is_empty() { tr("Your own DoH server") } else { host_of(&self.set.dns_own) };
            c.text(tr(d.0), &rect(r.left + s(16), r.top + s(50), tw - s(28), s(24)), &self.fonts.bold, k.text, LEFT);
            c.text(sub, &rect(r.left + s(16), r.top + s(72), tw - s(28), s(20)), &self.fonts.small, k.dim, LEFT);
            self.hits.push((r, hit));
        }
        y += (DNS.len() as i32 + cols - 1) / cols * (s(100) + gap);
        let r = rect(x, y, w, s(68));
        if self.env.is_some() && engine::dns_active() != self.dns_url() {
            self.button_row(c, r, "\u{E72C}", "Apply now", "Every open page will reload", "Apply", 7, true);
        } else {
            let safe = if self.set.dns == 0 { "Your Windows DNS is not changed" } else { "Encrypted, and only inside Aura" };
            let t = if self.set.dns == 0 { "Using the system DNS" } else { "Using your chosen DNS" };
            self.row_card(c, r, "\u{E72E}", t, safe, r.right - s(18), 0.0);
        }
        y + s(68) + s(10)
    }

    // ---- proxy ----

    fn pick_proxy(&mut self, i: usize) {
        if i == 0 {
            self.set.proxy_mode = 0;
            return;
        }
        // Địa chỉ của nó được gõ trong ô địa chỉ, giống như DNS.
        let pre = if i == 2 { "proxy:socks5://" } else { "proxy:" };
        self.set_edit(pre);
        self.typed = true;
        unsafe {
            let _ = SetFocus(Some(self.edit));
            SendMessageW(self.edit, 0x00B1, Some(WPARAM(99)), Some(LPARAM(99)));
        }
    }

    /// Xử lý nội dung gõ "proxy:host:port:user:pass". Đúng nếu đó thật sự là lệnh proxy.
    pub(super) fn typed_proxy(&mut self, t: &str) -> bool {
        let Some(v) = t.trim().strip_prefix("proxy:") else { return false };
        match store::parse_proxy(v) {
            Some((mode, host, port, user, pass)) => {
                self.set.proxy_mode = mode;
                self.set.proxy_host = host;
                self.set.proxy_port = port;
                self.set.proxy_user = user;
                self.set.proxy_pass = pass;
                self.save_settings();
            }
            None => self
                .modals
                .push(Modal::Msg(tr("A proxy address looks like proxy:host:port:user:pass or proxy:socks5://host:port").into())),
        }
        self.typed = false;
        self.shown_url.1 = "\0".into();
        self.section = 8;
        self.open_page(Page::Settings);
        true
    }

    fn paint_proxy(&mut self, c: &Canvas, x: i32, mut y: i32, w: i32) -> i32 {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let gap = s(12);
        let cards: [(&str, &str, &str); 3] = [
            ("No proxy", "Direct connection, no proxy", "\u{E7F8}"),
            ("HTTP proxy", "HTTP proxy", "\u{E774}"),
            ("SOCKS5 proxy", "SOCKS5 proxy", "\u{E753}"),
        ];
        let tw = (w - 2 * gap) / 3;
        for (i, (name, sub, glyph)) in cards.iter().enumerate() {
            let r = rect(x + i as i32 * (tw + gap), y, tw, s(100));
            let hit = Hit::Set(PROXYKEY, i as u8);
            let on = self.set.proxy_mode as usize == i;
            let g = self.glow(hit);
            if on {
                c.round(&inset(&r, -s(2)), s(18), op(self.ac()));
                c.round(&r, s(16), op(lerp(k.field, k.hover, g * 0.35)));
            } else {
                self.card(c, &r, g);
            }
            self.chip(c, r.left + s(14), r.top + s(30), s(34), glyph);
            if on {
                c.text("\u{E73E}", &rect(r.right - s(38), r.top + s(16), s(28), s(28)), &self.fonts.icon, self.ac(), CENTER);
            }
            let detail = if i > 0 && on && !self.set.proxy_host.is_empty() {
                format!("{}:{}", self.set.proxy_host, self.set.proxy_port)
            } else if i > 0 {
                tr("Not set yet").to_string()
            } else {
                tr(sub).to_string()
            };
            c.text(tr(name), &rect(r.left + s(16), r.top + s(50), tw - s(28), s(24)), &self.fonts.bold, k.text, LEFT);
            c.text(&detail, &rect(r.left + s(16), r.top + s(72), tw - s(28), s(20)), &self.fonts.small, k.dim, LEFT);
            self.hits.push((r, hit));
        }
        y += s(100) + gap;
        let r = rect(x, y, w, s(68));
        self.button_row(c, r, "\u{E70F}", "Set proxy", "Type it in the address bar, for example proxy:host:port:user:pass", "Set proxy", 11, false);
        y += s(68) + gap;
        let r = rect(x, y, w, s(68));
        if self.env.is_some() && engine::proxy_active() != self.set.proxy_url() {
            self.button_row(c, r, "\u{E72C}", "Apply now", "Every open page will reload", "Apply", 7, true);
        } else if self.set.proxy_mode == 0 {
            self.row_card(c, r, "\u{E72E}", "Proxy is off for this profile", "Applies to this profile only", r.right - s(18), 0.0);
        } else {
            self.row_card(c, r, "\u{E72E}", "This profile uses a proxy", "Applies to this profile only", r.right - s(18), 0.0);
        }
        y + s(68) + s(10)
    }

    // ---- trang lỗi ----

    fn paint_error(&mut self, c: &Canvas, title: &str, sub: &str) {
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let a = self.content;
        c.fill(&a, k.page);
        let w = s(620).min(a.right - s(40));
        let x = (a.right - w) / 2;
        let y = ((a.top + a.bottom) / 2 - s(170)).max(a.top + s(16));
        self.card(c, &rect(x, y, w, s(320)), 0.0);
        c.round(&rect(a.right / 2 - s(40), y + s(30), s(80), s(80)), s(26), 0x30 << 24 | self.ac() & 0xffffff);
        c.logo(a.right / 2 - s(24), y + s(46), s(48));
        c.text(tr(title), &rect(x + s(16), y + s(126), w - s(32), s(40)), &self.fonts.head, k.text, CENTER);
        let host = host_of(&self.tabs[self.active].url).to_string();
        c.text(&host, &rect(x + s(16), y + s(166), w - s(32), s(24)), &self.fonts.semi, self.ac(), CENTER);
        c.text(tr(sub), &rect(x + s(16), y + s(192), w - s(32), s(24)), &self.fonts.ui, k.dim, CENTER);
        if self.set.proxy_mode != 0 {
            // Proxy chết là nguyên nhân trắng trang khó đoán nhất: nói rõ ngay tại đây.
            let note = tr("This profile uses a proxy; if the proxy is down, pages will not open");
            c.text(note, &rect(x + s(16), y + s(216), w - s(32), s(24)), &self.fonts.small, self.ac(), CENTER);
        }
        let bw = c.text_width(tr("Try again"), &self.fonts.semi) + s(70);
        let dw = c.text_width(tr("Choose DNS"), &self.fonts.semi) + s(70);
        let l = a.right / 2 - (bw + dw + s(10)) / 2;
        self.pill(c, rect(l, y + s(242), bw, s(42)), "\u{E72C}", "Try again", Hit::Reload, true);
        self.pill(c, rect(l + bw + s(10), y + s(242), dw, s(42)), "\u{E774}", "Choose DNS", Hit::PickDns, false);
    }

    pub(super) fn mode_row(&mut self, c: &Canvas, r: RECT) {
        let sel = self.set.mode.min(2) as usize;
        self.pick_row(c, r, "\u{E706}", "Color mode", "Automatic follows Windows", &["Automatic", "Dark", "Light"], sel, MODE);
    }

    pub(super) fn limit_row(&mut self, c: &Canvas, r: RECT) {
        let sel = LIMITS.iter().position(|v| *v == self.set.mem_limit).unwrap_or(2);
        self.pick_row(c, r, "\u{EC4A}", "Memory limit", "Past the limit, other tabs go to sleep right away", &["Off", "500 MB", "800 MB", "1.5 GB"], sel, LIMIT);
    }

    /// Hàng với lựa chọn dạng đoạn ở bên phải.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_row(&mut self, c: &Canvas, r: RECT, glyph: &str, title: &str, sub: &str, labels: &[&str], sel: usize, key: u8) {
        let right = r.right - self.s(18);
        let l = self.probe(c, right, labels);
        self.row_card(c, r, glyph, title, sub, l, 0.0);
        self.segments(c, right, (r.top + r.bottom) / 2, labels, sel, key);
    }

    /// Mép trái của lựa chọn dạng đoạn mà không vẽ nó.
    pub(super) fn probe(&self, c: &Canvas, right: i32, labels: &[&str]) -> i32 {
        right - self.s(8) - labels.iter().map(|l| c.text_width(tr(l), &self.fonts.semi) + self.s(26)).sum::<i32>()
    }

    pub(super) fn toggle_row(&mut self, c: &Canvas, r: RECT, glyph: &str, title: &str, sub: &str, i: usize) {
        let hit = Hit::Set(TOGGLE, i as u8);
        let right = r.right - self.s(18);
        self.row_card(c, r, glyph, title, sub, right - self.s(50), self.glow(hit));
        self.toggle(c, right, (r.top + r.bottom) / 2, i);
        self.hits.push((r, hit));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn button_row(&mut self, c: &Canvas, r: RECT, glyph: &str, title: &str, sub: &str, label: &str, id: u8, main: bool) {
        let bw = c.text_width(tr(label), &self.fonts.semi) + self.s(40);
        let right = r.right - self.s(18);
        self.row_card(c, r, glyph, title, sub, right - bw, 0.0);
        let cy = (r.top + r.bottom) / 2;
        self.pill(c, rect(right - bw, cy - self.s(18), bw, self.s(36)), "", label, Hit::Set(BUTTON, id), main);
    }

    fn toggle_drive(&mut self) {
        self.set.drive_sync = !self.set.drive_sync;
        if !self.set.drive_sync {
            self.forget_sync(); // quyền Drive cũng bị xóa khỏi máy tính này
        } else if self.refresh.is_some() {
            self.start_sync();
        } else {
            let m = if self.account.is_some() { "Sign out, then sign in again so Google can ask for Drive access." } else { "Sync starts after you sign in with Google." };
            self.modals.push(Modal::Msg(tr(m).into()));
        }
    }

    pub(super) fn set_option(&mut self, key: u8, v: u8) {
        let i = v as usize;
        match key {
            WALL if i < scene::NAMES.len() => self.handle(Ev::Wallpaper(format!("theme:{i}"))),
            WALL if i == scene::NAMES.len() => self.handle(Ev::Wallpaper("grad".into())),
            WALL => self.modals.push(Modal::PickImage),
            ACCENT => {
                self.set.accent = i.min(THEMES.len() - 1);
                self.apply_mode();
            }
            DNSKEY => self.pick_dns(i),
            PROXYKEY => self.pick_proxy(i),
            MODE => {
                self.set.mode = v;
                self.apply_mode();
            }
            SLEEP => self.set.sleep_secs = SLEEPS[i.min(3)],
            DISCARD => self.set.discard_min = DISCARDS[i.min(3)],
            LIMIT => self.set.mem_limit = LIMITS[i.min(3)],
            BURN => self.set.burn_min = BURNS[i.min(3)],
            LANG => {
                self.set.lang = i.min(lang::LANGS.len() - 1);
                lang::set(self.set.lang);
            }
            ENGINE => self.set.engine = i.min(ENGINES.len() + self.set.custom_engines.len() - 1),
            SHIELDMODE => {
                let m = v.min(1);
                if m != self.set.shield_mode {
                    self.set.shield_mode = m;
                    // Danh tính/UA ở tầng máy web chỉ đổi khi máy khởi động lại.
                    if self.env.is_some() {
                        self.modals.push(Modal::AskEngineRestart);
                    }
                }
            }
            DENSITY => self.set.density = v.min(2),
            CORNERK => self.set.corner = v.min(2),
            FONTK => {
                self.set.font_scale = v.min(2);
                self.fonts = Fonts::scaled(self.dpi, self.set.font_scale);
                self.set_edit_font();
            }
            WALLDIM => self.set.wall_dim = v.min(2),
            WALLBLUR => self.set.wall_blur = v.min(2),
            HOMELAYOUT => self.set.home_layout = v.min(2),
            AUTOSTART => {
                self.set.auto_start_hour = 5 + v.min(3);
                self.apply_mode();
            }
            AUTOEND => {
                self.set.auto_end_hour = 17 + v.min(3);
                self.apply_mode();
            }
            STARTUP => {
                self.set.startup_mode = v.min(2);
                self.set.restore = self.set.startup_mode == 0;
            }
            PAGEZOOM => {
                self.set.page_zoom = [0.8, 0.9, 1.0, 1.1, 1.25][i.min(4)];
                let active = self.active;
                self.apply_zoom(active);
            }
            TOGGLE2 => match i {
                0 => self.set.online_suggest = !self.set.online_suggest,
                1 => self.set.privacy_shield = !self.set.privacy_shield,
                2 => self.set.block_3p_cookies = !self.set.block_3p_cookies,
                3 => self.set.https_upgrade = !self.set.https_upgrade,
                4 => self.set.fingerprint_guard = !self.set.fingerprint_guard,
                5 => self.set.widget_clock = !self.set.widget_clock,
                6 => self.set.widget_shortcuts = !self.set.widget_shortcuts,
                7 => self.set.widget_tasks = !self.set.widget_tasks,
                8 => self.set.widget_notes = !self.set.widget_notes,
                9 => self.set.widget_news = !self.set.widget_news,
                11 => self.set.clear_on_close = !self.set.clear_on_close,
                12 => {
                    self.set.pw_offer = !self.set.pw_offer;
                    self.pw_cfg_changed();
                }
                13 => {
                    self.set.pw_autofill = !self.set.pw_autofill;
                    self.pw_cfg_changed();
                }
                14 => self.pw_btn(5),
                15 => self.set.widget_greeting = !self.set.widget_greeting,
                16 => self.set.widget_search = !self.set.widget_search,
                17 => self.set.dl_ask = !self.set.dl_ask,
                18 => {
                    self.set.hw_accel = !self.set.hw_accel;
                    engine::set_hw_accel(self.set.hw_accel);
                    if self.env.is_some() {
                        self.modals.push(Modal::AskEngineRestart);
                    }
                }
                19 => self.set.bg_mode = !self.set.bg_mode,
                20 => self.set.filter_update = !self.set.filter_update,
                21 => self.set.favicon_fetch = !self.set.favicon_fetch,
                22 => {
                    self.set.mouse_gestures = !self.set.mouse_gestures;
                    engine::set_gesture_cfg(self.set.mouse_gestures, self.set.super_drag);
                    for t in &self.tabs {
                        if let Some(v) = &t.view {
                            v.gesture_script_sync();
                        }
                    }
                }
                23 => {
                    self.set.super_drag = !self.set.super_drag;
                    engine::set_gesture_cfg(self.set.mouse_gestures, self.set.super_drag);
                    for t in &self.tabs {
                        if let Some(v) = &t.view {
                            v.gesture_script_sync();
                        }
                    }
                }
                _ => {
                    self.set.auto_time_mode = !self.set.auto_time_mode;
                    if self.set.auto_time_mode {
                        let hour = unsafe { GetLocalTime() }.wHour as u8;
                        self.set.mode = if (self.set.auto_start_hour..self.set.auto_end_hour.max(self.set.auto_start_hour + 1)).contains(&hour) { 2 } else { 1 };
                        self.apply_mode();
                    }
                }
            },
            TOGGLE => match i {
                0 => {
                    self.set.adblock = !self.set.adblock;
                    engine::ADBLOCK.set(self.set.adblock);
                }
                1 => self.set.bookmark_bar = !self.set.bookmark_bar,
                2 => self.set.restore = !self.set.restore,
                3 => self.set.live_wall = !self.set.live_wall,
                5 => self.set.side_tabs = !self.set.side_tabs,
                8 => self.set.bar_home = !self.set.bar_home,
                9 => self.set.side_slim = !self.set.side_slim,
                7 => self.toggle_drive(),
                6 => {
                    self.set.ram_cache = !self.set.ram_cache;
                    if self.env.is_some() && self.set.ram_cache != self.lean {
                        self.modals.push(Modal::AskEngineRestart);
                    }
                }
                _ => self.set.updates = !self.set.updates,
            },
            _ => match i {
                0 => self.modals.push(Modal::ConfirmClearHistory),
                1 => self.modals.push(Modal::ConfirmClearData),
                2 => self.open_page(Page::Memory),
                3 => {
                    let _ = std::process::Command::new("explorer.exe").arg(&self.dir).spawn();
                }
                4 => self.command(Cmd::Burn),
                6 => self.intro_start(),
                7 => self.restart_engine(),
                8 => {
                    if let Err(e) = crate::shell::ask_default() {
                        self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Windows settings could not be opened."))));
                    }
                }
                9 => self.modals.push(Modal::ImportMenu),
                10 => self.modals.push(Modal::ExportMarks),
                11 => self.pick_proxy(if self.set.proxy_mode == 2 { 2 } else { 1 }),
                12 => self.modals.push(Modal::ProfileMenu),
                13 => self.open_page(Page::Bookmarks),
                14 => {
                    self.section = 0;
                    self.open_page(Page::Settings);
                }
                15 => self.update_filters(),
                30 => {
                    if let Some(code) = super::aurasync::new_code() {
                        let _ = crate::shell::copy_text(&code);
                        self.enable_aura_sync(code.clone());
                        self.modals.push(Modal::Msg(format!(
                            "{}\n\n{code}\n\n{}",
                            tr("Your Aura sync code (copied):"),
                            tr("Keep this code somewhere safe and enter it in Aura on your other device. Anyone with the code can read the synced data; if you lose it, the synced copy cannot be recovered.")
                        )));
                    }
                }
                31 => {
                    self.set_edit("sync:");
                    self.typed = true;
                    unsafe {
                        let _ = SetFocus(Some(self.edit));
                        SendMessageW(self.edit, 0x00B1, Some(WPARAM(99)), Some(LPARAM(99)));
                    }
                }
                32 => {
                    self.last_sync = Some(Instant::now());
                    self.start_aura_sync();
                }
                33 => {
                    if let Some(code) = self.aura_code.clone() {
                        let _ = crate::shell::copy_text(&code);
                        self.modals.push(Modal::Msg(format!(
                            "{}\n\n{code}\n\n{}",
                            tr("Your Aura sync code (copied):"),
                            tr("Keep this code somewhere safe and enter it in Aura on your other device. Anyone with the code can read the synced data; if you lose it, the synced copy cannot be recovered.")
                        )));
                    }
                }
                34 => self.disable_aura_sync(),
                40 => self.open_page(Page::Passwords),
                41 => self.open_page(Page::Reading),
                42 => self.modals.push(Modal::ShotMenu),
                43 => { crate::shell::copy_text("666799979"); }
                44 => self.handle(Ev::CustomColor),
                45 => self.handle(Ev::ThemeExport),
                46 => self.modals.push(Modal::PickThemeFile),
                47 => self.modals.push(Modal::ClearDialog),
                48 => self.open_form(super::pw::FORM_ENGINE, "Thêm công cụ tìm kiếm".into(), "Địa chỉ tìm kiếm dùng {} thay cho từ khóa, ví dụ https://example.com/search?q={}".into(), vec![("Tên công cụ".into(), String::new(), false), ("Địa chỉ tìm kiếm".into(), "https://example.com/search?q={}".into(), false)], vec!["Hủy", "Thêm"]),
                49 => {
                    if self.set.engine >= ENGINES.len() {
                        let idx = self.set.engine - ENGINES.len();
                        if idx < self.set.custom_engines.len() {
                            self.set.custom_engines.remove(idx);
                        }
                        self.set.engine = 0;
                        self.save_settings();
                    }
                }
                50 => { let u = self.set.startup_url.clone(); self.open_form(super::pw::FORM_STARTUP_URL, "Trang khởi động".into(), "Aura mở trang này mỗi khi khởi động".into(), vec![("Địa chỉ trang".into(), u, false)], vec!["Hủy", "Lưu"]) }
                51 => self.modals.push(Modal::PickDownloadDir),
                52 => self.open_page(Page::Downloads),
                53 => self.open_page(Page::Apps),
                54 => self.modals.push(Modal::ConfirmReset),
                55 => self.handle(Ev::CheckUpdate),
                56 => self.handle(Ev::Go("https://github.com/uservkt2006/aura-browser".into())),
                57 => self.open_bg_form(false),
                58 => self.open_bg_form(true),
                59 => {
                    self.set_custom_bg(false, None);
                    self.set_custom_bg(true, None);
                    self.toast("Đã đặt lại màu nền về Aura Pearl mặc định.".into());
                }
                60 => self.open_page(Page::Privacy),
                20..=27 => {
                    if let Some(url) = HOME_LINKS.with(|l| l.borrow().get(i - 20).cloned()) {
                        if !url.is_empty() {
                            self.handle(Ev::Go(url));
                        }
                    }
                }
                _ => self.handle(Ev::Douse),
            },
        }
        if key != BUTTON {
            self.save_settings();
        }
    }

    // ---- lịch sử, dấu trang, bộ nhớ ----

    fn paint_list(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let page = self.tabs[self.active].page;
        let w = s(860).min(area.right - s(40));
        let x = (area.right - w) / 2;
        let rh = s(64);
        let n = self.row_count();
        self.scroll_max = (s(150) + n as i32 * rh + s(20) - (area.bottom - area.top)).max(0);
        let y0 = area.top + s(20) - self.scroll;
        let hero = rect(x, y0, w, s(104));
        let (glyph, sub) = match page {
            Page::History => ("\u{E81C}", trf("{} visits saved on this computer", &[&n])),
            Page::Bookmarks if self.open_dir().is_empty() => ("\u{E735}", trf("{} saved sites", &[&self.marks.iter().filter(|m| !store::is_placeholder(m)).count()])),
            Page::Bookmarks => ("\u{E8B7}", trf("{} saved sites", &[&(n - 1)])),
            _ => ("\u{E950}", trf("Total {} MB  ·  updates by itself", &[&self.mem_total()])),
        };
        let head = match page {
            Page::Bookmarks if !self.open_dir().is_empty() => self.open_dir().to_string(),
            _ => tr(page.info().map_or("", |p| p.2)).to_string(),
        };
        self.hero(&c, hero, &head, &sub, glyph);
        let marks = if page == Page::Bookmarks { self.mark_rows() } else { Vec::new() };
        if page == Page::History && n > 0 {
            let bw = c.text_width(tr("Clear all"), &self.fonts.semi) + s(62);
            self.pill(&c, rect(hero.right - s(168) - bw, y0 + s(33), bw, s(38)), "\u{E74D}", "Clear all", Hit::ClearHistory, false);
        } else if page == Page::Bookmarks {
            let bw = c.text_width(tr("Add"), &self.fonts.semi) + s(62);
            self.pill(&c, rect(hero.right - s(28) - bw, y0 + s(33), bw, s(38)), "\u{E710}", "Add", Hit::AddMark, true);
        }
        let y1 = y0 + s(120);
        if n == 0 {
            let m = if page == Page::History { tr("No history yet") } else { tr("No bookmarks yet. Click the star in the address bar to add one.") };
            self.empty(&c, rect(x, y1, w, s(160)), glyph, m);
        }
        let first = ((area.top - y1) / rh).max(0) as usize;
        for i in first..n {
            let y = y1 + i as i32 * rh;
            if y > area.bottom {
                break;
            }
            let (title, sub, right, del) = self.row(i);
            let r = rect(x, y, w, rh - s(8));
            let g = self.glow(Hit::Row(i)).max(self.glow(Hit::RowDel(i)));
            self.card(&c, &r, if page == Page::Memory { 0.0 } else { g });
            if page != Page::Memory {
                self.hits.push((r, Hit::Row(i)));
            }
            let cy = (r.top + r.bottom) / 2;
            let mut end = r.right - s(16);
            let mut l = x + s(18);
            if page == Page::Memory {
                self.chip(&c, l, cy, s(34), if i == 0 { "\u{E72E}" } else { "\u{E950}" });
                l += s(48);
                let max = self.mem.iter().map(|m| m.1).max().unwrap_or(1).max(1);
                let full = s(240).min(w / 3);
                let bar = rect(end - s(84) - full, cy - s(4), full, s(8));
                c.round(&bar, s(4), op(k.hover));
                let bw = (full as u64 * self.mem[i].1 / max) as i32;
                c.round(&rect(bar.left, bar.top, bw.max(s(8)), s(8)), s(4), op(self.ac()));
                c.text(&right, &rect(end - s(78), r.top, s(78), r.bottom - r.top), &self.fonts.semi, k.text, RIGHT);
                end = bar.left - s(12);
            } else {
                match marks.get(i) {
                    Some(e) => self.mark_badge(&c, *e, l, cy - s(13), s(26)),
                    None => self.badge(&c, &sub, &title, l, cy - s(13), s(26), self.icons.get(host_of(&sub))),
                }
                l += s(42);
                if del {
                    let d = rect(end - s(32), cy - s(16), s(32), s(32));
                    let v = self.glow(Hit::RowDel(i));
                    if v > 0.0 {
                        c.round(&d, s(10), ((v * 255.0) as u32) << 24 | 0xb3543f);
                    }
                    if g > 0.0 {
                        c.text("\u{E74D}", &d, &self.fonts.icon, lerp(k.dim, 0xffffff, v), CENTER);
                    }
                    self.hits.push((d, Hit::RowDel(i)));
                    end -= s(42);
                }
                if !right.is_empty() {
                    let tw = c.text_width(&right, &self.fonts.small) + s(4);
                    c.text(&right, &rect(end - tw, r.top, tw, r.bottom - r.top), &self.fonts.small, k.dim, RIGHT);
                    end -= tw + s(12);
                }
            }
            let title = if title.is_empty() { &sub } else { &title };
            if sub.is_empty() {
                c.text(title, &RECT { left: l, top: r.top, right: end, bottom: r.bottom }, &self.fonts.bold, k.text, LEFT);
            } else {
                c.text(title, &RECT { left: l, top: cy - s(21), right: end, bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
                c.text(&sub, &RECT { left: l, top: cy, right: end, bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
            }
        }
    }

    pub fn paint_suggest(&self, dc: HDC) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.popup, &mut r) };
        let buf = Surface::new(dc, r.right, r.bottom);
        let k = self.col();
        let c = Canvas::new(buf.dc);
        c.fill(&r, k.field);
        let ac = self.ac();
        // Trượt xuống + mờ dần 180ms mỗi khi truy vấn/số dòng đổi.
        let key = format!("{}|{}", self.sugg_query, self.sugg.len());
        let p = sugg_progress(&key);
        let dy = ((1.0 - p) * self.s(6) as f32) as i32;
        let h = self.s(40);
        let query = self.sugg_query.trim();
        for (i, b) in self.sugg.iter().enumerate() {
            let y = i as i32 * h + dy;
            let sel = i as i32 == self.sugg_sel;
            if sel {
                // Dòng chọn Aura Pearl: nền điểm nhấn rất nhạt, viền tóc.
                let row = rect(self.s(4), y + self.s(2), r.right - self.s(8), h - self.s(4));
                c.round(&row, self.s(10), 0x2b << 24 | ac & 0xffffff);
                c.ring(&row, self.s(10), 1, 0x45 << 24 | ac & 0xffffff, 0x45 << 24 | ac & 0xffffff);
            }
            // Chip biểu tượng bên trái.
            let chip = rect(self.s(10), y + self.s(6), self.s(28), self.s(28));
            match b.kind {
                0 => {
                    c.round(&chip, self.s(9), op(ac));
                    c.text("\u{E721}", &chip, &self.fonts.icon, self.on_ac(), CENTER);
                }
                4 => {
                    // Marker Google: vòng trắng, chữ G xanh Google.
                    c.round(&chip, self.s(14), op(0xffffff));
                    c.ring(&chip, self.s(14), 1, op(lerp(k.hover, 0x4285f4, 0.45)), op(lerp(k.hover, 0xea4335, 0.35)));
                    c.text("G", &chip, &self.fonts.bold, 0x4285f4, CENTER);
                }
                _ => {
                    if self.icons.get(host_of(&b.url)).is_some() {
                        self.badge(&c, &b.url, &b.title, chip.left + self.s(6), chip.top + self.s(6), self.s(16), self.icons.get(host_of(&b.url)));
                    } else {
                        c.round(&chip, self.s(9), 0x2e << 24 | ac & 0xffffff);
                        let g = match b.kind { 1 => "\u{E734}", 3 => "\u{E8A7}", _ => "\u{E81C}" };
                        c.text(g, &chip, &self.fonts.icon, ac, CENTER);
                    }
                }
            }
            // Nhãn nguồn bên phải.
            let tag = match b.kind {
                1 => tr("Bookmarks"),
                2 => tr("History"),
                3 => tr("Open tab"),
                4 => "Google",
                _ => "",
            };
            let tag_w = if tag.is_empty() { 0 } else { c.text_width(tag, &self.fonts.small) + self.s(18) };
            if !tag.is_empty() {
                c.text(tag, &RECT { left: r.right - tag_w, top: y, right: r.right - self.s(12), bottom: y + h }, &self.fonts.small, k.dim, RIGHT);
            }
            let x = self.s(48);
            let w = (r.right - x - self.s(10) - tag_w).max(self.s(40));
            let sub = match b.kind {
                4 if b.sub == "Google" => String::new(),
                1 | 2 | 3 => host_of(&b.url).to_string(),
                _ => b.sub.clone(),
            };
            let (ty, th) = if sub.is_empty() { (y + self.s(2), h - self.s(4)) } else { (y + self.s(3), self.s(18)) };
            if b.kind == 4 && !query.is_empty() && b.title.len() > query.len()
                && b.title.is_char_boundary(query.len())
                && b.title[..query.len()].eq_ignore_ascii_case(query)
            {
                // Phần đã gõ thường, phần Google hoàn thiện in đậm.
                let (pre, rest) = b.title.split_at(query.len());
                let pw = c.text_width(pre, &self.fonts.ui);
                c.text(pre, &rect(x, ty, pw + self.s(2), th), &self.fonts.ui, k.dim, LEFT);
                c.text(rest, &rect(x + pw, ty, (w - pw).max(0), th), &self.fonts.bold, k.text, LEFT);
            } else {
                c.text(&b.title, &rect(x, ty, w, th), if sel || b.kind == 0 { &self.fonts.bold } else { &self.fonts.ui }, k.text, LEFT);
            }
            if !sub.is_empty() {
                c.text(&sub, &rect(x, y + self.s(21), w, self.s(16)), &self.fonts.small, k.dim, LEFT);
            }
        }
        if p < 1.0 {
            c.shade(&r, (((1.0 - p) * 190.0) as u32) << 24 | (k.field & 0xffffff));
        }
        buf.copy_to(dc, 0, 0);
    }

    // ---- menu và hộp thoại ----

    /// Biến yêu cầu menu/hộp thoại thành cửa sổ tự tạo; phần còn lại được trả về hàng đợi.
    pub(super) fn flush_modals(&mut self) {
        for m in std::mem::take(&mut self.modals) {
            let item = |glyph, text: &str, key, ev| Item { look: Look::Row, glyph, text: tr(text).into(), key, on: false, ev };
            let cmd = |glyph, text: &str, key, c| Item { look: Look::Row, glyph, text: tr(text).into(), key, on: false, ev: Some(Ev::Cmd(c)) };
            let sep = || Item { look: Look::Row, glyph: "", text: String::new(), key: "", on: false, ev: None };
            match m {
                Modal::MainMenu => {
                    let asleep = self.tabs.iter().filter(|t| t.view.as_ref().is_some_and(|v| v.suspended)).count();
                    let info = trf("{} MB used  ·  {} tabs, {} asleep", &[&self.mem_total(), &self.tabs.len(), &asleep]);
                    let t = &self.tabs[self.active];
                    let zoom = t.view.as_ref().filter(|_| t.page == Page::Web).map(|v| v.zoom_now());
                    let tile = |glyph, text: &str, c| Item { look: Look::Tile, ..cmd(glyph, text, "", c) };
                    let step = |glyph, text: &str, c| Item { look: Look::Zoom, ev: zoom.map(|_| Ev::Cmd(c)), ..item(glyph, text, "", None) };
                    let v = vec![
                        Item { look: Look::Banner, ..item("", &info, "", None) },
                        tile("\u{E710}", "New tab", Cmd::NewTab),
                        tile("\u{E916}", "Temporary tab", Cmd::Burn),
                        tile("\u{E727}", "Private", Cmd::Private),
                        tile("\u{E740}", "Full screen", Cmd::Fullscreen),
                        step("\u{E738}", "", Cmd::ZoomOut),
                        step("", &format!("{:.0}%", zoom.unwrap_or(1.0) * 100.0), Cmd::ZoomReset),
                        step("\u{E710}", "", Cmd::ZoomIn),
                        cmd("\u{E81C}", "History", "Ctrl+H", Cmd::History),
                        cmd("\u{E734}", "Bookmarks", "Ctrl+Shift+O", Cmd::Bookmarks),
                        cmd("\u{E896}", "Downloads", "Ctrl+J", Cmd::Downloads),
                        cmd("\u{EA86}", "Extensions", "", Cmd::Extensions),
                        cmd("\u{E7A7}", "Reopen closed tab", "Ctrl+Shift+T", Cmd::Reopen),
                        cmd("\u{E8A7}", "Picture-in-picture", "Alt+P", Cmd::Pip),
                        cmd("\u{E736}", "Reader mode", "", Cmd::Reader),
                        cmd("\u{F2B7}", if t.translated { "Show original" } else { "Translate page" }, "Alt+T", Cmd::Translate),
                        cmd("\u{E749}", "Print", "Ctrl+P", Cmd::Print),
                        sep(),
                        cmd("\u{E71D}", "Ứng dụng web đã cài", "", Cmd::Apps),
                        cmd("\u{E896}", "Install app…", "", Cmd::InstallApp),
                        cmd("\u{E734}", if self.set.bookmark_bar { "Ẩn thanh dấu trang" } else { "Hiển thị thanh dấu trang" }, "Ctrl+Shift+B", Cmd::ToggleBar),
                        cmd("\u{E74D}", "Xóa dữ liệu duyệt web…", "", Cmd::ClearDataDlg),
                        cmd("\u{E72E}", "Mật khẩu", "", Cmd::Passwords),
                        cmd("\u{E736}", "Đọc sau", "", Cmd::Reading),
                        cmd("\u{E734}", "Lưu trang này để đọc sau", "Ctrl+Shift+L", Cmd::SaveReading),
                        item("\u{E722}", "Chụp màn hình", "Ctrl+Shift+S", Some(Ev::ShotMenuOpen)),
                        cmd("\u{EA3B}", "Nhóm tab hiện tại", "Ctrl+Shift+G", Cmd::GroupTab),
                        sep(),
                        cmd("\u{E950}", "Memory usage", "", Cmd::Memory),
                        item("\u{E771}", "Accent color", "", Some(Ev::Section(0))),
                        cmd("\u{E713}", "Settings", "", Cmd::Settings),
                        item("\u{E77B}", "Profile", "", Some(Ev::ProfileMenu)),
                        cmd("\u{E7E8}", "Exit", "", Cmd::Quit),
                    ];
                    self.open_menu(v, 324, 1, Some(Hit::Menu));
                }
                Modal::ProfileMenu => {
                    let cur = self.current_profile();
                    let row = |name: String, on: bool, ev| Item { look: Look::Row, glyph: "\u{E77B}", text: name, key: "", on, ev: Some(ev) };
                    let mut v = vec![
                        Item { look: Look::Banner, ..item("", "Each profile has its own bookmarks, history, and account", "", None) },
                        row(tr("Main").to_string(), cur == "default", Ev::SwitchProfile("default".into())),
                    ];
                    for p in crate::store::profiles() {
                        let on = cur == p;
                        v.push(row(p.clone(), on, Ev::SwitchProfile(p)));
                    }
                    v.push(sep());
                    v.push(item("\u{E710}", "New profile…", "", Some(Ev::NewProfile)));
                    self.open_menu(v, 260, 9, None);
                }
                Modal::ShieldPanel => {
                    let t = &self.tabs[self.active];
                    let host = store::host_of(&t.url).to_ascii_lowercase();
                    let n = engine::blocked_for(t.id);
                    let eff = engine::effective_shield(&host);
                    let has_override = self.set.shield_sites.contains_key(&host);
                    let row = |glyph, text: String, on: bool, action: u8| Item {
                        look: Look::Row, glyph, text, key: "", on, ev: Some(Ev::ShieldSite(action)),
                    };
                    let state = |on: bool| if on { tr("On") } else { tr("Turn off") };
                    let mut v = vec![
                        Item { look: Look::Banner, ..item("\u{EA18}",
                            &trf("Aura Shields · {} · {} blocked", &[&host, &n]), "", None) },
                        row("\u{E72E}", trf("Shields for this site: {}", &[&state(eff.0)]), eff.0, 0),
                        row("\u{EA18}", trf("Block ads and trackers: {}", &[&state(eff.1)]), eff.1, 1),
                        row("\u{E894}", trf("Block third-party cookies: {}", &[&state(eff.2)]), eff.2, 2),
                        row("\u{E72E}", trf("Upgrade to HTTPS: {}", &[&state(eff.3)]), eff.3, 3),
                        row("\u{E77B}", trf("Anti-fingerprinting: {}", &[&if eff.4 == 1 { "Farbling" } else { "Chuẩn" }]), eff.4 == 1, 4),
                        sep(),
                    ];
                    if has_override {
                        v.push(row("\u{E72C}", tr("Reset this site to defaults").into(), false, 5));
                    }
                    v.push(item("\u{E713}", "Global Shields settings", "", Some(Ev::Section(3))));
                    self.open_menu(v, 340, 15, Some(Hit::ShieldPanel));
                }
                Modal::Meter => {
                    let n = self.sleepable();
                    let limit = if self.set.mem_limit == 0 { tr("no limit").to_string() } else { trf("limit {} MB", &[&self.set.mem_limit]) };
                    let v = vec![
                        item("", &trf("{} MB used, {}", &[&self.mem_total(), &limit]), "", None),
                        sep(),
                        item("\u{E708}", &if n > 0 { trf("Sleep {} other tabs", &[&n]) } else { "Sleep other tabs".into() }, "", Some(Ev::Douse)),
                        cmd("\u{E950}", "Memory details", "", Cmd::Memory),
                        item("\u{E713}", "Set the memory limit", "", Some(Ev::Section(2))),
                    ];
                    self.open_menu(v, 280, 2, Some(Hit::Meter));
                }
                Modal::TabMenu(id, muted) => {
                    let mut v = vec![
                        item("\u{E8C8}", "Duplicate tab", "", Some(Ev::Duplicate(id))),
                        item(if muted { "\u{E767}" } else { "\u{E74F}" }, if muted { "Unmute tab" } else { "Mute tab" }, "", Some(Ev::Mute(id))),
                    ];
                    if self.index(id).is_some_and(|i| self.tabs[i].burn.is_some()) {
                        v.push(item("\u{E916}", "Extend temporary tab time", "", Some(Ev::Refuel(id))));
                    }
                    let pinned = self.index(id).is_some_and(|i| self.tabs[i].pinned);
                    v.push(item(if pinned { "\u{E77A}" } else { "\u{E718}" }, if pinned { "Unpin tab" } else { "Pin tab" }, "", Some(Ev::Pin(id))));
                    v.push(item("\u{EA3B}", "Nhóm tab", "Ctrl+Shift+G", Some(Ev::GroupMenu(id))));
                    v.push(item("\u{E734}", "Thêm dấu trang cho tab này", "Ctrl+D", Some(Ev::BookmarkTab(id))));
                    v.push(sep());
                    v.push(item("\u{E711}", "Close tab", "Ctrl+W", Some(Ev::CloseTab(id))));
                    v.push(item("\u{E8BB}", "Close other tabs", "", Some(Ev::CloseOthers(id))));
                    self.open_menu(v, 260, 3, None);
                }
                Modal::GroupMenu(id) => {
                    let cur = self.index(id).map_or(0, |i| self.tabs[i].group);
                    let mut v = vec![item("\u{E710}", "Nhóm mới", "", Some(Ev::NewGroup(id)))];
                    for (gi, grp) in self.groups.iter().enumerate() {
                        let gid = gi as u8 + 1;
                        v.push(Item { look: Look::Row, glyph: "\u{EA3B}", text: grp.name.clone(), key: "", on: cur == gid, ev: Some(Ev::Group(id, gid)) });
                    }
                    if cur != 0 {
                        let collapsed = self.groups.get(cur as usize - 1).is_some_and(|g| g.collapsed);
                        let color = self.groups.get(cur as usize - 1).map_or(0, |g| g.color);
                        v.push(sep());
                        v.push(item("\u{E8AC}", "Đổi tên nhóm", "", Some(Ev::RenameGroup(cur))));
                        v.push(item(if collapsed { "\u{E710}" } else { "\u{E738}" }, if collapsed { "Mở nhóm" } else { "Thu gọn nhóm" }, "", Some(Ev::Collapse(cur))));
                        for (n, name) in ["Đỏ", "Cam", "Vàng", "Xanh lá", "Xanh dương", "Tím"].iter().enumerate() {
                            let c = n as u8 + 1;
                            v.push(Item { look: Look::Row, glyph: "\u{EA3B}", text: tr(name).to_string(), key: "", on: color == c, ev: Some(Ev::Recolor(cur, c)) });
                        }
                        v.push(sep());
                        v.push(item("\u{E711}", "Đưa tab ra khỏi nhóm", "", Some(Ev::Group(id, 0))));
                        v.push(item("\u{E711}", "Bỏ nhóm tất cả", "", Some(Ev::UngroupAll(cur))));
                        v.push(item("\u{E8BB}", "Đóng cả nhóm", "", Some(Ev::CloseGroup(cur))));
                    }
                    self.open_menu(v, 240, 3, None);
                }
                Modal::MarkMenu(i) => {
                    let Some(b) = self.marks.get(i).cloned() else { continue };
                    let dir = b.folder.clone();
                    let can_paste = self.mark_clip.is_some() || crate::shell::clipboard_text().is_some_and(|t| t.starts_with("http"));
                    let paste = if can_paste { Some(Ev::MarkPaste(dir.clone())) } else { None };
                    let v = vec![
                        item("\u{E8A7}", "Mở", "", Some(Ev::MarkOpen(i, 0))),
                        item("\u{E710}", "Mở trong tab mới", "", Some(Ev::MarkOpen(i, 1))),
                        item("\u{E8A7}", "Mở trong cửa sổ mới", "", Some(Ev::MarkOpen(i, 2))),
                        item("\u{E727}", "Mở trong cửa sổ riêng tư", "", Some(Ev::MarkOpen(i, 3))),
                        item("\u{EA3B}", "Mở trong nhóm tab mới", "", Some(Ev::MarkOpen(i, 4))),
                        sep(),
                        item("\u{E8AC}", "Sửa…", "", Some(Ev::MarkEdit(i))),
                        item("\u{E8C6}", "Cắt", "Ctrl+X", Some(Ev::MarkClip(i, true))),
                        item("\u{E8C8}", "Sao chép", "Ctrl+C", Some(Ev::MarkClip(i, false))),
                        Item { look: Look::Row, glyph: "\u{E77F}", text: tr("Paste").into(), key: "Ctrl+V", on: false, ev: paste },
                        item("\u{E8DE}", "Move to folder", "", Some(Ev::MoveMenu(i))),
                        sep(),
                        item("\u{E74D}", "Xóa", "", Some(Ev::DelBookmark(i))),
                        sep(),
                        item("\u{E710}", "Thêm trang…", "", Some(Ev::AddPageHere(dir.clone()))),
                        item("\u{E8F4}", "Thêm thư mục…", "", Some(Ev::AddFolderHere(dir.clone()))),
                        cmd("\u{E734}", "Mở trình quản lý dấu trang", "Ctrl+Shift+O", Cmd::Bookmarks),
                        cmd("\u{E734}", if self.set.bookmark_bar { "Ẩn thanh dấu trang" } else { "Hiển thị thanh dấu trang" }, "Ctrl+Shift+B", Cmd::ToggleBar),
                        item("\u{E8CB}", "Sắp xếp theo tên", "", Some(Ev::MarkSort(dir))),
                    ];
                    self.open_menu(v, 300, 4, None);
                }
                Modal::MoveMenu(i) => {
                    let Some(here) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let mut names: Vec<&String> = self.marks.iter().map(|m| &m.folder).filter(|f| !f.is_empty()).collect();
                    names.sort();
                    names.dedup();
                    let row = |glyph, text: String, on, ev| Item { look: Look::Row, glyph, text, key: "", on, ev: Some(ev) };
                    let mut v: Vec<Item> = names.into_iter().take(FOLDER_SHOW).map(|f| row("\u{E8B7}", f.clone(), *f == here, Ev::MoveMark(i, f.clone()))).collect();
                    if !v.is_empty() {
                        v.push(sep());
                    }
                    v.push(item("\u{E8F4}", "New folder…", "", Some(Ev::FolderNew(i))));
                    if !here.is_empty() {
                        v.push(item("\u{E711}", "Remove from folder", "", Some(Ev::MoveMark(i, String::new()))));
                    }
                    self.open_menu(v, 250, 9, None);
                }
                Modal::FolderList(i) => {
                    let Some(f) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let all: Vec<&Bookmark> = self.marks.iter().filter(|m| m.folder == f && !store::is_placeholder(m)).collect();
                    let row = |glyph, text: String, ev| Item { look: Look::Row, glyph, text, key: "", on: false, ev: Some(ev) };
                    let mut v: Vec<Item> = all.iter().take(FOLDER_SHOW).map(|m| row("", m.title.clone(), Ev::OpenMark(m.url.clone()))).collect();
                    v.push(sep());
                    v.push(row("\u{E8B7}", trf("See all ({})", &[&all.len()]), Ev::MarkDir(f.clone())));
                    self.open_menu(v, 290, 10, Some(Hit::Folder(i)));
                }
                Modal::MoreMarks(n) => {
                    // Nhiều nhất mức vừa màn hình; phần còn lại qua trang Dấu trang.
                    let room = (unsafe { GetSystemMetrics(SM_CYFULLSCREEN) } / self.s(38) - 4).clamp(5, 30) as usize;
                    let row = |glyph, text: String, ev| Item { look: Look::Row, glyph, text, key: "", on: false, ev: Some(ev) };
                    let mut v: Vec<Item> = entries(&self.marks, "").into_iter().skip(n).take(room).filter_map(|e| match e {
                        Entry::Mark(i) => Some(row("", self.marks[i].title.clone(), Ev::OpenMark(self.marks[i].url.clone()))),
                        Entry::Folder(i, _) => Some(row("\u{E8B7}", self.marks[i].folder.clone(), Ev::MarkDir(self.marks[i].folder.clone()))),
                        Entry::Up => None,
                    }).collect();
                    v.push(sep());
                    v.push(cmd("\u{E734}", "All bookmarks", "Ctrl+Shift+O", Cmd::Bookmarks));
                    self.open_menu(v, 300, 12, Some(Hit::MoreMarks(n)));
                }
                Modal::FolderMenu(i) => {
                    let Some(f) = self.marks.get(i).map(|m| m.folder.clone()) else { continue };
                    let can_paste = self.mark_clip.is_some() || crate::shell::clipboard_text().is_some_and(|t| t.starts_with("http"));
                    let paste = if can_paste { Some(Ev::MarkPaste(f.clone())) } else { None };
                    let v = vec![
                        item("\u{E8A7}", "Mở tất cả", "", Some(Ev::FolderOpenMode(f.clone(), 1))),
                        item("\u{E8A7}", "Mở tất cả trong cửa sổ mới", "", Some(Ev::FolderOpenMode(f.clone(), 2))),
                        item("\u{E727}", "Mở tất cả trong cửa sổ riêng tư", "", Some(Ev::FolderOpenMode(f.clone(), 3))),
                        item("\u{EA3B}", "Mở tất cả trong nhóm tab mới", "", Some(Ev::FolderOpenMode(f.clone(), 4))),
                        sep(),
                        item("\u{E8AC}", "Đổi tên…", "", Some(Ev::FolderRename(i))),
                        item("\u{E8C6}", "Cắt", "Ctrl+X", Some(Ev::FolderClip(f.clone(), true))),
                        item("\u{E8C8}", "Sao chép", "Ctrl+C", Some(Ev::FolderClip(f.clone(), false))),
                        Item { look: Look::Row, glyph: "\u{E77F}", text: tr("Paste").into(), key: "Ctrl+V", on: false, ev: paste },
                        sep(),
                        item("\u{E711}", "Đưa mọi dấu trang ra ngoài", "", Some(Ev::FolderFree(f.clone()))),
                        item("\u{E74D}", "Xóa", "", Some(Ev::FolderAsk(f.clone()))),
                        sep(),
                        item("\u{E710}", "Thêm trang…", "", Some(Ev::AddPageHere(f.clone()))),
                        item("\u{E8F4}", "Thêm thư mục…", "", Some(Ev::AddFolderHere(f.clone()))),
                        cmd("\u{E734}", "Mở trình quản lý dấu trang", "Ctrl+Shift+O", Cmd::Bookmarks),
                        cmd("\u{E734}", if self.set.bookmark_bar { "Ẩn thanh dấu trang" } else { "Hiển thị thanh dấu trang" }, "Ctrl+Shift+B", Cmd::ToggleBar),
                        item("\u{E8CB}", "Sắp xếp theo tên", "", Some(Ev::MarkSort(f))),
                    ];
                    self.open_menu(v, 320, 11, None);
                }
                Modal::AskFolder(f) => {
                    let n = self.marks.iter().filter(|m| m.folder == f).count();
                    self.open_ask(trf("Delete the folder {} and the {} bookmarks in it? This cannot be undone.", &[&f, &n]), "Delete", Some(Ev::FolderDel(f)), true)
                }
                Modal::WallMenu => {
                    let cur = self.set.wallpaper.clone();
                    let mut v: Vec<Item> = scene::NAMES
                        .iter()
                        .enumerate()
                        .map(|(i, n)| {
                            let w = format!("theme:{i}");
                            Item { look: Look::Row, glyph: "\u{E91B}", text: tr(n).to_string(), key: "", on: cur == w, ev: Some(Ev::Wallpaper(w)) }
                        })
                        .collect();
                    v.push(Item { look: Look::Row, glyph: "\u{E771}", text: tr("Pearl gradient").into(), key: "", on: cur == "grad", ev: Some(Ev::Wallpaper("grad".into())) });
                    v.push(sep());
                    v.push(Item { look: Look::Row, glyph: "\u{E8B9}", text: tr("Choose your own image").into(), key: "", on: cur.starts_with("file:"), ev: Some(Ev::PickImage) });
                    v.push(item("\u{E713}", "Appearance settings", "", Some(Ev::Section(0))));
                    self.open_menu(v, 250, 5, Some(Hit::Wall));
                }
                Modal::ImportMenu => {
                    let mut v: Vec<Item> = crate::shell::sources().into_iter().map(|(n, f)| item("\u{E734}", &n, "", Some(Ev::Import(f)))).collect();
                    if !v.is_empty() {
                        v.push(sep());
                    }
                    v.push(item("\u{E8E5}", "From an HTML file…", "", Some(Ev::ImportFile)));
                    self.open_menu(v, 260, 6, Some(Hit::Set(BUTTON, 9)));
                }
                Modal::RowMenu(i) => {
                    let page = self.tabs[self.active].page;
                    let url = match page {
                        Page::Bookmarks => self.marks.get(i).map(|b| b.url.clone()),
                        Page::History => {
                            let n = self.history.len();
                            n.checked_sub(1 + i).and_then(|k| self.history.get(k)).map(|v| v.url.clone())
                        }
                        _ => None,
                    };
                    let Some(url) = url else { continue };
                    let del = if page == Page::Bookmarks { Ev::DelBookmark(i) } else { Ev::DelHistory(i) };
                    let name = if page == Page::Bookmarks { "Delete bookmark" } else { "Remove from history" };
                    let v = vec![
                        item("\u{E8A7}", "Open in a new tab", "", Some(Ev::Go(url))),
                        sep(),
                        item("\u{E74D}", name, "", Some(del)),
                    ];
                    self.open_menu(v, 240, 8, None);
                }
                Modal::ExtMenu => {
                    let mut v: Vec<Item> = self.ext_items().into_iter().map(|(id, name, on)| Item { look: Look::Row, glyph: "\u{EA86}", text: name, key: if on { "" } else { "Off" }, on: false, ev: Some(Ev::Ext(ExtEv::Open(id))) }).collect();
                    v.push(sep());
                    v.push(item("\u{E8E5}", "Load from .crx file", "", Some(Ev::LoadCrx)));
                    v.push(cmd("\u{E713}", "Manage extensions", "", Cmd::Extensions));
                    self.open_menu(v, 280, 7, Some(Hit::Ext(0, super::ext::PUZZLE)));
                }
                Modal::TranslateMenu => {
                    let t = &self.tabs[self.active];
                    let mut v = vec![if t.translating {
                        item("\u{E711}", "Translating… click to cancel", "", Some(Ev::TrRestore))
                    } else if t.translated {
                        item("\u{E72C}", "Show original", "Alt+T", Some(Ev::TrRestore))
                    } else {
                        item("\u{F2B7}", "Translate page", "Alt+T", Some(Ev::TrPage))
                    }];
                    let row = |glyph, text: &str, on, ev| Item { look: Look::Row, glyph, text: tr(text).into(), key: "", on, ev };
                    v.push(row("\u{E8AC}", "Quick translate on selection", self.set.tr_quick, Some(Ev::TrQuick)));
                    v.push(sep());
                    v.push(row("", "Target language", false, None));
                    let now = crate::translate::valid_target(&self.set.tr_lang);
                    for (code, name) in crate::translate::TARGETS {
                        v.push(row("", name, now == code, Some(Ev::TrLang(code.into()))));
                    }
                    self.open_menu(v, 300, 13, Some(Hit::Translate));
                }
                Modal::ExtOne(i) => {
                    if let Some((id, name, on, pinned)) = self.ext_at(i) {
                        let mut v = vec![Item { look: Look::Row, glyph: "\u{EA86}", text: name, key: "", on: false, ev: None }];
                        v.push(sep());
                        if on {
                            v.push(item("\u{E8A7}", "Open", "", Some(Ev::Ext(ExtEv::Open(id.clone())))));
                        }
                        v.push(item("\u{E7E8}", if on { "Turn off" } else { "Light it" }, "", Some(Ev::Ext(ExtEv::Switch(id.clone())))));
                        v.push(item("\u{E718}", if pinned { "Unpin from toolbar" } else { "Pin to toolbar" }, "", Some(Ev::Ext(ExtEv::Pin(id.clone())))));
                        // Mục context "action" của tiện ích (chrome.contextMenus):
                        // máy web hiện menu trang, còn menu icon là của Aura.
                        if on {
                            let page = self.cur().url.clone();
                            for (mid, title, checked, enabled) in self.action_menu_items(&id) {
                                let info = serde_json::json!({ "menuItemId": mid, "pageUrl": page, "editable": false }).to_string();
                                v.push(Item {
                                    look: Look::Row,
                                    glyph: if checked { "\u{E73E}" } else { "" },
                                    text: title,
                                    key: if enabled { "" } else { "Off" },
                                    on: checked,
                                    ev: enabled.then(|| Ev::Ext(ExtEv::MenuClick(id.clone(), mid, info))),
                                });
                            }
                        }
                        v.push(sep());
                        v.push(item("\u{E74D}", "Delete", "", Some(Ev::Ext(ExtEv::Confirm(id)))));
                        self.open_menu(v, 240, 8, Some(Hit::Ext(i, super::ext::OPEN)));
                    }
                }
                Modal::AskExt(id, i) => {
                    let mut t = format!("{}\n\n", trf("Install {}?", &[&i.name]));
                    if i.access.is_empty() {
                        t.push_str(tr("This extension asks for no special permissions."));
                    } else {
                        t.push_str(tr("This extension can:"));
                        i.access.iter().for_each(|a| t.push_str(&format!("\n·  {a}")));
                    }
                    self.open_ask(t, "Install", Some(Ev::Ext(ExtEv::Install(id))), true)
                }
                Modal::AskEngineRestart => self.open_ask(
                    "This setting takes effect after the web engine restarts. All tabs will reload. Continue now?".into(),
                    "Restart",
                    Some(Ev::Ext(ExtEv::Restart)),
                    true,
                ),
                Modal::AskExtRestart(name) => self.open_ask(
                    trf("{} needs to restart the web engine before it can control tab audio. All tabs will reload. Continue now?", &[&name]),
                    "Restart",
                    Some(Ev::Ext(ExtEv::Restart)),
                    true,
                ),
                Modal::AskExtGone(id) => {
                    let name = self.ext_items().into_iter().find(|e| e.0 == id).map(|e| e.1).unwrap_or_default();
                    self.open_ask(trf("Remove {}? Its settings will be deleted too.", &[&name]), "Delete", Some(Ev::Ext(ExtEv::Remove(id))), true)
                }
                Modal::AskExtReload(text) => self.open_ask(text, "Restart", Some(Ev::Ext(ExtEv::Restart)), true),
                Modal::Msg(t) => self.open_ask(t, "OK", None, false),
                Modal::ConfirmClose(id) => {
                    self.open_ask("This tab is still downloading a file. Close it and cancel the download?".into(), "Close tab", Some(Ev::ForceClose(id)), true)
                }
                Modal::ConfirmQuit => {
                    self.open_ask("Downloads are still running. Exit and cancel them?".into(), "Exit", Some(Ev::ForceQuit), true)
                }
                Modal::ConfirmClearHistory => {
                    self.open_ask("Clear all history? This cannot be undone.".into(), "Delete", Some(Ev::ClearHistory), true)
                }
                Modal::ConfirmClearData => self.open_ask(
                    "Delete all cookies, cache, site data, and saved passwords? You will be signed out of every account in Aura.".into(),
                    "Delete",
                    Some(Ev::ClearData),
                    true,
                ),
                Modal::ShotMenu => {
                    let v = vec![
                        Item { look: Look::Banner, ..item("\u{E722}", "Chụp màn hình trang · lưu PNG vào Downloads + bộ nhớ tạm", "", None) },
                        item("\u{E7F4}", "Vùng nhìn thấy", "", Some(Ev::Shot(0))),
                        item("\u{E8A7}", "Toàn trang", "", Some(Ev::Shot(1))),
                        item("\u{E722}", "Chọn vùng", "Ctrl+Shift+S", Some(Ev::Shot(2))),
                    ];
                    self.open_menu(v, 340, 16, None);
                }
                Modal::PwMenu => {
                    let host = vault::host_key(&self.tabs[self.active].url);
                    let mut v = vec![
                        Item { look: Look::Banner, ..item("\u{E8D7}", &format!("Đăng nhập đã lưu cho {host}"), "", None) },
                    ];
                    for e in self.vault.matches(&host) {
                        let label = if e.username.is_empty() { "(không có tên đăng nhập)".to_string() } else { e.username.clone() };
                        v.push(Item { look: Look::Row, glyph: "\u{E77B}", text: label, key: "Điền", on: false, ev: Some(Ev::PwFill(e.id.clone())) });
                    }
                    v.push(sep());
                    v.push(item("\u{E8D7}", "Sinh mật khẩu mạnh", "", Some(Ev::PwGen)));
                    v.push(cmd("\u{E72E}", "Quản lý mật khẩu", "", Cmd::Passwords));
                    self.open_menu(v, 320, 17, Some(Hit::PwKey));
                }
                Modal::GroupChipMenu(g) => {
                    let Some(info) = self.groups.get(g as usize - 1).cloned() else { continue };
                    let n = self.tabs.iter().filter(|t| t.group == g).count();
                    let mut v = vec![
                        Item { look: Look::Banner, ..item("\u{EA3B}", &format!("Nhóm {} · {} tab", info.name, n), "", None) },
                        item("\u{E8AC}", "Đổi tên nhóm", "", Some(Ev::RenameGroup(g))),
                        item(if info.collapsed { "\u{E710}" } else { "\u{E738}" }, if info.collapsed { "Mở nhóm" } else { "Thu gọn nhóm" }, "", Some(Ev::Collapse(g))),
                    ];
                    for (i, name) in ["Đỏ", "Cam", "Vàng", "Xanh lá", "Xanh dương", "Tím"].iter().enumerate() {
                        let col = i as u8 + 1;
                        v.push(Item { look: Look::Row, glyph: "\u{EA3B}", text: name.to_string(), key: "", on: info.color == col, ev: Some(Ev::Recolor(g, col)) });
                    }
                    v.push(sep());
                    v.push(item("\u{E711}", "Bỏ nhóm tất cả", "", Some(Ev::UngroupAll(g))));
                    v.push(item("\u{E8BB}", "Đóng cả nhóm", "", Some(Ev::CloseGroup(g))));
                    self.open_menu(v, 280, 18, Some(Hit::Group(g)));
                }
                Modal::BarMenu(dir) => {
                    let can_paste = self.mark_clip.is_some() || crate::shell::clipboard_text().is_some_and(|t| t.starts_with("http"));
                    let paste = if can_paste { Some(Ev::MarkPaste(dir.clone())) } else { None };
                    let v = vec![
                        item("\u{E710}", "Thêm trang…", "", Some(Ev::AddPageHere(dir.clone()))),
                        item("\u{E8F4}", "Thêm thư mục…", "", Some(Ev::AddFolderHere(dir.clone()))),
                        Item { look: Look::Row, glyph: "\u{E77F}", text: tr("Paste").into(), key: "Ctrl+V", on: false, ev: paste },
                        sep(),
                        item("\u{E8CB}", "Sắp xếp theo tên", "", Some(Ev::MarkSort(dir))),
                        cmd("\u{E734}", "Mở trình quản lý dấu trang", "Ctrl+Shift+O", Cmd::Bookmarks),
                        cmd("\u{E734}", if self.set.bookmark_bar { "Ẩn thanh dấu trang" } else { "Hiển thị thanh dấu trang" }, "Ctrl+Shift+B", Cmd::ToggleBar),
                    ];
                    self.open_menu(v, 300, 19, None);
                }
                Modal::SiteInfo => self.open_site_info(),
                Modal::ClearDialog => self.open_clear_dialog(),
                Modal::ConfirmReset => self.open_ask(
                    "Đặt lại mọi cài đặt Aura về mặc định? Dấu trang, lịch sử, mật khẩu và ứng dụng đã cài được giữ nguyên.".into(),
                    "Đặt lại",
                    Some(Ev::ResetSettings),
                    true,
                ),
                other => self.modals.push(other),
            }
        }
    }

    fn open_menu(&mut self, v: Vec<Item>, width: i32, tag: u8, anchor: Option<Hit>) {
        // Lần nhấp thứ hai vào cùng một nút đóng menu, không mở lại nó.
        if self.pop_closed.is_some_and(|(t, at)| t == tag && at.elapsed() < Duration::from_millis(250)) {
            self.pop_closed = None;
            return;
        }
        let w = self.s(width);
        let h = self.menu_rects(&v, w).last().map_or(0, |r| r.bottom) + self.s(6);
        let mut p = POINT::default();
        let a = anchor.and_then(|a| self.hits.iter().rev().find(|x| x.1 == a).map(|x| x.0));
        unsafe {
            match a {
                Some(r) => {
                    p = POINT { x: r.right - w, y: r.bottom + self.s(6) };
                    let _ = ClientToScreen(self.hwnd, &mut p);
                }
                None => {
                    let _ = GetCursorPos(&mut p);
                }
            }
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
            let m = mi.rcWork;
            if p.y + h > m.bottom {
                p.y = match a {
                    Some(r) => p.y - (r.bottom - r.top) - self.s(12) - h,
                    None => p.y - h,
                };
            }
            p.x = p.x.min(m.right - w).max(m.left);
            p.y = p.y.min(m.bottom - h).max(m.top);
        }
        self.show_pop(Pop { kind: Kind::Menu(v), sel: -1, tag, w, h, born: Instant::now(), anchor: POINT::default() }, p);
    }

    /// Vị trí của từng mục menu.
    fn menu_rects(&self, v: &[Item], w: i32) -> Vec<RECT> {
        let s = |n: i32| self.s(n);
        let mut y = s(6);
        let mut out: Vec<RECT> = Vec::with_capacity(v.len());
        for (i, it) in v.iter().enumerate() {
            let same = |j: usize| v[j].look == it.look;
            let first = (0..=i).rev().take_while(|j| same(*j)).last().unwrap_or(i);
            let n = (first..v.len()).take_while(|j| same(*j)).count() as i32;
            let at = (i - first) as i32;
            let (r, h) = match it.look {
                Look::Row if it.text.is_empty() => (rect(s(6), y, w - s(12), s(11)), s(11)),
                Look::Row => (rect(s(6), y, w - s(12), s(38)), s(38)),
                Look::Banner => (rect(s(6), y, w - s(12), s(66)), s(74)),
                Look::Tile => {
                    let cw = (w - s(12) - (n - 1) * s(6)) / n;
                    (rect(s(6) + at * (cw + s(6)), y, cw, s(70)), s(78))
                }
                // chữ "Zoom" ở bên trái, các nút ở bên phải
                Look::Zoom => (rect(w - s(18) - (n - at) * s(54), y + s(7), s(52), s(30)), s(50)),
            };
            out.push(r);
            if at == n - 1 || it.look == Look::Row {
                y += h;
            }
        }
        out
    }

    /// Hộp thoại thêm dấu trang thủ công: hai ô EDIT thật trên cửa sổ menu.
    pub(super) fn open_add_mark(&mut self) {
        let folder = if self.tabs[self.active].page == Page::Bookmarks { self.open_dir().to_string() } else { String::new() };
        self.open_add_mark_in(&folder, false);
    }

    pub(super) fn open_add_mark_in(&mut self, folder: &str, prefill_current: bool) {
        let (t0, u0) = if prefill_current && self.tabs[self.active].page == Page::Web {
            (self.tabs[self.active].title.clone(), self.tabs[self.active].url.clone())
        } else {
            (String::new(), String::new())
        };
        self.open_mark_dialog(t0, u0, None, folder.to_string());
    }

    pub(super) fn open_edit_mark(&mut self, i: usize) {
        let Some(m) = self.marks.get(i).cloned() else { return };
        self.open_mark_dialog(m.title, m.url, Some(i), m.folder);
    }

    fn open_mark_dialog(&mut self, t0: String, u0: String, edit: Option<usize>, folder: String) {
        let (w, h) = (self.s(430), self.s(226));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let mk = |y: i32, text: &str| -> HWND {
            let e = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0), w!("EDIT"), None,
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    self.s(20), y, w - self.s(40), self.s(30),
                    Some(self.menu), None, Some(inst), None,
                ).unwrap_or_default()
            };
            let hs = HSTRING::from(text);
            unsafe {
                SendMessageW(e, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
                let _ = SendMessageW(e, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            }
            e
        };
        let (title, url) = (mk(self.s(50), &t0), mk(self.s(120), &u0));
        self.show_pop(Pop { kind: Kind::AddMark { title, url, edit, folder }, sel: 1, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() }, p);
        let _ = unsafe { SetFocus(Some(title)) };
        unsafe { let _ = SendMessageW(title, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1))); }
    }

    fn site_h(&self, view: u8) -> i32 {
        self.s(56 + 3 * 46 + 12) + match view { 1 => self.s(118), 2 => self.s(118), 3 => self.s(4 * 44 + 46), _ => 0 }
    }

    pub(super) fn open_site_info(&mut self) {
        if self.pop_closed.is_some_and(|(t, at)| t == 21 && at.elapsed() < Duration::from_millis(250)) {
            self.pop_closed = None;
            return;
        }
        let t = &self.tabs[self.active];
        if t.page != Page::Web {
            return;
        }
        let (host, secure, url) = (store::host_of(&t.url).to_string(), t.url.starts_with("https://"), t.url.clone());
        if let Some(v) = &t.view {
            v.cookie_count(&url);
        }
        let (w, h) = (self.s(360), self.site_h(0));
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let o = self.omni_rect(r.right);
        let mut p = POINT { x: o.left, y: o.bottom + self.s(6) };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut p) };
        self.show_pop(Pop { kind: Kind::SiteInfo { host, secure, view: 0, cookies: None }, sel: -1, tag: 21, w, h, born: Instant::now(), anchor: POINT::default() }, p);
    }

    /// Số cookie đếm xong từ engine: cập nhật popup nếu đang mở.
    pub(super) fn site_cookies(&mut self, n: usize) {
        if let Some(Pop { kind: Kind::SiteInfo { cookies, .. }, .. }) = &mut self.pop {
            *cookies = Some(n);
            let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
        }
    }

    /// Vùng bấm popup thông tin trang: 0 X, 1 kết nối, 2 cookie, 3 cài đặt,
    /// 4.. tùy phần mở rộng (xóa cookie / 4 quyền + Shields).
    fn site_rects(&self, p: &Pop) -> Vec<RECT> {
        let s = |n: i32| self.s(n);
        let view = match &p.kind { Kind::SiteInfo { view, .. } => *view, _ => 0 };
        // Tuần tự như Brave: phần mở rộng nằm ngay dưới hàng của nó, đẩy các
        // hàng sau xuống. Chỉ số giữ nguyên: 0 X, 1..3 hàng chính, 4.. mở rộng.
        let mut v = vec![rect(p.w - s(48), s(12), s(32), s(32))];
        let mut extra: Vec<RECT> = Vec::new();
        let mut y = s(56);
        for i in 1..=3u8 {
            v.push(rect(s(8), y, p.w - s(16), s(46)));
            y += s(46);
            if view == i {
                match i {
                    1 => y += s(118),
                    2 => { extra.push(rect(s(20), y + s(64), p.w - s(40), s(40))); y += s(118); }
                    _ => {
                        for j in 0..4 {
                            extra.push(rect(s(8), y + j * s(44), p.w - s(16), s(44)));
                        }
                        extra.push(rect(s(8), y + s(4 * 44), p.w - s(16), s(46)));
                        y += s(4 * 44 + 46);
                    }
                }
            }
        }
        v.extend(extra);
        v
    }

    pub(super) fn open_clear_dialog(&mut self) {
        let (w, h) = (self.s(460), self.s(520));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        self.show_pop(Pop { kind: Kind::ClearData, sel: 13, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() }, p);
    }

    /// Rects hộp xóa dữ liệu: 0..4 khoảng thời gian, 5..10 mục, 11 Hủy, 12? (xem paint)
    fn clear_rects(&self, p: &Pop) -> Vec<RECT> {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let mut v = Vec::new();
        for i in 0..5 {
            v.push(rect(s(20) + i * s(84), s(92), s(80), s(34)));
        }
        for i in 0..6 {
            v.push(rect(s(20), s(168) + i * s(42), p.w - s(40), s(38)));
        }
        v.push(rect(p.w - s(20) - s(120) - s(10) - s(110), p.h - s(56), s(110), s(38)));
        v.push(rect(p.w - s(20) - s(120), p.h - s(56), s(120), s(38)));
        v
    }

    /// Tên hồ sơ đang chạy ("default" = hồ sơ chính).
    pub(super) fn current_profile(&self) -> String {
        if self.dir.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("profiles") {
            self.dir.file_name().and_then(|n| n.to_str()).unwrap_or("default").to_string()
        } else {
            "default".to_string()
        }
    }

    /// Chạy Aura cho hồ sơ khác (cửa sổ riêng). Instance mới tự tạo thư mục của nó.
    pub(super) fn switch_profile(&self, name: &str) {
        if name == self.current_profile() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg(format!("--profile={name}")).spawn();
        }
    }

    pub(super) fn open_new_profile(&mut self) {
        self.open_name(PROFILE_NEW, "");
    }

    /// Hộp thoại đổi tên nhóm tab.
    pub(super) fn open_rename(&mut self, group: u8) {
        let Some(name) = self.groups.get(group as usize - 1).map(|g| g.name.clone()) else { return };
        self.open_name(group, &name);
    }

    /// Hộp thoại một ô nhập: tên nhóm, hồ sơ, hoặc thư mục dấu trang, theo dấu hiệu của nó.
    pub(super) fn open_name(&mut self, group: u8, text: &str) {
        let (w, h) = (self.s(430), self.s(156));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), None,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                self.s(20), self.s(50), w - self.s(40), self.s(30),
                Some(self.menu), None, Some(inst), None,
            ).unwrap_or_default()
        };
        let hs = HSTRING::from(text);
        unsafe {
            let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
            let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            let _ = SendMessageW(edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        self.show_pop(Pop { kind: Kind::Rename { edit, group }, sel: 1, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() }, p);
        let _ = unsafe { SetFocus(Some(edit)) };
    }

    /// Hộp thoại sửa danh sách trang được phép của một tiện ích.
    pub(super) fn open_ext_sites(&mut self, id: &str, text: &str) {
        let (w, h) = (self.s(480), self.s(186));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), None,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                self.s(20), self.s(64), w - self.s(40), self.s(30),
                Some(self.menu), None, Some(inst), None,
            ).unwrap_or_default()
        };
        let hs = HSTRING::from(text);
        unsafe {
            let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
            let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            let _ = SendMessageW(edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        self.show_pop(Pop { kind: Kind::ExtSites { edit, id: id.to_string() }, sel: 1, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() }, p);
        let _ = unsafe { SetFocus(Some(edit)) };
    }

    /// Hộp thoại biểu mẫu dùng chung cho mật khẩu/PIN/xác nhận. Ô nhập là
    /// EDIT thật trên cửa sổ menu; ô mật khẩu che bằng ES_PASSWORD.
    pub(super) fn open_form(
        &mut self,
        code: u8,
        title: String,
        sub: String,
        fields: Vec<(String, String, bool)>,
        buttons: Vec<&'static str>,
    ) {
        let w = self.s(460);
        let body = unsafe {
            let dc = GetDC(Some(self.hwnd));
            let h = Canvas::new(dc).para_height(&sub, w - self.s(40), &self.fonts.small);
            ReleaseDC(Some(self.hwnd), dc);
            h
        };
        let sub_h = if sub.is_empty() { 0 } else { body.max(self.s(18)) + self.s(8) };
        let h = self.s(58) + sub_h + fields.len() as i32 * self.s(62) + self.s(70);
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let mut edits: Vec<(String, HWND, bool)> = Vec::new();
        for (i, (label, initial, secret)) in fields.into_iter().enumerate() {
            let y = self.s(58) + sub_h + i as i32 * self.s(62) + self.s(24);
            // ES_PASSWORD = 0x20.
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | if secret { 0x20 } else { 0 });
            let edit = unsafe {
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, style, self.s(28), y, w - self.s(56), self.s(24), Some(self.menu), None, Some(inst), None)
                    .unwrap_or_default()
            };
            let hs = HSTRING::from(&initial);
            unsafe {
                let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
                let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            }
            edits.push((label, edit, secret));
        }
        let sel = buttons.len() as i32 - 1;
        let first = edits.first().map(|f| f.1);
        self.show_pop(
            Pop { kind: Kind::Form { code, title, sub, fields: edits, buttons }, sel, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() },
            p,
        );
        if let Some(e) = first {
            unsafe {
                let _ = SetFocus(Some(e));
                let _ = SendMessageW(e, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
    }

    /// Vị trí các nút của hộp thoại biểu mẫu (nút cuối là nút chính, bên phải).
    fn form_buttons(&self, p: &Pop) -> Vec<RECT> {
        let Kind::Form { buttons, .. } = &p.kind else { return Vec::new() };
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let y = p.h - s(58);
        let mut out = Vec::new();
        let mut right = p.w - s(20);
        for (i, label) in buttons.iter().enumerate().rev() {
            let bw = if i == buttons.len() - 1 { s(132) } else { s(118) };
            let _ = label;
            out.push(rect(right - bw, y, bw, s(40)));
            right -= bw + s(10);
        }
        out.reverse();
        out
    }

    /// Bong bóng lưu/cập nhật mật khẩu neo góc trên phải dưới thanh công cụ
    /// (kiểu Chrome): hiện không cướp focus, trang vẫn tương tác được.
    pub(super) fn open_pw_bubble(&mut self, update: bool, host: String, username: &str, password: &str) {
        let (w, h) = (self.s(368), self.s(252));
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let mut p = POINT {
            x: (r.right - w - self.s(14)).max(self.s(8)),
            y: if self.bar_hidden() { self.s(14) } else { self.chrome_h() + self.s(8) },
        };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut p) };
        let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.menu, GWLP_HINSTANCE) } as *mut _);
        let mk = |y: i32, width: i32, secret: bool, initial: &str| {
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32 | if secret { 0x20 } else { 0 });
            let edit = unsafe {
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, style, self.s(28), y, width, self.s(24), Some(self.menu), None, Some(inst), None)
                    .unwrap_or_default()
            };
            let hs = HSTRING::from(initial);
            unsafe {
                let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
                let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(hs.as_ptr() as isize)));
            }
            edit
        };
        let user = mk(self.s(88), w - self.s(56), false, username);
        let pass = mk(self.s(148), w - self.s(56) - self.s(36), true, password);
        self.show_pop(
            Pop { kind: Kind::PwBubble { update, host, user, pass, show: false }, sel: 2, tag: 0, w, h, born: Instant::now(), anchor: p },
            POINT { x: p.x, y: p.y - self.s(14) },
        );
    }

    /// Vị trí nút bong bóng mật khẩu: [Không bao giờ, X, Lưu, mắt hiện/ẩn].
    fn pw_bubble_rects(&self, p: &Pop) -> [RECT; 4] {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let y = p.h - s(56);
        [
            rect(s(20), y, s(124), s(40)),
            rect(p.w - s(44), s(10), s(32), s(32)),
            rect(p.w - s(20) - s(132), y, s(132), s(40)),
            rect(p.w - s(20) - s(36), s(144), s(36), s(32)),
        ]
    }

    pub(super) fn pw_bubble_age(&self) -> Option<Duration> {
        match &self.pop {
            Some(Pop { kind: Kind::PwBubble { .. }, born, .. }) => Some(born.elapsed()),
            _ => None,
        }
    }

    /// Neo lại bong bóng vào góc phải khi cửa sổ đổi kích thước/di chuyển.
    pub(super) fn reanchor_pw_bubble(&mut self) {
        if !self.pop_is_bubble() {
            return;
        }
        let (w, h) = self.pop.as_ref().map_or((0, 0), |p| (p.w, p.h));
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let mut p = POINT {
            x: (r.right - w - self.s(14)).max(self.s(8)),
            y: if self.bar_hidden() { self.s(14) } else { self.chrome_h() + self.s(8) },
        };
        let _ = unsafe { ClientToScreen(self.hwnd, &mut p) };
        if let Some(pop) = &mut self.pop {
            pop.anchor = p;
        }
        let _ = unsafe {
            SetWindowPos(self.menu, Some(HWND_TOP), p.x, p.y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW)
        };
    }

    pub(super) fn pop_is_bubble(&self) -> bool {
        matches!(self.pop, Some(Pop { kind: Kind::PwBubble { .. }, .. }))
    }

    fn open_ask(&mut self, text: String, ok: &'static str, ev: Option<Ev>, cancel: bool) {
        let text = tr(&text).to_string();
        let w = self.s(430);
        let body = unsafe {
            let dc = GetDC(Some(self.hwnd));
            let h = Canvas::new(dc).para_height(&text, w - self.s(108), &self.fonts.bold);
            ReleaseDC(Some(self.hwnd), dc);
            h
        };
        let h = self.s(112) + body.max(self.s(44));
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let p = POINT { x: (r.left + r.right - w) / 2, y: (r.top + r.bottom - h) / 2 };
        // Hành động xóa một thứ gì đó: tiêu điểm ban đầu ở Hủy.
        let sel = if cancel { 0 } else { 1 };
        self.show_pop(Pop { kind: Kind::Ask(text, ok, ev, cancel), sel, tag: 0, w, h, born: Instant::now(), anchor: POINT::default() }, p);
    }

    fn show_pop(&mut self, mut pop: Pop, p: POINT) {
        let (w, h) = (pop.w, pop.h);
        let bubble = matches!(pop.kind, Kind::PwBubble { .. });
        if pop.anchor.x == 0 && pop.anchor.y == 0 {
            pop.anchor = p;
        }
        // Hộp thoại có ô EDIT đừng bắt chuột của nó, để ô có thể được nhấp.
        let grab = !matches!(pop.kind, Kind::AddMark { .. } | Kind::Rename { .. } | Kind::ExtSites { .. } | Kind::Form { .. });
        self.hide_suggest();
        self.pop = Some(pop);
        unsafe {
            if bubble {
                // Bong bóng không cướp focus: trang vẫn dùng bình thường,
                // chỉ khi bấm vào ô nhập/nút mới nhận chuột/phím.
                let _ = SetWindowPos(self.menu, Some(HWND_TOP), p.x, p.y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                let _ = SetWindowPos(self.menu, Some(HWND_TOP), p.x, p.y, w, h, SWP_SHOWWINDOW);
                let _ = SetForegroundWindow(self.menu);
                let _ = SetFocus(Some(self.menu));
                if grab {
                    SetCapture(self.menu);
                }
            }
            let _ = InvalidateRect(Some(self.menu), None, false);
        }
    }

    /// Thứ đang mở là hộp thoại câu hỏi, không phải menu.
    pub(super) fn asking(&self) -> bool {
        matches!(self.pop, Some(Pop { kind: Kind::Ask(..) | Kind::Form { .. }, .. }))
    }

    pub(super) fn close_pop(&mut self) {
        if self.pop.is_some() {
            let _ = unsafe { ReleaseCapture() };
        }
        if let Some(p) = self.pop.take() {
            match &p.kind {
                Kind::AddMark { title, url, .. } => unsafe {
                    let _ = DestroyWindow(*title);
                    let _ = DestroyWindow(*url);
                },
                Kind::Rename { edit, .. } | Kind::ExtSites { edit, .. } => unsafe {
                    let _ = DestroyWindow(*edit);
                },
                Kind::Form { fields, .. } => unsafe {
                    for (_, edit, _) in fields {
                        let _ = DestroyWindow(*edit);
                    }
                },
                Kind::PwBubble { user, pass, .. } => unsafe {
                    let _ = DestroyWindow(*user);
                    let _ = DestroyWindow(*pass);
                },
                _ => {}
            }
            self.pop_closed = Some((p.tag, Instant::now()));
            let _ = unsafe { ShowWindow(self.menu, SW_HIDE) };
        }
    }

    fn ask_buttons(&self, p: &Pop) -> [RECT; 2] {
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let y = p.h - s(56);
        [rect(p.w - s(20) - s(120) - s(10) - s(110), y, s(110), s(38)), rect(p.w - s(20) - s(120), y, s(120), s(38))]
    }

    fn pop_at(&self, x: i32, y: i32) -> i32 {
        let Some(p) = &self.pop else { return -1 };
        match &p.kind {
            Kind::Menu(v) => {
                let rs = self.menu_rects(v, p.w);
                (0..v.len()).find(|i| v[*i].ev.is_some() && hit(&rs[*i], x, y)).map_or(-1, |i| i as i32)
            }
            Kind::Ask(.., cancel) => {
                let b = self.ask_buttons(p);
                (0..2).find(|i| (*i == 1 || *cancel) && hit(&b[*i as usize], x, y)).unwrap_or(-1)
            }
            Kind::AddMark { .. } | Kind::Rename { .. } | Kind::ExtSites { .. } => {
                let b = self.ask_buttons(p);
                (0..2).find(|i| hit(&b[*i as usize], x, y)).unwrap_or(-1)
            }
            Kind::Form { .. } => {
                let b = self.form_buttons(p);
                (0..b.len()).find(|i| hit(&b[*i], x, y)).map_or(-1, |i| i as i32)
            }
            Kind::ClearData => {
                let b = self.clear_rects(p);
                (0..b.len()).find(|i| hit(&b[*i], x, y)).map_or(-1, |i| i as i32)
            }
            Kind::SiteInfo { .. } => {
                let b = self.site_rects(p);
                (0..b.len()).find(|i| hit(&b[*i], x, y)).map_or(-1, |i| i as i32)
            }
            Kind::PwBubble { .. } => {
                let b = self.pw_bubble_rects(p);
                // X và mắt xét trước để không bị nút dưới che.
                [1usize, 3, 0, 2].into_iter().find(|i| hit(&b[*i], x, y)).map_or(-1, |i| i as i32)
            }
        }
    }

    pub(super) fn pop_move(&mut self, x: i32, y: i32) {
        let at = self.pop_at(x, y);
        if let Some(p) = &mut self.pop {
            if p.sel != at && (at >= 0 || matches!(p.kind, Kind::Menu(_))) {
                p.sel = at;
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
            }
        }
    }

    pub(super) fn pop_click(&mut self, x: i32, y: i32) {
        let at = self.pop_at(x, y);
        if at >= 0 {
            self.pop_choose(at);
        }
    }

    fn pop_choose(&mut self, at: i32) {
        // Nút zoom có thể nhấp nhiều lần: menu của nó vẫn mở.
        if let Some(Kind::Menu(v)) = self.pop.as_ref().map(|p| &p.kind) {
            if let Some(Item { look: Look::Zoom, ev: Some(Ev::Cmd(c)), .. }) = v.get(at as usize) {
                let c = *c;
                self.command(c);
                let t = &self.tabs[self.active];
                let z = t.view.as_ref().map_or(1.0, |v| v.zoom_now());
                if let Some(Kind::Menu(v)) = self.pop.as_mut().map(|p| &mut p.kind) {
                    if let Some(i) = v.iter_mut().find(|i| i.look == Look::Zoom && !i.text.is_empty()) {
                        i.text = format!("{:.0}%", z * 100.0);
                    }
                }
                let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                return;
            }
        }
        if let Some(Kind::SiteInfo { view, .. }) = self.pop.as_ref().map(|p| &p.kind) {
            let view = *view;
            match at {
                0 => { self.close_pop(); self.pop_closed = None; }
                1..=3 => {
                    let nv = if view == at as u8 { 0 } else { at as u8 };
                    let h = self.site_h(nv);
                    if let Some(p) = &mut self.pop {
                        if let Kind::SiteInfo { view, .. } = &mut p.kind { *view = nv; }
                        p.h = h;
                        p.sel = at;
                    }
                    unsafe {
                        let mut r = RECT::default();
                        let _ = GetWindowRect(self.menu, &mut r);
                        let _ = SetWindowPos(self.menu, Some(HWND_TOP), r.left, r.top, self.s(360), h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        let _ = InvalidateRect(Some(self.menu), None, false);
                    }
                    if nv == 2 {
                        let url = self.tabs[self.active].url.clone();
                        if let Some(v) = &self.tabs[self.active].view {
                            v.cookie_count(&url);
                        }
                    }
                }
                _ => {
                    // Phần mở rộng: cookie -> xóa; cài đặt -> quyền/Shields.
                    let act = match (view, at) {
                        (2, 4) => Some(4u8),
                        (3, 4..=7) => Some((at - 4) as u8),
                        (3, 8) => Some(5u8),
                        _ => None,
                    };
                    if let Some(a) = act {
                        if a == 5 {
                            self.close_pop();
                            self.pop_closed = None;
                        }
                        post(Ev::SitePerm(a));
                        let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                    }
                }
            }
            return;
        }
        if matches!(self.pop.as_ref().map(|p| &p.kind), Some(Kind::ClearData)) {
            match at {
                0..=4 => {
                    self.clear_range = at as u8;
                    if self.clear_range != 4 {
                        self.clear_cats[4] = false;
                    }
                    let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                }
                5..=10 => {
                    let i = (at - 5) as usize;
                    if i == 4 && self.clear_range != 4 {
                        // Mật khẩu chỉ xóa toàn bộ.
                    } else {
                        self.clear_cats[i] = !self.clear_cats[i];
                    }
                    let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
                }
                12 => {
                    self.close_pop();
                    self.pop_closed = None;
                    post(Ev::ClearDo);
                }
                _ => {
                    self.close_pop();
                    self.pop_closed = None;
                }
            }
            return;
        }
        if let Some(Kind::AddMark { title, url, edit, folder }) = self.pop.as_ref().map(|p| &p.kind) {
            let (te, ue, edit, folder) = (*title, *url, *edit, folder.clone());
            if at == 1 {
                let (name, addr) = (win_text(te), win_text(ue));
                if !addr.trim().is_empty() {
                    let u = store::resolve_in(addr.trim(), self.set.engine, &self.set.custom_engines);
                    let title = if name.trim().is_empty() { host_of(&u).to_string() } else { name.trim().to_string() };
                    if let Some(bytes) = self.fav_bytes.get(host_of(&u)) {
                        let _ = std::fs::write(store::icon_file(&self.dir, host_of(&u)), bytes);
                    }
                    match edit {
                        Some(i) if i < self.marks.len() => {
                            self.marks[i].url = u;
                            self.marks[i].title = title;
                            self.save_marks();
                            self.load_icons();
                        }
                        _ => {
                            if self.marks.iter().any(|m| m.url == u && m.folder == folder && !store::is_placeholder(m)) {
                                self.toast("Trang này đã có trong dấu trang".into());
                            } else {
                                self.marks.push(Bookmark { url: u, title, folder });
                                self.save_marks();
                                self.load_icons();
                            }
                        }
                    }
                }
            }
            self.close_pop();
            self.pop_closed = None;
            return;
        }
        if let Some(Kind::ExtSites { edit, id }) = self.pop.as_ref().map(|p| &p.kind) {
            let (ed, id) = (*edit, id.clone());
            let text = if at == 1 { win_text(ed) } else { String::new() };
            self.close_pop();
            self.pop_closed = None;
            if at == 1 {
                self.set_ext_sites(&id, &text);
            }
            return;
        }
        if let Some(Kind::PwBubble { user, pass, show, .. }) = self.pop.as_ref().map(|p| &p.kind) {
            let (ue, pe, shown) = (*user, *pass, *show);
            if at == 3 {
                // Hiện/ẩn mật khẩu ngay trong bong bóng, không đóng.
                if let Some(Kind::PwBubble { show, .. }) = self.pop.as_mut().map(|p| &mut p.kind) {
                    *show = !shown;
                }
                unsafe {
                    // EM_SETPASSWORDCHAR = 0xCC; 0 = hiện rõ.
                    let _ = SendMessageW(pe, 0xCC, Some(WPARAM(if shown { '●' as usize } else { 0 })), None);
                    let _ = InvalidateRect(Some(pe), None, true);
                    let _ = InvalidateRect(Some(self.menu), None, false);
                }
                return;
            }
            let (username, password) = (win_text(ue), win_text(pe));
            self.close_pop();
            self.pop_closed = None;
            self.pw_bubble_done(at, username, password);
            return;
        }
        if let Some(Kind::Form { code, fields, .. }) = self.pop.as_ref().map(|p| &p.kind) {
            let (code, values) = (*code, fields.iter().map(|(_, e, _)| win_text(*e)).collect::<Vec<String>>());
            self.close_pop();
            self.pop_closed = None;
            self.form_done(code, at, values);
            return;
        }
        if let Some(Kind::Rename { edit, group }) = self.pop.as_ref().map(|p| &p.kind) {
            let (ed, g) = (*edit, *group);
            if at == 1 {
                let name = win_text(ed);
                if g == PROFILE_NEW {
                    let clean = crate::store::clean_profile(&name);
                    if !clean.is_empty() && clean != "default" {
                        self.switch_profile(&clean);
                    }
                } else if g == FOLDER_CREATE {
                    let name: String = name.trim().chars().take(60).collect();
                    if !name.is_empty() {
                        let parent = self.pending_folder_parent.clone();
                        let full = if parent.is_empty() { name } else { format!("{parent}/{name}") };
                        if self.marks.iter().any(|m| m.folder == full) {
                            self.toast(format!("Thư mục {full} đã có"));
                        } else {
                            self.marks.push(store::folder_placeholder(&full));
                            self.save_marks();
                            self.toast(format!("Đã tạo thư mục {full}"));
                        }
                    }
                } else if g == FOLDER_NEW || g == FOLDER_NAME {
                    let name: String = name.trim().chars().take(60).collect();
                    let old = self.marks.get(self.mark_for).map(|m| m.folder.clone());
                    if let (Some(old), false) = (old, name.is_empty()) {
                        if g == FOLDER_NEW {
                            self.marks[self.mark_for].folder = name;
                        } else {
                            for m in self.marks.iter_mut().filter(|m| m.folder == old) {
                                if store::is_placeholder(m) {
                                    m.url = format!("aura://folder/{name}");
                                }
                                m.folder = name.clone();
                            }
                            if self.mark_dir == old {
                                self.mark_dir = name;
                            }
                        }
                        self.save_marks();
                    }
                } else if !name.trim().is_empty() {
                    if let Some(info) = self.groups.get_mut(g as usize - 1) {
                        info.name = name.trim().to_string();
                        self.save_all();
                    }
                }
            }
            self.close_pop();
            self.pop_closed = None;
            return;
        }
        let ev = match self.pop.as_mut().map(|p| &mut p.kind) {
            Some(Kind::Menu(v)) => v.get_mut(at as usize).and_then(|i| i.ev.take()),
            Some(Kind::Ask(_, _, ev, _)) if at == 1 => ev.take(),
            _ => None,
        };
        self.close_pop();
        self.pop_closed = None;
        if let Some(ev) = ev {
            post(ev);
        }
    }

    pub(super) fn pop_key(&mut self, vk: u16) {
        let Some(p) = &mut self.pop else { return };
        match VIRTUAL_KEY(vk) {
            VK_ESCAPE => {
                if self.pop_is_bubble() {
                    return self.pop_choose(1);
                }
                return self.close_pop();
            }
            VK_RETURN | VK_SPACE => {
                let sel = p.sel;
                if sel >= 0 {
                    self.pop_choose(sel);
                }
                return;
            }
            VK_DOWN | VK_UP | VK_LEFT | VK_RIGHT | VK_TAB => match &p.kind {
                Kind::Menu(v) => {
                    let n = v.len() as i32;
                    let d = if VIRTUAL_KEY(vk) == VK_UP { -1 } else { 1 };
                    let mut i = if p.sel < 0 && d < 0 { n } else { p.sel };
                    for _ in 0..n {
                        i = (i + d).rem_euclid(n);
                        if v[i as usize].ev.is_some() {
                            break;
                        }
                    }
                    p.sel = i;
                }
                Kind::Ask(.., cancel) => p.sel = if *cancel { 1 - p.sel.clamp(0, 1) } else { 1 },
                Kind::AddMark { .. } | Kind::Rename { .. } | Kind::ExtSites { .. } => p.sel = 1 - p.sel.clamp(0, 1),
                Kind::ClearData => { let d = if matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_UP) { 12 } else { 1 }; p.sel = (p.sel + d).rem_euclid(13); }
                Kind::SiteInfo { .. } => { let n = 9; p.sel = (p.sel + if VIRTUAL_KEY(vk) == VK_UP { -1 } else { 1 }).rem_euclid(n); }
                Kind::PwBubble { user, pass, .. } => {
                    if VIRTUAL_KEY(vk) == VK_TAB {
                        let cur = unsafe { GetFocus() };
                        let next = if cur == *user { *pass } else { *user };
                        unsafe {
                            let _ = SetFocus(Some(next));
                            let _ = SendMessageW(next, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
                        }
                    } else {
                        let order = [0i32, 2];
                        let at = order.iter().position(|i| *i == p.sel).unwrap_or(1);
                        let d = if matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_UP) { order.len() - 1 } else { 1 };
                        p.sel = order[(at + d) % order.len()];
                    }
                }
                Kind::Form { fields, buttons, .. } => {
                    if VIRTUAL_KEY(vk) == VK_TAB && !fields.is_empty() {
                        // Tab chuyển ô nhập kế tiếp, hết ô thì quay vòng.
                        let cur = unsafe { GetFocus() };
                        let at = fields.iter().position(|(_, e, _)| *e == cur).map_or(0, |i| (i + 1) % fields.len());
                        let edit = fields[at].1;
                        unsafe {
                            let _ = SetFocus(Some(edit));
                            let _ = SendMessageW(edit, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
                        }
                    } else {
                        let n = buttons.len() as i32;
                        let d = if matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_UP) { -1 } else { 1 };
                        p.sel = (p.sel + d).rem_euclid(n.max(1));
                    }
                }
            },
            _ => return,
        }
        let _ = unsafe { InvalidateRect(Some(self.menu), None, false) };
    }

    pub fn paint_pop(&self, dc: HDC) {
        let Some(p) = &self.pop else { return };
        let fade = ease_out(p.born.elapsed().as_secs_f32() / 0.24);
        let buf = Surface::new(dc, p.w, p.h);
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        c.fill(&rect(0, 0, p.w, p.h), lerp(k.field, k.bar, 0.35));
        // Viền mảnh quanh hộp thoại/menu: tách khỏi nền trang, vẫn Pearl.
        c.ring(&rect(0, 0, p.w, p.h), s(14), 1, op(lerp(k.hover, self.ac(), 0.35)), op(lerp(k.hover, self.ac(), 0.35)));
        match &p.kind {
            Kind::Menu(v) => {
                let rs = self.menu_rects(v, p.w);
                let main = p.tag == 1;
                for (i, it) in v.iter().enumerate() {
                    let r = rs[i];
                    let on = p.sel == i as i32;
                    // Menu Aura Pearl: biểu tượng đơn sắc điểm nhấn, không cầu vồng từng mục.
                    match it.look {
                        Look::Banner => {
                            c.round(&r, s(14), op(lerp(k.field, self.ac(), 0.16)));
                            c.round(&rect(r.left + s(16), r.bottom - s(8), s(36), s(3)), s(2), op(self.ac()));
                            if self.account.is_some() {
                                self.avatar(&c, &rect(r.left + s(12), r.top + s(11), s(44), s(44)));
                            } else {
                                c.round(&rect(r.left + s(12), r.top + s(11), s(44), s(44)), s(14), op(k.page));
                                c.logo(r.left + s(19), r.top + s(18), s(30));
                            }
                            let who = self.account.as_ref().map_or("Aura", |a| &a.name);
                            c.text(who, &rect(r.left + s(68), r.top + s(10), s(200), s(26)), &self.fonts.title, k.text, LEFT);
                            c.text(&it.text, &RECT { left: r.left + s(68), top: r.top + s(35), right: r.right - s(8), bottom: r.top + s(55) }, &self.fonts.small, k.dim, LEFT);
                            continue;
                        }
                        Look::Tile => {
                            c.round(&r, s(13), op(if on { k.hover } else { lerp(k.field, k.hover, 0.45) }));
                            if on {
                                c.ring(&r, s(13), s(2), op(self.ac()), op(self.ac()));
                            }
                            let m = (r.left + r.right) / 2;
                            let d = rect(m - s(16), r.top + s(9), s(32), s(32));
                            c.round(&d, s(11), 0x30 << 24 | self.ac() & 0xffffff);
                            c.text(it.glyph, &d, &self.fonts.icon, self.ac(), CENTER);
                            c.text(&it.text, &rect(r.left, r.top + s(45), r.right - r.left, s(20)), &self.fonts.small, k.text, CENTER);
                            continue;
                        }
                        Look::Zoom => {
                            if !it.text.is_empty() {
                                c.text(tr("Zoom"), &rect(s(18), r.top, s(100), s(30)), &self.fonts.semi, k.text, LEFT);
                            }
                            let live = it.ev.is_some();
                            if it.text.is_empty() || on {
                                c.round(&r, s(15), op(if on { k.hover } else { lerp(k.field, k.hover, 0.45) }));
                            }
                            let fg = if !live { lerp(k.bar, k.dim, 0.5) } else if on { self.ac() } else { k.text };
                            if it.text.is_empty() {
                                c.text(it.glyph, &r, &self.fonts.icon, fg, CENTER);
                            } else {
                                c.text(&it.text, &r, &self.fonts.semi, fg, CENTER);
                            }
                            continue;
                        }
                        Look::Row => {}
                    }
                    if it.text.is_empty() {
                        c.fill(&rect(s(14), r.top + s(5), p.w - s(28), 1), k.hover);
                        continue;
                    }
                    if it.ev.is_none() {
                        // Tiêu đề mục; chỉ menu bộ nhớ mới có thanh RAM.
                        if p.tag != 2 {
                            c.text(&it.text, &rect(r.left + s(12), r.top, r.right - s(24), s(38)), &self.fonts.semi, k.dim, LEFT);
                            continue;
                        }
                        c.text(&it.text, &rect(r.left + s(12), r.top, r.right - s(24), s(24)), &self.fonts.semi, k.text, LEFT);
                        let b = rect(r.left + s(12), r.top + s(27), r.right - r.left - s(24), s(5));
                        c.round(&b, s(2), op(k.hover));
                        let w = ((b.right - b.left) as f32 * self.heat()) as i32;
                        c.round(&RECT { right: b.left + w.max(s(5)), ..b }, s(2), op(self.ac()));
                        continue;
                    }
                    if on {
                        c.round(&r, s(10), 0x33 << 24 | self.ac() & 0xffffff);
                    }
                    let g = rect(r.left + s(7), r.top + s(5), s(28), s(28));
                    if main {
                        let al = if on { 0x59 } else { 0x2b } << 24;
                        c.round(&g, s(9), al | self.ac() & 0xffffff);
                    }
                    let fg = if main { self.ac() } else if on || it.on { self.ac() } else { k.dim };
                    match &it.ev {
                        Some(Ev::OpenMark(u)) => self.badge(&c, u, &it.text, g.left + s(5), g.top + s(5), s(18), self.icons.get(host_of(u))),
                        _ => c.text(it.glyph, &g, &self.fonts.icon, fg, CENTER),
                    }
                    let kw = if it.key.is_empty() { s(12) } else { c.text_width(it.key, &self.fonts.small) + s(18) };
                    c.text(&it.text, &RECT { left: r.left + s(44), top: r.top, right: r.right - kw, bottom: r.bottom }, &self.fonts.ui, k.text, LEFT);
                    c.text(it.key, &RECT { right: r.right - s(12), ..r }, &self.fonts.small, k.dim, RIGHT);
                    if it.on {
                        c.text("\u{E73E}", &rect(r.right - s(34), r.top, s(22), s(38)), &self.fonts.icon, self.ac(), CENTER);
                    }
                }
            }

            Kind::SiteInfo { host, secure, view, cookies } => {
                // Kiểu Brave, tông Pearl: domain + X, ba hàng mở rộng tại chỗ.
                let rs = self.site_rects(p);
                c.text(host, &rect(s(20), s(12), p.w - s(76), s(32)), &self.fonts.title, k.text, LEFT);
                if p.sel == 0 {
                    c.round(&rs[0], s(10), op(k.hover));
                }
                c.text("\u{E8BB}", &rs[0], &self.fonts.icon, k.dim, CENTER);
                let rows: [(&str, String, &str); 3] = [
                    ("\u{E72E}", if *secure { "Kết nối này an toàn".into() } else { "Kết nối không an toàn".into() }, "\u{E76C}"),
                    ("\u{E9CE}", "Cookie và dữ liệu trang web".into(), "\u{E76C}"),
                    ("\u{E713}", "Cài đặt trang web".into(), "\u{E8A7}"),
                ];
                for (i, (glyph, label, chev)) in rows.iter().enumerate() {
                    let r = rs[i + 1];
                    if p.sel == (i + 1) as i32 {
                        c.round(&r, s(12), 0x33 << 24 | self.ac() & 0xffffff);
                    }
                    c.text(glyph, &rect(r.left + s(10), r.top, s(28), s(46)), &self.fonts.icon, if i == 0 && *secure { self.ac() } else { k.dim }, CENTER);
                    c.text(label, &rect(r.left + s(48), r.top, r.right - r.left - s(88), s(46)), &self.fonts.ui, k.text, LEFT);
                    let open = *view == (i + 1) as u8;
                    c.text(if open { "\u{E70D}" } else { chev }, &rect(r.right - s(40), r.top, s(28), s(46)), &self.fonts.icon, k.dim, CENTER);
                }
                // Chi tiết phần đang mở, ngay dưới hàng của nó.
                let dy = rs[*view as usize].bottom;
                match view {
                    1 => {
                        let lines: [&str; 3] = if *secure {
                            ["Thông tin bạn gửi tới trang này được mã hóa qua HTTPS.", "Chứng chỉ của trang đã được máy web kiểm tra khi tải.", "WebView2 không cung cấp chi tiết chứng chỉ cho Aura hiển thị thêm."]
                        } else {
                            ["Trang này không dùng HTTPS; thông tin gửi đi có thể bị đọc.", "Đừng nhập mật khẩu hay thông tin thanh toán ở đây.", "Bật Nâng cấp HTTPS trong Aura Shields để thử bản an toàn."]
                        };
                        let mut ly = dy + s(2);
                        for l in lines.iter() {
                            let lh = c.para_height(l, p.w - s(76), &self.fonts.small).max(s(18));
                            c.para(l, &rect(s(56), ly, p.w - s(76), lh), &self.fonts.small, k.dim);
                            ly += lh + s(4);
                        }
                    }
                    2 => {
                        let label = match cookies {
                            Some(n) => format!("Trang này đang có {n} cookie trên máy bạn."),
                            None => "Đang đếm cookie của trang này…".into(),
                        };
                        c.para(&label, &rect(s(56), dy + s(4), p.w - s(76), s(36)), &self.fonts.small, k.dim);
                        c.para("Xóa chỉ gỡ cookie của đúng trang này, không đụng trang khác.", &rect(s(56), dy + s(28), p.w - s(76), s(36)), &self.fonts.small, k.dim);
                        let b = rs[4];
                        c.round(&b, s(20), op(lerp(k.hover, self.ac(), if p.sel == 4 { 0.45 } else { 0.22 })));
                        c.text("Xóa cookie của trang này", &b, &self.fonts.semi, k.text, CENTER);
                    }
                    3 => {
                        let perms = self.set.site_perms.get(&host.to_ascii_lowercase()).copied().unwrap_or([-1; 4]);
                        let names = [("\u{E722}", "Camera"), ("\u{E720}", "Micro"), ("\u{E81D}", "Vị trí"), ("\u{E8BD}", "Thông báo")];
                        for (i, (glyph, name)) in names.iter().enumerate() {
                            let r = rs[4 + i];
                            if p.sel == (4 + i) as i32 {
                                c.round(&r, s(12), 0x33 << 24 | self.ac() & 0xffffff);
                            }
                            c.text(glyph, &rect(r.left + s(10), r.top, s(28), s(44)), &self.fonts.icon, k.dim, CENTER);
                            c.text(name, &rect(r.left + s(48), r.top, s(140), s(44)), &self.fonts.ui, k.text, LEFT);
                            let state = match perms[i] { 1 => "Cho phép", 0 => "Chặn", _ => "Hỏi mỗi lần" };
                            c.text(state, &RECT { right: r.right - s(16), ..r }, &self.fonts.semi, if perms[i] == 1 { self.ac() } else { k.dim }, RIGHT);
                        }
                        let r = rs[8];
                        if p.sel == 8 {
                            c.round(&r, s(12), 0x33 << 24 | self.ac() & 0xffffff);
                        }
                        c.text("\u{EA18}", &rect(r.left + s(10), r.top, s(28), s(46)), &self.fonts.icon, self.ac(), CENTER);
                        c.text("Aura Shields cho trang này", &rect(r.left + s(48), r.top, r.right - r.left - s(88), s(46)), &self.fonts.ui, k.text, LEFT);
                        c.text("\u{E8A7}", &rect(r.right - s(40), r.top, s(28), s(46)), &self.fonts.icon, k.dim, CENTER);
                    }
                    _ => {}
                }
            }
            Kind::Rename { group, .. } => {
                let (head, label, ok) = match *group {
                    PROFILE_NEW => (tr("New profile"), tr("Profile name"), tr("Create")),
                    FOLDER_NEW => (tr("New folder"), tr("Folder name"), tr("Create")),
                    FOLDER_NAME => (tr("Rename folder"), tr("Folder name"), tr("Save")),
                    FOLDER_CREATE => (tr("New folder"), tr("Folder name"), tr("Create")),
                    _ => (tr("Rename group"), tr("Group name"), tr("Save")),
                };
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                c.text(head, &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                c.text(label, &rect(s(22), s(34), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for i in 0..2 {
                    let on = p.sel == i as i32;
                    if on {
                        c.round(&inset(&b[i], -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    if i == 1 {
                        c.round(&b[i], s(19), op(self.ac()));
                    } else {
                        c.round(&b[i], s(19), op(k.hover));
                    }
                    c.text(if i == 1 { ok } else { tr("Cancel") }, &b[i], &self.fonts.semi, if i == 1 { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::ExtSites { .. } => {
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                c.text(tr("Allowed sites"), &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                c.text(tr("Separate with commas. Example: example.com, *.contoh.id"), &rect(s(22), s(38), p.w - s(40), s(20)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for i in 0..2 {
                    let on = p.sel == i as i32;
                    if on {
                        c.round(&inset(&b[i], -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    if i == 1 {
                        c.round(&b[i], s(19), op(self.ac()));
                    } else {
                        c.round(&b[i], s(19), op(k.hover));
                    }
                    c.text(tr(if i == 1 { "Save" } else { "Cancel" }), &b[i], &self.fonts.semi, if i == 1 { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::AddMark { edit, folder, .. } => {
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                let head = if edit.is_some() { tr("Edit bookmark") } else { tr("Add bookmark") };
                c.text(head, &rect(s(20), s(9), p.w - s(40), s(24)), &self.fonts.title, k.text, LEFT);
                if !folder.is_empty() {
                    c.text(&format!("{}: {folder}", tr("Folder")), &rect(s(20), s(150), p.w - s(40), s(18)), &self.fonts.small, k.dim, LEFT);
                }
                c.text(tr("Name"), &rect(s(22), s(34), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                c.text(tr("Address"), &rect(s(22), s(104), p.w - s(40), s(16)), &self.fonts.small, k.dim, LEFT);
                let b = self.ask_buttons(p);
                for i in 0..2 {
                    let on = p.sel == i as i32;
                    if on {
                        c.round(&inset(&b[i], -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    if i == 1 {
                        c.round(&b[i], s(19), op(self.ac()));
                    } else {
                        c.round(&b[i], s(19), op(k.hover));
                    }
                    c.text(tr(if i == 1 { "Save" } else { "Cancel" }), &b[i], &self.fonts.semi, if i == 1 { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::Form { title, sub, fields, buttons, .. } => {
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                c.text(title, &rect(s(20), s(10), p.w - s(40), s(28)), &self.fonts.title, k.text, LEFT);
                let sub_h = if sub.is_empty() {
                    0
                } else {
                    let h = c.para_height(sub, p.w - s(40), &self.fonts.small);
                    c.para(sub, &RECT { left: s(20), top: s(40), right: p.w - s(20), bottom: s(40) + h }, &self.fonts.small, k.dim);
                    h.max(s(18)) + s(8)
                };
                for (i, (label, _, _)) in fields.iter().enumerate() {
                    let y = s(58) + sub_h + i as i32 * s(62);
                    c.text(label, &rect(s(22), y, p.w - s(40), s(18)), &self.fonts.small, k.dim, LEFT);
                    // Khung ô nhập vẽ tay; EDIT thật nằm lọt bên trong.
                    let fr = rect(s(20), y + s(20), p.w - s(40), s(32));
                    c.round(&fr, s(9), op(lerp(k.hover, self.ac(), 0.35)));
                    c.round(&inset(&fr, 1), s(8), op(k.field));
                }
                let b = self.form_buttons(p);
                for (i, label) in buttons.iter().enumerate() {
                    let on = p.sel == i as i32;
                    let main = i == buttons.len() - 1;
                    if on {
                        c.round(&inset(&b[i], -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    c.round(&b[i], s(20), op(if main { self.ac() } else { k.hover }));
                    c.text(label, &b[i], &self.fonts.semi, if main { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::PwBubble { update, host, show, .. } => {
                // Bong bóng kiểu Chrome: chìa khóa + tiêu đề, X góc phải,
                // trang + tên đăng nhập + mật khẩu che, mắt hiện/ẩn, hai nút.
                let chip = rect(s(20), s(14), s(36), s(36));
                c.round(&chip, s(12), 0x2b << 24 | self.ac() & 0xffffff);
                c.text("\u{E8D7}", &chip, &self.fonts.icon, self.ac(), CENTER);
                let title = if *update { "Cập nhật mật khẩu?" } else { "Lưu mật khẩu?" };
                c.text(title, &rect(s(66), s(12), p.w - s(120), s(26)), &self.fonts.title, k.text, LEFT);
                c.text(host, &rect(s(66), s(38), p.w - s(120), s(20)), &self.fonts.small, k.dim, LEFT);
                let b = self.pw_bubble_rects(p);
                let x_on = p.sel == 1;
                if x_on {
                    c.round(&b[1], s(10), op(k.hover));
                }
                c.text("\u{E711}", &b[1], &self.fonts.icon, k.dim, CENTER);
                for (i, label, fy) in [(0usize, "Tên đăng nhập", s(84)), (1, "Mật khẩu", s(144))] {
                    c.text(label, &rect(s(22), fy - s(20), p.w - s(40), s(18)), &self.fonts.small, k.dim, LEFT);
                    let fr = rect(s(20), fy, p.w - s(40), s(32));
                    c.round(&fr, s(9), op(lerp(k.hover, self.ac(), 0.35)));
                    c.round(&inset(&fr, 1), s(8), op(k.field));
                    let _ = i;
                }
                let eye_on = p.sel == 3;
                if eye_on {
                    c.round(&b[3], s(9), op(k.hover));
                }
                c.text(if *show { "\u{ED1A}" } else { "\u{E7B3}" }, &b[3], &self.fonts.icon, k.dim, CENTER);
                for (i, label) in [(0i32, "Không bao giờ"), (2, if *update { "Cập nhật" } else { "Lưu" })] {
                    let r = b[i as usize];
                    let main = i == 2;
                    if p.sel == i {
                        c.round(&inset(&r, -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    c.round(&r, s(20), op(if main { self.ac() } else { k.hover }));
                    c.text(label, &r, &self.fonts.semi, if main { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::ClearData => {
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                c.text(tr("Clear browsing data"), &rect(s(20), s(12), p.w - s(40), s(30)), &self.fonts.title, k.text, LEFT);
                c.text(tr("Time range"), &rect(s(22), s(52), p.w - s(40), s(20)), &self.fonts.small, k.dim, LEFT);
                let rs = self.clear_rects(p);
                for (i, label) in ["Last hour", "Last 24 hours", "Last 7 days", "Last 4 weeks", "All time"].iter().enumerate() {
                    let r = rs[i];
                    let on = self.clear_range as usize == i;
                    if p.sel == i as i32 {
                        c.round(&inset(&r, -s(2)), s(12), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    c.round(&r, s(10), op(if on { self.ac() } else { k.hover }));
                    c.text(tr(label), &r, &self.fonts.small, if on { self.on_ac() } else { k.text }, CENTER);
                }
                c.text(tr("Data to clear"), &rect(s(22), s(140), p.w - s(40), s(20)), &self.fonts.small, k.dim, LEFT);
                let cats = [
                    ("Browsing history", "Trang đã xem trong khoảng thời gian đã chọn"),
                    ("Cookies and site data", "Anh sẽ đăng xuất khỏi các trang trong khoảng này"),
                    ("Cached files and images", "Giải phóng dung lượng, trang tải lại chậm hơn lần đầu"),
                    ("Download history", "Chỉ xóa danh sách, tệp đã tải vẫn còn"),
                    ("Saved passwords", "Chỉ xóa khi chọn Tất cả"),
                    ("Autofill form data", "Thông tin biểu mẫu trang web đã ghi nhớ"),
                ];
                for (i, (title, sub)) in cats.iter().enumerate() {
                    let r = rs[5 + i];
                    let disabled = i == 4 && self.clear_range != 4;
                    if p.sel == (5 + i) as i32 && !disabled {
                        c.round(&r, s(10), 0x33 << 24 | self.ac() & 0xffffff);
                    }
                    let boxr = rect(r.left + s(8), r.top + s(9), s(20), s(20));
                    c.round(&boxr, s(6), op(if self.clear_cats[i] && !disabled { self.ac() } else { k.hover }));
                    if self.clear_cats[i] && !disabled {
                        c.text("\u{E73E}", &boxr, &self.fonts.tiny, self.on_ac(), CENTER);
                    }
                    let fg = if disabled { lerp(k.bar, k.dim, 0.5) } else { k.text };
                    c.text(tr(title), &rect(r.left + s(42), r.top + s(1), r.right - r.left - s(50), s(20)), &self.fonts.bold, fg, LEFT);
                    c.text(tr(sub), &rect(r.left + s(42), r.top + s(20), r.right - r.left - s(50), s(18)), &self.fonts.small, k.dim, LEFT);
                }
                for (i, label) in [(11usize, "Cancel"), (12usize, "Clear data")] {
                    let r = rs[i];
                    if p.sel == i as i32 {
                        c.round(&inset(&r, -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    c.round(&r, s(19), op(if i == 12 { self.ac() } else { k.hover }));
                    c.text(tr(label), &r, &self.fonts.semi, if i == 12 { self.on_ac() } else { k.text }, CENTER);
                }
            }
            Kind::Ask(text, ok, ev, cancel) => {
                c.round(&rect(s(20), s(2), s(44), s(3)), s(2), op(self.ac()));
                self.chip(&c, s(22), s(24) + s(22), s(44), if ev.is_some() { "\u{E7BA}" } else { "\u{E946}" });
                c.para(text, &RECT { left: s(84), top: s(34), right: p.w - s(24), bottom: p.h - s(66) }, &self.fonts.bold, k.text);
                let b = self.ask_buttons(p);
                for i in 0..2 {
                    if i == 0 && !cancel {
                        continue;
                    }
                    let on = p.sel == i as i32;
                    if on {
                        c.round(&inset(&b[i], -s(3)), s(22), 0x60 << 24 | self.ac() & 0xffffff);
                    }
                    if i == 1 {
                        c.round(&b[i], s(19), op(self.ac()));
                    } else {
                        c.round(&b[i], s(19), op(k.hover));
                    }
                    c.text(tr(if i == 1 { ok } else { "Cancel" }), &b[i], &self.fonts.semi, if i == 1 { self.on_ac() } else { k.text }, CENTER);
                }
            }
        }
        if fade < 1.0 {
            c.shade(&rect(0, 0, p.w, p.h), (((1.0 - fade) * 170.0) as u32) << 24 | (lerp(k.field, k.bar, 0.35) & 0xffffff));
        }
        buf.copy_to(dc, 0, 0);
    }
}

#[cfg(test)]
mod anim_tests {
    use super::*;

    #[test]
    fn easing_va_lam_muot() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.95); // đáp nhanh, đuôi nhẹ
        // Cùng thời gian, chia khung khác nhau cho cùng kết quả xấp xỉ.
        let run = |steps: u32| {
            let dt = 0.2 / steps as f32;
            let mut v = 0.0f32;
            for _ in 0..steps {
                v += (1.0 - v) * smooth_alpha(dt, 0.045);
            }
            v
        };
        assert!((run(6) - run(24)).abs() < 0.01);
        assert!(run(12) > 0.98);
    }

    #[test]
    fn mau_nhan_duoc_lam_diu_va_chu_doc_ro() {
        // Xanh lá tươi bão hoà phải dịu xuống rõ rệt, vẫn giữ sắc xanh.
        let c = soften(0x53d400, false);
        let (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255);
        assert!(g > r && g > b, "vẫn là xanh: #{c:06x}");
        assert!(g - r.min(b) < 90, "hết chói gắt: #{c:06x}");
        // Chữ trên nền sáng là nâu đen, trên nền tối là kem.
        assert_eq!(readable_on(0xf3efe6), 0x2a2114);
        assert_eq!(readable_on(0x171512), 0xf7f3ea);
        assert_eq!(readable_on(0x000000), 0xf7f3ea);
        assert_eq!(readable_on(0xffffff), 0x2a2114);
    }
}
