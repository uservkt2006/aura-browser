//! Mesin web: WebView2 bawaan Windows, dikendalikan lewat COM.
//! Callback di sini tidak pernah menyentuh state aplikasi langsung; semuanya lewat `post`.
use crate::app::{key_to_cmd, post, Ev, ExtEv};
use crate::filters::{Ctx as FilterCtx, Filters, LISTS};
use crate::gfx::Image;
use crate::store::{clean_link, host_of, https_upgrade_url, is_blocked, SiteShield};
use std::cell::Cell;
use std::path::PathBuf;
use std::path::Path;
use windows::Win32::System::Com::IStream;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, E_POINTER, HWND, RECT};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;

thread_local! {
    pub static ADBLOCK: Cell<bool> = const { Cell::new(true) };
    /// Tema gelap, dan warna latar sebelum halaman pertama tampil.
    pub static LOOK: Cell<(bool, u32)> = const { Cell::new((true, 0)) };
    /// Bahasa tujuan terjemahan, dan apakah terjemahan cepat untuk teks pilihan menyala.
    static TR_CFG: std::cell::RefCell<(String, bool)> = const { std::cell::RefCell::new((String::new(), false)) };
    static DNS_ON: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// Proxy profil ini: (alamat tanpa kredensial, user, pass) untuk mesin yang sedang menyala.
    static PROXY_CFG: std::cell::RefCell<(String, String, String)> =
        const { std::cell::RefCell::new((String::new(), String::new(), String::new())) };
    pub static BLOCK_COUNT: Cell<u64> = const { Cell::new(0) };
    /// Aura Shield: (shield, chặn cookie bên thứ ba, nâng https, chống dấu vân tay, chế độ).
    /// Chế độ 0 = Chuẩn (giá trị thật, nhất quán), 1 = Farbling (nhiễu kiểu Brave).
    /// Mặc định BẬT + Chuẩn để bảo vệ chạy ngay cả khi app.rs chưa nối `set_privacy_cfg`.
    static PRIVACY: Cell<(bool, bool, bool, bool, u8)> = const { Cell::new((true, true, true, true, 0)) };
    /// Bộ lọc EasyList/EasyPrivacy/ABPVN đã nạp (None = chưa nạp, dùng danh sách cứng cũ).
    static FILTERS: std::cell::RefCell<Option<std::rc::Rc<Filters>>> = const { std::cell::RefCell::new(None) };
    /// Ghi đè Shields theo host trang, từ panel Shields.
    /// Quyền theo host từ popup thông tin trang: [camera, micro, vị trí, thông báo] -1/0/1.
    static SITE_PERMS: std::cell::RefCell<std::collections::HashMap<String, [i8; 4]>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static SITE_OVERRIDES: std::cell::RefCell<std::collections::HashMap<String, SiteShield>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Số yêu cầu bị chặn theo tab, cho huy hiệu trên thanh công cụ.
    static BLOCKED_BY_TAB: std::cell::RefCell<std::collections::HashMap<u64, u64>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Script cosmetic đã dựng sẵn; dựng lại khi bộ lọc/ghi đè đổi.
    static COSMETIC_JS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Trình quản lý mật khẩu: (đề nghị lưu, tự điền). Cửa sổ riêng tư tắt cả hai.
    static PW_CFG: Cell<(bool, bool)> = const { Cell::new((true, true)) };
    /// Cài đặt tải xuống: (thư mục đích, hỏi nơi lưu mỗi lần).
    static DL_CFG: std::cell::RefCell<(String, bool)> = const { std::cell::RefCell::new((String::new(), false)) };
    /// Tăng tốc phần cứng GPU; tắt thì máy web chạy --disable-gpu.
    static HW_ACCEL: Cell<bool> = const { Cell::new(true) };
}

/// app.rs gọi khi nạp/đổi cài đặt mật khẩu.
pub fn set_pw_cfg(offer: bool, autofill: bool) {
    PW_CFG.with(|c| c.set((offer, autofill)));
}

pub fn pw_cfg() -> (bool, bool) {
    PW_CFG.with(|c| c.get())
}

pub fn set_download_cfg(dir: &str, ask: bool) {
    DL_CFG.with(|c| *c.borrow_mut() = (dir.to_string(), ask));
}

pub fn set_hw_accel(on: bool) {
    HW_ACCEL.set(on);
}

/// Nhóm dữ liệu cho hộp xóa dữ liệu (bit của COREWEBVIEW2_BROWSING_DATA_KINDS).
pub const DATA_COOKIES: i32 = 64;
pub const DATA_SITE: i32 = 128 | 1 | 2 | 4 | 8 | 16 | 32768;
pub const DATA_CACHE: i32 = 256 | 16;
pub const DATA_AUTOFILL: i32 = 1024;

/// Đường dẫn tải không trùng tên trong thư mục đích.
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let mut candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() => (a.to_string(), format!(".{b}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1..1000 {
        candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    candidate
}

/// Nạp bộ lọc từ `dir/filters/*.txt` nếu có (bản cập nhật), không thì bản đóng gói.
/// File cập nhật hỏng/rỗng thì quay về bản đóng gói, không bao giờ mất lọc.
pub fn load_filters(dir: &Path) {
    let owned: Vec<(String, String)> = LISTS
        .iter()
        .map(|l| {
            let cached = std::fs::read_to_string(dir.join("filters").join(l.file))
                .ok()
                .filter(|t| t.len() > 10_000 && t.contains("##") || t.len() > 100_000);
            (l.name.to_string(), cached.unwrap_or_else(|| l.bundled.to_string()))
        })
        .collect();
    let refs: Vec<(&str, &str)> = owned.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let f = Filters::parse(&refs);
    FILTERS.with(|c| *c.borrow_mut() = Some(std::rc::Rc::new(f)));
    COSMETIC_JS.with(|c| *c.borrow_mut() = None);
}

pub fn filters_info() -> Option<(usize, usize, Vec<(String, String)>)> {
    FILTERS.with(|c| {
        c.borrow().as_ref().map(|f| (f.network_rules, f.cosmetic_rules, f.versions.clone()))
    })
}

pub fn set_site_overrides(map: std::collections::HashMap<String, SiteShield>) {
    SITE_OVERRIDES.with(|c| *c.borrow_mut() = map);
    COSMETIC_JS.with(|c| *c.borrow_mut() = None);
}

pub fn set_site_perms(map: std::collections::HashMap<String, [i8; 4]>) {
    SITE_PERMS.with(|c| *c.borrow_mut() = map);
}

/// Quyền đã lưu cho host + loại (0 camera, 1 micro, 2 vị trí, 3 thông báo); -1 = hỏi.
pub fn site_perm(host: &str, kind: usize) -> i8 {
    SITE_PERMS.with(|c| c.borrow().get(host).map_or(-1, |v| v[kind.min(3)]))
}

pub fn blocked_for(tab: u64) -> u64 {
    BLOCKED_BY_TAB.with(|c| c.borrow().get(&tab).copied().unwrap_or(0))
}

pub fn reset_blocked(tab: u64) {
    BLOCKED_BY_TAB.with(|c| {
        c.borrow_mut().insert(tab, 0);
    });
}

fn count_blocked(tab: u64) {
    BLOCK_COUNT.set(BLOCK_COUNT.get() + 1);
    BLOCKED_BY_TAB.with(|c| *c.borrow_mut().entry(tab).or_insert(0) += 1);
}

/// Cấu hình Shields hiệu lực cho một host trang:
/// (shield, chặn quảng cáo, cookie bên thứ ba, nâng https, chế độ vân tay).
pub fn effective_shield(host: &str) -> (bool, bool, bool, bool, u8) {
    let (shield, cookies3p, https, _fp, mode) = privacy_cfg();
    let mut eff = (shield, ADBLOCK.get(), cookies3p, https, mode);
    SITE_OVERRIDES.with(|c| {
        let map = c.borrow();
        let mut h = host.to_ascii_lowercase();
        loop {
            if let Some(o) = map.get(&h) {
                if let Some(v) = o.shield {
                    eff.0 = v;
                    if !v {
                        // Tắt Shields cho trang này: tắt mọi lớp của trang đó.
                        eff.1 = false;
                        eff.2 = false;
                        eff.3 = false;
                    }
                }
                if let Some(v) = o.ads { eff.1 = v; }
                if let Some(v) = o.cookies3p { eff.2 = v; }
                if let Some(v) = o.https { eff.3 = v; }
                if let Some(v) = o.mode { eff.4 = v.min(1); }
                break;
            }
            match h.find('.') {
                Some(i) => h = h[i + 1..].to_string(),
                None => break,
            }
        }
    });
    eff
}

fn ctx_of(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> FilterCtx {
    if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT { FilterCtx::Document }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET { FilterCtx::Stylesheet }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE { FilterCtx::Image }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA { FilterCtx::Media }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT { FilterCtx::Font }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT { FilterCtx::Script }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST { FilterCtx::Xhr }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH { FilterCtx::Fetch }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_TEXT_TRACK { FilterCtx::TextTrack }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE { FilterCtx::EventSource }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET { FilterCtx::WebSocket }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MANIFEST { FilterCtx::Manifest }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SIGNED_EXCHANGE { FilterCtx::SignedExchange }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING { FilterCtx::Ping }
    else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT { FilterCtx::CspReport }
    else { FilterCtx::Other }
}

/// Script ẩn phần tử quảng cáo: selector generic + theo domain, trừ ngoại lệ,
/// bỏ qua trang đã tắt Shields/quảng cáo trong panel. Chạy lúc tạo tài liệu
/// nên quảng cáo không kịp lóe lên.
fn cosmetic_js() -> Option<String> {
    if !ADBLOCK.get() {
        return None;
    }
    if let Some(js) = COSMETIC_JS.with(|c| c.borrow().clone()) {
        return Some(js);
    }
    let js = FILTERS.with(|c| {
        let f = c.borrow();
        let f = f.as_ref()?;
        let (generic, specific, exc, no_generic, no_elem, no_specific) = f.cosmetic_data();
        let mut off: Vec<String> = f.exempt_hosts.iter().cloned().collect();
        SITE_OVERRIDES.with(|o| {
            for (host, ov) in o.borrow().iter() {
                if ov.shield == Some(false) || ov.ads == Some(false) {
                    off.push(host.clone());
                }
            }
        });
        let js = format!(
            "(()=>{{try{{const h=location.hostname;if(!h)return;\
             const m=d=>h===d||h.endsWith('.'+d);\
             if({off}.some(m)||{no_elem}.some(m))return;\
             const G={generic},S={specific},E={exc};\
             const ex=new Set();for(const d in E)if(m(d))for(const s of E[d])ex.add(s);\
             let sels={no_generic}.some(m)?[]:G.filter(s=>!ex.has(s));\
             if(!{no_specific}.some(m))for(const d in S)if(m(d))sels=sels.concat(S[d]);\
             if(!sels.length)return;\
             let css='';for(let i=0;i<sels.length;i+=256)css+=sels.slice(i,i+256).join(',')+'{{display:none!important}}\\n';\
             const st=document.createElement('style');st.textContent=css;\
             (document.head||document.documentElement).appendChild(st);\
             }}catch(e){{}}}})()",
            off = serde_json::json!(off),
            generic = serde_json::json!(generic),
            specific = serde_json::json!(specific),
            exc = serde_json::json!(exc),
            no_generic = serde_json::json!(no_generic),
            no_elem = serde_json::json!(no_elem),
            no_specific = serde_json::json!(no_specific),
        );
        Some(js)
    })?;
    COSMETIC_JS.with(|c| *c.borrow_mut() = Some(js.clone()));
    Some(js)
}

/// Script farbling theo trang: chỉ đăng ký khi có trang cần farbling.
/// Chuẩn toàn cục + không trang nào ghi đè Farbling = không script nào,
/// giữ điểm trust xanh như trước.
fn farble_js() -> Option<String> {
    let (shield, _c, _h, fingerprint, mode) = privacy_cfg();
    if !shield || !fingerprint {
        return None;
    }
    let (mut only, mut never) = (Vec::new(), Vec::new());
    SITE_OVERRIDES.with(|o| {
        for (host, ov) in o.borrow().iter() {
            if ov.shield == Some(false) || ov.mode == Some(0) {
                never.push(host.clone());
            } else if ov.mode == Some(1) {
                only.push(host.clone());
            }
        }
    });
    if mode == 0 && only.is_empty() {
        return None;
    }
    let gate = if mode == 1 {
        format!("!{}.some(d=>location.hostname===d||location.hostname.endsWith('.'+d))", serde_json::json!(never))
    } else {
        format!("{}.some(d=>location.hostname===d||location.hostname.endsWith('.'+d))", serde_json::json!(only))
    };
    Some(format!("if({gate}){{{}}}", fingerprint_js()))
}

/// app.rs gọi khi nạp/đổi cài đặt: engine::set_privacy_cfg(s.privacy_shield, s.block_3p_cookies,
/// s.https_upgrade, s.fingerprint_guard). Chặn yêu cầu + script đọc giá trị này trực tiếp nên
/// đổi là ăn ngay ở tab mới/yêu cầu mới; riêng tham số dòng lệnh của máy web chỉ áp khi
/// `create_env` chạy lại (khởi động lại trình duyệt).
pub fn set_privacy_cfg(shield: bool, cookies3p: bool, https: bool, fingerprint: bool, mode: u8) {
    PRIVACY.with(|c| c.set((shield, cookies3p, https, fingerprint, mode.min(1))));
}

pub fn privacy_cfg() -> (bool, bool, bool, bool, u8) {
    PRIVACY.with(|c| c.get())
}

/// Gốc (scheme://host[:port]/) của một URL, bỏ userinfo/đường dẫn/truy vấn. Rỗng nếu không rõ.
fn origin_of(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return String::new() };
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let auth = auth.rsplit_once('@').map_or(auth, |x| x.1);
    if auth.is_empty() || !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return String::new();
    }
    format!("{}://{auth}/", scheme.to_ascii_lowercase())
}

pub fn set_translate_cfg(lang: &str, quick: bool) {
    TR_CFG.with(|c| *c.borrow_mut() = (lang.into(), quick));
}

/// Nomor tab untuk jendela kecil ekstensi, yang bukan tab.
pub const POP_ID: u64 = u64::MAX;
/// Nomor tampilan panel samping ekstensi, yang juga bukan tab.
pub const PANEL_ID: u64 = u64::MAX - 1;


pub type Env = ICoreWebView2Environment;
type Res<T> = windows::core::Result<T>;

fn read(f: impl FnOnce(*mut PWSTR) -> Res<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() {
        take_pwstr(p)
    } else {
        String::new()
    }
}

fn flag(f: impl FnOnce(*mut BOOL) -> Res<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

/// Seluruh isi IStream, untuk menyimpan logo situs ke disk.
pub fn stream_bytes(s: &IStream) -> Vec<u8> {
    stream_bytes_cap(s, 2_000_000)
}

/// Như `stream_bytes` nhưng trần dung lượng tự chọn (ảnh chụp trang lớn hơn logo).
pub fn stream_bytes_cap(s: &IStream, cap: usize) -> Vec<u8> {
    let mut out = Vec::new();
    unsafe {
        let _ = s.Seek(0, windows::Win32::System::Com::STREAM_SEEK_SET, None);
        let mut buf = [0u8; 65536];
        loop {
            let mut got = 0u32;
            let _ = s.Read(buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len() as u32, Some(&mut got));
            if got == 0 || out.len() > cap {
                break;
            }
            out.extend_from_slice(&buf[..got as usize]);
        }
    }
    out
}

/// Pilihan DNS dibaca mesin dari berkas "Local State" saat menyala, jadi ditulis sebelum itu.
/// Berkas hanya disentuh bila pilihannya memang berubah dan mesin lama sudah benar-benar berhenti.
fn write_dns(root: &Path, url: &str) -> bool {
    let file = root.join("Local State");
    let old: Option<serde_json::Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if old.is_none() && url.is_empty() {
        return true;
    }
    let want = serde_json::json!({ "mode": if url.is_empty() { "automatic" } else { "secure" }, "templates": url });
    let now = old.as_ref().and_then(|v| v.get("dns_over_https"));
    if now == Some(&want) || now.is_none() && url.is_empty() {
        return true;
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while root.join("lockfile").exists() {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    // Baca ulang: mesin yang baru berhenti bisa saja menulis keadaan terakhirnya.
    let mut v: serde_json::Value =
        std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| serde_json::json!({}));
    let Some(o) = v.as_object_mut() else { return false };
    o.insert("dns_over_https".into(), want);
    let tmp = root.join("Local State.aura");
    std::fs::create_dir_all(root).is_ok() && std::fs::write(&tmp, v.to_string()).is_ok() && std::fs::rename(&tmp, &file).is_ok()
}

/// Alamat DoH yang dipakai mesin yang sedang menyala.
pub fn dns_active() -> String {
    DNS_ON.with(|d| d.borrow().clone())
}

/// Alamat proxy yang dipakai mesin yang sedang menyala; kosong = langsung.
pub fn proxy_active() -> String {
    PROXY_CFG.with(|d| d.borrow().0.clone())
}

/// Judul dan keterangan untuk halaman yang gagal dibuka. None bila navigasinya hanya dibatalkan
/// (misalnya berubah menjadi unduhan) atau situsnya mengirim halaman galatnya sendiri.
pub fn why_failed(code: i32) -> Option<(&'static str, &'static str)> {
    match COREWEBVIEW2_WEB_ERROR_STATUS(code) {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => Some(("Alamat ini tidak ditemukan", "Periksa ejaannya, koneksi internet, atau pilihan DNS")),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => Some(("Situs ini terlalu lama menjawab", "Coba lagi sebentar lagi")),
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => Some(("Koneksi ke situs ini tidak aman", "Sertifikatnya bermasalah, jadi Aura tidak membukanya")),
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED => {
            Some(("Proxy menolak koneksi", "Periksa alamat, nama pengguna, dan kata sandi proxy profil ini"))
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED => {
            Some(("Situs ini meminta masuk", "Nama pengguna atau kata sandi yang diminta situs belum benar"))
        }
        // Semua kegagalan lain tetap menampilkan halaman galat: halaman putih
        // tanpa keterangan (mis. proxy mati) tidak boleh terjadi lagi.
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED => None,
        _ => Some(("Situs ini tidak bisa dihubungi", "Periksa koneksi internet, lalu coba lagi")),
    }
}

/// `grab`: id ekstensi yang boleh mengambil suara tab, atau kosong. Mesinnya hanya menerima satu.
/// `lean`: jangan simpan cache web ke disk.
pub fn create_env(dir: &Path, dns: &str, grab: &str, lean: bool, proxy: (&str, &str, &str)) -> Res<()> {
    if write_dns(&dir.join("mesin").join("EBWebView"), dns) {
        DNS_ON.with(|d| *d.borrow_mut() = dns.into());
    }
    crate::inspeksi::prepare(&dir.join("mesin").join("EBWebView"));
    let opts = CoreWebView2EnvironmentOptions::default();
    unsafe {
        // Cache disk dibatasi 100 MB; tab dari situs yang sama berbagi satu proses.
        // BackForwardCache: Kembali/Maju menampilkan halaman yang masih utuh di memori, tanpa memuat ulang.
        // Dibatasi dua halaman per tab selama tiga menit supaya RAM tetap hemat.
        // mse-*: potongan video yang sudah diputar disimpan paling banyak 60 MB, bukan 150 MB.
        let (shield, cookies3p, https_up, _fingerprint, _mode) = privacy_cfg();
        // Aura Shield ở tầng máy web: tắt API quảng cáo/đo lường của Privacy Sandbox, gợi ý
        // tối ưu hoá và MediaRouter (quét mạng LAN). Tên feature lạ bị Chromium bỏ qua vô hại.
        // Chỉ một --disable-features/--enable-features duy nhất: thêm cái thứ hai sẽ ghi đè cái đầu.
        let mut disable = "msWebOOUI,msPdfOOUI".to_string();
        let mut enable = "BackForwardCache,BackForwardCacheSize:cache_size/2/foreground_cache_size/2,BackForwardCacheTimeToLiveControl:time_to_live_seconds/180".to_string();
        if shield {
            disable.push_str(",PrivacySandboxAdsAPIs,BrowsingTopics,AttributionReporting,InterestCohortAPI,AdInterestGroupAPI,AutofillServerCommunication,OptimizationHints,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions");
            enable.push_str(",ThirdPartyStoragePartitioning,PartitionedCookies");
        }
        let mut args = format!("--process-per-site --mse-video-buffer-size-limit-mb=60 --mse-audio-buffer-size-limit-mb=6 --disable-features={disable} --enable-features={enable}");
        let mut overridden = false;
        if let Ok(extra) = std::env::var("AURA_ARGS") {
            args = extra; // untuk membandingkan setelan mesin
            overridden = true;
        }
        // Chế độ Farbling dùng danh tính Chrome/Aura: đặt UA ở tầng máy web để worker
        // cũng thấy cùng UA như trang chính. Chế độ Chuẩn không đặt: giữ nguyên danh
        // tính Edge thật của WebView2, nhất quán UA/UA-CH/header/worker, không vá script.
        if privacy_cfg().4 == 1 {
            let v = version();
            let major = v.split('.').next().unwrap_or("0");
            args.push_str(&format!(" --user-agent=\"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36\""));
        }
        if let Ok(extra) = std::env::var("AURA_EXTRA_ARGS") {
            // Tham số máy web bổ sung do người dùng tự đặt (vd cổng DevTools để kiểm thử).
            if !extra.trim().is_empty() {
                args.push(' ');
                args.push_str(extra.trim());
            }
        }
        if shield && !overridden {
            // WebRTC: UDP chỉ qua proxy (mặc định của Brave) — IP thật/LAN không rò qua ICE.
            // Đánh đổi: không có proxy thì cuộc gọi WebRTC phải dựa TURN/TCP, có thể không nối được.
            // --no-pings: tắt hyperlink auditing. --disable-domain-reliability: tắt báo cáo
            // độ tin cậy miền gửi về Google. Safe Browsing giữ nguyên (không tắt phishing detection).
            args.push_str(" --force-webrtc-ip-handling-policy=disable_non_proxied_udp --enforce-webrtc-ip-permission-check --no-pings --disable-domain-reliability");
            if cookies3p {
                // Chặn cookie bên thứ ba ở tầng Chromium; WebView2 không có API riêng cho việc này.
                args.push_str(" --block-third-party-cookies");
            }
            if https_up {
                args.push_str(" --enable-strict-mixed-content-checking");
            }
        }
        // Ukuran 1 byte: tidak ada yang muat, jadi yang tersisa hanya cache di memori.
        args.push_str(if lean { " --disk-cache-size=1 --media-cache-size=1 --disable-gpu-shader-disk-cache" } else { " --disk-cache-size=104857600" });
        if !HW_ACCEL.get() {
            args.push_str(" --disable-gpu");
        }
        if !grab.is_empty() {
            args.push_str(&format!(" --allowlisted-extension-id={grab}"));
        }
        // Proxy khusus profil ini. Kredensial tidak ikut di argumen; dijawab lewat
        // peristiwa BasicAuthenticationRequested di tiap tampilan.
        PROXY_CFG.with(|d| *d.borrow_mut() = (proxy.0.into(), proxy.1.into(), proxy.2.into()));
        if !proxy.0.is_empty() {
            args.push_str(&format!(" --proxy-server={} --proxy-bypass-list=localhost;127.0.0.1;<local>", proxy.0));
        }
        opts.set_additional_browser_arguments(args);
        opts.set_language(crate::lang::code().into());
        opts.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
        opts.set_are_browser_extensions_enabled(true);
        let opts: ICoreWebView2EnvironmentOptions = opts.into();
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(dir.join("mesin").as_path()),
            &opts,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|hr, env| {
                post(Ev::EnvReady(hr.and_then(|_| env.ok_or_else(|| E_POINTER.into()))));
                Ok(())
            })),
        )
    }
}

/// Hộp "Lưu thành" của Windows cho tùy chọn hỏi nơi lưu khi tải.
fn ask_save_path(name: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OPENFILENAMEW, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST};
    let mut buf: Vec<u16> = name.encode_utf16().chain(std::iter::repeat(0)).take(1024).collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut ofn) }.as_bool() {
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
    } else {
        None
    }
}

pub fn create_view(env: &Env, hwnd: HWND, id: u64, private: bool) -> Res<()> {
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
        post(Ev::ViewReady(id, hr.and_then(|_| c.ok_or_else(|| E_POINTER.into()))));
        Ok(())
    }));
    unsafe {
        let env10: ICoreWebView2Environment10 = env.cast()?;
        let opts = env10.CreateCoreWebView2ControllerOptions()?;
        opts.SetIsInPrivateModeEnabled(private)?;
        env10.CreateCoreWebView2ControllerWithOptions(hwnd, &opts, &done)
    }
}

/// Panggil perintah DevTools di halaman, atau di bingkai `session` bila tidak kosong.
fn devtools(web: &ICoreWebView2, session: &str, method: &str, args: serde_json::Value, then: impl FnOnce(Option<serde_json::Value>) + 'static) {
    let then = Cell::new(Some(then));
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, r| {
        if let Some(f) = then.take() {
            f(hr.ok().and_then(|_| serde_json::from_str(&r).ok()));
        }
        Ok(())
    }));
    let (method, args) = (HSTRING::from(method), HSTRING::from(args.to_string()));
    let _ = unsafe {
        match web.cast::<ICoreWebView2_11>() {
            Ok(w) if !session.is_empty() => w.CallDevToolsProtocolMethodForSession(&HSTRING::from(session), &method, &args, &done),
            _ => web.CallDevToolsProtocolMethod(&method, &args, &done),
        }
    };
}

/// Nama fungsi yang dipakai `assets/skrip.js`.
const RUN: &str = "auraJalan";
const READY: &str = "https://aura.invalid/siap";

fn bind_scripts(web: &ICoreWebView2, session: &str, names: &[String]) {
    for n in names {
        devtools(web, session, "Runtime.addBinding", serde_json::json!({ "name": RUN, "executionContextName": n }), |_| ());
    }
}

/// Kabari kemunculan bingkai dari situs lain di dalam `session`.
fn watch_frames(web: &ICoreWebView2, session: &str) {
    let args = serde_json::json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true, "filter": [{ "type": "iframe" }] });
    devtools(web, session, "Target.setAutoAttach", args, |_| ());
}

/// Jalankan teks skrip kiriman `assets/skrip.js`: di dunia terpisah pengirimnya, atau di halaman pada bingkai yang sama.
/// Semuanya terikat pada konteks pengirim, jadi skrip tidak pernah nyasar ke halaman yang dibuka sesudahnya.
fn run_script(web: &ICoreWebView2, session: String, v: &serde_json::Value) {
    use serde_json::json;
    let (Some(ctx), Some(raw)) = (v["executionContextId"].as_i64().filter(|_| v["name"] == RUN), v["payload"].as_str()) else { return };
    let ask: serde_json::Value = serde_json::from_str(raw).unwrap_or_default();
    let (Some(id), Some(code)) = (ask["id"].as_i64(), ask["code"].as_str().map(String::from)) else { return };
    let (w, s) = (web.clone(), session.clone());
    let reply = move |r: Option<serde_json::Value>| {
        let bad = r.as_ref().map_or(Some("skrip gagal dijalankan"), |r| {
            let e = &r["exceptionDetails"];
            e["exception"]["description"].as_str().or(e["text"].as_str())
        });
        let js = format!("__auraSkrip.done({id},{})", json!(bad));
        devtools(&w, &s, "Runtime.evaluate", json!({ "expression": js, "contextId": ctx }), |_| ());
    };
    if ask["main"] != true {
        return devtools(web, &session, "Runtime.evaluate", json!({ "expression": code, "contextId": ctx }), reply);
    }
    // Dari `document` di dunia terpisah ke `document` yang sama di dunia halaman.
    let (w, s) = (web.clone(), session.clone());
    devtools(web, &session, "Runtime.evaluate", json!({ "expression": "document", "contextId": ctx }), move |r| {
        let Some(o) = r.and_then(|r| r["result"]["objectId"].as_str().map(String::from)) else { return reply(None) };
        let (w2, s2) = (w.clone(), s.clone());
        devtools(&w, &s, "DOM.describeNode", json!({ "objectId": o }), move |r| {
            let Some(n) = r.and_then(|r| r["node"]["backendNodeId"].as_i64()) else { return reply(None) };
            let (w3, s3) = (w2.clone(), s2.clone());
            devtools(&w2, &s2, "DOM.resolveNode", json!({ "backendNodeId": n }), move |r| {
                let Some(o) = r.and_then(|r| r["object"]["objectId"].as_str().map(String::from)) else { return reply(None) };
                devtools(&w3, &s3, "Runtime.callFunctionOn", json!({ "objectId": o, "functionDeclaration": code }), reply);
            });
        });
    });
}

type Shared = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

pub struct View {
    ctl: ICoreWebView2Controller,
    web: ICoreWebView2,
    pub suspended: bool,
    /// Nama ekstensi yang skrip penggunanya sudah bisa dijalankan di tab ini.
    armed: Shared,
    /// Sesi DevTools bingkai dari situs lain, yang hidup di proses sendiri.
    frames: Shared,
    /// Nomor skrip terjemahan cepat yang terpasang, supaya bisa dicabut.
    quick: std::rc::Rc<std::cell::RefCell<String>>,
    /// Id script cosmetic + farbling đã đăng ký, để thay khi panel Shields đổi.
    shield_scripts: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    /// Id script mật khẩu đã đăng ký, để gỡ khi tắt đề nghị lưu/tự điền.
    pw_script: std::rc::Rc<std::cell::RefCell<String>>,
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctl.Close();
        }
    }
}

impl View {
    pub fn new(ctl: ICoreWebView2Controller, env: &Env, id: u64) -> Res<Self> {
        let web = unsafe { ctl.CoreWebView2()? };
        let v = Self { ctl, web, suspended: false, armed: Default::default(), frames: Default::default(), quick: Default::default(), shield_scripts: Default::default(), pw_script: Default::default() };
        v.hook(env, id)?;
        let _ = v.identity();
        if id != POP_ID && TR_CFG.with(|c| c.borrow().1) {
            v.quick_script();
        }
        if id != POP_ID && id != PANEL_ID {
            v.pw_script_sync();
        }
        v.scheme();
        v.paper(LOOK.get().1);
        Ok(v)
    }

    fn hook(&self, env: &Env, id: u64) -> Res<()> {
        let (web, ctl) = (&self.web, &self.ctl);
        let mut t = 0i64;
        let t = &mut t;
        unsafe {
            web.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        post(Ev::Title(id, read(|p| w.DocumentTitle(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |w, a| {
                    if let (Some(w), Some(a)) = (w, a) {
                        post(Ev::Source(id, read(|p| w.Source(p)), flag(|p| a.IsNewDocument(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                    // Sinyal shim ekstensi (minta panel samping/popup): Aura yang
                    // membuka tampilannya; halaman sinyalnya menutup diri sendiri
                    // sesudah dimuat, seperti halaman klik.
                    if let Some(a) = a {
                        let uri = read(|p| a.Uri(p));
                        if let Some((ext, kind, path)) = crate::crx::signal(&uri) {
                            post(Ev::Ext(ExtEv::Signal(ext, kind, path)));
                        }
                    }
                    post(Ev::Loading(id));
                    Ok(())
                })),
                t,
            )?;
            web.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                    let mut code = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    let ok = a.is_some_and(|a| {
                        let _ = a.WebErrorStatus(&mut code);
                        flag(|p| a.IsSuccess(p))
                    });
                    post(Ev::Loaded(id, ok, code.0));
                    Ok(())
                })),
                t,
            )?;
            web.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        post(Ev::Nav(id, flag(|p| w.CanGoBack(p)), flag(|p| w.CanGoForward(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_WindowCloseRequested(
                &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                    post(Ev::CloseTab(id));
                    Ok(())
                })),
                t,
            )?;
            web.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, a| {
                    // Quyền theo trang đã chọn trong popup thông tin trang thì áp
                    // ngay; chưa chọn (-1) để WebView2 hỏi mặc định.
                    if let Some(a) = a {
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        let _ = a.PermissionKind(&mut kind);
                        let idx = match kind {
                            COREWEBVIEW2_PERMISSION_KIND_CAMERA => Some(0),
                            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Some(1),
                            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Some(2),
                            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Some(3),
                            _ => None,
                        };
                        if let Some(i) = idx {
                            let host = host_of(&read(|p| a.Uri(p))).to_ascii_lowercase();
                            match site_perm(&host, i) {
                                1 => { let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW); }
                                0 => { let _ = a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY); }
                                _ => {}
                            }
                        }
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_ContainsFullScreenElementChanged(
                &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        post(Ev::PageFullscreen(id, flag(|p| w.ContainsFullScreenElement(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                    let Some(a) = a else { return Ok(()) };
                    if !flag(|p| a.IsUserInitiated(p)) {
                        return a.SetHandled(true); // pop-up tanpa klik: blokir
                    }
                    // Jendela berukuran khusus (mis. login Google) butuh window.opener,
                    // jadi biarkan WebView2 membukanya sebagai jendela sungguhan.
                    if a.WindowFeatures().is_ok_and(|f| flag(|p| f.HasSize(p))) {
                        return Ok(());
                    }
                    a.SetHandled(true)?;
                    post(Ev::OpenTab(id, read(|p| a.Uri(p))));
                    Ok(())
                })),
                t,
            )?;
            web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, a| {
                    let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    if let Some(a) = a {
                        a.ProcessFailedKind(&mut k)?;
                        if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                            post(Ev::EngineDied);
                        }
                    }
                    Ok(())
                })),
                t,
            )?;

            if let Ok(w2) = web.cast::<ICoreWebView2_2>() {
                let first = Cell::new(true);
                w2.add_DOMContentLoaded(
                    &DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
                        if first.replace(false) {
                            post(Ev::Dom(id));
                        }
                        Ok(())
                    })),
                    t,
                )?;
            }
            if let Ok(w4) = web.cast::<ICoreWebView2_4>() {
                w4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_, a| {
                        let Some(a) = a else { return Ok(()) };
                        let op = a.DownloadOperation()?;
                        // Paket ekstensi (.crx) tidak diunduh sebagai berkas (sering gagal): langsung dipasang.
                        let path: String = read(|p| a.ResultFilePath(p)).into();
                        if let Some(cid) = crate::crx::download_id(&dl_url(&op), &path) {
                            a.SetCancel(true)?;
                            post(Ev::InstallCrx(cid));
                            return Ok(());
                        }
                        a.SetHandled(true)?; // panel bawaan diganti halaman Unduhan
                        // Thư mục tải tùy chỉnh / hỏi nơi lưu (Cài đặt > Chung).
                        {
                            let (dir, ask) = DL_CFG.with(|c| c.borrow().clone());
                            let current: String = read(|p| a.ResultFilePath(p)).into();
                            let name = Path::new(&current).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "download".into());
                            if ask {
                                match ask_save_path(&name) {
                                    Some(chosen) => {
                                        let _ = a.SetResultFilePath(&HSTRING::from(chosen.as_path()));
                                    }
                                    None => {
                                        let _ = a.SetCancel(true);
                                        return Ok(());
                                    }
                                }
                            } else if !dir.is_empty() {
                                let target = unique_path(Path::new(&dir), &name);
                                let _ = std::fs::create_dir_all(&dir);
                                let _ = a.SetResultFilePath(&HSTRING::from(target.as_path()));
                            }
                        }
                        post(Ev::Download(id, 1));
                        post(Ev::DlNew(id, op.clone()));
                        let running = Cell::new(true);
                        op.add_StateChanged(
                            &StateChangedEventHandler::create(Box::new(move |op, _| {
                                let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
                                if let Some(op) = op {
                                    op.State(&mut s)?;
                                }
                                let now = s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                                if running.replace(now) != now {
                                    post(Ev::Download(id, if now { 1 } else { -1 }));
                                }
                                Ok(())
                            })),
                            &mut 0,
                        )
                    })),
                    t,
                )?;
            }
            if let Ok(w8) = web.cast::<ICoreWebView2_8>() {
                w8.add_IsDocumentPlayingAudioChanged(
                    &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                        if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                            post(Ev::Audio(id, flag(|p| w.IsDocumentPlayingAudio(p))));
                        }
                        Ok(())
                    })),
                    t,
                )?;
            }
            if let Ok(w15) = web.cast::<ICoreWebView2_15>() {
                w15.add_FaviconChanged(
                    &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                        let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                        w.GetFavicon(
                            COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                            &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                                let (img, bytes) = match s {
                                    Some(s) => (Image::from_stream(&s), stream_bytes(&s)),
                                    None => (None, Vec::new()),
                                };
                                post(Ev::Favicon(id, img, bytes));
                                Ok(())
                            })),
                        )
                    })),
                    t,
                )?;
            }
            // Jawab tantangan autentikasi proxy dengan kredensial profil ini.
            // Hanya sekali per tampilan: permintaan kedua berarti kredensial ditolak
            // atau situsnya sendiri yang meminta, jadi dibatalkan agar tidak berputar.
            let (purl, puser, ppass) = PROXY_CFG.with(|d| d.borrow().clone());
            if !purl.is_empty() && !puser.is_empty() {
                if let Ok(w10) = web.cast::<ICoreWebView2_10>() {
                    let answered = Cell::new(false);
                    w10.add_BasicAuthenticationRequested(
                        &BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, a| {
                            let Some(a) = a else { return Ok(()) };
                            if answered.replace(true) {
                                return a.SetCancel(true);
                            }
                            let resp = a.Response()?;
                            resp.SetUserName(&HSTRING::from(&puser))?;
                            resp.SetPassword(&HSTRING::from(&ppass))
                        })),
                        t,
                    )?;
                }
            }
            // Chặn MỌI yêu cầu http/https (kể cả khung lintas trang): bộ lọc
            // EasyList/EasyPrivacy/ABPVN + ghi đè Shields theo trang quyết định
            // trong handler. Khớp rule ~10µs nên chi phí thấp.
            {
                let all = windows::core::w!("*://*/*");
                match web.cast::<ICoreWebView2_22>() {
                    Ok(w) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
                    Err(_) => web.AddWebResourceRequestedFilter(all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
                }
            }
            let env_ctx = env.clone();
            let env = env.clone();
            let (names, frames) = (self.armed.clone(), self.frames.clone());
            web.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |w, a| {
                    let Some(a) = a else { return Ok(()) };
                    let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                    a.ResourceContext(&mut ctx)?;
                    let req = a.Request()?;
                    let uri = read(|p| req.Uri(p));
                    let names = names.borrow();
                    // `assets/skrip.js` baru mulai di sebuah bingkai dan butuh fungsinya.
                    if !names.is_empty() && uri == READY {
                        if let Some(w) = w {
                            bind_scripts(&w, "", &names);
                            frames.borrow().iter().for_each(|s| bind_scripts(&w, s, &names));
                        }
                        let r = env.CreateWebResourceResponse(None, 204, windows::core::w!("OK"), &HSTRING::from("Cache-Control: no-store"))?;
                        return a.SetResponse(&r);
                    }
                    // Host trang chính: quyết định ghi đè Shields theo trang.
                    let src_host = w.map(|w| host_of(&read(|p| w.Source(p))).to_ascii_lowercase()).unwrap_or_default();
                    let (shield, ads, cookies3p, https_up, _mode) = effective_shield(&src_host);
                    if ads
                        && ctx != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                        && (uri.starts_with("http://") || uri.starts_with("https://"))
                    {
                        let blocked = FILTERS.with(|c| {
                            c.borrow().as_ref().is_some_and(|f| {
                                !f.is_exempt(&src_host)
                                    && f.should_block(&uri, &src_host, ctx_of(ctx))
                            })
                        }) || is_blocked(&uri);
                        if blocked {
                            let r = env.CreateWebResourceResponse(
                                None,
                                403,
                                &HSTRING::from("Blocked"),
                                &HSTRING::new(),
                            )?;
                            a.SetResponse(&r)?;
                            count_blocked(id);
                            return Ok(());
                        }
                    }
                    if shield && (uri.starts_with("http://") || uri.starts_with("https://")) {
                        // Nâng http->https (mọi ngữ cảnh, chỉ GET/HEAD) và cắt tham số theo dõi
                        // khỏi điều hướng tài liệu, bằng chuyển hướng 307 giữ nguyên phương thức.
                        let method = read(|p| req.Method(p));
                        if method.eq_ignore_ascii_case("GET") || method.eq_ignore_ascii_case("HEAD") {
                            let mut target = uri.clone();
                            if https_up {
                                if let Some(up) = https_upgrade_url(&target) {
                                    target = up;
                                }
                            }
                            if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                                target = clean_link(&target);
                            }
                            if target != uri && !target.contains(['\r', '\n']) {
                                let head = format!("Location: {target}\r\nCache-Control: no-store");
                                let r = env.CreateWebResourceResponse(None, 307, &HSTRING::from("Temporary Redirect"), &HSTRING::from(head))?;
                                a.SetResponse(&r)?;
                                return Ok(());
                            }
                        }
                        // Gọt Referer xuống gốc khi khác host (kể cả khi trang đặt
                        // referrer-policy=unsafe-url), bỏ X-Client-Data, gửi tín hiệu GPC.
                        if let Ok(headers) = req.Headers() {
                            let referer = read(|p| headers.GetHeader(windows::core::w!("Referer"), p));
                            if !referer.is_empty()
                                && !host_of(&referer).eq_ignore_ascii_case(host_of(&uri))
                            {
                                let origin = origin_of(&referer);
                                if !origin.is_empty() && origin != referer {
                                    let _ = headers.SetHeader(windows::core::w!("Referer"), &HSTRING::from(origin));
                                }
                            }
                            let _ = headers.RemoveHeader(windows::core::w!("X-Client-Data"));
                            let _ = headers.SetHeader(windows::core::w!("Sec-GPC"), windows::core::w!("1"));
                            // Cookie bên thứ ba theo trang: cắt header Cookie khi
                            // host yêu cầu khác site trang chính. (Cờ Chromium
                            // --block-third-party-cookies là toàn cục; lớp này cho
                            // phép bật riêng từng trang khi cờ chung đang tắt.)
                            if cookies3p && !src_host.is_empty()
                                && !crate::filters::host_matches(&host_of(&uri), &src_host)
                                && !crate::filters::host_matches(&src_host, &host_of(&uri))
                            {
                                let _ = headers.RemoveHeader(windows::core::w!("Cookie"));
                            }
                        }
                    }
                    Ok(())
                })),
                t,
            )?;
            if id != POP_ID {
                web.add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |w, a| {
                        let Some(a) = a else { return Ok(()) };
                        let msg = read(|p| a.WebMessageAsJson(p));
                        if msg.contains("\"__aura_add\"") {
                            // Id diambil dari alamat tab, bukan dari pesannya: hanya halaman toko yang didengar.
                            let at = w.map(|w| read(|p| w.Source(p))).unwrap_or_default();
                            if let Some(ext) = crate::crx::store_id(&at) {
                                post(Ev::InstallCrx(ext.into()));
                            }
                        } else if msg.len() < 1_000_000 && msg.contains("\"__aura_tr\"") {
                            post(Ev::TrReq(id, msg));
                        } else if msg.len() < 8192 && msg.contains("\"__aura_pwa\"") {
                            post(Ev::PwaFound(id, msg));
                        } else if msg.len() < 8192 && msg.contains("\"__aura_pw\"") {
                            // Nguồn lấy từ khung gửi thật (a.Source), không tin URL trong tin:
                            // trang chỉ được đề nghị lưu/tự điền cho chính host của nó.
                            let src = read(|p| a.Source(p));
                            post(Ev::PwMsg(id, src, msg));
                        }
                        Ok(())
                    })),
                    t,
                )?;
            }
            // Menu chuột phải trên trang: thêm mục Aura kiểu Brave lên đầu menu
            // mặc định (thêm dấu trang, cài thành ứng dụng, đọc sau). Mục của
            // tiện ích (contextMenus) do shim xử lý riêng.
            if id != POP_ID && id != PANEL_ID {
                if let Ok(w11) = web.cast::<ICoreWebView2_11>() {
                    let env9 = env_ctx.clone();
                    let _ = w11.add_ContextMenuRequested(
                        &ContextMenuRequestedEventHandler::create(Box::new(move |w, a| {
                            let Some(a) = a else { return Ok(()) };
                            let Ok(env9) = env9.cast::<ICoreWebView2Environment9>() else { return Ok(()) };
                            let Ok(items) = a.MenuItems() else { return Ok(()) };
                            let target = a.ContextMenuTarget().ok();
                            let page_uri = target.as_ref().map(|t| read(|p| t.PageUri(p))).unwrap_or_default();
                            let link_uri = target.as_ref().filter(|t| flag(|p| t.HasLinkUri(p))).map(|t| read(|p| t.LinkUri(p))).unwrap_or_default();
                            let link_text = target.as_ref().filter(|t| flag(|p| t.HasLinkText(p))).map(|t| read(|p| t.LinkText(p))).unwrap_or_default();
                            let title = w.map(|w| read(|p| w.DocumentTitle(p))).unwrap_or_default();
                            let mut add = |label: &str, ev: Ev| {
                                if let Ok(item) = env9.CreateContextMenuItem(&HSTRING::from(label), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                                    let ev = std::cell::RefCell::new(Some(ev));
                                    let _ = item.add_CustomItemSelected(
                                        &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                                            if let Some(ev) = ev.borrow_mut().take() {
                                                post(ev);
                                            }
                                            Ok(())
                                        })),
                                        &mut 0,
                                    );
                                    let _ = items.InsertValueAtIndex(0, &item);
                                }
                            };
                            // Chèn ngược thứ tự để mục đầu tiên nằm trên cùng.
                            if page_uri.starts_with("http") {
                                add(crate::lang::tr("Cài đặt ứng dụng…"), Ev::Cmd(crate::app::Cmd::InstallApp));
                                add(crate::lang::tr("Lưu trang để đọc sau"), Ev::Cmd(crate::app::Cmd::SaveReading));
                            }
                            if link_uri.starts_with("http") {
                                let t = if link_text.is_empty() { link_uri.clone() } else { link_text };
                                add(crate::lang::tr("Đánh dấu liên kết"), Ev::BookmarkUrl(link_uri, t));
                            } else if page_uri.starts_with("http") {
                                add(crate::lang::tr("Thêm dấu trang"), Ev::BookmarkUrl(page_uri, title));
                            }
                            if let Ok(sep) = env9.CreateContextMenuItem(windows::core::w!(""), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR) {
                                let _ = items.InsertValueAtIndex(3.min({
                                    let mut n = 0u32;
                                    let _ = items.Count(&mut n);
                                    n
                                }), &sep);
                            }
                            Ok(())
                        })),
                        t,
                    );
                }
            }
            ctl.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
                    let Some(a) = a else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    a.KeyEventKind(&mut kind)?;
                    if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    {
                        return Ok(());
                    }
                    let mut vk = 0;
                    a.VirtualKey(&mut vk)?;
                    if let Some(cmd) = key_to_cmd(vk as u16) {
                        a.SetHandled(true)?;
                        post(Ev::Cmd(cmd));
                    }
                    Ok(())
                })),
                t,
            )?;
        }
        Ok(())
    }

    /// Aura memperkenalkan diri sebagai Aura, bukan Edge: tanda Edg/ dibuang dari user agent
    /// và danh sách thương hiệu (Sec-CH-UA, navigator.userAgentData) được thay.
    fn identity(&self) -> Res<()> {
        unsafe {
            let set: ICoreWebView2Settings2 = self.web.Settings()?.cast()?;
            set.SetIsBuiltInErrorPageEnabled(false)?; // diganti halaman galat Aura
            // Kho mật khẩu tích hợp của WebView2 tắt: Aura có kho riêng
            // (vault.rs) với giao diện quản lý + PIN + đồng bộ E2E; để cả hai
            // cùng đề nghị lưu sẽ chồng chéo. Tự điền biểu mẫu thường vẫn bật.
            // Mật khẩu đã lưu trong máy web từ bản cũ không có API đọc ra nên
            // không chuyển sang kho Aura được.
            if let Ok(s4) = self.web.Settings()?.cast::<ICoreWebView2Settings4>() {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
                let _ = s4.SetIsGeneralAutofillEnabled(true);
            }
            // Chuẩn (0): danh tính thật của máy web, không vá brands/UA — mọi bề mặt
            // (trang chính, worker, header) khớp nhau, bộ chấm trust không thấy "nói dối".
            // Farbling (1): danh tính Chrome/Aura như trước, kèm nhiễu vân tay.
            let edge_identity = privacy_cfg().4 == 0;
            let ua = read(|p| set.UserAgent(p));
            let ua = if edge_identity {
                ua
            } else {
                ua.split(' ').filter(|w| !w.starts_with("Edg")).collect::<Vec<_>>().join(" ")
            };
            set.SetUserAgent(&HSTRING::from(&ua))?;
            let full = version();
            let full = full.split(' ').next().unwrap_or("").to_string();
            let major = full.split('.').next().unwrap_or("");
            // "Google Chrome" disertakan supaya situs (termasuk Chrome Web Store) mengenali
            // Aura sebagai peramban Chromium biasa, bukan Edge atau peramban tak dikenal;
            // "Aura" tetap ada sebagai identitas aslinya.
            let list = |engine: &str, own: &str, other: &str| {
                serde_json::json!([
                    { "brand": "Chromium", "version": engine },
                    { "brand": "Google Chrome", "version": engine },
                    { "brand": "Aura", "version": own },
                    { "brand": "Not_A Brand", "version": other },
                ])
            };
            let me = env!("CARGO_PKG_VERSION");
            // Bingkai lintas situs berjalan di proses lain yang tidak terjangkau penggantian di bawah.
            // Ngôn ngữ nhất quán: navigator.language/languages khớp ngôn ngữ máy web
            // (Accept-Language), mặc định vi-VN theo cài đặt. Không giả múi giờ: múi giờ thật
            // khớp IP mới là nhất quán.
            let lang = crate::lang::code();
            let base = lang.split('-').next().unwrap_or(lang);
            let fix = if edge_identity {
                LANG_JS.replace("$LANG", lang).replace("$BASE", base)
            } else {
                BRANDS_JS
                    .replace("$FULL", me)
                    .replace("$MAJOR", me.split('.').next().unwrap_or("1"))
                    .replace("$LANG", lang)
                    .replace("$BASE", base)
            };
            if !edge_identity {
                // Chuẩn: không chèn script ngôn ngữ/brands nào; ngôn ngữ máy web tự
                // cho danh sách languages tự nhiên, khớp Accept-Language.
                let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
                self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(fix), &done)?;
            }
            let (shield, _cookies3p, _https_up, _fingerprint, _mode) = privacy_cfg();
            if shield {
                // navigator.globalPrivacyControl khớp header Sec-GPC: 1 gửi ở tầng mạng.
                let d = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
                self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(GPC_JS), &d)?;
            }
            // Cosmetic (ẩn phần tử quảng cáo) + farbling theo trang: đăng ký
            // riêng để panel Shields thay được mà không khởi động lại máy web.
            self.refresh_shield_scripts();
            // Chrome Web Store: buang rayuan "pindah ke Chrome" supaya alur Aura yang tampil.
            let d3 = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
            self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(STOREFIX), &d3)?;
            // Pembersih iklan untuk YouTube dan Spotify, bagian dari pemblokir iklan.
            if ADBLOCK.get() {
                let d2 = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
                self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(ADCLEAN), &d2)?;
            }
            if edge_identity {
                return Ok(());
            }
            let meta = serde_json::json!({
                "userAgent": ua,
                "acceptLanguage": format!("{lang},{base};q=0.9"),
                "userAgentMetadata": {
                    "brands": list(major, me.split('.').next().unwrap_or("1"), "99"),
                    "fullVersionList": list(&full, me, "99.0.0.0"),
                    "platform": "Windows",
                    "platformVersion": platform_version(),
                    "architecture": if cfg!(target_arch = "aarch64") { "arm" } else { "x86" },
                    "bitness": "64",
                    "model": "",
                    "mobile": false,
                },
            });
            self.web.CallDevToolsProtocolMethod(windows::core::w!("Emulation.setUserAgentOverride"), &HSTRING::from(meta.to_string()), None)
        }
    }
    /// Situs yang mendukung mode gelap ikut tema Aura.
    pub fn post_msg(&self, json: &str) {
        let _ = unsafe { self.web.PostWebMessageAsJson(&HSTRING::from(json)) };
    }

    /// Chạy một đoạn JS trong khung chính, không chờ kết quả (tự điền mật khẩu).
    pub fn exec(&self, js: &str) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { self.web.ExecuteScript(&HSTRING::from(js), &done) };
    }

    /// Đăng ký/gỡ script mật khẩu theo cài đặt hiện tại. Script chỉ báo
    /// "có biểu mẫu đăng nhập" và "vừa gửi đăng nhập" về Aura; quyết định
    /// lưu/tự điền nằm ở app.rs, mật khẩu không đi đâu khác.
    pub fn pw_script_sync(&self) {
        let old = self.pw_script.take();
        if !old.is_empty() {
            let _ = unsafe { self.web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)) };
        }
        let (offer, autofill) = pw_cfg();
        if offer || autofill {
            let slot = self.pw_script.clone();
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                slot.replace(id);
                Ok(())
            }));
            let _ = unsafe { self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(PW_JS), &done) };
        }
    }

    /// Chụp vùng nhìn thấy thành PNG. Kết quả về qua Ev::ShotDone(0, bytes);
    /// bytes rỗng nghĩa là chụp hỏng.
    pub fn capture_visible(&self) {
        let stream = unsafe { windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal(Default::default(), true) };
        let Ok(stream) = stream else {
            post(Ev::ShotDone(0, Vec::new()));
            return;
        };
        let keep = stream.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
            let bytes = if hr.is_ok() { stream_bytes_cap(&keep, 64_000_000) } else { Vec::new() };
            post(Ev::ShotDone(0, bytes));
            Ok(())
        }));
        if unsafe { self.web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &done) }.is_err() {
            post(Ev::ShotDone(0, Vec::new()));
        }
    }

    /// Chụp toàn trang (kể cả phần ngoài màn hình) qua DevTools Protocol.
    /// Trang quá cao thì thu tỉ lệ để cạnh dài không quá ~16000 px.
    /// Kết quả về qua Ev::ShotDone(1, bytes).
    pub fn capture_full(&self) {
        let web = self.web.clone();
        let ask = serde_json::json!({
            "expression": "[Math.max(document.documentElement.scrollWidth,document.body?document.body.scrollWidth:0),Math.max(document.documentElement.scrollHeight,document.body?document.body.scrollHeight:0),window.innerWidth,window.innerHeight]",
            "returnByValue": true,
        });
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, r| {
            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
            let v = &v["result"]["value"];
            let (w, h) = (v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0));
            let (vw, vh) = (v[2].as_f64().unwrap_or(0.0), v[3].as_f64().unwrap_or(0.0));
            let (w, h) = (w.max(vw).max(1.0), h.max(vh).max(1.0));
            let scale = (16000.0 / h).min(16000.0 / w).min(1.0);
            let params = serde_json::json!({
                "format": "png",
                "captureBeyondViewport": true,
                "fromSurface": true,
                "clip": { "x": 0, "y": 0, "width": w, "height": h, "scale": scale },
            });
            let done2 = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, r| {
                let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
                let bytes = v["data"].as_str().and_then(|d| crate::app::unb64_pub(d)).unwrap_or_default();
                post(Ev::ShotDone(1, bytes));
                Ok(())
            }));
            let _ = unsafe { web.CallDevToolsProtocolMethod(windows::core::w!("Page.captureScreenshot"), &HSTRING::from(params.to_string()), &done2) };
            Ok(())
        }));
        if unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(ask.to_string()), &done) }.is_err() {
            post(Ev::ShotDone(1, Vec::new()));
        }
    }
    fn translate_js() -> String {
        TR_CFG.with(|c| crate::translate::init_js(&c.borrow().0, c.borrow().1, LOOK.get().0))
    }
    /// Pasang penerjemah di halaman ini bila belum ada, lalu terjemahkan.
    pub fn translate_page(&self, target: &str) {
        let msg = serde_json::json!({ "__aura_tr": true, "cmd": "translate", "tl": crate::translate::valid_target(target) }).to_string();
        let web = self.web.clone();
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, _| unsafe { web.PostWebMessageAsJson(&HSTRING::from(&msg)) }));
        let _ = unsafe { self.web.ExecuteScript(&HSTRING::from(Self::translate_js()), &done) };
    }
    pub fn translate_restore(&self) {
        self.post_msg(r#"{"__aura_tr":true,"cmd":"restore"}"#);
    }
    /// Pasang ulang skrip terjemahan cepat untuk halaman berikutnya, atau cabut bila dimatikan.
    fn quick_script(&self) {
        let old = self.quick.take();
        if !old.is_empty() {
            let _ = unsafe { self.web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)) };
        }
        if TR_CFG.with(|c| c.borrow().1) {
            let slot = self.quick.clone();
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                slot.replace(id);
                Ok(())
            }));
            let _ = unsafe { self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(Self::translate_js()), &done) };
        }
    }
    /// Bahasa tujuan, tema, atau terjemahan cepat berganti: berlaku juga di halaman yang sedang terbuka.
    pub fn translate_cfg(&self) {
        self.quick_script();
        let (tl, quick) = TR_CFG.with(|c| c.borrow().clone());
        if quick {
            let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
            let _ = unsafe { self.web.ExecuteScript(&HSTRING::from(Self::translate_js()), &done) };
        }
        let msg = serde_json::json!({ "__aura_tr": true, "cmd": "config", "tl": crate::translate::valid_target(&tl), "quick": quick, "dark": LOOK.get().0 });
        self.post_msg(&msg.to_string());
    }
    pub fn scheme(&self) {
        let v = if LOOK.get().0 { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT };
        if let Ok(p) = self.web.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }) {
            let _ = unsafe { p.SetPreferredColorScheme(v) };
        }
    }
    /// Warna di balik halaman yang belum tergambar.
    pub fn paper(&self, rgb: u32) {
        if let Ok(c) = self.ctl.cast::<ICoreWebView2Controller2>() {
            let v = COREWEBVIEW2_COLOR { A: 255, R: (rgb >> 16) as u8, G: (rgb >> 8) as u8, B: rgb as u8 };
            let _ = unsafe { c.SetDefaultBackgroundColor(v) };
        }
    }
    /// Proses utama mesin web, untuk menunggu mesinnya benar-benar berhenti.
    pub fn process(&self) -> u32 {
        let mut pid = 0;
        let _ = unsafe { self.web.BrowserProcessId(&mut pid) };
        pid
    }
    pub fn source(&self) -> String {
        read(|p| unsafe { self.web.Source(p) })
    }
    pub fn go(&self, url: &str) -> bool {
        unsafe { self.web.Navigate(&HSTRING::from(url)).is_ok() }
    }
    pub fn back(&self) {
        let _ = unsafe { self.web.GoBack() };
    }
    pub fn forward(&self) {
        let _ = unsafe { self.web.GoForward() };
    }
    pub fn reload(&self) {
        let _ = unsafe { self.web.Reload() };
    }
    /// Đăng ký lại script cosmetic + farbling theo cấu hình Shields hiện tại.
    /// Gọi khi panel theo trang đổi hoặc bộ lọc cập nhật xong; trang đang mở
    /// cần tải lại để áp dụng (panel tự tải lại).
    pub fn refresh_shield_scripts(&self) {
        for old in self.shield_scripts.take() {
            let _ = unsafe { self.web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)) };
        }
        for js in [cosmetic_js(), farble_js()].into_iter().flatten() {
            let slot = self.shield_scripts.clone();
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
                slot.borrow_mut().push(id);
                Ok(())
            }));
            let _ = unsafe { self.web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done) };
        }
    }
    pub fn stop(&self) {
        let _ = unsafe { self.web.Stop() };
    }
    pub fn bounds(&self, r: RECT) {
        let _ = unsafe { self.ctl.SetBounds(r) };
    }
    pub fn moved(&self) {
        let _ = unsafe { self.ctl.NotifyParentWindowPositionChanged() };
    }
    pub fn focus(&self) {
        let _ = unsafe { self.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }
    pub fn show(&mut self, on: bool) {
        unsafe {
            if on && self.suspended {
                if let Ok(w) = self.web.cast::<ICoreWebView2_3>() {
                    let _ = w.Resume();
                }
                self.memory(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                self.suspended = false;
            }
            let _ = self.ctl.SetIsVisible(on);
        }
    }
    unsafe fn memory(&self, level: COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_19>() {
            let _ = w.SetMemoryUsageTargetLevel(level);
        }
    }
    /// Bekukan skrip dan timer halaman, lalu minta mesin melepas memori.
    pub fn suspend(&mut self) {
        unsafe {
            if let Ok(w) = self.web.cast::<ICoreWebView2_3>() {
                let h = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                self.suspended = w.TrySuspend(&h).is_ok();
            }
            self.memory(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        }
    }
    /// Buang sisa memori skrip yang menumpuk selama halaman dimuat. Mesin web menundanya cukup lama;
    /// di YouTube sisanya sekitar 60 MB.
    pub fn tidy(&self) {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("HeapProfiler.collectGarbage"), windows::core::w!("{}"), &done) };
    }
    pub fn mute(&self, on: bool) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_8>() {
            let _ = unsafe { w.SetIsMuted(on) };
        }
    }
    pub fn downloads(&self) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_9>() {
            let _ = unsafe { w.OpenDefaultDownloadDialog() };
        }
    }
    /// Đếm cookie của đúng URL trang này; kết quả về qua Ev::SiteCookies.
    pub fn cookie_count(&self, url: &str) {
        unsafe {
            if let Ok(cm) = self.web.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) {
                let h = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                    let mut n = 0u32;
                    if let Some(list) = list {
                        let _ = list.Count(&mut n);
                    }
                    post(Ev::SiteCookies(n as usize));
                    Ok(())
                }));
                let _ = cm.GetCookies(&HSTRING::from(url), &h);
            }
        }
    }
    /// Xóa cookie của đúng URL trang này (không đụng trang khác).
    pub fn clear_site_cookies(&self, url: &str) {
        unsafe {
            if let Ok(cm) = self.web.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) {
                let cm2 = cm.clone();
                let h = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                    if let Some(list) = list {
                        let mut n = 0u32;
                        let _ = list.Count(&mut n);
                        for i in 0..n {
                            if let Ok(c) = list.GetValueAtIndex(i) {
                                let _ = cm2.DeleteCookie(&c);
                            }
                        }
                    }
                    post(Ev::SiteCookies(0));
                    Ok(())
                }));
                let _ = cm.GetCookies(&HSTRING::from(url), &h);
            }
        }
    }
    pub fn clear_data(&self) {
        self.clear_data_then(|| {});
    }
    /// Xóa cookie/cache/dữ liệu trang, gọi `done` khi xong (cho xóa-khi-đóng).
    pub fn clear_data_then(&self, done: impl FnOnce() + 'static) {
        let done = Cell::new(Some(done));
        unsafe {
            if let Ok(p) = self.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>()) {
                let h = ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                    if let Some(f) = done.take() {
                        f();
                    }
                    Ok(())
                }));
                if p.ClearBrowsingDataAll(&h).is_ok() {
                    return;
                }
            }
        }
        // Không gọi được API: coi như xong để luồng đóng không treo.
        // (done đã bị chuyển vào handler; trường hợp này handler không chạy
        // nên người gọi phải tự có hẹn giờ dự phòng.)
    }
    /// Xóa cookie/cache/dữ liệu trang theo nhóm + khoảng thời gian (giây;
    /// 0 = từ trước tới nay) cho hộp xóa dữ liệu kiểu Brave.
    pub fn clear_kinds(&self, kinds: i32, span_secs: u64) {
        unsafe {
            if let Ok(p) = self.web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>()) {
                let h = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
                let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(kinds);
                if span_secs == 0 {
                    let _ = p.ClearBrowsingData(kinds, &h);
                } else {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                    let _ = p.ClearBrowsingDataInTimeRange(kinds, now - span_secs as f64, now, &h);
                }
            }
        }
    }

    /// Hỏi trang có manifest PWA không; kết quả về qua Ev::PwaFound.
    pub fn pwa_probe(&self) {
        self.exec(PWA_JS);
    }

    pub fn print(&self) {
        if let Ok(w) = self.web.cast::<ICoreWebView2_16>() {
            let _ = unsafe { w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) };
        }
    }
    /// Samakan ekstensi yang dimuat mesin dengan daftar (id, folder, nyala, dihapus).
    /// Ekstensi yang tidak ada di daftar tidak disentuh: itu bawaan mesin.
    pub fn sync_exts(&self, want: Vec<(String, PathBuf, bool, bool)>) {
        let Ok(p) = self.web.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).and_then(|p| p.cast::<ICoreWebView2Profile7>()) else {
            return;
        };
        let q = p.clone();
        let done = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
            hr?;
            let Some(list) = list else { return Ok(()) };
            let mut n = 0;
            unsafe { list.Count(&mut n)? };
            let have: Vec<_> = (0..n).filter_map(|i| unsafe { list.GetValueAtIndex(i) }.ok()).map(|e| (read(|p| unsafe { e.Id(p) }), e)).collect();
            for (id, dir, on, gone) in want {
                let old = have.iter().find(|h| h.0 == id).map(|h| h.1.clone());
                match (old, gone) {
                    (Some(e), true) => {
                        let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |hr| {
                            if hr.is_ok() {
                                post(Ev::Ext(ExtEv::Gone(id)));
                            }
                            Ok(())
                        }));
                        let _ = unsafe { e.Remove(&done) };
                    }
                    (None, true) => post(Ev::Ext(ExtEv::Gone(id))),
                    (Some(e), false) => {
                        if flag(|p| unsafe { e.IsEnabled(p) }) != on {
                            let _ = unsafe { e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())))) };
                        }
                    }
                    (None, false) => {
                        let key = id.clone();
                        let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |hr, e| {
                            let r = hr.and_then(|_| e.ok_or_else(|| E_POINTER.into())).map(|e| {
                                if !on {
                                    let _ = unsafe { e.Enable(false, &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())))) };
                                }
                                on
                            });
                            post(Ev::Ext(ExtEv::Added(id, r)));
                            Ok(())
                        }));
                        if let Err(e) = unsafe { q.AddBrowserExtension(&HSTRING::from(dir.as_path()), &done) } {
                            post(Ev::Ext(ExtEv::Added(key, Err(e))));
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = unsafe { p.GetBrowserExtensions(&done) };
    }
    /// Beri dunia terpisah milik ekstensi `names` sebuah fungsi untuk menjalankan teks skrip.
    /// Halaman web dan ekstensi lain tidak melihat fungsi ini.
    pub fn arm_scripts(&self, names: &[String]) {
        let first = self.armed.borrow().is_empty();
        let new: Vec<String> = names.iter().filter(|n| !self.armed.borrow().contains(n)).cloned().collect();
        if new.is_empty() {
            return;
        }
        self.armed.borrow_mut().extend(new.clone());
        if first {
            let _ = self.hear_scripts();
            watch_frames(&self.web, "");
        }
        bind_scripts(&self.web, "", &new);
    }

    fn hear_scripts(&self) -> Res<()> {
        let mut t = 0i64;
        unsafe {
            let run = self.web.GetDevToolsProtocolEventReceiver(windows::core::w!("Runtime.bindingCalled"))?;
            run.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(|w, a| {
                    if let (Some(w), Some(a)) = (w, a) {
                        let v: serde_json::Value = serde_json::from_str(&read(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                        let from = a.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>().map(|a| read(|p| a.SessionId(p))).unwrap_or_default();
                        run_script(&w, from, &v);
                    }
                    Ok(())
                })),
                &mut t,
            )?;
            // Bingkai dari situs lain hidup di proses sendiri, jadi disiapkan satu per satu saat muncul.
            let (names, frames) = (self.armed.clone(), self.frames.clone());
            let sub = self.web.GetDevToolsProtocolEventReceiver(windows::core::w!("Target.attachedToTarget"))?;
            sub.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |w, a| {
                    if let (Some(w), Some(a)) = (w, a) {
                        let v: serde_json::Value = serde_json::from_str(&read(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                        if let Some(s) = v["sessionId"].as_str() {
                            frames.borrow_mut().push(s.into());
                            watch_frames(&w, s);
                            bind_scripts(&w, s, &names.borrow());
                        }
                    }
                    Ok(())
                })),
                &mut t,
            )?;
            let frames = self.frames.clone();
            let gone = self.web.GetDevToolsProtocolEventReceiver(windows::core::w!("Target.detachedFromTarget"))?;
            gone.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, a| {
                    if let Some(a) = a {
                        let v: serde_json::Value = serde_json::from_str(&read(|p| a.ParameterObjectAsJson(p))).unwrap_or_default();
                        frames.borrow_mut().retain(|s| v["sessionId"] != s.as_str());
                    }
                    Ok(())
                })),
                &mut t,
            )?;
        }
        Ok(())
    }

    /// Ukur isi halaman ekstensi setelah `wait` milidetik.
    pub fn measure(&self, wait: u32) {
        let js = format!(
            "new Promise(r=>setTimeout(()=>{{const b=document.body,s=getComputedStyle(b),n=x=>parseFloat(x)||0;\
             r([Math.ceil(Math.max(b.offsetWidth,b.scrollWidth)+n(s.marginLeft)+n(s.marginRight)),\
             Math.ceil(Math.max(b.offsetHeight,b.scrollHeight)+n(s.marginTop)+n(s.marginBottom))])}},{wait}))"
        );
        let ask = serde_json::json!({ "expression": js, "awaitPromise": true, "returnByValue": true });
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, r| {
            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
            let v = &v["result"]["value"];
            if let (Some(w), Some(h)) = (v[0].as_i64(), v[1].as_i64()) {
                post(Ev::Ext(ExtEv::Size(w as i32, h as i32)));
            }
            Ok(())
        }));
        let _ = unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(ask.to_string()), &done) };
    }
    /// Pindahkan video di halaman ke jendela kecil yang selalu di atas, atau kembalikan.
    pub fn pip(&self, id: u64) {
        let ask = serde_json::json!({ "expression": PIP_JS, "userGesture": true, "awaitPromise": true, "returnByValue": true });
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, r| {
            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
            post(Ev::Pip(id, v["result"]["value"].as_str() == Some("on"), v["result"]["value"].as_str() == Some("off")));
            Ok(())
        }));
        let _ = unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(ask.to_string()), &done) };
    }
    /// Mode Baca: menyederhanakan halaman jadi kolom artikel yang bersih, atau mengembalikannya.
    pub fn reader(&self, dark: bool) {
        let js = READER_JS.replace("__DARK__", if dark { "1" } else { "0" });
        let ask = serde_json::json!({ "expression": js, "userGesture": true, "returnByValue": true });
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { self.web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"), &HSTRING::from(ask.to_string()), &done) };
    }
    pub fn zoom_now(&self) -> f64 {
        let mut z = 1.0;
        let _ = unsafe { self.ctl.ZoomFactor(&mut z) };
        z
    }
    pub fn zoom(&self, step: f64) {
        unsafe {
            let mut z = 1.0;
            let _ = self.ctl.ZoomFactor(&mut z);
            let z = if step == 0.0 { 1.0 } else { (z + step).clamp(0.3, 4.0) };
            let _ = self.ctl.SetZoomFactor(z);
        }
    }
}

/// Video yang sedang diputar didahulukan, lalu yang paling besar. Bingkai dari situs lain tidak terjangkau.
const READER_JS: &str = r#"(()=>{try{const ID='__aura_reader__';
const old=document.getElementById(ID);
if(old){old.remove();document.documentElement.style.overflow='';return 'off';}
const score=e=>{let n=0;for(const p of e.querySelectorAll('p')){const t=(p.innerText||'').trim();if(t.length>20)n+=t.length;}return n;};
let best=document.querySelector('article')||document.querySelector('main');
if(!best||score(best)<400){let b=null,s=0;for(const e of document.querySelectorAll('article,main,section,div')){const v=score(e);if(v>s){s=v;b=e;}}if(b&&s>=400)best=b;}
if(!best||score(best)<200)return 'none';
const title=(document.querySelector('h1')||{}).innerText||document.title||'';
const art=best.cloneNode(true);
art.querySelectorAll('script,style,noscript,iframe,form,button,input,nav,aside,footer,header,[role=navigation],[aria-hidden=true]').forEach(x=>x.remove());
const dark=__DARK__;const bg=dark?'#171512':'#faf7f0',fg=dark?'#f3efe6':'#24211b',lk=dark?'#d3b578':'#a87f3d';
const wrap=document.createElement('div');wrap.id=ID;
wrap.setAttribute('style',`position:fixed;inset:0;z-index:2147483647;overflow:auto;background:${bg};color:${fg};`);
const col=document.createElement('div');
col.setAttribute('style','max-width:720px;margin:0 auto;padding:64px 24px 120px;font:19px/1.7 Georgia,\'Times New Roman\',serif;');
const h=document.createElement('h1');h.textContent=title;h.setAttribute('style',`font:700 34px/1.25 Georgia,serif;margin:0 0 28px;color:${fg};`);
col.appendChild(h);
const body=document.createElement('div');body.innerHTML=art.innerHTML;
body.querySelectorAll('*').forEach(e=>{e.style.maxWidth='100%';e.removeAttribute('class');e.removeAttribute('width');e.removeAttribute('height');});
body.querySelectorAll('img').forEach(i=>i.setAttribute('style','max-width:100%;height:auto;border-radius:8px;margin:16px 0;display:block;'));
body.querySelectorAll('a').forEach(a=>a.style.color=lk);
col.appendChild(body);wrap.appendChild(col);
document.documentElement.style.overflow='hidden';document.body.appendChild(wrap);
wrap.addEventListener('keydown',e=>{if(e.key==='Escape'){wrap.remove();document.documentElement.style.overflow='';}});
return 'on';}catch(e){return String(e);}})()"#;

const PIP_JS: &str = r#"(async()=>{const all=[];const walk=d=>{all.push(...d.querySelectorAll('video'));
for(const f of d.querySelectorAll('iframe')){try{if(f.contentDocument)walk(f.contentDocument)}catch{}}};walk(document);
const on=all.map(v=>v.ownerDocument).find(d=>d.pictureInPictureElement);
if(on){await on.exitPictureInPicture();return 'off'}
const size=v=>v.clientWidth*v.clientHeight;
const v=all.filter(v=>v.readyState>0).sort((a,b)=>(a.paused-b.paused)||size(b)-size(a))[0];
if(!v)return 'none';v.disablePictureInPicture=false;
try{await v.requestPictureInPicture();return 'on'}catch(e){return String(e)}})()"#;

/// Pemblokir iklan sisi halaman, gaya Brave: sembunyikan unit iklan umum di SEMUA situs, dan di
/// YouTube buang iklan video dari respons player API (adPlacements/adSlots/playerAds) sebelum
/// pemutar membacanya, lalu lewati sisa iklan yang sempat muncul. Iklan audio Spotify tidak bisa
/// dihapus dari sini karena bercampur dengan lagu di saluran yang sama; slot iklannya disembunyikan.
/// Script mật khẩu: phát hiện biểu mẫu đăng nhập (để Aura tự điền) và bắt
/// lúc gửi đăng nhập (để Aura đề nghị lưu). Chỉ gửi về Aura qua
/// chrome.webview.postMessage; host phía Aura kiểm tra nguồn khung thật.
/// Đọc manifest PWA của trang (nếu có) và báo về Aura để hiện nút cài ứng dụng.
const PWA_JS: &str = r#"(()=>{try{const l=document.querySelector('link[rel~="manifest"]');if(!l||!l.href)return;fetch(l.href,{credentials:'omit'}).then(r=>r.ok?r.json():null).then(m=>{if(!m)return;const icons=(m.icons||[]).filter(i=>i&&i.src);icons.sort((a,b)=>{const s=i=>Math.max(...String(i.sizes||'0').split(/\s+/).map(x=>parseInt(x)||0));return s(b)-s(a)});const png=icons.find(i=>/png/i.test(i.type||'')||/\.png($|\?)/i.test(i.src))||icons[0];const abs=u=>{try{return new URL(u,l.href).href}catch(e){return ''}};chrome.webview.postMessage(JSON.stringify({__aura_pwa:1,name:m.short_name||m.name||document.title,start_url:abs(m.start_url||location.href),icon:png?abs(png.src):''}))}).catch(()=>{})}catch(e){}})()"#;

const PW_JS: &str = r#"(()=>{try{
if(window.__auraPw)return;window.__auraPw=1;
const post=o=>{try{chrome.webview.postMessage(o)}catch(e){}};
const visible=el=>{const r=el.getBoundingClientRect();const s=getComputedStyle(el);
  return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'&&!el.disabled};
const pwFields=()=>[...document.querySelectorAll('input[type=password]')].filter(visible);
const userField=pw=>{
  const scope=pw.form||document;
  const inputs=[...scope.querySelectorAll('input')].filter(visible);
  const before=inputs.slice(0,inputs.indexOf(pw)).reverse();
  return before.find(i=>['text','email','tel',''].includes((i.type||'').toLowerCase())
      &&!/search|otp|code|captcha/i.test((i.name||'')+(i.id||'')+(i.autocomplete||'')))
    ||inputs.find(i=>(i.autocomplete||'').includes('username')||(i.type||'')==='email')||null};
let reported=false;
const scan=()=>{if(!reported&&pwFields().length){reported=true;
  post({__aura_pw:'form',url:location.href})}};
let last='',lastAt=0;
const collect=()=>{
  for(const pw of pwFields()){
    if(!pw.value)continue;
    const u=userField(pw);
    const user=u?u.value:'';
    const key=user+'\n'+pw.value;
    const now=Date.now();
    if(key===last&&now-lastAt<3000)return;
    last=key;lastAt=now;
    post({__aura_pw:'submit',url:location.href,user:user,pass:pw.value});
    return;
  }};
document.addEventListener('submit',()=>collect(),true);
document.addEventListener('click',e=>{
  const b=e.target.closest&&e.target.closest('button,input[type=submit],input[type=image],[role=button]');
  if(b&&(b.type==='submit'||!b.type||b.getAttribute('role')==='button'))setTimeout(collect,0);
},true);
document.addEventListener('keydown',e=>{
  if(e.key==='Enter'&&e.target&&e.target.type==='password')collect();
},true);
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',scan);
else scan();
let tries=0;
const iv=setInterval(()=>{scan();if(reported||++tries>20)clearInterval(iv)},500);
try{new MutationObserver(()=>scan()).observe(document.documentElement,{childList:true,subtree:true})}catch(e){}
}catch(e){}})()"#;

const ADCLEAN: &str = r#"(()=>{try{
var h=location.hostname,yt=/(^|\.)youtube(-nocookie)?\.com$/.test(h),sp=/(^|\.)spotify\.com$/.test(h);
if(yt){
 var scrub=function(o){if(!o||typeof o!=="object")return o;delete o.adPlacements;delete o.adSlots;delete o.playerAds;delete o.adBreakHeartbeatParams;if(o.playerResponse)scrub(o.playerResponse);return o;};
 var has=function(r){return r&&typeof r==="object"&&(r.adPlacements||r.adSlots||r.playerAds||r.playerResponse);};
 try{var _y;Object.defineProperty(window,"ytInitialPlayerResponse",{configurable:true,get:function(){return _y;},set:function(v){try{scrub(v);}catch(e){}_y=v;}});}catch(e){}
 try{var JP=JSON.parse;JSON.parse=function(){var r=JP.apply(this,arguments);try{if(has(r))scrub(r);}catch(e){}return r;};}catch(e){}
 try{var RJ=Response.prototype.json;Response.prototype.json=function(){return RJ.apply(this,arguments).then(function(r){try{if(has(r))scrub(r);}catch(e){}return r;});};}catch(e){}
}
if(sp){
 try{var AD=/\/(ads|ad-logic|gabo-receiver-service|slots)\b/i,F=window.fetch;window.fetch=function(u){try{var s=typeof u==="string"?u:(u&&u.url)||"";if(AD.test(s))return Promise.resolve(new Response("{}",{status:200,headers:{"content-type":"application/json"}}));}catch(e){}return F.apply(this,arguments);};}catch(e){}
}
var css='ins.adsbygoogle,.adsbygoogle,[data-ad-client],[data-ad-slot],[id^="google_ads_"],[id^="div-gpt-ad"],[id^="gpt-"],iframe[src*="googlesyndication"],iframe[src*="doubleclick"],iframe[src*="adservice"],iframe[src*="/ads/"],.ad-banner,.ad-container,.ad-wrapper,.ad-slot,.adslot,.advertisement,[class*="sponsored-"]{display:none!important}';
if(yt)css+=' .video-ads,.ytp-ad-module,.ytp-ad-overlay-container,.ytp-ad-image-overlay,.ytp-ad-player-overlay,.ytp-ad-player-overlay-layout,ytd-ad-slot-renderer,ytd-in-feed-ad-layout-renderer,ytd-banner-promo-renderer,ytd-promoted-sparkles-web-renderer,ytd-display-ad-renderer,ytd-companion-slot-renderer,#masthead-ad,#player-ads,ytmusic-mealbar-promo-renderer,ytd-ad-inline-playback-meta-block{display:none!important}';
if(sp)css+=' [data-testid="ad-slot-container"],[data-testid="hpto-container"],.ad-container,[aria-label="Advertisement"]{display:none!important}';
// Lembar gaya terpasang sebelum halaman mulai digambar, jadi tidak ada hitung ulang tata letak belakangan.
var sheet=null;try{sheet=new CSSStyleSheet();sheet.replaceSync(css);}catch(e){sheet=null;}
var mount=function(){try{if(sheet){var l=document.adoptedStyleSheets;if(l.indexOf(sheet)<0)document.adoptedStyleSheets=[].concat(Array.from(l),sheet);return;}}catch(e){}
try{var root=document.head||document.documentElement;if(!root||document.getElementById("aura-ad-css"))return;var s=document.createElement("style");s.id="aura-ad-css";s.textContent=css;root.appendChild(s);}catch(e){}};
mount();try{document.addEventListener("DOMContentLoaded",mount);}catch(e){}
if(yt){
 var skip=function(){try{mount();var p=document.querySelector(".html5-video-player"),v=document.querySelector("video");
  if(p&&p.classList.contains("ad-showing")){if(v&&isFinite(v.duration)&&v.duration>0){try{v.currentTime=v.duration;v.muted=true;}catch(e){}}var b=document.querySelector(".ytp-ad-skip-button,.ytp-ad-skip-button-modern,.ytp-skip-ad-button,.ytp-ad-skip-button-container button");if(b)b.click();}
  var o=document.querySelector(".ytp-ad-overlay-close-button,.ytp-ad-overlay-close-container button");if(o)o.click();}catch(e){}};
 setInterval(skip,250);
}else{setInterval(mount,1500);}
}catch(e){}})()"#;

const LANG_JS: &str = r#"(()=>{try{
const NP=Navigator.prototype,langs=Object.freeze(['$LANG','$BASE']);
Object.defineProperty(NP,'language',{get(){return '$LANG'},enumerable:true,configurable:true});
Object.defineProperty(NP,'languages',{get(){return langs},enumerable:true,configurable:true});
}catch(e){}})()"#;

const BRANDS_JS: &str = r#"(()=>{try{
const NP=Navigator.prototype,langs=Object.freeze(['$LANG','$BASE']);
Object.defineProperty(NP,'language',{get(){return '$LANG'},enumerable:true,configurable:true});
Object.defineProperty(NP,'languages',{get(){return langs},enumerable:true,configurable:true});
}catch(e){}
const d=navigator.userAgentData,P=self.NavigatorUAData&&NavigatorUAData.prototype;
if(!d||!P)return;
const need=l=>l.some(b=>/Edge|Aura/.test(b.brand))||!l.some(b=>/Google Chrome/.test(b.brand))||!l.some(b=>/Aura/.test(b.brand));
if(!need(d.brands))return;
const g=Object.getOwnPropertyDescriptor(P,'brands'),h=P.getHighEntropyValues,j=P.toJSON,
cv=l=>{const c=l.find(b=>/Chromium/.test(b.brand));return c?c.version:'$MAJOR'},
f=(l,v)=>{let o=l.filter(b=>!/Edge|Aura/.test(b.brand));
if(!o.some(b=>/Google Chrome/.test(b.brand)))o=o.concat({brand:'Google Chrome',version:cv(l)});
if(!o.some(b=>/Aura/.test(b.brand)))o=o.concat({brand:'Aura',version:v});return o},
w=o=>{if(o.brands)o.brands=f(o.brands,'$MAJOR');if(o.fullVersionList)o.fullVersionList=f(o.fullVersionList,'$FULL');return o};
Object.defineProperty(P,'brands',{...g,get(){return f(g.get.call(this),'$MAJOR')}});
P.getHighEntropyValues=function(x){return h.call(this,x).then(w)};P.toJSON=function(){return w(j.call(this))}})()"#;

const GPC_JS: &str = r#"(()=>{try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get(){return true},enumerable:true,configurable:true})}catch(e){}})()"#;

/// Hạt giống phiên cho farbling: đổi mỗi lần mở trình duyệt, ổn định trong phiên.
fn session_seed() -> u32 {
    static SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *SEED.get_or_init(|| {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        let x = t ^ ((std::process::id() as u64) << 32) ^ 0x9e3779b97f4a7c15;
        (x ^ (x >> 32)) as u32 | 1
    })
}

fn fingerprint_js() -> String {
    FINGERPRINT_JS.replace("$SEED", &session_seed().to_string())
}

/// Chống dấu vân tay kiểu Brave farbling: nhiễu xác định theo (phiên + tên miền) nên cùng một
/// trang cho cùng kết quả trong phiên, trang khác nhau cho kết quả khác nhau, và không trang nào
/// đọc được giá trị gốc chính xác. Mọi bề mặt đều bọc try/catch riêng và che toString.
/// Giới hạn thật của WebView2: phông chữ liệt kê qua canvas vẫn lộ một phần, múi giờ/IP không
/// giả (cố ý, để nhất quán), và bingkai lintas proses có thể không nhận script này.
const FINGERPRINT_JS: &str = r#"(()=>{try{
const SESSION=$SEED>>>0;
let hsh=SESSION^0x811c9dc5;const host=location.hostname||'';
for(let i=0;i<host.length;i++){hsh^=host.charCodeAt(i);hsh=Math.imul(hsh,0x01000193)>>>0}
const SEED=hsh>>>0;
const hash=n=>{let x=(SEED^Math.imul(n+1,0x9e3779b1))>>>0;x^=x>>>16;x=Math.imul(x,0x21f0aaad)>>>0;x^=x>>>15;return x>>>0};
const sign=n=>(hash(n)&1)?1:-1;
// Che Function.prototype.toString cho mọi hàm đã vá.
const cloaked=new WeakMap(),origTS=Function.prototype.toString;
const cloak=(fn,name)=>{try{Object.defineProperty(fn,'name',{value:name,configurable:true});cloaked.set(fn,name)}catch(e){}return fn};
const ts=function toString(){const n=cloaked.get(this);if(n!==undefined)return 'function '+n+'() { [native code] }';return origTS.call(this)};
cloak(ts,'toString');
try{Object.defineProperty(Function.prototype,'toString',{value:ts,writable:true,configurable:true})}catch(e){}
const patch=(obj,name,wrap)=>{try{const orig=obj[name];if(typeof orig!=='function')return;
 const fn=cloak(function(){return wrap.call(this,orig,arguments)},name);
 Object.defineProperty(obj,name,{value:fn,writable:true,configurable:true})}catch(e){}};
const def=(obj,name,get)=>{try{Object.defineProperty(obj,name,{get:cloak(get,'get '+name),enumerable:true,configurable:true})}catch(e){}};
// --- Canvas: nhiễu ±1 thưa trên kênh màu, khôi phục canvas gốc sau khi xuất ---
const farbleData=(data,step)=>{for(let i=0;i<data.length;i+=step){const v=data[i]+sign(i);data[i]=v<0?0:v>255?255:v}};
const withFarble=(canvas,run)=>{try{
 const w=canvas.width,h=canvas.height;
 if(!w||!h||w*h>4000000||typeof canvas.getContext!=='function')return run();
 const ctx=canvas.getContext('2d');if(!ctx)return run();
 const img=ctx.getImageData(0,0,w,h),copy=new ImageData(new Uint8ClampedArray(img.data),w,h);
 farbleData(copy.data, 997*4);ctx.putImageData(copy,0,0);
 try{return run()}finally{ctx.putImageData(img,0,0)}
}catch(e){return run()}};
patch(HTMLCanvasElement.prototype,'toDataURL',function(orig,args){const c=this;return withFarble(c,()=>orig.apply(c,args))});
patch(HTMLCanvasElement.prototype,'toBlob',function(orig,args){const c=this;return withFarble(c,()=>orig.apply(c,args))});
try{patch(CanvasRenderingContext2D.prototype,'getImageData',function(orig,args){
 const img=orig.apply(this,args);try{farbleData(img.data,997*4)}catch(e){}return img})}catch(e){}
try{if(self.OffscreenCanvas)patch(OffscreenCanvas.prototype,'convertToBlob',function(orig,args){
 const c=this;return withFarble(c,()=>orig.apply(c,args))})}catch(e){}
// --- WebGL: chuẩn hoá vendor/renderer, nhiễu readPixels ---
const glParam=function(orig,args){const p=args[0];
 if(p===37445)return 'Google Inc. (Intel)';
 if(p===37446)return 'ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)';
 if(p===7936)return 'WebKit';if(p===7937)return 'WebKit WebGL';
 return orig.apply(this,args)};
try{patch(WebGLRenderingContext.prototype,'getParameter',glParam)}catch(e){}
try{if(self.WebGL2RenderingContext)patch(WebGL2RenderingContext.prototype,'getParameter',glParam)}catch(e){}
const glRead=function(orig,args){const r=orig.apply(this,args);
 try{const px=args[6];if(px&&px.length)for(let i=0;i<px.length;i+=997){const v=px[i]+sign(i);px[i]=v<0?0:v>255?255:v}}catch(e){}return r};
try{patch(WebGLRenderingContext.prototype,'readPixels',glRead)}catch(e){}
try{if(self.WebGL2RenderingContext)patch(WebGL2RenderingContext.prototype,'readPixels',glRead)}catch(e){}
// --- Audio: nhiễu cực nhỏ xác định, mỗi buffer chỉ farble một lần mỗi kênh ---
try{patch(AnalyserNode.prototype,'getFloatFrequencyData',function(orig,args){
 const r=orig.apply(this,args);try{const a=args[0];for(let i=0;i<a.length;i+=7)a[i]+=sign(i)*0.0001}catch(e){}return r})}catch(e){}
try{patch(AnalyserNode.prototype,'getByteFrequencyData',function(orig,args){
 const r=orig.apply(this,args);try{const a=args[0];for(let i=0;i<a.length;i+=7){const v=a[i]+sign(i);a[i]=v<0?0:v>255?255:v}}catch(e){}return r})}catch(e){}
try{const done=new WeakMap();
 patch(AudioBuffer.prototype,'getChannelData',function(orig,args){
  const ch=orig.apply(this,args);
  try{let s=done.get(this);if(!s){s=new Set();done.set(this,s)}
   if(!s.has(args[0])){s.add(args[0]);for(let i=0;i<ch.length;i+=997)ch[i]+=sign(i)*1e-7}}catch(e){}
  return ch})}catch(e){}
// --- Navigator / màn hình / mạng: giá trị phổ biến, giống nhau cho mọi máy Aura ---
try{const NP=Navigator.prototype;
 def(NP,'hardwareConcurrency',function(){return 8});
 if('deviceMemory' in NP)def(NP,'deviceMemory',function(){return 8});
 def(NP,'maxTouchPoints',function(){return 0});
 def(NP,'vendor',function(){return 'Google Inc.'});
 try{Object.defineProperty(NP,'getBattery',{value:undefined,enumerable:true,configurable:true})}catch(e){}
}catch(e){}
try{const SP=Screen.prototype;
 def(SP,'availWidth',function(){return this.width});
 def(SP,'availHeight',function(){return this.height});
 def(SP,'colorDepth',function(){return 24});
 def(SP,'pixelDepth',function(){return 24});
}catch(e){}
try{if(self.NetworkInformation){const IP=NetworkInformation.prototype;
 def(IP,'effectiveType',function(){return '4g'});
 def(IP,'rtt',function(){return 50});
 def(IP,'downlink',function(){return 10});
 def(IP,'saveData',function(){return false});
}}catch(e){}
}catch(e){}})()"#;

/// Di Chrome Web Store, Google menyodorkan spanduk "Switch to Chrome", popup promo, dan tombol
/// "Add to Chrome" ke peramban non-Chrome. Aura punya tombol "Pasang di Aura" sendiri di kotak
/// alamat, jadi semua rayuan itu disembunyikan agar halaman toko bersih dan identitas tetap Aura.
const STOREFIX: &str = r#"(()=>{try{
if(!/(^|\.)chromewebstore\.google\.com$/.test(location.hostname))return;
// Tombol "Tambahkan ke Chrome", dalam bahasa apa pun, membuka pemasangan Aura. Tanpa ini mesin web
// menampilkan dialognya sendiri yang bertuliskan Microsoft Edge.
addEventListener('click',e=>{
  const b=e.target.closest&&e.target.closest('button,[role=button]');
  if(!b||!/chrome/i.test(b.innerText||'')||!/\/detail\//.test(location.pathname)||!window.chrome||!chrome.webview)return;
  e.preventDefault();e.stopImmediatePropagation();chrome.webview.postMessage({__aura_add:true});
},true);
const BAD=['switch to chrome','get chrome','choose chrome','download chrome','install chrome','available on chrome','to add this extension','chuyển sang chrome','tải chrome','cài đặt chrome','beralih ke chrome','unduh chrome','cambiar a chrome','descargar chrome','切换到 chrome','下载 chrome'];
const bad=s=>{s=(s||'').toLowerCase();return BAD.some(b=>s.includes(b))};
const scrub=()=>{
  for(const d of document.querySelectorAll('[role=dialog],[role=alertdialog]')){ if(bad(d.innerText)) d.remove(); }
  for(const el of document.querySelectorAll('a,button,[role=button]')){
    const t=(el.innerText||el.getAttribute('aria-label')||'').trim();
    if(t && t.length<40 && bad(t)) el.style.display='none';
  }
  for(const el of document.querySelectorAll('div[role=alert],section,div')){
    const t=(el.innerText||'').trim();
    if(t && t.length<90 && /^(switch to chrome|chuyển sang chrome|beralih ke chrome|cambiar a chrome|切换到\s*chrome)/i.test(t)) el.style.display='none';
  }
};
const go=()=>{try{scrub()}catch(e){}};
go(); document.addEventListener('DOMContentLoaded',go);
let q=false; const run=()=>{q=false;go()};
new MutationObserver(()=>{if(!q){q=true;requestAnimationFrame(run)}}).observe(document.documentElement,{childList:true,subtree:true});
}catch(e){}})()"#;

/// Nomor versi Windows seperti yang dilaporkan browser Chromium.
fn platform_version() -> &'static str {
    let mut v = windows::Win32::System::SystemInformation::OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<windows::Win32::System::SystemInformation::OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let _ = unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut v) };
    match v.dwBuildNumber {
        26100.. => "19.0.0",
        22621.. => "15.0.0",
        22000.. => "14.0.0",
        // Windows Server 2022 (20348): máy web tự báo 12.0.0 ở worker, khớp theo nó
        // để trang chính và worker không lệch nhau.
        20348.. => "12.0.0",
        _ => "10.0.0",
    }
}

pub const DL_HELD: &str = "Ditahan pemeriksaan keamanan";

pub enum DlEnd {
    Done,
    Paused,
    Stopped(&'static str),
}

pub struct DlRead {
    pub path: std::path::PathBuf,
    pub got: i64,
    pub total: i64,
    pub end: Option<DlEnd>,
}

/// Keadaan unduhan saat ini, langsung dari mesin.
pub fn dl_read(op: &ICoreWebView2DownloadOperation) -> DlRead {
    let (mut got, mut total) = (0, 0);
    let (mut st, mut why) = (COREWEBVIEW2_DOWNLOAD_STATE::default(), COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default());
    unsafe {
        let _ = op.BytesReceived(&mut got);
        let _ = op.TotalBytesToReceive(&mut total);
        // Tab asalnya sudah tidak ada: jangan dibaca sebagai "masih berjalan".
        if op.State(&mut st).is_err() {
            st = COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED;
            why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN;
        } else {
            let _ = op.InterruptReason(&mut why);
        }
    }
    let end = match st {
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => None,
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => Some(DlEnd::Done),
        _ => Some(match why {
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => DlEnd::Paused,
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN => DlEnd::Stopped("Dibatalkan"),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => DlEnd::Stopped(DL_HELD),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => DlEnd::Stopped("Ruang disk tidak cukup"),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH => DlEnd::Stopped("Koneksi terputus"),
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE => DlEnd::Stopped("Server menolak unduhan ini"),
            _ => DlEnd::Stopped("Berkas gagal ditulis"),
        }),
    };
    DlRead { path: read(|p| unsafe { op.ResultFilePath(p) }).into(), got, total, end }
}

pub fn dl_url(op: &ICoreWebView2DownloadOperation) -> String {
    read(|p| unsafe { op.Uri(p) })
}

pub fn dl_can_resume(op: &ICoreWebView2DownloadOperation) -> bool {
    flag(|p| unsafe { op.CanResume(p) })
}

/// Versi WebView2 yang terpasang.
pub fn version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| read(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) }))
}

/// Apakah mesin web untuk folder data ini sedang menyala, di jendela mana pun.
/// Berkas kuncinya dibuka eksklusif dan hilang sendiri saat mesinnya berhenti.
pub fn running(dir: &Path) -> bool {
    let lock = dir.join("mesin").join("EBWebView").join("lockfile");
    lock.exists() && std::fs::OpenOptions::new().write(true).open(lock).is_err()
}

/// Tunggu sebuah proses selesai, paling lama `ms` milidetik.
pub fn wait_exit(pid: u32, ms: u32) {
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    if pid == 0 {
        return;
    }
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, ms);
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
    }
}

fn private_bytes(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        m.cb = n;
        let ok = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, n);
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(m.PrivateWorkingSetSize as u64)
    }
}

/// Nama proses dan memori privatnya (angka yang sama dengan kolom Memory di Task Manager).
pub fn memory_report(env: Option<&Env>) -> Vec<(String, u64)> {
    let mut out = vec![("Aplikasi Aura (Rust)".to_string(), private_bytes(std::process::id()).unwrap_or(0))];
    let Some(list) = env
        .and_then(|e| e.cast::<ICoreWebView2Environment8>().ok())
        .and_then(|e| unsafe { e.GetProcessInfos().ok() })
    else {
        return out;
    };
    let mut n = 0;
    let _ = unsafe { list.Count(&mut n) };
    for i in 0..n {
        let Ok(p) = (unsafe { list.GetValueAtIndex(i) }) else { continue };
        let (mut pid, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
        let _ = unsafe { p.ProcessId(&mut pid) };
        let _ = unsafe { p.Kind(&mut kind) };
        let name = match kind {
            COREWEBVIEW2_PROCESS_KIND_BROWSER => "Mesin web: induk",
            COREWEBVIEW2_PROCESS_KIND_RENDERER => "Mesin web: halaman",
            COREWEBVIEW2_PROCESS_KIND_GPU => "Mesin web: grafis (GPU)",
            COREWEBVIEW2_PROCESS_KIND_UTILITY => "Mesin web: jaringan/audio/penyimpanan",
            _ => "Mesin web: lainnya",
        };
        if let Some(b) = private_bytes(pid as u32) {
            out.push((name.to_string(), b));
        }
    }
    out[1..].sort_by_key(|x| std::cmp::Reverse(x.1));
    out
}

