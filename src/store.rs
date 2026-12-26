//! Dữ liệu đã lưu (cài đặt, dấu trang, lịch sử, phiên), bộ phân tích địa chỉ và danh sách chặn.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HISTORY_MAX: usize = 5000;

pub const ENGINES: [(&str, &str); 5] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
];

/// Phím tắt tìm kiếm kiểu Brave: gõ `@youtube từ khóa` hoặc `!yt từ khóa` ở thanh địa chỉ.
/// Mỗi dòng: (từ khóa, tên hiển thị, mẫu URL chứa `{}`, trang chủ khi không có từ khóa).
/// Thêm dòng mới vào bảng này là có thêm phím tắt, cả dạng `@` lẫn `!`.
pub const SHORTCUTS: &[(&str, &str, &str, &str)] = &[
    ("youtube", "YouTube", "https://www.youtube.com/results?search_query={}", "https://www.youtube.com"),
    ("yt", "YouTube", "https://www.youtube.com/results?search_query={}", "https://www.youtube.com"),
    ("github", "GitHub", "https://github.com/search?q={}", "https://github.com"),
    ("gh", "GitHub", "https://github.com/search?q={}", "https://github.com"),
    ("google", "Google", "https://www.google.com/search?q={}", "https://www.google.com"),
    ("g", "Google", "https://www.google.com/search?q={}", "https://www.google.com"),
    ("wikipedia", "Wikipedia", "https://vi.wikipedia.org/w/index.php?search={}", "https://vi.wikipedia.org"),
    ("w", "Wikipedia", "https://vi.wikipedia.org/w/index.php?search={}", "https://vi.wikipedia.org"),
    ("bing", "Bing", "https://www.bing.com/search?q={}", "https://www.bing.com"),
    ("brave", "Brave Search", "https://search.brave.com/search?q={}", "https://search.brave.com"),
    ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={}", "https://duckduckgo.com"),
    ("maps", "Google Maps", "https://www.google.com/maps/search/{}", "https://www.google.com/maps"),
    ("facebook", "Facebook", "https://www.facebook.com/search/top/?q={}", "https://www.facebook.com"),
    ("fb", "Facebook", "https://www.facebook.com/search/top/?q={}", "https://www.facebook.com"),
    ("shopee", "Shopee", "https://shopee.vn/search?keyword={}", "https://shopee.vn"),
    ("tiki", "Tiki", "https://tiki.vn/search?q={}", "https://tiki.vn"),
    ("lazada", "Lazada", "https://www.lazada.vn/catalog/?q={}", "https://www.lazada.vn"),
    ("dich", "Google Dịch", "https://translate.google.com/?sl=auto&tl=vi&text={}&op=translate", "https://translate.google.com"),
    ("anh", "Google Hình ảnh", "https://www.google.com/search?tbm=isch&q={}", "https://images.google.com"),
    ("tin", "Google Tin tức", "https://news.google.com/search?q={}&hl=vi", "https://news.google.com"),
];

/// Nhận diện phím tắt ở đầu nội dung gõ: `@youtube nhạc` / `!yt nhạc`.
/// Trả về (tên máy tìm, từ khóa còn lại, URL đích). Từ khóa lạ thì None.
pub fn parse_shortcut(input: &str) -> Option<(&'static str, String, String)> {
    let text = input.trim();
    let rest = text.strip_prefix('@').or_else(|| text.strip_prefix('!'))?;
    let (key, query) = match rest.split_once(char::is_whitespace) {
        Some((k, q)) => (k, q.trim()),
        None => (rest, ""),
    };
    let (_, name, template, home) = SHORTCUTS.iter().find(|s| s.0.eq_ignore_ascii_case(key))?;
    let url = if query.is_empty() {
        home.to_string()
    } else {
        template.replace("{}", &encode_query(query))
    };
    Some((name, query.to_string(), url))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: usize,
    pub adblock: bool,
    /// Số giây trước khi tab không hoạt động bị đưa vào trạng thái ngủ.
    pub sleep_secs: u64,
    /// Số phút trước khi tab đang ngủ bị giải phóng hoàn toàn khỏi bộ nhớ. 0 = không bao giờ.
    pub discard_min: u64,
    pub restore: bool,
    pub bookmark_bar: bool,
    /// Thanh dấu trang chỉ hiện ở trang đầu.
    pub bar_home: bool,
    /// "theme:N" hoặc "file:tên-tệp" trong thư mục dữ liệu.
    pub wallpaper: String,
    pub accent: usize,
    /// 0 = theo Windows, 1 = tối, 2 = sáng.
    pub mode: u8,
    /// Hình nền Kawah theo bộ nhớ và giờ.
    pub live_wall: bool,
    /// MB; trên mức này các tab khác lập tức bị đưa vào trạng thái ngủ. 0 = không giới hạn.
    pub mem_limit: u64,
    /// Số phút đến khi Tab Bara hết hạn.
    pub burn_min: u64,
    /// Thứ tự trong `lang::LANGS`; 0 = tiếng Anh.
    pub lang: usize,
    /// Thứ tự trong `ui::DNS` và địa chỉ DoH tự gõ.
    pub dns: usize,
    pub dns_own: String,
    /// Hỏi GitHub xem có phiên bản mới không.
    pub updates: bool,
    /// Đã bỏ qua màn chào lần đầu.
    pub welcomed: bool,
    /// Tab xếp dọc xuống ở phía trái.
    pub side_tabs: bool,
    /// Tab dọc chỉ hiện biểu tượng và mở rộng khi con trỏ chạm vào.
    pub side_slim: bool,
    /// Ngôn ngữ đích khi dịch; trống = theo ngôn ngữ giao diện.
    pub tr_lang: String,
    /// Nút dịch hiện khi chọn văn bản trên trang.
    pub tr_quick: bool,
    /// Bộ nhớ đệm web không ghi xuống đĩa, để giảm ghi lên SSD.
    pub ram_cache: bool,
    /// Sao chép dấu trang, lịch sử và cài đặt lên Google Drive của người dùng. Tắt trừ khi được bật.
    pub drive_sync: bool,
    /// Proxy riêng cho hồ sơ này: 0 = tắt, 1 = HTTP, 2 = SOCKS5.
    pub proxy_mode: u8,
    pub proxy_host: String,
    pub proxy_port: u16,
    pub proxy_user: String,
    pub proxy_pass: String,
    /// Gợi ý tìm kiếm trực tuyến từ Google khi gõ ở thanh địa chỉ.
    #[serde(default = "default_true")]
    pub online_suggest: bool,
    /// Lớp bảo vệ riêng tư Aura Shield.
    #[serde(default = "default_true")]
    pub privacy_shield: bool,
    #[serde(default = "default_true")]
    pub block_3p_cookies: bool,
    #[serde(default = "default_true")]
    pub https_upgrade: bool,
    #[serde(default = "default_true")]
    pub fingerprint_guard: bool,
    /// Chế độ Aura Shield chống nhận diện: 0 = Chuẩn (giá trị thật, nhất quán —
    /// mặc định, điểm trust xanh nhất), 1 = Farbling (nhiễu vân tay kiểu Brave).
    #[serde(default)]
    pub shield_mode: u8,
    /// Trang tab mới cá nhân.
    #[serde(default = "default_true")]
    pub widget_clock: bool,
    #[serde(default = "default_true")]
    pub widget_shortcuts: bool,
    #[serde(default = "default_true")]
    pub widget_tasks: bool,
    #[serde(default = "default_true")]
    pub widget_notes: bool,
    pub widget_news: bool,
    pub note_text: String,
    pub tasks_text: String,
    /// Giao diện tự đổi sáng/tối theo giờ trong ngày.
    pub auto_time_mode: bool,
    /// Mức zoom nhớ theo host.
    pub zoom_by_host: std::collections::HashMap<String, f64>,
    /// Ghi đè Aura Shield theo host trang (panel Shields). Chỉ lưu mục khác mặc định.
    #[serde(default)]
    pub shield_sites: std::collections::HashMap<String, SiteShield>,
    /// Quyền theo trang (popup thông tin trang): host -> [camera, micro, vị trí,
    /// thông báo], mỗi mục -1 = hỏi mỗi lần, 0 = chặn, 1 = cho phép.
    #[serde(default)]
    pub site_perms: std::collections::HashMap<String, [i8; 4]>,
    /// Xóa cookie/cache/lịch sử khi đóng trình duyệt.
    #[serde(default)]
    pub clear_on_close: bool,
    /// Lần cập nhật bộ lọc quảng cáo gần nhất (unix giây); 0 = chưa từng.
    #[serde(default)]
    pub filters_updated: u64,
    /// Aura Sync mã hóa đầu cuối bằng mã đồng bộ. Mã lưu riêng (DPAPI), không ở đây.
    #[serde(default)]
    pub aura_sync: bool,
    /// Máy chủ Aura Sync; trống = mặc định.
    #[serde(default)]
    pub sync_server: String,
    /// Chế độ nhà phát triển ở trang tiện ích (kiểu Chrome/Brave): nạp thư mục
    /// chưa đóng gói, đóng gói, cập nhật ngay, hiện ID trên thẻ.
    #[serde(default)]
    pub ext_dev: bool,
    /// Trình quản lý mật khẩu Aura: đề nghị lưu khi đăng nhập.
    #[serde(default = "default_true")]
    pub pw_offer: bool,
    /// Tự điền mật khẩu đã lưu khi trang đăng nhập hiện ra.
    #[serde(default = "default_true")]
    pub pw_autofill: bool,
    /// Đồng bộ mật khẩu qua Aura Sync (mã hóa đầu cuối). Mặc định tắt,
    /// người dùng tự bật ở trang Mật khẩu; lựa chọn này không đồng bộ sang máy khác.
    #[serde(default)]
    pub pw_sync: bool,
    /// Màu chủ đạo tùy chỉnh (0xRRGGBB); 0 = dùng bảng màu có sẵn.
    /// Khi khác 0 và `accent` >= số màu có sẵn, màu này thắng.
    #[serde(default)]
    pub custom_accent: u32,
    /// Màu nền giao diện tùy chỉnh cho chế độ sáng/tối (0xRRGGBB + bit 24
    /// đánh dấu đã chọn, để cả màu đen #000000 cũng dùng được); 0 = Aura Pearl.
    #[serde(default)]
    pub custom_bg_light: u32,
    #[serde(default)]
    pub custom_bg_dark: u32,
    /// Mật độ giao diện: 0 gọn, 1 vừa (mặc định), 2 thoáng.
    #[serde(default = "default_one_u8")]
    pub density: u8,
    /// Bo góc: 0 ít, 1 vừa (mặc định), 2 nhiều.
    #[serde(default = "default_one_u8")]
    pub corner: u8,
    /// Cỡ chữ giao diện: 0 nhỏ, 1 vừa (mặc định), 2 lớn.
    #[serde(default = "default_one_u8")]
    pub font_scale: u8,
    /// Làm tối hình nền tab mới: 0..=3.
    #[serde(default)]
    pub wall_dim: u8,
    /// Làm mờ hình nền tab mới: 0..=3.
    #[serde(default)]
    pub wall_blur: u8,
    /// Giờ bắt đầu/kết thúc chế độ sáng khi tự đổi theo giờ.
    #[serde(default = "default_day_start")]
    pub auto_start_hour: u8,
    #[serde(default = "default_day_end")]
    pub auto_end_hour: u8,
    /// Bố cục tab mới: 0 cột phải, 1 căn giữa, 2 tối giản.
    #[serde(default)]
    pub home_layout: u8,
    #[serde(default = "default_true")]
    pub widget_greeting: bool,
    #[serde(default = "default_true")]
    pub widget_search: bool,
    /// Khi mở Aura: 0 khôi phục phiên, 1 tab mới, 2 trang chỉ định.
    #[serde(default)]
    pub startup_mode: u8,
    #[serde(default)]
    pub startup_url: String,
    /// Máy tìm kiếm tự thêm: (tên, mẫu URL chứa {} hoặc tiền tố truy vấn).
    #[serde(default)]
    pub custom_engines: Vec<(String, String)>,
    /// Thư mục tải xuống; trống = thư mục Downloads của Windows.
    #[serde(default)]
    pub download_dir: String,
    /// Hỏi nơi lưu trước mỗi lần tải.
    #[serde(default)]
    pub dl_ask: bool,
    /// Zoom trang mặc định (1.0 = 100%).
    #[serde(default = "default_zoom")]
    pub page_zoom: f64,
    /// Tăng tốc phần cứng (GPU) của máy web; tắt cần khởi động lại máy web.
    #[serde(default = "default_true")]
    pub hw_accel: bool,
    /// Chạy nền ở khay hệ thống khi đóng cửa sổ.
    #[serde(default)]
    pub bg_mode: bool,
    /// Tự cập nhật bộ lọc quảng cáo mỗi tuần (1.4.0: tắt được, xem trang
    /// Quyền riêng tư aura://privacy để biết Aura liên lạc máy chủ nào).
    #[serde(default = "default_true")]
    pub filter_update: bool,
    /// Tự lấy logo (favicon) cho dấu trang từ chính trang web đó.
    #[serde(default = "default_true")]
    pub favicon_fetch: bool,
    /// Cử chỉ chuột: giữ chuột phải kéo để quay lại/tiến/tải lại/đóng tab.
    #[serde(default = "default_true")]
    pub mouse_gestures: bool,
    /// Kéo thả siêu tốc: kéo liên kết/ảnh/chữ thả ra vùng trống mở tab mới.
    #[serde(default = "default_true")]
    pub super_drag: bool,
}

/// Ghi đè Shields cho một trang; None = theo cài đặt chung.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteShield {
    pub shield: Option<bool>,
    pub ads: Option<bool>,
    pub cookies3p: Option<bool>,
    pub https: Option<bool>,
    /// 0 = Chuẩn, 1 = Farbling.
    pub mode: Option<u8>,
}

impl SiteShield {
    pub fn is_default(&self) -> bool {
        self.shield.is_none() && self.ads.is_none() && self.cookies3p.is_none()
            && self.https.is_none() && self.mode.is_none()
    }
}

fn default_true() -> bool { true }
fn default_one_u8() -> u8 { 1 }
fn default_day_start() -> u8 { 6 }
fn default_day_end() -> u8 { 18 }
fn default_zoom() -> f64 { 1.0 }

impl Settings {
    /// Địa chỉ proxy cho `--proxy-server`, không kèm thông tin xác thực. Trống khi tắt/chưa đầy đủ.
    pub fn proxy_url(&self) -> String {
        let scheme = match self.proxy_mode {
            1 => "http",
            2 => "socks5",
            _ => return String::new(),
        };
        let host = self.proxy_host.trim();
        if host.is_empty() || self.proxy_port == 0 {
            return String::new();
        }
        format!("{scheme}://{host}:{}", self.proxy_port)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: 0,
            adblock: true,
            sleep_secs: 30,
            discard_min: 15,
            restore: true,
            bookmark_bar: true,
            bar_home: false,
            wallpaper: "theme:0".into(),
            accent: 0,
            mode: 0,
            live_wall: true,
            mem_limit: 800,
            burn_min: 10,
            lang: 5,
            dns: 0,
            dns_own: String::new(),
            updates: true,
            welcomed: false,
            side_tabs: false,
            side_slim: false,
            tr_lang: String::new(),
            tr_quick: false,
            ram_cache: false,
            drive_sync: false,
            proxy_mode: 0,
            proxy_host: String::new(),
            proxy_port: 0,
            proxy_user: String::new(),
            proxy_pass: String::new(),
            online_suggest: true,
            privacy_shield: true,
            block_3p_cookies: true,
            https_upgrade: true,
            fingerprint_guard: true,
            shield_mode: 0,
            widget_clock: true,
            widget_shortcuts: true,
            widget_tasks: true,
            widget_notes: true,
            widget_news: false,
            note_text: String::new(),
            tasks_text: String::new(),
            auto_time_mode: false,
            zoom_by_host: Default::default(),
            shield_sites: Default::default(),
            site_perms: Default::default(),
            clear_on_close: false,
            filters_updated: 0,
            aura_sync: false,
            sync_server: String::new(),
            ext_dev: false,
            pw_offer: true,
            pw_autofill: true,
            pw_sync: false,
            custom_accent: 0,
            custom_bg_light: 0,
            custom_bg_dark: 0,
            density: 1,
            corner: 1,
            font_scale: 1,
            wall_dim: 0,
            wall_blur: 0,
            auto_start_hour: 6,
            auto_end_hour: 18,
            home_layout: 0,
            widget_greeting: true,
            widget_search: true,
            startup_mode: 0,
            startup_url: String::new(),
            custom_engines: Vec::new(),
            download_dir: String::new(),
            dl_ask: false,
            page_zoom: 1.0,
            hw_accel: true,
            bg_mode: false,
            filter_update: true,
            favicon_fetch: true,
            mouse_gestures: true,
            super_drag: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[derive(Default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// Tên thư mục, trống khi ở ngoài thư mục. Thư mục tồn tại chừng nào còn chứa mục.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
}

/// Một tab được lưu cho phiên: địa chỉ, tiêu đề và việc nó được ghim hay thuộc nhóm màu.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group: u8,
}

/// Nhóm tab: màu (1..=6), tên và việc nó đang được thu gọn hay không.
#[derive(Clone, Serialize, Deserialize)]
pub struct Group {
    pub color: u8,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// Một trang trong Danh sách đọc (Đọc sau), lưu ở `doc-sau.json` theo hồ sơ.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingItem {
    pub url: String,
    pub title: String,
    /// Lúc lưu (unix giây).
    pub added: u64,
    pub read: bool,
    /// Lần sửa gần nhất (đánh dấu đã đọc/chưa đọc), để gộp đồng bộ.
    pub updated: u64,
}

impl Default for ReadingItem {
    fn default() -> Self {
        Self { url: String::new(), title: String::new(), added: 0, read: false, updated: 0 }
    }
}

/// Thêm trang vào danh sách đọc. Đã có thì không nhân đôi: giữ nguyên,
/// chỉ đưa về chưa đọc nếu đang đã đọc (lưu lại nghĩa là muốn đọc lại).
/// Trả về true nếu danh sách thay đổi.
pub fn reading_add(list: &mut Vec<ReadingItem>, url: &str, title: &str, now: u64) -> bool {
    if url.is_empty() {
        return false;
    }
    if let Some(it) = list.iter_mut().find(|i| i.url == url) {
        if it.read {
            it.read = false;
            it.updated = now;
            return true;
        }
        return false;
    }
    list.push(ReadingItem {
        url: url.into(),
        title: if title.is_empty() { host_of(url).into() } else { title.into() },
        added: now,
        read: false,
        updated: now,
    });
    true
}

/// Đánh dấu đã đọc/chưa đọc theo URL. Trả về true nếu có mục khớp.
pub fn reading_set_read(list: &mut [ReadingItem], url: &str, read: bool, now: u64) -> bool {
    match list.iter_mut().find(|i| i.url == url) {
        Some(it) => {
            it.read = read;
            it.updated = now;
            true
        }
        None => false,
    }
}

/// Xóa khỏi danh sách đọc theo URL. Trả về true nếu có mục bị xóa.
pub fn reading_remove(list: &mut Vec<ReadingItem>, url: &str) -> bool {
    let before = list.len();
    list.retain(|i| i.url != url);
    list.len() != before
}

/// Gộp danh sách đọc từ thiết bị khác: hợp nhất theo URL, bản sửa mới hơn
/// thắng trạng thái đã đọc, `added` lấy sớm nhất. Xóa không đồng bộ
/// (giống dấu trang: xóa ở một máy có thể hiện lại từ máy khác).
pub fn reading_merge(remote: Vec<ReadingItem>, local: &[ReadingItem]) -> Vec<ReadingItem> {
    let mut out = remote;
    for it in local {
        match out.iter_mut().find(|r| r.url == it.url) {
            Some(r) => {
                r.added = r.added.min(it.added);
                if it.updated > r.updated {
                    r.read = it.read;
                    r.updated = it.updated;
                    if !it.title.is_empty() {
                        r.title = it.title.clone();
                    }
                }
            }
            None => out.push(it.clone()),
        }
    }
    out.sort_by(|a, b| b.added.cmp(&a.added));
    out
}

/// Vị trí cửa sổ lần cuối: trái, trên, phải, dưới và việc nó có được phóng to hay không.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place(pub i32, pub i32, pub i32, pub i32, pub bool);

/// Tên họ gói khi Aura được cài từ Microsoft Store (MSIX), ngoài ra là None.
pub fn package() -> Option<String> {
    let (mut b, mut n) = ([0u16; 128], 128u32);
    let r = unsafe {
        windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName(&mut n, Some(windows::core::PWSTR(b.as_mut_ptr())))
    };
    (r.0 == 0 && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
}

/// Thư mục dữ liệu gốc (hồ sơ "Main"). Các hồ sơ có tên lồng dưới `profiles/`.
fn base_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("AURA_DATA").or_else(|| std::env::var_os("MADIFY_DATA")) {
        return d.into();
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()));
    // Gói Store: LocalState không bị Windows chuyển hướng, nên Aura và WebView2 thấy cùng một tệp.
    if let Some(p) = package() {
        return local.join("Packages").join(p).join("LocalState");
    }
    // Chế độ portable: thư mục "data" bên cạnh aura.exe.
    if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("data"))) {
        if d.is_dir() {
            return d;
        }
    }
    // Di trú dữ liệu từ tên cũ: đổi tên thư mục một lần, giữ nguyên hồ sơ.
    let dir = local.join("Aura");
    let old = local.join("Madify");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

/// Loại bỏ ký tự không an toàn khỏi tên hồ sơ (ngăn nhảy thư mục, giới hạn độ dài).
pub fn clean_profile(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(40)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Thư mục dữ liệu cho một hồ sơ. `None`, trống hoặc "default" nghĩa là hồ sơ Utama (gốc).
pub fn data_dir_for(profile: Option<&str>) -> PathBuf {
    let base = base_dir();
    if let Some(name) = profile {
        let clean = clean_profile(name);
        if !clean.is_empty() && clean != "default" {
            // Windows không phân biệt chữ hoa-thường: "kerja" và "Kerja" là cùng một thư mục,
            // nên dùng cách viết đã có sẵn để dữ liệu của nó không bị hai tiến trình mở cùng lúc.
            let known = profiles().into_iter().find(|p| p.to_lowercase() == clean.to_lowercase());
            return base.join("profiles").join(known.unwrap_or(clean));
        }
    }
    base
}

/// Danh sách tên các hồ sơ có tên đã tồn tại (ngoài Utama), xếp theo bảng chữ cái.
pub fn profiles() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(base_dir().join("profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    v.sort();
    v
}

/// Tên tệp dữ liệu cũ (trước 1.4.0) cho từng tên mới: đọc được cả hai,
/// ghi luôn theo tên mới rồi xóa tên cũ. Thư mục máy web và thư mục tiện
/// ích giữ nguyên tên cũ vì chứa dữ liệu đăng nhập/tiện ích đã cài.
pub fn legacy_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "settings.json" => "pengaturan.json",
        "history.json" => "riwayat.json",
        "session.json" => "sesi.json",
        "downloads.json" => "unduhan.json",
        "window.json" => "jendela.json",
        "engine-settings.json" => "setelan-mesin.json",
        "extensions.json" => "ekstensi.json",
        "extension-menus.json" => "ekstensi-menu.json",
        "account.json" => "akun.json",
        "account-photo" => "akun-foto",
        "account-token" => "akun-token",
        "reading-list.json" => "doc-sau.json",
        "vault.json" => "mat-khau.json",
        "other-device-tabs.json" => "tabs-thiet-bi-khac.json",
        "bookmarks.json" => "bookmark.json",
        _ => return None,
    })
}

/// Đường dẫn tệp dữ liệu: ưu tiên tên mới, chưa có thì dùng tên cũ.
pub fn data_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if path.exists() {
        return path;
    }
    match legacy_name(name) {
        Some(old) if dir.join(old).exists() => dir.join(old),
        _ => path,
    }
}

pub fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let path = data_path(dir, name);
    let raw = std::fs::read(&path).ok()?;
    match serde_json::from_slice(&raw) {
        Ok(v) => Some(v),
        Err(_) => {
            // Đừng để tệp hỏng bị ghi đè lặng lẽ: lưu một bản sao của nó.
            let _ = std::fs::rename(&path, dir.join(format!("{name}.corrupt")));
            None
        }
    }
}

/// Ghi vào tệp tạm rồi thay thế, để dữ liệu cũ an toàn nếu thất bại giữa chừng.
pub fn save<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) -> bool {
    let tmp = dir.join(format!("{name}.tmp"));
    let done = serde_json::to_vec(value)
        .ok()
        .and_then(|raw| std::fs::write(&tmp, raw).ok())
        .and_then(|_| std::fs::rename(&tmp, dir.join(name)).ok())
        .is_some();
    if done {
        if let Some(old) = legacy_name(name) {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }
    done
}

/// Mã hóa dữ liệu bằng DPAPI (chỉ cùng tài khoản Windows mới mở được). Dùng cho refresh token Google.
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let mut input = data.to_vec();
    let indata = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&indata, windows::core::PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

/// Mở dữ liệu đã được mã hóa bằng `protect`.
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let mut input = data.to_vec();
    let indata = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&indata, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn encode_query(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Biến nội dung người dùng gõ thành URL, hoặc tìm kiếm nếu không phải địa chỉ.
pub fn resolve(input: &str, engine: usize) -> String {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    if ["http://", "https://", "file:///", "madify://", "aura://", "view-source:", "chrome-extension://"].iter().any(|p| lower.starts_with(p))
        || lower == "about:blank"
    {
        return text.to_string();
    }
    let b = text.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        let path = text.replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23");
        return format!("file:///{path}");
    }
    if let Some((_, _, url)) = parse_shortcut(text) {
        return url;
    }
    if !text.contains(char::is_whitespace) {
        let host_port = text.split(['/', '?', '#']).next().unwrap_or("");
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
        let local = host.eq_ignore_ascii_case("localhost");
        let ip = host.parse::<std::net::Ipv4Addr>().is_ok();
        let tld_ok = host.rsplit_once('.').is_some_and(|(name, tld)| {
            !name.is_empty() && tld.chars().count() >= 2 && tld.chars().all(|c| c.is_alphabetic() || c == '-')
                || tld.starts_with("xn--")
        });
        let chars_ok = !host.starts_with('.')
            && !host.contains("..")
            && host.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.' || c == '_');
        if port_ok && (local || ip) {
            return format!("http://{text}");
        }
        if port_ok && chars_ok && tld_ok {
            return format!("https://{text}");
        }
    }
    let base = ENGINES.get(engine).unwrap_or(&ENGINES[0]).1;
    format!("{base}{}", encode_query(text))
}

/// Như `resolve`, nhưng máy tìm có thể là máy tự thêm (chỉ số sau ENGINES).
pub fn resolve_in(input: &str, engine: usize, custom: &[(String, String)]) -> String {
    if engine < ENGINES.len() {
        return resolve(input, engine);
    }
    let Some((_, template)) = custom.get(engine - ENGINES.len()) else {
        return resolve(input, 0);
    };
    let text = input.trim();
    // Địa chỉ thật vẫn mở thẳng, chỉ chữ tìm kiếm mới qua máy tự thêm.
    let probe = resolve(text, 0);
    let is_search = probe.starts_with(ENGINES[0].1);
    if !is_search {
        return probe;
    }
    if template.contains("{}") {
        template.replace("{}", &encode_query(text))
    } else {
        format!("{template}{}", encode_query(text))
    }
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = auth.rsplit_once('@').map_or(auth, |x| x.1);
    host.split(':').next().unwrap_or("")
}

/// Tên miền quảng cáo và trình theo dõi bên thứ ba. Chặn chúng giúp tiết kiệm bộ nhớ và dung lượng.
pub const BLOCKED: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "google-analytics.com",
    "adservice.google.com", "amazon-adsystem.com", "adnxs.com", "adsrvr.org", "criteo.com",
    "criteo.net", "taboola.com", "outbrain.com", "rubiconproject.com", "pubmatic.com", "openx.net",
    "casalemedia.com", "scorecardresearch.com", "quantserve.com", "moatads.com", "adform.net",
    "smartadserver.com", "bidswitch.net", "yieldmo.com", "sharethrough.com", "3lift.com",
    "teads.tv", "mgid.com", "revcontent.com", "propellerads.com", "popads.net", "popcash.net",
    "adsterra.com", "exoclick.com", "hotjar.com", "mouseflow.com", "fullstory.com",
    "crazyegg.com", "chartbeat.com", "adcolony.com", "serving-sys.com", "media.net",
    "zedo.com", "adroll.com", "demdex.net", "bluekai.com", "innity.com", "innity.net",
    "googletagservices.com", "googletagmanager.com", "app-measurement.com", "branch.io", "amplitude.com",
    "mixpanel.com", "segment.io", "segment.com", "heapanalytics.com", "kissmetrics.com", "ads-twitter.com",
    "static.ads-twitter.com", "analytics.tiktok.com", "ads.tiktok.com", "pixel.spotify.com",
    "adeventtracker.spotify.com", "analytics.spotify.com", "ads.yahoo.com", "advertising.com",
    // Sàn giao dịch và mạng quảng cáo bổ sung (phạm vi rộng hơn, kiểu Brave).
    "2mdn.net", "indexww.com", "contextweb.com", "lijit.com", "sonobi.com", "spotxchange.com",
    "spotx.tv", "adsafeprotected.com", "adsymptotic.com", "agkn.com", "rlcdn.com", "crwdcntrl.net",
    "everesttech.net", "gumgum.com", "districtm.io", "sharethrough.com", "yieldlab.net",
    "improvedigital.com", "onetag.com", "richaudience.com", "adyoulike.com", "connatix.com",
    "vidazoo.com", "aniview.com", "primis.tech", "smaato.net", "inmobi.com", "applovin.com",
    "vungle.com", "chartboost.com", "mopub.com", "tapad.com", "liadm.com", "id5-sync.com",
    "pubnative.net", "adkernel.com", "smartclip.net", "adtelligent.com", "yieldmo.com",
    // Trình theo dõi / phân tích bổ sung.
    "clarity.ms", "mc.yandex.ru", "matomo.cloud", "stats.wp.com", "quantcast.com",
    "cxense.com", "permutive.com", "tynt.com", "parsely.com", "nr-data.net", "bugsnag.com",
    // Popunder / quảng cáo hung hăng.
    "juicyads.com", "trafficjunky.com", "hilltopads.net", "clickadu.com", "a-mo.net",
    "admaven.com", "mgid.net", "revcontent.net",
];

/// Tệp logo trang web đã lưu (favicon), để dấu trang vẫn có logo sau khi mở lại.
pub fn icon_file(dir: &Path, host: &str) -> PathBuf {
    let folder = dir.join("ikon");
    let _ = std::fs::create_dir_all(&folder);
    let safe: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    folder.join(format!("{safe}.png"))
}

pub fn is_blocked(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    BLOCKED.iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
}

/// Một dòng trong danh sách dấu trang. Con số là số thứ tự dấu trang; với thư mục, là dấu trang đầu tiên bên trong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Up,
    Folder(usize, usize),
    Mark(usize),
}

/// Thư mục trống được giữ bằng một dấu trang giữ chỗ (URL nội bộ), vì mô hình
/// dữ liệu chỉ có trường `folder` trên từng dấu trang. Giữ chỗ không bao giờ
/// hiện thành một dấu trang thật, không mở, không xuất ra file.
pub fn is_placeholder(m: &Bookmark) -> bool {
    m.url.starts_with("aura://folder/")
}

pub fn folder_placeholder(folder: &str) -> Bookmark {
    Bookmark { url: format!("aura://folder/{folder}"), title: String::new(), folder: folder.to_string() }
}

/// Nội dung thư mục `dir`, hoặc cấp cao nhất nếu trống: thư mục xuất hiện tại vị trí dấu trang đầu tiên của nó.
pub fn entries(marks: &[Bookmark], dir: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    if !dir.is_empty() {
        out.push(Entry::Up);
        out.extend((0..marks.len()).filter(|i| marks[*i].folder == dir && !is_placeholder(&marks[*i])).map(Entry::Mark));
        return out;
    }
    let mut at: std::collections::HashMap<&str, usize> = Default::default();
    for (i, m) in marks.iter().enumerate() {
        if m.folder.is_empty() {
            if !is_placeholder(m) {
                out.push(Entry::Mark(i));
            }
        } else if let Some(Entry::Folder(_, n)) = at.get(m.folder.as_str()).and_then(|k| out.get_mut(*k)) {
            if !is_placeholder(m) {
                *n += 1;
            }
        } else {
            at.insert(&m.folder, out.len());
            out.push(Entry::Folder(i, usize::from(!is_placeholder(m))));
        }
    }
    out
}

/// Sắp xếp theo tên (không dấu, kiểu Brave "Sắp xếp theo tên"): trong một thư
/// mục thì xếp các dấu trang của thư mục đó; ở cấp cao nhất thì xếp cả dấu
/// trang lẫn thư mục theo tên hiển thị, nội dung thư mục cũng xếp theo tên.
pub fn sort_marks(marks: &mut Vec<Bookmark>, dir: &str) {
    if !dir.is_empty() {
        let mut idx: Vec<usize> = (0..marks.len()).filter(|i| marks[*i].folder == dir && !is_placeholder(&marks[*i])).collect();
        let mut sorted: Vec<Bookmark> = idx.iter().map(|i| marks[*i].clone()).collect();
        sorted.sort_by_key(|m| fold(&m.title));
        idx.sort_unstable();
        for (pos, m) in idx.into_iter().zip(sorted) {
            marks[pos] = m;
        }
        return;
    }
    let mut groups: Vec<(String, Vec<Bookmark>)> = Vec::new();
    for e in entries(marks, "") {
        match e {
            Entry::Mark(i) => groups.push((fold(&marks[i].title), vec![marks[i].clone()])),
            Entry::Folder(i, _) => {
                let f = marks[i].folder.clone();
                let mut inner: Vec<Bookmark> = marks.iter().filter(|m| m.folder == f).cloned().collect();
                inner.sort_by_key(|m| (is_placeholder(m), fold(&m.title)));
                groups.push((fold(&f), inner));
            }
            Entry::Up => {}
        }
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    *marks = groups.into_iter().flat_map(|(_, v)| v).collect();
}

/// Di chuyển dấu trang tới cuối thư mục `to`, không dịch chuyển vị trí thư mục. Trống: ra khỏi thư mục.
pub fn move_mark(marks: &mut Vec<Bookmark>, i: usize, to: String) {
    let mut m = marks.remove(i);
    let near = if to.is_empty() { &m.folder } else { &to };
    let at = marks.iter().rposition(|b| b.folder == *near).map_or(i, |k| k + 1);
    m.folder = to;
    marks.insert(at, m);
}

/// Gấp chữ về dạng không dấu, chữ thường, để tìm tiếng Việt không cần gõ dấu:
/// "Đà Nẵng" và "da nang" gặp nhau ở "da nang".
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for c in c.to_lowercase() {
            out.push_str(match c {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ'
                | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => "a",
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => "e",
                'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ị' | 'ỉ' => "i",
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ'
                | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' | 'ơ' => "o",
                'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ụ' | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ'
                | 'ự' | 'ư' => "u",
                'ý' | 'ÿ' | 'ỵ' | 'ỷ' | 'ỹ' => "y",
                'đ' | 'ð' => "d",
                'ñ' => "n",
                'ç' | 'ć' | 'č' => "c",
                'ß' => "ss",
                '\u{300}'..='\u{36f}' => "",
                _ => {
                    out.push(c);
                    continue;
                }
            });
        }
    }
    out
}

/// Một dòng gợi ý ở thanh địa chỉ. `kind`: 0 = hành động (tìm kiếm/mở thẳng/phím tắt),
/// 1 = bookmark, 2 = lịch sử, 3 = tab đang mở, 4 = gợi ý Google trực tuyến.
/// `fill` là chữ đặt vào ô địa chỉ khi chọn dòng.
#[derive(Clone, Debug, PartialEq)]
pub struct Sugg {
    pub url: String,
    pub title: String,
    pub sub: String,
    pub fill: String,
    pub kind: u8,
}

fn bare_host(url: &str) -> String {
    host_of(url).to_ascii_lowercase().strip_prefix("www.").unwrap_or(host_of(url)).to_string()
}

/// Gợi ý cục bộ cho thanh địa chỉ (không gửi gì ra mạng): tab đang mở, bookmark, lịch sử.
/// Tìm không dấu tiếng Việt; xếp hạng theo khớp tiền tố domain/tiêu đề, tần suất và độ mới.
/// `tabs` là (url, tiêu đề) của các tab khác tab hiện tại.
pub fn suggest(q: &str, marks: &[Bookmark], history: &[Visit], tabs: &[(String, String)], max: usize) -> Vec<Sugg> {
    let query = fold(q.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = query.split_whitespace().collect();
    // url -> (tiêu đề, kind, điểm). Kind cao hơn thắng khi trùng URL: tab > bookmark > lịch sử.
    let mut cand: std::collections::HashMap<String, (String, u8, i64)> = Default::default();
    let add = |url: &str, title: &str, kind: u8, base: i64, cand: &mut std::collections::HashMap<String, (String, u8, i64)>| {
        if url.is_empty() || url.starts_with("madify://") || url.starts_with("aura://") || url == "about:blank" {
            return;
        }
        let hay = format!("{} {}", fold(title), fold(url));
        if !tokens.iter().all(|t| hay.contains(t)) {
            return;
        }
        let host = bare_host(url);
        let mut score = base;
        if !query.contains(char::is_whitespace) && host.starts_with(&query) {
            score += 100;
        }
        let ft = fold(title);
        if ft.starts_with(&query) {
            score += 60;
        } else if ft.split_whitespace().any(|w| w.starts_with(tokens[0])) {
            score += 30;
        }
        if fold(url).contains(&query) {
            score += 10;
        }
        let e = cand.entry(url.to_string()).or_insert_with(|| (title.to_string(), kind, score));
        if kind > e.1 || (kind == e.1 && score > e.2) {
            *e = (if title.is_empty() { e.0.clone() } else { title.to_string() }, kind.max(e.1), score.max(e.2));
        } else {
            e.2 = e.2.max(score);
            if e.0.is_empty() {
                e.0 = title.to_string();
            }
        }
    };
    for (url, title) in tabs {
        add(url, title, 3, 40, &mut cand);
    }
    for b in marks {
        add(&b.url, &b.title, 1, 30, &mut cand);
    }
    // Lịch sử: cộng điểm theo số lần ghé và độ mới (cuối danh sách là mới nhất).
    let n = history.len().max(1) as i64;
    for (i, v) in history.iter().enumerate() {
        let recency = (i as i64 * 10) / n;
        add(&v.url, &v.title, 2, 10 + recency, &mut cand);
    }
    // Tần suất: URL ghé nhiều lần được cộng thêm, tối đa +20.
    let mut freq: std::collections::HashMap<&str, i64> = Default::default();
    for v in history {
        *freq.entry(&v.url).or_default() += 1;
    }
    let mut out: Vec<(i64, Sugg)> = cand
        .into_iter()
        .map(|(url, (title, kind, score))| {
            let score = score + freq.get(url.as_str()).copied().unwrap_or(0).min(20);
            let title = if title.is_empty() { bare_host(&url) } else { title };
            (score, Sugg { sub: url.clone(), fill: url.clone(), url, title, kind })
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.url.len().cmp(&b.1.url.len())));
    out.truncate(max);
    out.into_iter().map(|(_, s)| s).collect()
}

/// Phân tích đáp ứng endpoint gợi ý Google dạng JSON:
/// ["truy vấn", ["gợi ý", ...], ["mô tả", ...], [], {...}].
/// Trả Vec<(gợi ý, mô tả)>; chịu được cả dạng rút gọn.
pub fn parse_google_suggest(raw: &[u8]) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(raw) else { return Vec::new() };
    let Some(arr) = v.as_array() else { return Vec::new() };
    let Some(items) = arr.get(1).and_then(|x| x.as_array()) else { return Vec::new() };
    let descs = arr.get(2).and_then(|x| x.as_array());
    items.iter().enumerate().filter_map(|(i, item)| {
        let title = item.as_str()?.trim().to_string();
        if title.is_empty() { return None; }
        let desc = descs.and_then(|d| d.get(i)).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        Some((title, desc))
    }).collect()
}

/// URL endpoint gợi ý Google tiếng Việt, tối ưu cho thanh địa chỉ.
pub fn google_suggest_url(query: &str) -> String {
    format!("https://suggestqueries.google.com/complete/search?client=chrome&hl=vi&gl=vn&q={}", encode_query(query.trim()))
}

/// Nâng http lên https cho host công cộng; giữ localhost/IP nội bộ/file.
pub fn https_upgrade_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let host = host_of(url).to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host.ends_with(".local") || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return None;
    }
    Some(format!("https://{rest}"))
}

/// Tự hoàn thành domain khi đang gõ dở: "face" -> "facebook.com" nếu lịch sử/bookmark có.
/// Chỉ khi nội dung gõ là một cụm không khoảng trắng, trông như đầu tên miền.
pub fn complete_host(q: &str, marks: &[Bookmark], history: &[Visit]) -> Option<String> {
    let q = q.trim().to_ascii_lowercase();
    if q.len() < 2
        || q.contains(char::is_whitespace)
        || q.contains("://")
        || q.ends_with('.')
        || !q.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return None;
    }
    let mut freq: std::collections::HashMap<String, i64> = Default::default();
    for v in history {
        *freq.entry(bare_host(&v.url)).or_default() += 1;
    }
    for b in marks {
        *freq.entry(bare_host(&b.url)).or_default() += 5;
    }
    freq.into_iter()
        .filter(|(h, _)| h.len() > q.len() && h.starts_with(&q) && h.contains('.'))
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.len().cmp(&a.0.len())))
        .map(|(h, _)| h)
}

/// Tham số theo dõi bị bỏ khi sao chép link sạch (kiểu Brave Copy Clean Link).
const TRACKING: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid", "igsh",
    "_ga", "_gl", "yclid", "twclid", "ttclid", "ref_src", "ref_url", "spm", "scm", "vero_id", "oly_anon_id",
];

/// Bỏ tham số theo dõi khỏi URL, giữ nguyên phần còn lại (kể cả thứ tự và #fragment).
pub fn clean_link(url: &str) -> String {
    let (before_hash, hash) = match url.split_once('#') {
        Some((b, h)) => (b, Some(h)),
        None => (url, None),
    };
    let Some((base, query)) = before_hash.split_once('?') else {
        return url.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let key = p.split('=').next().unwrap_or("").to_ascii_lowercase();
            !key.starts_with("utm_") && !TRACKING.contains(&key.as_str())
        })
        .collect();
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(h) = hash {
        out.push('#');
        out.push_str(h);
    }
    out
}

/// Phân tích địa chỉ proxy người dùng gõ: `host:port`, `host:port:user:pass`,
/// `http://user:pass@host:port`, `socks5://host:port`, hoặc `off`.
/// Trả về (mode, host, port, user, pass); mode 0 = tắt.
pub fn parse_proxy(t: &str) -> Option<(u8, String, u16, String, String)> {
    let t = t.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("mati") {
        return Some((0, String::new(), 0, String::new(), String::new()));
    }
    let (mode, rest) = if let Some(r) = t.strip_prefix("socks5://") {
        (2, r)
    } else if let Some(r) = t.strip_prefix("socks://") {
        (2, r)
    } else if let Some(r) = t.strip_prefix("http://") {
        (1, r)
    } else if t.contains("://") {
        return None;
    } else {
        (1, t)
    };
    let rest = rest.trim_end_matches('/');
    // Dạng URL: [user:pass@]host:port. Dạng thuần: host:port[:user:pass].
    let (user, pass, hostport) = match rest.rsplit_once('@') {
        Some((cred, hp)) => {
            let (u, p) = cred.split_once(':').unwrap_or((cred, ""));
            (u.to_string(), p.to_string(), hp.to_string())
        }
        None => {
            let parts: Vec<&str> = rest.split(':').collect();
            match parts.len() {
                2 => (String::new(), String::new(), rest.to_string()),
                4.. => (parts[2].to_string(), parts[3..].join(":"), format!("{}:{}", parts[0], parts[1])),
                _ => return None,
            }
        }
    };
    let (host, port) = hostport.rsplit_once(':')?;
    let host = host.trim();
    let port: u16 = port.trim().parse().ok()?;
    let host_ok = !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    (host_ok && port > 0).then(|| (mode, host.to_string(), port, user, pass))
}

/// Chuẩn hóa địa chỉ máy chủ DoH. "1.1.1.1" hoặc chỉ tên máy chủ sẽ được bổ sung thành địa chỉ đầy đủ.
pub fn doh_url(t: &str) -> Option<String> {
    let t = t.trim().trim_end_matches('/');
    let rest = t.strip_prefix("https://").unwrap_or(t);
    let (host, path) = rest.split_once('/').map_or((rest, "dns-query"), |(h, p)| (h, p));
    let good = host.contains('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
        && path.chars().all(|c| c.is_ascii_graphic());
    good.then(|| format!("https://{host}/{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_bookmark() {
        let b = |u: &str, f: &str| Bookmark { url: u.into(), title: u.into(), folder: f.into() };
        let m = [b("1", ""), b("2", "A"), b("3", "B"), b("4", "A"), b("5", "")];
        assert_eq!(entries(&m, ""), [Entry::Mark(0), Entry::Folder(1, 2), Entry::Folder(2, 1), Entry::Mark(4)]);
        assert_eq!(entries(&m, "A"), [Entry::Up, Entry::Mark(1), Entry::Mark(3)]);
        let mut l = m.to_vec();
        move_mark(&mut l, 0, "B".into());
        assert_eq!(l.iter().map(|b| b.url.as_str()).collect::<String>(), "23145");
        assert_eq!(entries(&l, ""), [Entry::Folder(0, 2), Entry::Folder(1, 2), Entry::Mark(4)]);
        move_mark(&mut l, 0, String::new());
        assert_eq!(l.iter().map(|b| b.url.as_str()).collect::<String>(), "31425");
        // Tệp từ phiên bản cũ không có thư mục vẫn đọc được, và tệp không có thư mục được ghi như trước.
        let old: Bookmark = serde_json::from_str(r#"{"url":"u","title":"t"}"#).unwrap();
        assert!(old.folder.is_empty() && !serde_json::to_string(&old).unwrap().contains("folder"));
    }

    #[test]
    fn quyen_theo_trang() {
        // Cài đặt cũ không có site_perms vẫn đọc được; quyền lưu/đọc nguyên vẹn.
        let old: Settings = serde_json::from_str("{}").unwrap_or_default();
        assert!(old.site_perms.is_empty());
        let mut s = Settings::default();
        s.site_perms.insert("example.com".into(), [1, 0, -1, 1]);
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.site_perms["example.com"], [1, 0, -1, 1]);
    }

    #[test]
    fn proxy_address() {
        assert_eq!(parse_proxy("off").unwrap().0, 0);
        assert_eq!(parse_proxy("1.2.3.4:8080").unwrap(), (1, "1.2.3.4".into(), 8080, "".into(), "".into()));
        assert_eq!(
            parse_proxy("proxy.example.com:3128:alex:rahasia").unwrap(),
            (1, "proxy.example.com".into(), 3128, "alex".into(), "rahasia".into())
        );
        assert_eq!(
            parse_proxy("socks5://user:pass@host.local:1080").unwrap(),
            (2, "host.local".into(), 1080, "user".into(), "pass".into())
        );
        assert_eq!(parse_proxy("http://host:0"), None);
        assert_eq!(parse_proxy("ftp://host:21"), None);
        assert_eq!(parse_proxy("bukan alamat"), None);
        let s = Settings { proxy_mode: 2, proxy_host: "h".into(), proxy_port: 1080, ..Default::default() };
        assert_eq!(s.proxy_url(), "socks5://h:1080");
        assert_eq!(Settings::default().proxy_url(), "");
        assert_eq!(Settings::default().lang, 5);
    }

    #[test]
    fn dns_address() {
        assert_eq!(doh_url(" 1.1.1.1 ").as_deref(), Some("https://1.1.1.1/dns-query"));
        assert_eq!(doh_url("https://dns.nextdns.io/abc12").as_deref(), Some("https://dns.nextdns.io/abc12"));
        assert_eq!(doh_url("http://dns.google/dns-query"), None);
        assert_eq!(doh_url("https://"), None);
        assert_eq!(doh_url("bukan alamat"), None);
    }

    #[test]
    fn address_and_search() {
        assert_eq!(resolve("youtube.com", 0), "https://youtube.com");
        assert_eq!(resolve(" https://a.b/c ", 0), "https://a.b/c");
        assert_eq!(resolve("localhost:3000/x", 0), "http://localhost:3000/x");
        assert_eq!(resolve("192.168.1.1", 0), "http://192.168.1.1");
        assert_eq!(resolve("tokopedia.com/cari?q=a", 0), "https://tokopedia.com/cari?q=a");
        assert_eq!(resolve("C:\\a b\\x.html", 0), "file:///C:/a%20b/x.html");
        assert_eq!(resolve("harga beras", 0), "https://www.google.com/search?q=harga+beras");
        assert_eq!(resolve("1+1=2 & é", 1), "https://duckduckgo.com/?q=1%2B1%3D2+%26+%C3%A9");
        assert!(resolve("javascript:alert(1)", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("3.14", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("node.js:abc", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("x", 99).starts_with("https://www.google.com/"));
    }

    #[test]
    fn blokir_hanya_domain_yang_tepat() {
        assert!(is_blocked("https://ad.doubleclick.net/x"));
        assert!(is_blocked("https://doubleclick.net"));
        assert!(!is_blocked("https://notdoubleclick.net/"));
        assert!(!is_blocked("https://example.com/?u=https://ad.doubleclick.net/"));
        assert!(!is_blocked("https://www.youtube.com/watch?v=1"));
        assert!(!is_blocked("https://doubleclick.net@example.com/"));
    }

    #[test]
    fn saran_tanpa_duplikat() {
        let m = vec![Bookmark { url: "https://y.com/".into(), title: "YouTube".into(), ..Default::default() }];
        let h = vec![
            Visit { url: "https://y.com/".into(), title: "YouTube".into(), time: 1 },
            Visit { url: "https://z.com/you".into(), title: "Z".into(), time: 2 },
        ];
        assert_eq!(suggest("YOU", &m, &h, &[], 7).len(), 2);
        assert_eq!(suggest("you", &m, &h, &[], 1).len(), 1);
        assert!(suggest("  ", &m, &h, &[], 7).is_empty());
    }

    #[test]
    fn goi_y_khong_dau_va_tab() {
        assert_eq!(fold("Đà Nẵng Ơi"), "da nang oi");
        assert_eq!(fold("Tiếng Việt"), "tieng viet");
        let m = vec![Bookmark { url: "https://vnexpress.net/".into(), title: "VnExpress - Tin tức Việt Nam".into(), ..Default::default() }];
        let h = vec![
            Visit { url: "https://www.facebook.com/".into(), title: "Facebook".into(), time: 1 },
            Visit { url: "https://www.facebook.com/".into(), title: "Facebook".into(), time: 2 },
            Visit { url: "https://danang.gov.vn/".into(), title: "Đà Nẵng".into(), time: 3 },
        ];
        let tabs = vec![("https://www.facebook.com/".into(), "Facebook".into())];
        // Không dấu vẫn khớp tiêu đề có dấu.
        assert_eq!(suggest("da nang", &m, &h, &[], 7)[0].url, "https://danang.gov.vn/");
        assert_eq!(suggest("tin tuc", &m, &h, &[], 7)[0].kind, 1);
        // URL đang mở trong tab thì kind = 3, không trùng dòng.
        let s = suggest("face", &m, &h, &tabs, 7);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].kind, 3);
        // Tự hoàn thành domain từ lịch sử.
        assert_eq!(complete_host("face", &m, &h).as_deref(), Some("facebook.com"));
        assert_eq!(complete_host("vnex", &m, &h).as_deref(), Some("vnexpress.net"));
        assert_eq!(complete_host("facebook.com", &m, &h), None);
        assert_eq!(complete_host("hai tu", &m, &h), None);
        assert_eq!(complete_host("x", &m, &h), None);
    }

    #[test]
    fn search_shortcut() {
        assert_eq!(resolve("@youtube nhạc trẻ", 0), "https://www.youtube.com/results?search_query=nh%E1%BA%A1c+tr%E1%BA%BB");
        assert_eq!(resolve("!yt lofi", 0), "https://www.youtube.com/results?search_query=lofi");
        assert_eq!(resolve("@github aura", 0), "https://github.com/search?q=aura");
        assert_eq!(resolve("!w Hà Nội", 0), "https://vi.wikipedia.org/w/index.php?search=H%C3%A0+N%E1%BB%99i");
        assert_eq!(resolve("@youtube", 0), "https://www.youtube.com");
        assert_eq!(parse_shortcut("@youtube lofi").unwrap().0, "YouTube");
        // Từ khóa lạ hoặc email thì tìm kiếm bình thường, không nuốt mất.
        assert!(resolve("@khongco abc", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("ai@example.com", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("!quantrong", 0).starts_with("https://www.google.com/search"));
    }

    #[test]
    fn link_sach() {
        assert_eq!(
            clean_link("https://example.com/bai?id=5&utm_source=fb&fbclid=abc&gclid=x#phan2"),
            "https://example.com/bai?id=5#phan2"
        );
        assert_eq!(clean_link("https://example.com/?utm_medium=cpc"), "https://example.com/");
        assert_eq!(clean_link("https://example.com/a?b=1&c=2"), "https://example.com/a?b=1&c=2");
        assert_eq!(clean_link("https://example.com/a"), "https://example.com/a");
        assert_eq!(clean_link("https://shopee.vn/x?spm=a&y=1"), "https://shopee.vn/x?y=1");
    }

    #[test]
    fn save_load_and_corrupt_file() {
        let d = std::env::temp_dir().join(format!("aura-uji-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let s = Settings { engine: 2, ..Default::default() };
        assert!(save(&d, "a.json", &s) && save(&d, "a.json", &s));
        assert_eq!(load::<Settings>(&d, "a.json").unwrap().engine, 2);
        std::fs::write(d.join("a.json"), b"{rusak").unwrap();
        assert!(load::<Settings>(&d, "a.json").is_none());
        assert!(d.join("a.json.corrupt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn goi_y_google_va_https() {
        let raw = br#"["nang",["nang am xa dan","nang studio"],["Bai hat cua Son Tung",""],[],{}]"#;
        assert_eq!(parse_google_suggest(raw), vec![("nang am xa dan".into(), "Bai hat cua Son Tung".into()), ("nang studio".into(), "".into())]);
        assert!(parse_google_suggest(b"khong json").is_empty());
        assert!(google_suggest_url("nắng ấm").contains("hl=vi"));
        assert_eq!(https_upgrade_url("http://example.com/a?x=1").as_deref(), Some("https://example.com/a?x=1"));
        assert_eq!(https_upgrade_url("http://localhost:3000/"), None);
        assert_eq!(https_upgrade_url("https://example.com/"), None);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.online_suggest && old.privacy_shield && old.fingerprint_guard);
        assert_eq!(old.shield_mode, 0); // mặc định Chuẩn: giá trị thật, nhất quán
        // Mật khẩu: đề nghị lưu + tự điền mặc định bật, đồng bộ mặc định tắt.
        assert!(old.pw_offer && old.pw_autofill && !old.pw_sync);
    }

    #[test]
    fn danh_sach_doc_crud_va_gop() {
        let mut l: Vec<ReadingItem> = Vec::new();
        assert!(reading_add(&mut l, "https://a.vn/bai", "Bài A", 100));
        assert!(reading_add(&mut l, "https://b.vn/bai", "", 200));
        assert_eq!(l[1].title, "b.vn"); // không tiêu đề thì lấy host
        // Lưu lại trang chưa đọc: không nhân đôi, không đổi.
        assert!(!reading_add(&mut l, "https://a.vn/bai", "Bài A", 300));
        assert_eq!(l.len(), 2);
        // Đánh dấu đã đọc rồi lưu lại: quay về chưa đọc.
        assert!(reading_set_read(&mut l, "https://a.vn/bai", true, 400));
        assert!(l[0].read && l[0].updated == 400);
        assert!(reading_add(&mut l, "https://a.vn/bai", "Bài A", 500));
        assert!(!l[0].read && l[0].added == 100);
        assert!(!reading_set_read(&mut l, "https://khong-co.vn/", true, 1));
        assert!(reading_remove(&mut l, "https://b.vn/bai"));
        assert!(!reading_remove(&mut l, "https://b.vn/bai"));
        assert_eq!(l.len(), 1);
        // Gộp đồng bộ: hợp nhất URL, bản sửa mới hơn thắng trạng thái đọc.
        let remote = vec![
            ReadingItem { url: "https://a.vn/bai".into(), title: "Bài A".into(), added: 90, read: true, updated: 600 },
            ReadingItem { url: "https://c.vn/".into(), title: "C".into(), added: 700, read: false, updated: 700 },
        ];
        let merged = reading_merge(remote, &l);
        assert_eq!(merged.len(), 2);
        let a = merged.iter().find(|i| i.url == "https://a.vn/bai").unwrap();
        assert!(a.read && a.added == 90 && a.updated == 600);
        assert_eq!(merged[0].url, "https://c.vn/"); // mới nhất lên đầu
        // JSON vòng tròn giữ nguyên trạng thái.
        let raw = serde_json::to_string(&merged).unwrap();
        let back: Vec<ReadingItem> = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.len(), 2);
        assert!(back.iter().find(|i| i.url == "https://a.vn/bai").unwrap().read);
    }

    #[test]
    fn nhom_tab_ben_qua_phien() {
        // Nhóm tab (tên, màu, thu gọn) + tab thuộc nhóm sống qua lưu/nạp phiên.
        let s = Session {
            tabs: vec![
                SavedTab { url: "https://a.vn/".into(), title: "A".into(), pinned: false, group: 1 },
                SavedTab { url: "https://b.vn/".into(), title: "B".into(), pinned: false, group: 1 },
                SavedTab { url: "https://c.vn/".into(), title: "C".into(), pinned: true, group: 0 },
            ],
            active: 2,
            groups: vec![Group { color: 4, name: "Công việc".into(), collapsed: true }],
        };
        let raw = serde_json::to_string(&s).unwrap();
        let back: Session = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.groups.len(), 1);
        assert_eq!(back.groups[0].name, "Công việc");
        assert_eq!(back.groups[0].color, 4);
        assert!(back.groups[0].collapsed);
        assert_eq!(back.tabs.iter().map(|t| t.group).collect::<Vec<_>>(), [1, 1, 0]);
        // Phiên cũ không có groups vẫn nạp được.
        let old: Session = serde_json::from_str(r#"{"tabs":[],"active":0}"#).unwrap();
        assert!(old.groups.is_empty());
    }
    #[test]
    fn thu_muc_trong_va_sap_xep() {
        let b = |u: &str, t: &str, f: &str| Bookmark { url: u.into(), title: t.into(), folder: f.into() };
        let mut m = vec![folder_placeholder("Trống"), b("https://b.vn", "Bánh", ""), b("https://a.vn", "Áo", "")];
        assert_eq!(entries(&m, ""), [Entry::Folder(0, 0), Entry::Mark(1), Entry::Mark(2)]);
        assert_eq!(entries(&m, "Trống"), [Entry::Up]);
        sort_marks(&mut m, "");
        // Áo (ao) < Bánh (banh) < Trống (trong)
        assert_eq!(m.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Áo", "Bánh", ""]);
        let mut inner = vec![b("1", "Zebra", "F"), b("2", "Apple", "F"), b("3", "Ngoài", "")];
        sort_marks(&mut inner, "F");
        assert_eq!(inner[0].title, "Apple");
        assert_eq!(inner[2].title, "Ngoài");
    }

    #[test]
    fn may_tim_tu_them_va_mac_dinh_moi() {
        let custom = vec![("Cốc Cốc".to_string(), "https://coccoc.com/search?query={}".to_string())];
        assert_eq!(resolve_in("nắng ấm", ENGINES.len(), &custom), "https://coccoc.com/search?query=n%E1%BA%AFng+%E1%BA%A5m");
        assert_eq!(resolve_in("example.com", ENGINES.len(), &custom), "https://example.com");
        let d = Settings::default();
        assert!(d.updates && d.hw_accel && d.widget_greeting && d.widget_search);
        assert_eq!((d.density, d.corner, d.font_scale, d.auto_start_hour, d.auto_end_hour), (1, 1, 1, 6, 18));
        assert_eq!(d.page_zoom, 1.0);
        // Hồ sơ cũ thiếu trường mới vẫn đọc được với mặc định.
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.density, 1);
        assert_eq!(old.page_zoom, 1.0);
    }

}
