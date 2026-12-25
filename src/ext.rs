//! Ekstensi di aplikasi: daftar, tombol di toolbar, jendela kecil, dan halaman Ekstensi.
use super::ui::*;
use super::*;
use crate::crx::{self, Info};
use crate::engine::{PANEL_ID, POP_ID};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};

fn yes() -> bool {
    true
}

/// "Alt+Shift+C" / "Ctrl+Shift+Y" / "F9" -> (vk, ctrl, shift, alt).
fn parse_key(s: &str) -> Option<(u16, bool, bool, bool)> {
    let (mut ctrl, mut shift, mut alt, mut vk) = (false, false, false, None);
    for part in s.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "command" | "macctrl" => ctrl = true,
            "shift" => shift = true,
            "alt" | "option" => alt = true,
            "comma" => vk = Some(0xBC),
            "period" => vk = Some(0xBE),
            "space" => vk = Some(0x20),
            "up" => vk = Some(0x26),
            "down" => vk = Some(0x28),
            "left" => vk = Some(0x25),
            "right" => vk = Some(0x27),
            p if p.len() == 1 => {
                let c = p.as_bytes()[0].to_ascii_uppercase();
                vk = (c.is_ascii_alphanumeric()).then_some(c as u16);
            }
            p if p.starts_with('f') && p[1..].parse::<u16>().is_ok_and(|n| (1..=12).contains(&n)) => {
                vk = Some(0x70 + p[1..].parse::<u16>().unwrap() - 1);
            }
            _ => return None,
        }
    }
    // Chrome mewajibkan Ctrl/Alt untuk pintasan ekstensi (kecuali tombol fungsi).
    vk.filter(|v| ctrl || alt || (0x70..=0x7B).contains(v)).map(|v| (v, ctrl, shift, alt))
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Saved {
    id: String,
    on: bool,
    /// Sudah dihapus pengguna, tetapi mesin web belum sempat melepasnya.
    #[serde(default)]
    gone: bool,
    /// Ikonnya tampil di toolbar atas. Ekstensi lama (tanpa field ini) ikut tampil.
    #[serde(default = "yes")]
    pin: bool,
    /// Quyền truy cập trang: 0 mọi trang, 1 khi bấm, 2 trang cụ thể (crx::SITE_*).
    #[serde(default)]
    site_access: u8,
    /// Match pattern các trang được phép khi site_access = 2.
    #[serde(default)]
    sites: Vec<String>,
    /// Cho chạy trong cửa sổ riêng tư.
    #[serde(default)]
    allow_private: bool,
    /// Cho truy cập URL tệp file://.
    #[serde(default)]
    allow_file: bool,
    /// Nạp từ thư mục cục bộ (chưa đóng gói), không phải từ cửa hàng.
    #[serde(default)]
    unpacked: bool,
    /// Thư mục nguồn của tiện ích chưa đóng gói, để nạp lại đúng chỗ.
    #[serde(default)]
    source: String,
}

impl Saved {
    fn fresh(id: String) -> Self {
        Saved {
            id,
            on: true,
            gone: false,
            pin: true,
            site_access: crx::SITE_ALL,
            sites: Vec::new(),
            allow_private: false,
            allow_file: false,
            unpacked: false,
            source: String::new(),
        }
    }
}

pub struct Ext {
    pub(super) id: String,
    pub(super) on: bool,
    pub(super) gone: bool,
    pub(super) pin: bool,
    pub(super) site_access: u8,
    pub(super) sites: Vec<String>,
    pub(super) allow_private: bool,
    pub(super) allow_file: bool,
    pub(super) unpacked: bool,
    pub(super) source: String,
    pub(super) info: Info,
    icon: Option<Image>,
    /// Vị trí công tắc bật/tắt 0..1, trượt mượt theo khung hình (ui::step).
    pub(super) tog: f32,
}

impl Ext {
    fn saved(&self) -> Saved {
        Saved {
            id: self.id.clone(),
            on: self.on,
            gone: self.gone,
            pin: self.pin,
            site_access: self.site_access,
            sites: self.sites.clone(),
            allow_private: self.allow_private,
            allow_file: self.allow_file,
            unpacked: self.unpacked,
            source: self.source.clone(),
        }
    }
}

/// Thẻ tiện ích có khớp bộ lọc (0 tất cả, 1 đang bật, 2 đang tắt) và từ khóa
/// tìm kiếm không dấu hay không. Hàm thuần, có kiểm thử.
pub(super) fn ext_matches(name: &str, about: &str, id: &str, on: bool, filter: u8, query: &str) -> bool {
    if (filter == 1 && !on) || (filter == 2 && on) {
        return false;
    }
    let q = crate::store::fold(query.trim());
    if q.is_empty() {
        return true;
    }
    let hay = format!("{} {} {}", crate::store::fold(name), crate::store::fold(about), id);
    q.split_whitespace().all(|t| hay.contains(t))
}

/// Dung lượng đọc được: B, KB, MB.
fn fmt_size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// Jendela kecil milik tombol ekstensi.
pub struct ExtPop {
    hwnd: HWND,
    url: String,
    view: Option<View>,
    right: i32,
    top: i32,
}

impl Drop for ExtPop {
    fn drop(&mut self) {
        self.view = None;
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Panel samping ekstensi (chrome.sidePanel): jendela anak di tepi kanan area
/// isi, hanya mengambil ruang saat terbuka dan bisa ditutup kapan pun.
pub struct ExtPanel {
    hwnd: HWND,
    pub(super) id: String,
    url: String,
    view: Option<View>,
}

impl Drop for ExtPanel {
    fn drop(&mut self) {
        self.view = None;
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Tinggi kepala panel (nama ekstensi + tombol tutup), dalam piksel logis.
pub(super) const PANEL_HEAD: i32 = 40;

pub(super) const SWITCH: u8 = 1;
pub(super) const REMOVE: u8 = 2;
pub(super) const INSTALL: u8 = 3;
pub(super) const SHOP: u8 = 4;
pub(super) const PUZZLE: u8 = 5;
pub(super) const OPTIONS: u8 = 6;
/// Klik ikon ekstensi di toolbar: buka jendela kecilnya.
pub(super) const OPEN: u8 = 7;
/// Sematkan / lepas ikon ekstensi dari toolbar.
pub(super) const PIN: u8 = 8;
/// Pasang dari berkas `.crx` di komputer.
pub(super) const LOAD: u8 = 9;
/// Mở chi tiết tiện ích (i = chỉ số), và quay lại lưới thẻ.
pub(super) const DETAILS: u8 = 10;
pub(super) const BACK: u8 = 11;
/// Lọc lưới thẻ; i = 0 tất cả, 1 đang bật, 2 đang tắt.
pub(super) const FILTER: u8 = 12;
/// Tìm tiện ích: đưa con trỏ vào thanh địa chỉ với tiền tố ext:
pub(super) const SEARCH: u8 = 13;
/// Bật/tắt chế độ nhà phát triển.
pub(super) const DEV: u8 = 14;
/// Nạp thư mục chưa đóng gói, đóng gói thư mục, cập nhật ngay.
pub(super) const LOAD_UNPACKED: u8 = 15;
pub(super) const PACK_PICK: u8 = 16;
pub(super) const UPDATE_NOW: u8 = 17;
/// Nạp lại tiện ích i, đóng gói tiện ích i.
pub(super) const RELOAD: u8 = 18;
pub(super) const PACK: u8 = 19;
/// Quyền truy cập trang của tiện ích i: khi bấm / trang cụ thể / mọi trang, sửa danh sách.
pub(super) const SITE_CLICK: u8 = 20;
pub(super) const SITE_SPECIFIC: u8 = 21;
pub(super) const SITE_ALL: u8 = 22;
pub(super) const SITE_EDIT: u8 = 23;
/// Cho chạy ở cửa sổ riêng tư, cho truy cập URL tệp.
pub(super) const ALLOW_PRIVATE: u8 = 24;
pub(super) const ALLOW_FILE: u8 = 25;
/// Mở trang cửa hàng, trang chủ, trang tiện ích để kiểm tra, trang phím tắt.
pub(super) const STORE_PAGE: u8 = 26;
pub(super) const HOMEPAGE: u8 = 27;
pub(super) const INSPECT: u8 = 28;
pub(super) const SHORTCUTS: u8 = 29;
/// Xóa từ khóa tìm kiếm.
pub(super) const CLEAR_SEARCH: u8 = 30;
/// Mở mã nguồn service worker / halaman latar trong tab.
pub(super) const INSPECT_SW: u8 = 31;

impl App {
    pub(super) fn load_exts(&mut self) {
        let list: Vec<Saved> = load(&self.dir, "ekstensi.json").unwrap_or_default();
        for s in list {
            // Cửa sổ riêng tư chỉ nạp tiện ích người dùng cho phép chạy ở đó.
            if self.private && (!s.allow_private || s.gone) {
                continue;
            }
            // Pembaruan yang sudah diunduh dipasang di sini, selagi mesin web belum menyala.
            if !s.gone {
                if !self.private {
                    let _ = crx::swap(&self.dir, &s.id);
                }
                // Lựa chọn truy cập trang/URL tệp áp vào manifest qua adapt.
                let _ = crx::write_site(&crx::folder(&self.dir, &s.id), s.site_access, &s.sites, s.allow_file);
                let _ = crx::adapt(&crx::folder(&self.dir, &s.id), true);
            }
            let info = crx::read(&crx::folder(&self.dir, &s.id));
            let gone = s.gone || info.is_err();
            self.push_ext(s, gone, info.unwrap_or_default());
        }
        self.register_keys();
        self.load_menus();
    }

    fn push_ext(&mut self, s: Saved, gone: bool, info: Info) {
        let icon = info.icon.as_deref().and_then(Image::from_file);
        // Giữ nguyên vị trí trong danh sách khi nạp lại/áp cài đặt.
        let at = self.exts.iter().position(|e| e.id == s.id);
        if let Some(at) = at {
            self.exts.remove(at);
        }
        let ext = Ext {
            tog: s.on as u8 as f32,
            id: s.id,
            on: s.on,
            gone,
            pin: s.pin,
            site_access: s.site_access,
            sites: s.sites,
            allow_private: s.allow_private,
            allow_file: s.allow_file,
            unpacked: s.unpacked,
            source: s.source,
            info,
            icon,
        };
        match at {
            Some(at) => self.exts.insert(at.min(self.exts.len()), ext),
            None => self.exts.push(ext),
        }
    }

    fn save_exts(&mut self) {
        // Cửa sổ riêng tư chỉ giữ tập con được phép: ghi đè sẽ làm mất phần còn lại.
        if !self.private {
            let v: Vec<Saved> = self.exts.iter().map(|e| e.saved()).collect();
            Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "ekstensi.json", &v);
        }
        self.register_keys();
    }

    /// Daftarkan pintasan `commands` semua ekstensi aktif (WebView2 tidak
    /// mendaftarkannya: commands.getAll() mengembalikan shortcut kosong).
    pub(super) fn register_keys(&self) {
        let mut keys = Vec::new();
        for (_, e) in self.live_exts().filter(|(_, e)| e.on) {
            for (name, key, _) in &e.info.commands {
                if let Some((vk, ctrl, shift, alt)) = parse_key(key) {
                    keys.push((vk, ctrl, shift, alt, e.id.clone(), name.clone()));
                }
            }
        }
        if let Ok(mut slot) = EXT_KEYS.lock() {
            *slot = keys;
        }
    }

    /// Pintasan perintah ekstensi ditekan.
    pub(super) fn ext_command(&mut self, i: usize) {
        let Some((id, name)) = EXT_KEYS.lock().ok().and_then(|k| k.get(i).map(|k| (k.4.clone(), k.5.clone()))) else { return };
        if name == "_execute_action" || name == "_execute_browser_action" || name == "_execute_page_action" {
            return self.open_ext(&id);
        }
        // Teruskan ke pendengar chrome.commands.onCommand lewat halaman klik;
        // shim di sana yang men-dispatch dengan tab aktif sebagai argumen.
        self.dispatch_ext(&id, &format!("aura-klik.html#cmd={}", name.replace('%', "%25").replace('#', "%23")));
    }

    /// Yang terpasang, dengan nomor urutnya di daftar.
    fn live_exts(&self) -> impl Iterator<Item = (usize, &Ext)> {
        self.exts.iter().enumerate().filter(|(_, e)| !e.gone)
    }

    /// Samakan ekstensi di mesin web dengan daftar kita. Butuh satu tab situs yang menyala.
    pub(super) fn sync_exts(&mut self) {
        // Cửa sổ riêng tư cũng đồng bộ, nhưng danh sách của nó chỉ gồm
        // tiện ích được phép chạy riêng tư (xem load_exts).
        if self.exts.is_empty() {
            return;
        }
        let Some(v) = self.tabs.iter().filter(|t| t.burn.is_none()).find_map(|t| t.view.as_ref()) else { return };
        self.arm_scripts();
        v.sync_exts(self.exts.iter().map(|e| (e.id.clone(), crx::folder(&self.dir, &e.id), e.on, e.gone)).collect());
        // Đánh thức tiện ích có menu đã lưu để shim tạo lại menu gốc
        // (máy web không giữ contextMenus qua lần mở lại).
        let wake: Vec<String> = EXT_MENUS.lock().map(|g| g.iter().map(|(id, _, _)| id.clone()).collect()).unwrap_or_default();
        for id in wake {
            self.dispatch_bridge(&id, serde_json::json!({ "t": "wake" }));
        }
    }

    /// Siapkan tab-tab yang menyala supaya pengelola skrip pengguna bisa menjalankan skripnya.
    pub(super) fn arm_scripts(&self) {
        let names: Vec<String> = self.live_exts().filter(|(_, e)| e.on).flat_map(|(_, e)| e.info.worlds.clone()).collect();
        if names.is_empty() {
            return;
        }
        for v in self.tabs.iter().filter(|t| t.burn.is_none()).filter_map(|t| t.view.as_ref()) {
            v.arm_scripts(&names);
        }
    }

    pub(super) fn ext_job(&mut self, f: impl FnOnce() -> Option<crx::Msg> + Send + 'static) {
        let (tx, hwnd) = (self.ext_tx.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            if let Some(m) = f() {
                let _ = tx.send(m);
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_EXT, WPARAM(0), LPARAM(0)) };
            }
        });
    }

    /// Cari versi baru ekstensi sekali sehari.
    pub(super) fn refresh_exts(&mut self) {
        let due = self.ext_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(24 * 3600));
        if self.private || !self.set.updates || !due {
            return;
        }
        self.refresh_now(false);
    }

    /// Kiểm tra cập nhật ngay (nút nhà phát triển): bỏ qua lịch hằng ngày.
    /// Bản mới tải về áp dụng ở lần mở Aura kế tiếp, như cơ chế cập nhật sẵn có.
    pub(super) fn refresh_now(&mut self, tell: bool) {
        if self.private {
            return;
        }
        self.ext_asked = Some(Instant::now());
        // Tiện ích chưa đóng gói không có trên cửa hàng: không hỏi cập nhật.
        let (dir, list) = (
            self.dir.clone(),
            self.live_exts().filter(|(_, e)| !e.unpacked).map(|(_, e)| (e.id.clone(), e.info.clone())).collect::<Vec<_>>(),
        );
        if list.is_empty() {
            if tell {
                self.modals.push(Modal::Msg(tr("Tidak ada ekstensi dari toko untuk diperbarui.").into()));
            }
            return;
        }
        if tell {
            self.modals.push(Modal::Msg(
                tr("Memeriksa pembaruan ekstensi. Pembaruan yang ditemukan berlaku saat Aura dibuka berikutnya.").into(),
            ));
        }
        self.ext_job(move || {
            list.iter().for_each(|(id, i)| crx::refresh(&dir, id, i));
            None
        });
    }

    pub(super) fn ext_msg(&mut self) {
        while let Ok(m) = self.ext_rx.try_recv() {
            if let crx::Msg::EngineOff = m {
                self.engine_off();
                continue;
            }
            if let crx::Msg::Icon(host) = m {
                self.icons.remove(&host);
                self.read_icons();
                let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
                continue;
            }
            if let crx::Msg::Imported(marks, visits) = m {
                self.imported(marks, visits);
                continue;
            }
            // Selama jendela diperkecil, dialognya akan muncul di luar layar: tunggu sampai dibuka lagi.
            if self.minimized {
                let _ = self.ext_tx.send(m);
                return;
            }
            self.ext_busy = None;
            match m {
                crx::Msg::EngineOff | crx::Msg::Icon(_) | crx::Msg::Imported(..) => {}
                crx::Msg::Note(t) => self.modals.push(Modal::Msg(t)),
                // Sudah terpasang: jangan timpa folder yang sedang dipakai mesin web.
                crx::Msg::Ready(id, _) if self.live_exts().any(|(_, e)| e.id == id) => {
                    crx::discard(&self.dir, &id);
                    self.open_page(Page::Extensions);
                }
                crx::Msg::Ready(id, info) => self.modals.push(Modal::AskExt(id, info)),
                crx::Msg::Failed(e) => self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Ekstensi tidak bisa dipasang.")))),
            }
        }
    }

    pub(super) fn ext_event(&mut self, ev: ExtEv) {
        match ev {
            ExtEv::Install(id) => {
                let (dir, key) = (self.dir.clone(), id.clone());
                if let Err(e) = crx::swap(&dir, &key) {
                    self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Ekstensi tidak bisa dipasang."))));
                    return;
                }
                // Cài lại tiện ích cũ thì giữ lựa chọn truy cập trang/riêng tư của nó.
                let mut saved = self.exts.iter().find(|e| e.id == id).map(|e| e.saved()).unwrap_or_else(|| Saved::fresh(id.clone()));
                saved.on = true;
                saved.gone = false;
                saved.unpacked = false;
                saved.source = String::new();
                let _ = crx::write_site(&crx::folder(&dir, &key), saved.site_access, &saved.sites, saved.allow_file);
                let _ = crx::adapt(&crx::folder(&dir, &key), true);
                match crx::read(&crx::folder(&dir, &key)) {
                    Ok(info) => self.push_ext(saved, false, info),
                    Err(e) => return self.modals.push(Modal::Msg(e)),
                }
                self.save_exts();
                self.sync_exts();
            }
            ExtEv::Added(id, r) => {
                let name = self.exts.iter().find(|e| e.id == id).map(|e| e.info.name.clone()).unwrap_or_default();
                match r {
                    Ok(true) if self.needs_restart(&id) => self.modals.push(Modal::AskExtRestart(name)),
                    Ok(true) => self.modals.push(Modal::Msg(trf("{} sudah terpasang. Muat ulang halaman yang sudah terbuka supaya ikut berjalan di sana.", &[&name]))),
                    Ok(false) => {}
                    Err(e) => {
                        self.exts.retain(|e| e.id != id);
                        self.save_exts();
                        let _ = std::fs::remove_dir_all(crx::folder(&self.dir, &id));
                        self.modals.push(Modal::Msg(format!("{} {name}\n\n{e}", tr("Ekstensi tidak bisa dipasang."))));
                    }
                }
            }
            ExtEv::Gone(id) => {
                self.exts.retain(|e| e.id != id);
                self.save_exts();
                let _ = std::fs::remove_dir_all(crx::folder(&self.dir, &id));
                crx::discard(&self.dir, &id);
            }
            ExtEv::Remove(id) => {
                if let Some(e) = self.exts.iter_mut().find(|e| e.id == id) {
                    e.gone = true;
                    e.icon = None;
                }
                self.save_exts();
                self.sync_exts();
            }
            ExtEv::Open(id) => self.open_ext(&id),
            ExtEv::MenuClick(id, item, info) => {
                let info: serde_json::Value = serde_json::from_str(&info).unwrap_or_default();
                self.dispatch_bridge(&id, serde_json::json!({ "t": "menu-click", "info": info, "item": item }));
            }
            ExtEv::Pin(id) => {
                if let Some(e) = self.exts.iter_mut().find(|e| e.id == id) {
                    e.pin = !e.pin;
                }
                self.save_exts();
            }
            ExtEv::Switch(id) => {
                if let Some(i) = self.exts.iter().position(|e| e.id == id && !e.gone) {
                    self.switch_ext(i);
                }
            }
            ExtEv::Restart => self.restart_engine(),
            ExtEv::Confirm(id) => self.modals.push(Modal::AskExtGone(id)),
            ExtEv::Blur(h) => {
                if self.ext_pop.as_ref().is_some_and(|p| p.hwnd.0 as isize == h) {
                    self.ext_pop = None;
                }
            }
            ExtEv::Size(w, h) => self.size_ext(w, h),
            ExtEv::Signal(id, kind, path) => {
                // Tab sinyal yang sempat tercipta ditutup lagi.
                let signal_url = format!("chrome-extension://{id}/aura-{kind}.html");
                if let Some(i) = self.tabs.iter().position(|t| t.url.starts_with(&signal_url)) {
                    self.close(i, false);
                }
                match kind {
                    "bridge" => self.bridge(&id, &path),
                    "panel" => self.open_panel(&id, &path),
                    "panel-close" => {
                        if self.ext_panel.as_ref().is_some_and(|p| p.id == id) {
                            self.close_panel();
                        }
                    }
                    _ => self.open_popup_page(&id, &path),
                }
            }
        }
    }

    pub(super) fn ext_act(&mut self, i: usize, what: u8) {
        match what {
            INSTALL => {
                if let Some(id) = crx::store_id(&self.cur().url).map(String::from) {
                    self.fetch_ext(id);
                }
            }
            SHOP => self.open_new(crx::STORE),
            PUZZLE => self.modals.push(Modal::ExtMenu),
            LOAD if !self.private => self.modals.push(Modal::LoadCrx),
            LOAD => {}
            OPEN => {
                if let Some(id) = self.exts.get(i).filter(|e| !e.gone).map(|e| e.id.clone()) {
                    self.open_ext(&id);
                }
            }
            BACK => {
                self.ext_born = Instant::now();
                self.ext_detail = None;
                self.ext_shortcuts = false;
                self.scroll = 0;
            }
            FILTER => {
                self.ext_born = Instant::now();
                self.ext_filter = (i as u8).min(2);
                self.scroll = 0;
            }
            SEARCH => {
                // Ô tìm kiếm thật là thanh địa chỉ với tiền tố ext: gõ là lọc trực tiếp.
                self.typed = true;
                let text = format!("ext: {}", self.ext_query);
                self.set_edit(&text);
                self.prev_typed = text.clone();
                unsafe {
                    let _ = SetFocus(Some(self.edit));
                    // Con trỏ ở cuối, không bôi chọn hết như focus_url.
                    SendMessageW(self.edit, 0x00B1, Some(WPARAM(text.len())), Some(LPARAM(text.len() as isize)));
                }
            }
            CLEAR_SEARCH => {
                self.ext_query.clear();
                self.scroll = 0;
            }
            DEV if !self.private => {
                self.set.ext_dev = !self.set.ext_dev;
                self.save_settings();
            }
            LOAD_UNPACKED if !self.private => self.modals.push(Modal::LoadUnpacked),
            PACK_PICK if !self.private => self.modals.push(Modal::PackFolder),
            UPDATE_NOW => self.refresh_now(true),
            SHORTCUTS => {
                self.ext_born = Instant::now();
                self.ext_shortcuts = true;
                self.scroll = 0;
            }
            _ => {
                let Some(e) = self.exts.get(i).filter(|e| !e.gone) else { return };
                let id = e.id.clone();
                match what {
                    DETAILS => {
                        self.ext_born = Instant::now();
                        self.ext_detail = Some(id);
                        self.ext_shortcuts = false;
                        self.scroll = 0;
                    }
                    SWITCH => self.switch_ext(i),
                    PIN => {
                        self.exts[i].pin = !self.exts[i].pin;
                        self.save_exts();
                    }
                    REMOVE if !self.private => self.modals.push(Modal::AskExtGone(id)),
                    OPTIONS => {
                        let u = format!("chrome-extension://{id}/{}", self.exts[i].info.options);
                        self.open_new(&u);
                    }
                    STORE_PAGE => {
                        if !self.exts[i].unpacked {
                            self.open_new(&format!("https://chromewebstore.google.com/detail/{id}"));
                        }
                    }
                    HOMEPAGE => {
                        let u = self.exts[i].info.homepage.clone();
                        if !u.is_empty() {
                            self.open_new(&u);
                        }
                    }
                    INSPECT => {
                        // Mở trang của tiện ích trong tab; F12 ở tab đó mở DevTools.
                        // Service worker không kiểm tra trực tiếp được trong WebView2:
                        // mở mã nguồn của nó thay thế, trang chi tiết nói rõ điều này.
                        let e = &self.exts[i];
                        let page = if !e.info.options.is_empty() {
                            e.info.options.clone()
                        } else if !e.info.popup.is_empty() {
                            e.info.popup.clone()
                        } else if !e.info.bg.is_empty() {
                            e.info.bg.clone()
                        } else {
                            "aura-klik.html".to_string()
                        };
                        self.open_new(&format!("chrome-extension://{id}/{page}"));
                    }
                    INSPECT_SW => {
                        let bg = self.exts[i].info.bg.clone();
                        if !bg.is_empty() {
                            self.open_new(&format!("chrome-extension://{id}/{bg}"));
                        }
                    }
                    RELOAD if !self.private => self.reload_ext(i),
                    PACK if !self.private => self.pack_ext(i),
                    SITE_CLICK if !self.private => self.set_site_access(i, crx::SITE_CLICK),
                    SITE_SPECIFIC if !self.private => self.set_site_access(i, crx::SITE_SPECIFIC),
                    SITE_ALL if !self.private => self.set_site_access(i, crx::SITE_ALL),
                    SITE_EDIT if !self.private => {
                        let cur = self.exts[i].sites.join(", ");
                        self.open_ext_sites(&id, &cur);
                    }
                    ALLOW_PRIVATE if !self.private => {
                        self.exts[i].allow_private = !self.exts[i].allow_private;
                        self.save_exts();
                    }
                    ALLOW_FILE if !self.private => {
                        self.exts[i].allow_file = !self.exts[i].allow_file;
                        self.save_exts();
                        self.apply_site_now(i, true);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Áp lựa chọn truy cập trang/URL tệp của tiện ích i vào manifest rồi
    /// mời khởi động lại máy web, vì máy đang chạy vẫn giữ quyền cũ.
    fn apply_site_now(&mut self, i: usize, tell: bool) {
        let e = &self.exts[i];
        let (id, name, mode, sites, allow_file) =
            (e.id.clone(), e.info.name.clone(), e.site_access, e.sites.clone(), e.allow_file);
        let folder = crx::folder(&self.dir, &id);
        let _ = crx::write_site(&folder, mode, &sites, allow_file);
        let _ = crx::adapt(&folder, true);
        if let Ok(info) = crx::read(&folder) {
            let saved = self.exts[i].saved();
            self.push_ext(saved, false, info);
        }
        if tell {
            self.modals.push(Modal::AskExtReload(trf(
                "Setelan akses situs {} berlaku setelah mesin web dinyalakan ulang. Semua tab akan dimuat ulang. Lanjutkan sekarang?",
                &[&name],
            )));
        }
    }

    fn set_site_access(&mut self, i: usize, mode: u8) {
        if self.exts[i].site_access == mode {
            return;
        }
        self.exts[i].site_access = mode;
        // Chọn "trang cụ thể" lần đầu: lấy sẵn host_permissions hiện tại làm danh sách.
        if mode == crx::SITE_SPECIFIC && self.exts[i].sites.is_empty() {
            let hosts: Vec<String> =
                self.exts[i].info.hosts.iter().filter(|h| *h != "<all_urls>" && !h.starts_with("file:")).cloned().collect();
            self.exts[i].sites = hosts;
        }
        self.save_exts();
        // Riêng "trang cụ thể" sắp mở dialog sửa danh sách: modal khởi động
        // lại sẽ đè mất dialog, nên để dành tới khi lưu danh sách xong.
        self.apply_site_now(i, mode != crx::SITE_SPECIFIC);
        if mode == crx::SITE_SPECIFIC {
            let (id, cur) = (self.exts[i].id.clone(), self.exts[i].sites.join(", "));
            self.open_ext_sites(&id, &cur);
        }
    }

    /// Lưu danh sách trang từ dialog sửa: chuẩn hoá, lưu, áp vào manifest.
    pub(super) fn set_ext_sites(&mut self, id: &str, text: &str) {
        let Some(i) = self.exts.iter().position(|e| e.id == id && !e.gone) else { return };
        if self.private {
            return;
        }
        self.exts[i].sites = crx::parse_sites(text);
        self.exts[i].site_access = crx::SITE_SPECIFIC;
        self.save_exts();
        self.apply_site_now(i, true);
    }

    /// Thay thư mục tiện ích đã cài bằng bản chép từ nguồn, qua thư mục tạm:
    /// chép lỗi hay thư mục đang bị máy web khóa thì bản cũ vẫn nguyên.
    fn replace_dir(src: &PathBuf, dest: &PathBuf) -> std::io::Result<()> {
        let tmp = dest.with_extension("tam");
        let old = dest.with_extension("lama");
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        crx::copy_dir(src, &tmp)?;
        let _ = std::fs::remove_dir_all(tmp.join("_metadata"));
        if dest.exists() {
            if old.exists() {
                std::fs::remove_dir_all(&old)?;
            }
            std::fs::rename(dest, &old)?;
            if let Err(e) = std::fs::rename(&tmp, dest) {
                let _ = std::fs::rename(&old, dest);
                return Err(e);
            }
            let _ = std::fs::remove_dir_all(&old);
        } else {
            std::fs::rename(&tmp, dest)?;
        }
        Ok(())
    }

    /// Ghi khóa vào manifest thư mục đã cài (ID máy web gán sẽ khớp ID Aura quản lý).
    fn stamp_key(dest: &PathBuf, key: &str) {
        if key.is_empty() {
            return;
        }
        let file = dest.join("manifest.json");
        if let Ok(raw) = std::fs::read(&file) {
            if let Ok(mut m) = serde_json::from_slice::<serde_json::Value>(&raw) {
                m["key"] = key.into();
                if let Some(o) = m.as_object_mut() {
                    o.remove("update_url");
                }
                let _ = std::fs::write(&file, m.to_string());
            }
        }
    }

    /// Nạp thư mục chưa đóng gói (chế độ nhà phát triển): chép vào thư mục
    /// Aura quản lý, thích ứng, đăng ký như tiện ích thường. ID lấy từ khóa
    /// RSA sinh riêng (giữ nguyên khi nạp lại cùng thư mục nguồn) để khớp
    /// ID máy web gán; không sinh được khóa thì dự phòng ID theo đường dẫn.
    pub(super) fn load_unpacked(&mut self, path: PathBuf) {
        if self.private {
            return;
        }
        if !path.join("manifest.json").is_file() {
            self.modals.push(Modal::Msg(tr("Folder itu tidak berisi manifest.json.").into()));
            return;
        }
        if let Err(e) = crx::read(&path) {
            self.modals.push(Modal::Msg(e));
            return;
        }
        let source = path.to_string_lossy().into_owned();
        let existing = self
            .exts
            .iter()
            .find(|e| e.unpacked && e.source.eq_ignore_ascii_case(&source))
            .map(|e| e.saved());
        // Khóa cũ trong thư mục đã cài (hoặc khóa sẵn trong manifest nguồn)
        // được giữ để ID không đổi; chưa có thì sinh khóa mới.
        let kept = existing
            .as_ref()
            .and_then(|sv| crx::manifest_key(&crx::folder(&self.dir, &sv.id)))
            .or_else(|| crx::manifest_key(&path));
        let (id, key) = match kept {
            Some((id, key)) => (id, key),
            None => crx::make_unpacked_key().unwrap_or_else(|| (crx::unpacked_id(&path), String::new())),
        };
        let dest = crx::folder(&self.dir, &id);
        let mut saved = existing
            .or_else(|| self.exts.iter().find(|e| e.id == id).map(|e| e.saved()))
            .unwrap_or_else(|| Saved::fresh(id.clone()));
        saved.id = id.clone();
        saved.on = true;
        saved.gone = false;
        saved.unpacked = true;
        saved.source = source;
        let copied = (|| -> std::io::Result<()> {
            Self::replace_dir(&path, &dest)?;
            Self::stamp_key(&dest, &key);
            crx::write_site(&dest, saved.site_access, &saved.sites, saved.allow_file)?;
            crx::adapt(&dest, true)
        })();
        if let Err(e) = copied {
            self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Ekstensi tidak bisa dipasang."))));
            return;
        }
        match crx::read(&dest) {
            Ok(info) => {
                self.push_ext(saved, false, info);
                self.save_exts();
                self.sync_exts();
                self.ext_detail = Some(id);
                self.ext_born = Instant::now();
                self.scroll = 0;
            }
            Err(e) => self.modals.push(Modal::Msg(e)),
        }
    }

    /// Nạp lại tiện ích: chưa đóng gói thì chép lại từ thư mục nguồn (giữ khóa
    /// cũ để ID không đổi); từ cửa hàng thì đọc lại manifest. Máy web cần
    /// khởi động lại để chạy bản mới.
    fn reload_ext(&mut self, i: usize) {
        let e = &self.exts[i];
        let (id, name, source, unpacked) = (e.id.clone(), e.info.name.clone(), e.source.clone(), e.unpacked);
        let dest = crx::folder(&self.dir, &id);
        if unpacked && !source.is_empty() {
            let src = PathBuf::from(&source);
            if !src.join("manifest.json").is_file() {
                self.modals.push(Modal::Msg(tr("Folder itu tidak berisi manifest.json.").into()));
                return;
            }
            let key = crx::manifest_key(&dest).map(|(_, k)| k).unwrap_or_default();
            let copied = (|| -> std::io::Result<()> {
                Self::replace_dir(&src, &dest)?;
                Self::stamp_key(&dest, &key);
                Ok(())
            })();
            if let Err(e) = copied {
                self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Ekstensi tidak bisa dipasang."))));
                return;
            }
        }
        let saved = self.exts[i].saved();
        let _ = crx::write_site(&dest, saved.site_access, &saved.sites, saved.allow_file);
        let _ = crx::adapt(&dest, true);
        if let Ok(info) = crx::read(&dest) {
            self.push_ext(saved, false, info);
        }
        self.save_exts();
        self.modals.push(Modal::AskExtReload(trf(
            "{} sudah dimuat ulang. Mesin web perlu dinyalakan ulang supaya versi barunya berjalan. Semua tab akan dimuat ulang. Lanjutkan sekarang?",
            &[&name],
        )));
    }

    /// Đóng gói một thư mục bất kỳ thành .zip trong Downloads (nút nhà phát triển).
    pub(super) fn pack_folder(&mut self, path: PathBuf) {
        if self.private {
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "extension".into());
        self.ext_job(move || {
            Some(crx::Msg::Note(match crx::pack_zip(&path, &name) {
                Ok(out) => trf("Ekstensi dikemas ke {}. Hasilnya berkas .zip, bukan .crx bertanda tangan.", &[&out.display()]),
                Err(e) => e,
            }))
        });
    }

    /// Đóng gói tiện ích i: thư mục nguồn nếu chưa đóng gói, thư mục đã cài nếu từ cửa hàng.
    fn pack_ext(&mut self, i: usize) {
        let e = &self.exts[i];
        let folder = if e.unpacked && !e.source.is_empty() {
            PathBuf::from(&e.source)
        } else {
            crx::folder(&self.dir, &e.id)
        };
        let name = e.info.name.clone();
        self.ext_job(move || {
            Some(crx::Msg::Note(match crx::pack_zip(&folder, &name) {
                Ok(out) => trf("Ekstensi dikemas ke {}. Hasilnya berkas .zip, bukan .crx bertanda tangan.", &[&out.display()]),
                Err(e) => e,
            }))
        });
    }

    /// Unduh dan siapkan sebuah ekstensi lewat jalur internal (bukan unduhan berkas).
    /// Dipakai tombol "Pasang di Aura" dan saat paket `.crx` dicegat dari unduhan.
    pub(super) fn fetch_ext(&mut self, id: String) {
        if self.private || self.live_exts().any(|(_, e)| e.id == id) {
            return self.open_page(Page::Extensions);
        }
        if self.ext_busy.is_some() {
            return;
        }
        self.ext_busy = Some(id.clone());
        let dir = self.dir.clone();
        self.ext_job(move || {
            Some(match crx::fetch(&dir, &id, true) {
                Ok(i) => crx::Msg::Ready(id, i),
                Err(e) => crx::Msg::Failed(e),
            })
        });
    }

    /// Pasang dari berkas `.crx` pilihan pengguna, satu pemasangan setiap kali.
    pub(super) fn open_crx(&mut self, path: PathBuf) {
        if self.private || self.ext_busy.is_some() {
            return;
        }
        self.ext_busy = Some(String::new()); // id-nya baru diketahui setelah berkas dibaca
        let dir = self.dir.clone();
        self.ext_job(move || {
            Some(match crx::open_file(&dir, &path) {
                Ok((id, info)) => crx::Msg::Ready(id, info),
                Err(e) => crx::Msg::Failed(e),
            })
        });
    }

    fn switch_ext(&mut self, i: usize) {
        self.exts[i].on ^= true;
        let (id, on, name) = (self.exts[i].id.clone(), self.exts[i].on, self.exts[i].info.name.clone());
        self.save_exts();
        self.sync_exts();
        if on && self.needs_restart(&id) {
            self.modals.push(Modal::AskExtRestart(name));
        }
    }

    /// Ekstensi yang diberi izin mengambil suara tab: yang terakhir dipasang di antara yang memintanya.
    pub(super) fn want_grab(&self) -> String {
        self.live_exts().filter(|(_, e)| e.on && e.info.captures()).last().map(|(_, e)| e.id.clone()).unwrap_or_default()
    }

    fn needs_restart(&self, id: &str) -> bool {
        self.grab != id && self.want_grab() == id
    }

    fn open_ext(&mut self, id: &str) {
        let Some(e) = self.exts.iter().find(|e| e.id == id && !e.gone) else { return };
        if !e.on {
            return self.open_page(Page::Extensions);
        }
        // Ekstensi panel samping tanpa popup (mis. Muse): klik tombol membuka/
        // menutup panel, seperti openPanelOnActionClick di Chrome.
        if e.info.popup.is_empty() && !e.info.side_panel.is_empty() {
            if self.ext_panel.as_ref().is_some_and(|p| p.id == id) {
                return self.close_panel();
            }
            return self.open_panel(id, "");
        }
        self.open_popup_page(id, "");
    }

    /// Mesin web belum menyala (mis. klik ikon dari tab baru): nyalakan lewat
    /// tab aktif dan jalankan permintaan ini begitu tampilannya siap.
    fn wait_env(&mut self, id: &str, page: &str, panel: bool) {
        self.pending_ext = Some((id.to_string(), page.to_string(), panel));
        let active = self.active;
        self.ensure_view(active);
    }

    pub(super) fn run_pending_ext(&mut self) {
        if let Some((id, page, panel)) = self.pending_ext.take() {
            if panel {
                self.open_panel(&id, &page);
            } else {
                self.open_popup_page(&id, &page);
            }
        }
    }

    /// Buka popup ekstensi; `page` kosong berarti popup/klik bawaan manifest.
    fn open_popup_page(&mut self, id: &str, page: &str) {
        let Some(e) = self.exts.iter().find(|e| e.id == id && !e.gone) else { return };
        // Tanpa popup: halaman tersembunyi ini hanya meneruskan kliknya ke ekstensi.
        let click = page.starts_with("aura-klik.html") || page.is_empty() && e.info.click;
        let page = if !page.is_empty() {
            page
        } else if click {
            "aura-klik.html"
        } else if e.info.popup.is_empty() {
            &e.info.options
        } else {
            &e.info.popup
        };
        if page.is_empty() || !e.on {
            return self.open_page(Page::Extensions);
        }
        let page = page.to_string();
        let url = format!("chrome-extension://{id}/{page}");
        if self.env.is_none() && (click || !e.info.popup.is_empty() || page != e.info.options) {
            return self.wait_env(id, &page, false);
        }
        let env = self.env.clone().filter(|_| click || !e.info.popup.is_empty() || page != e.info.options);
        let Some(env) = env else { return self.open_new(&url) };
        let at = self.hits.iter().rev().find(|h| h.1 == Hit::Ext(0, PUZZLE)).or_else(|| self.hits.iter().rev().find(|h| h.1 == Hit::Menu)).map_or(RECT::default(), |h| h.0);
        let mut p = POINT { x: at.right, y: at.bottom + self.s(6) };
        let (w, h) = (self.s(360), self.s(420));
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut p);
            let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, crate::EXTWIN, None, WS_POPUP, p.x - w, p.y, w, h, Some(self.hwnd), None, None, None) else { return };
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const _, 4);
            self.ext_pop = Some(ExtPop { hwnd, url, view: None, right: p.x, top: p.y });
            if !click {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            if let Err(e) = engine::create_view(&env, hwnd, POP_ID, false) {
                self.ext_pop = None;
                self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Halaman tidak bisa dibuka."))));
            }
        }
    }

    pub(super) fn ext_view(&mut self, ctl: ICoreWebView2Controller) {
        let (Some(p), Some(env)) = (&mut self.ext_pop, &self.env) else {
            let _ = unsafe { ctl.Close() };
            return;
        };
        if let Ok(mut v) = View::new(ctl, env, POP_ID) {
            let mut r = RECT::default();
            let _ = unsafe { GetClientRect(p.hwnd, &mut r) };
            v.bounds(r);
            v.paper(0xffffff); // seperti di Chrome; banyak popup tidak menyetel latarnya sendiri
            v.show(true);
            v.go(&p.url);
            if unsafe { IsWindowVisible(p.hwnd) }.as_bool() {
                v.focus();
            }
            p.view = Some(v);
        }
    }

    pub(super) fn ext_loaded(&mut self) {
        if let Some(v) = self.ext_pop.as_ref().and_then(|p| p.view.as_ref()) {
            v.measure(120);
            v.measure(900);
        }
    }

    /// Kirim kejadian ke ekstensi lewat halaman klik tersembunyi (perintah papan ketik, dsb).
    fn dispatch_ext(&mut self, id: &str, page: &str) {
        self.open_popup_page(id, page);
    }

    /// Lebar panel samping saat terbuka; 0 bila tertutup. Dibatasi supaya
    /// halaman web tetap dapat ruang di jendela sempit.
    pub(super) fn panel_w(&self, win_w: i32) -> i32 {
        if self.ext_panel.is_none() || self.minimized {
            return 0;
        }
        let full = self.s(400).min((win_w / 2).max(self.s(280)));
        (full as f32 * super::ui::ease_out(self.panel_anim)) as i32
    }

    /// Samakan jendela panel dengan tata letak: tepi kanan area isi, di bawah bilah alat.
    pub(super) fn place_panel(&mut self, r: RECT, top: i32) {
        let w = self.panel_w(r.right);
        let head = self.s(PANEL_HEAD);
        let Some(p) = &mut self.ext_panel else { return };
        let h = (r.bottom - top).max(0);
        // Jendela anak mulai di bawah kepala panel, yang digambar jendela utama.
        unsafe {
            let _ = SetWindowPos(p.hwnd, None, r.right - w, top + head, w, (h - head).max(0), SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(p.hwnd, if w > 0 { SW_SHOWNA } else { SW_HIDE });
        }
        if let Some(v) = &mut p.view {
            v.bounds(rect(0, 0, w, (h - head).max(0)));
            v.show(w > 0);
        }
    }

    /// Buka panel samping ekstensi. `page` kosong memakai side_panel manifest.
    pub(super) fn open_panel(&mut self, id: &str, page: &str) {
        let Some(e) = self.exts.iter().find(|e| e.id == id && !e.gone && e.on) else { return };
        let page = if page.is_empty() { e.info.side_panel.clone() } else { page.to_string() };
        if page.is_empty() {
            return self.open_page(Page::Extensions);
        }
        let url = format!("chrome-extension://{id}/{page}");
        if self.ext_panel.as_ref().is_some_and(|p| p.id == id && p.url == url) {
            if let Some(v) = self.ext_panel.as_ref().and_then(|p| p.view.as_ref()) {
                v.focus();
            }
            return;
        }
        let Some(env) = self.env.clone() else { return self.wait_env(id, &page, true) };
        self.panel_closing = false;
        self.ext_pop = None;
        let hwnd = unsafe {
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                crate::EXTWIN,
                None,
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                0, 0, 10, 10,
                Some(self.hwnd),
                None,
                None,
                None,
            ) else { return };
            hwnd
        };
        self.ext_panel = Some(ExtPanel { hwnd, id: id.to_string(), url, view: None });
        if let Err(e) = engine::create_view(&env, hwnd, PANEL_ID, false) {
            self.ext_panel = None;
            self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Halaman tidak bisa dibuka."))));
            return;
        }
        self.sync();
    }

    pub(super) fn close_panel(&mut self) {
        // Trượt ra rồi mới tháo; step() hoàn tất việc đóng.
        if self.ext_panel.is_some() && !self.panel_closing {
            self.panel_closing = true;
        }
    }

    pub(super) fn panel_view(&mut self, ctl: ICoreWebView2Controller) {
        let (Some(p), Some(env)) = (&mut self.ext_panel, &self.env) else {
            let _ = unsafe { ctl.Close() };
            return;
        };
        if let Ok(mut v) = View::new(ctl, env, PANEL_ID) {
            v.paper(0xffffff);
            v.show(true);
            v.go(&p.url);
            p.view = Some(v);
        }
        self.sync();
        if let Some(v) = self.ext_panel.as_ref().and_then(|p| p.view.as_ref()) {
            v.focus();
        }
    }

    /// Nama ekstensi panel yang terbuka, untuk kepala panel.
    pub(super) fn panel_name(&self) -> Option<String> {
        let p = self.ext_panel.as_ref()?;
        self.exts.iter().find(|e| e.id == p.id).map(|e| e.info.name.clone())
    }

    /// Sesuaikan jendela dengan isi halamannya, dengan batas yang sama seperti Chrome.
    fn size_ext(&mut self, w: i32, h: i32) {
        let (w, h) = (self.s(w.clamp(240, 800)), self.s(h.clamp(80, 600)));
        let Some(p) = &self.ext_pop else { return };
        let left = unsafe {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
            (p.right - w).max(mi.rcWork.left)
        };
        let _ = unsafe { SetWindowPos(p.hwnd, None, left, p.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
        if let Some(v) = &p.view {
            v.bounds(rect(0, 0, w, h));
        }
    }


    // ---- Jembatan shim: contextMenus / omnibox / notifications ----

    /// Kirim kejadian jembatan ke tiện ích qua trang klik tersembunyi.
    pub(super) fn dispatch_bridge(&mut self, id: &str, data: serde_json::Value) {
        let enc = data.to_string().replace('%', "%25").replace('#', "%23").replace('&', "%26");
        self.dispatch_ext(id, &format!("aura-klik.html#d={enc}"));
    }

    /// Nạp registry menu đã lưu và công bố ke máy web.
    pub(super) fn load_menus(&mut self) {
        let saved: std::collections::HashMap<String, serde_json::Value> =
            load(&self.dir, "ekstensi-menu.json").unwrap_or_default();
        self.publish_menus(&saved);
    }

    fn publish_menus(&self, saved: &std::collections::HashMap<String, serde_json::Value>) {
        let list: Vec<(String, String, serde_json::Value)> = self
            .live_exts()
            .filter(|(_, e)| e.on)
            .filter_map(|(_, e)| saved.get(&e.id).map(|items| (e.id.clone(), e.info.name.clone(), items.clone())))
            .collect();
        if let Ok(mut slot) = EXT_MENUS.lock() {
            *slot = list;
        }
    }

    /// Muatan dari shim: registry menu, pemberitahuan, gợi ý omnibox.
    pub(super) fn bridge(&mut self, id: &str, json: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
        match v["t"].as_str().unwrap_or("") {
            "menus" => {
                let mut saved: std::collections::HashMap<String, serde_json::Value> =
                    load(&self.dir, "ekstensi-menu.json").unwrap_or_default();
                saved.insert(id.to_string(), v["items"].clone());
                Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "ekstensi-menu.json", &saved);
                self.publish_menus(&saved);
            }
            "omni-sugg" => self.omni_sugg(id, &v),
            _ => {}
        }
    }

    /// Mục menu context "action" của tiện ích, untuk menu icon toolbar Aura:
    /// (menuItemId, tiêu đề, đã chọn, bật).
    pub(super) fn action_menu_items(&self, id: &str) -> Vec<(String, String, bool, bool)> {
        let registry = EXT_MENUS.lock().map(|g| g.clone()).unwrap_or_default();
        let Some((_, _, list)) = registry.iter().find(|(e, _, _)| e == id) else { return Vec::new() };
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|i| {
                i["parentId"].is_null()
                    && i["visible"].as_bool() != Some(false)
                    && i["contexts"].as_array().is_some_and(|c| c.iter().any(|x| x == "action" || x == "all"))
            })
            .map(|i| {
                (
                    i["id"].as_str().unwrap_or("").to_string(),
                    i["title"].as_str().unwrap_or("").to_string(),
                    i["checked"].as_bool().unwrap_or(false),
                    i["enabled"].as_bool().unwrap_or(true),
                )
            })
            .filter(|(mid, title, _, _)| !mid.is_empty() && !title.is_empty())
            .collect()
    }

    /// Tiện ích omnibox khớp ketikan: (id, kata kunci, teks sesudahnya).
    pub(super) fn omni_match(&self, q: &str) -> Option<(String, String, String)> {
        if self.private {
            return None;
        }
        let (head, rest) = q.split_once(char::is_whitespace).map_or((q, None), |(h, r)| (h, Some(r.trim_start())));
        self.live_exts()
            .filter(|(_, e)| e.on && !e.info.omnibox.is_empty() && e.info.omnibox == head.to_ascii_lowercase())
            .map(|(_, e)| (e.id.clone(), e.info.omnibox.clone(), rest.unwrap_or("").to_string()))
            .next()
            .filter(|_| rest.is_some() || q == head)
    }

    pub(super) fn omni_name(&self, id: &str) -> String {
        self.exts.iter().find(|e| e.id == id).map(|e| e.info.name.clone()).unwrap_or_default()
    }

    /// Gợi ý omnibox từ tiện ích về: ghép vào danh sách đang hiện.
    fn omni_sugg(&mut self, id: &str, v: &serde_json::Value) {
        let Some((cur, kw, text)) = self.omni_ext.clone() else { return };
        if cur != id || v["q"].as_str().unwrap_or("") != text {
            return;
        }
        let strip = |s: &str| {
            let mut out = String::new();
            let mut tag = false;
            for ch in s.chars() {
                match ch {
                    '<' => tag = true,
                    '>' => tag = false,
                    _ if !tag => out.push(ch),
                    _ => {}
                }
            }
            out
        };
        let name = self.omni_name(id);
        let mut rows = Vec::new();
        if let Some(def) = v["def"]["description"].as_str() {
            rows.push(Sugg { url: text.clone(), title: strip(def), sub: name.clone(), fill: format!("{kw} {text}"), kind: 5 });
        }
        for item in v["list"].as_array().into_iter().flatten().take(8) {
            let content = item["content"].as_str().unwrap_or("").to_string();
            if content.is_empty() {
                continue;
            }
            rows.push(Sugg {
                title: strip(item["description"].as_str().unwrap_or(&content)),
                sub: name.clone(),
                fill: format!("{kw} {content}"),
                url: content,
                kind: 5,
            });
        }
        if !rows.is_empty() {
            self.sugg = rows;
            self.sugg_sel = 0;
            self.show_suggest();
        }
    }

    // ---- tampilan ----

    /// Lebar gugus ekstensi di toolbar: tombol puzzle + satu ikon per ekstensi tersemat.
    pub(super) fn ext_w(&self) -> i32 {
        if self.live_exts().next().is_some() {
            self.s(38) + self.ext_bar().len() as i32 * self.s(34)
        } else {
            0
        }
    }

    /// Ekstensi yang ikonnya tampil di toolbar (tersemat), dengan nomor urut dan status aktif.
    pub(super) fn ext_bar(&self) -> Vec<(usize, bool)> {
        self.live_exts().filter(|(_, e)| e.pin).map(|(i, e)| (i, e.on)).collect()
    }

    /// Ikon asli ekstensi ke-i, bila berhasil dimuat dari manifest.
    pub(super) fn ext_icon(&self, i: usize) -> Option<&Image> {
        self.exts.get(i).and_then(|e| e.icon.as_ref())
    }

    /// Data satu ekstensi untuk menu klik-kanan: (id, nama, aktif, tersemat).
    pub(super) fn ext_at(&self, i: usize) -> Option<(String, String, bool, bool)> {
        self.exts.get(i).filter(|e| !e.gone).map(|e| (e.id.clone(), e.info.name.clone(), e.on, e.pin))
    }

    /// Tombol pasang di kotak alamat, saat halaman ekstensi di Chrome Web Store terbuka.
    pub(super) fn ext_offer(&self) -> Option<&'static str> {
        let t = &self.tabs[self.active];
        if self.private || t.page != Page::Web {
            return None;
        }
        let id = crx::store_id(&t.url)?;
        Some(if self.live_exts().any(|(_, e)| e.id == id) {
            "Terpasang"
        } else if self.ext_busy.is_some() {
            "Mengunduh…"
        } else {
            "Pasang di Aura"
        })
    }

    pub(super) fn ext_items(&self) -> Vec<(String, String, bool)> {
        self.live_exts().map(|(_, e)| (e.id.clone(), e.info.name.clone(), e.on)).collect()
    }

    /// Công tắc bật/tắt của tiện ích: vị trí trượt lấy từ Ext::tog.
    fn ext_toggle(&mut self, c: &Canvas, r: RECT, v: f32, hit: Hit) {
        let k = self.col();
        let s = |n: i32| self.s(n);
        c.round(&r, s(13), op(lerp(k.hover, k.dim, 0.35)));
        let al = ((v.clamp(0.0, 1.0) * 255.0) as u32) << 24;
        c.round(&r, s(13), al | self.ac() & 0xffffff);
        let x = r.left + s(3) + ((r.right - r.left - s(26)) as f32 * v.clamp(0.0, 1.0)) as i32;
        c.round(&rect(x, r.top + s(4), s(20), s(20)), s(10), 0x33000000);
        c.round(&rect(x, r.top + s(3), s(20), s(20)), s(10), 0xffff_ffff);
        self.hits.push((inset(&r, -s(6)), hit));
    }

    /// Chip lọc / đoạn chọn: trả về chiều rộng đã dùng.
    fn ext_chip(&mut self, c: &Canvas, x: i32, y: i32, label: &str, sel: bool, hit: Hit) -> i32 {
        let k = self.col();
        let s = |n: i32| self.s(n);
        let w = c.text_width(label, &self.fonts.semi) + s(30);
        let r = rect(x, y, w, s(34));
        let g = self.glow(hit);
        if sel {
            if g > 0.0 {
                c.round(&inset(&r, -s(3)), s(20), ((g * 70.0) as u32) << 24 | self.ac() & 0xffffff);
            }
            c.round(&r, s(17), op(self.ac()));
        } else {
            c.round(&r, s(17), op(lerp(k.hover, self.ac(), g * 0.35)));
            c.round(&inset(&r, 1), s(16), op(lerp(lerp(k.field, k.hover, 0.5), k.hover, g)));
        }
        let fg = if sel { self.on_ac() } else { lerp(k.dim, k.text, g) };
        c.text(label, &r, &self.fonts.semi, fg, CENTER);
        self.hits.push((r, hit));
        w
    }

    pub(super) fn paint_exts(&mut self, buf: &Surface) {
        // Cảnh hiện tại đổi (lưới/chi tiết/phím tắt, lọc, tìm kiếm) thì chạy
        // lại chuyển cảnh trượt/mờ; gõ tiếp trong lúc đang chạy vẫn mượt vì
        // mốc chỉ đặt lại khi khóa cảnh thật sự khác.
        // Từ khóa tìm kiếm không nằm trong khóa: gõ tiếp chỉ lọc lại,
        // không chạy lại hoạt hình thẻ mỗi phím.
        let scene = format!(
            "{}|{}|{}",
            self.ext_detail.as_deref().unwrap_or(""),
            self.ext_shortcuts as u8,
            self.ext_filter
        );
        if scene != self.ext_scene {
            self.ext_scene = scene;
            self.ext_born = Instant::now();
        }
        if self.ext_shortcuts {
            return self.paint_ext_shortcuts(buf);
        }
        if let Some(id) = self.ext_detail.clone() {
            if let Some(i) = self.exts.iter().position(|e| e.id == id && !e.gone) {
                return self.paint_ext_detail(buf, i);
            }
            self.ext_detail = None;
        }
        self.paint_ext_list(buf);
    }

    fn paint_ext_list(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(1180).min(area.right - s(40)).max(s(320));
        let x = (area.right - w) / 2;
        let elapsed = self.ext_born.elapsed().as_secs_f32();
        let live: Vec<usize> = self.live_exts().map(|(i, _)| i).collect();
        let shown: Vec<usize> = live
            .iter()
            .copied()
            .filter(|i| {
                let e = &self.exts[*i];
                ext_matches(&e.info.name, &e.info.about, &e.id, e.on, self.ext_filter, &self.ext_query)
            })
            .collect();
        let y0 = area.top + s(20) - self.scroll;
        let hero = rect(x, y0, w, s(104));
        let sub = if shown.len() == live.len() {
            trf("{} terpasang", &[&live.len()])
        } else {
            trf("{} dari {} ekstensi", &[&shown.len(), &live.len()])
        };
        self.hero(&c, hero, tr("Ekstensi"), &sub, "\u{EA86}");
        let mut y = y0 + s(118);

        // Hàng công cụ: tìm kiếm, lọc, chế độ nhà phát triển.
        let search_w = s(330).min(w / 2);
        let sr = rect(x, y, search_w, s(38));
        let sg = self.glow(Hit::Ext(0, SEARCH));
        c.round(&sr, s(19), op(lerp(k.hover, self.ac(), sg * 0.4)));
        c.round(&inset(&sr, 1), s(18), op(lerp(k.field, k.hover, sg * 0.5)));
        c.text("\u{E721}", &rect(sr.left + s(12), sr.top, s(22), s(38)), &self.fonts.icon, k.dim, CENTER);
        let (qtext, qcol) = if self.ext_query.is_empty() {
            (tr("Cari ekstensi").to_string(), k.dim)
        } else {
            (format!("ext: {}", self.ext_query), k.text)
        };
        c.text(&qtext, &RECT { left: sr.left + s(40), top: sr.top, right: sr.right - s(40), bottom: sr.bottom }, &self.fonts.semi, qcol, LEFT);
        self.hits.push((sr, Hit::Ext(0, SEARCH)));
        if !self.ext_query.is_empty() {
            self.button(&c, rect(sr.right - s(38), sr.top + s(2), s(34), s(34)), "\u{E711}", Hit::Ext(0, CLEAR_SEARCH), true, Some(k.dim));
        }
        let narrow = w < s(860);
        let mut cx = if narrow { x } else { sr.right + s(12) };
        let chip_y = if narrow { y + s(50) } else { y + s(2) };
        for (f, label) in [(0u8, "Semua"), (1, "Aktif"), (2, "Nonaktif")] {
            cx += self.ext_chip(&c, cx, chip_y, tr(label), self.ext_filter == f, Hit::Ext(f as usize, FILTER)) + s(8);
        }
        // Chế độ nhà phát triển ở góc phải, như Chrome/Brave.
        if !self.private {
            let label = tr("Mode pengembang");
            let lw = c.text_width(label, &self.fonts.semi);
            let tr_rect = rect(x + w - s(46), y + s(6), s(46), s(26));
            if !narrow {
                c.text(label, &RECT { left: tr_rect.left - lw - s(12), top: y, right: tr_rect.left - s(10), bottom: y + s(38) }, &self.fonts.semi, k.dim, RIGHT);
            }
            let v = super::ui::ease_out(self.ext_dev_anim);
            self.ext_toggle(&c, tr_rect, v, Hit::Ext(0, DEV));
        }
        y += if narrow { s(100) } else { s(52) };

        // Thanh nhà phát triển trượt mở/đóng theo ext_dev_anim.
        let dev_full = if w < s(760) { s(104) } else { s(56) };
        let dev_h = (dev_full as f32 * super::ui::ease_out(self.ext_dev_anim)) as i32;
        if dev_h > s(8) && !self.private {
            let bar = rect(x, y, w, dev_h - s(8));
            self.card(&c, &bar, 0.0);
            let mut by = bar.top + s(6);
            let mut bx = x + s(14);
            for (glyph, label, code) in [
                ("\u{E8B7}", "Muat yang belum dikemas", LOAD_UNPACKED),
                ("\u{E7B8}", "Kemas ekstensi", PACK_PICK),
                ("\u{E72C}", "Perbarui sekarang", UPDATE_NOW),
            ] {
                let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
                if bx + bw > x + w - s(10) && bx > x + s(14) {
                    bx = x + s(14);
                    by += s(44);
                }
                if by + s(36) <= bar.bottom {
                    self.pill(&c, rect(bx, by, bw, s(36)), glyph, label, Hit::Ext(0, code), false);
                }
                bx += bw + s(10);
            }
            y += dev_h;
        }

        // Lối cài đặt: cửa hàng, tệp .crx, kéo-thả.
        if !self.private {
            let mut bx = x;
            for (glyph, label, code, main) in [
                ("\u{E719}", "Chrome Web Store", SHOP, true),
                ("\u{E8E5}", "Muat dari berkas .crx", LOAD, false),
            ] {
                let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
                self.pill(&c, rect(bx, y, bw, s(38)), glyph, label, Hit::Ext(0, code), main);
                bx += bw + s(10);
            }
            c.text(
                tr("Seret berkas .crx ke jendela Aura untuk memasangnya."),
                &RECT { left: bx + s(6), top: y, right: x + w, bottom: y + s(38) },
                &self.fonts.small,
                k.dim,
                LEFT,
            );
            y += s(52);
        } else {
            c.text(
                tr("Hanya ekstensi yang diizinkan yang berjalan di jendela privat ini."),
                &rect(x + s(4), y, w - s(8), s(24)),
                &self.fonts.small,
                k.dim,
                LEFT,
            );
            y += s(34);
        }

        if shown.is_empty() {
            let m = if self.private && live.is_empty() {
                "Hanya ekstensi yang diizinkan yang berjalan di jendela privat ini."
            } else if live.is_empty() {
                "Belum ada ekstensi. Buka Chrome Web Store, pilih satu, lalu klik Pasang di Aura."
            } else {
                "Tidak ada ekstensi yang cocok."
            };
            self.empty(&c, rect(x, y, w, s(160)), "\u{EA86}", tr(m));
            self.scroll_max = (y + s(180) + self.scroll - area.bottom).max(0);
            return;
        }

        // Lưới thẻ đáp ứng theo chiều rộng, thẻ vào so le nhẹ.
        let gap = s(16);
        let cols = (((w + gap) / (s(360) + gap)).max(1)) as usize;
        let card_w = (w - gap * (cols as i32 - 1)) / cols as i32;
        let card_h = s(204);
        let rows = shown.len().div_ceil(cols);
        self.scroll_max = (y + rows as i32 * (card_h + gap) + s(10) + self.scroll - area.bottom).max(0);
        for (at, i) in shown.into_iter().enumerate() {
            let (col, row) = (at % cols, at / cols);
            let t = super::ui::ease_out((elapsed - at as f32 * 0.035) / 0.28);
            let dy = ((1.0 - t) * s(16) as f32) as i32;
            let r = rect(x + col as i32 * (card_w + gap), y + row as i32 * (card_h + gap) + dy, card_w, card_h);
            if r.top > area.bottom {
                break;
            }
            if r.bottom < area.top {
                continue;
            }
            let (on, tog, pin, unpacked, errors, name, version, about, id, has_options) = {
                let e = &self.exts[i];
                (
                    e.on,
                    e.tog,
                    e.pin,
                    e.unpacked,
                    e.info.errors.len(),
                    e.info.name.clone(),
                    e.info.version.clone(),
                    e.info.about.clone(),
                    e.id.clone(),
                    !e.info.options.is_empty(),
                )
            };
            let g = self.glow(Hit::Ext(i, DETAILS));
            self.card(&c, &r, g);
            self.hits.push((r, Hit::Ext(i, DETAILS)));
            let pad = s(18);
            match &self.exts[i].icon {
                Some(m) => c.image_round(m, &rect(r.left + pad, r.top + pad, s(44), s(44)), s(10)),
                None => self.chip(&c, r.left + pad, r.top + pad + s(22), s(44), "\u{EA86}"),
            }
            if !on {
                c.round(&rect(r.left + pad, r.top + pad, s(44), s(44)), s(10), 0x8c << 24 | (k.field & 0xffffff));
            }
            let tx = r.left + pad + s(58);
            let pin_r = rect(r.right - pad - s(34), r.top + s(12), s(34), s(34));
            c.text(
                &name,
                &RECT { left: tx, top: r.top + pad - s(2), right: pin_r.left - s(6), bottom: r.top + pad + s(22) },
                &self.fonts.bold,
                if on { k.text } else { k.dim },
                LEFT,
            );
            let ver = if unpacked {
                format!("{} · {}", version, tr("Belum dikemas"))
            } else {
                version.clone()
            };
            c.text(&ver, &RECT { left: tx, top: r.top + pad + s(22), right: pin_r.left - s(6), bottom: r.top + pad + s(42) }, &self.fonts.small, k.dim, LEFT);
            let pc = if pin { self.ac() } else { k.dim };
            self.button(&c, pin_r, "\u{E718}", Hit::Ext(i, PIN), true, Some(pc));
            // Mô tả tối đa hai dòng.
            let max_chars = ((card_w - pad * 2) / s(7).max(1) * 2).max(20) as usize;
            let desc: String = if about.chars().count() > max_chars {
                format!("{}…", about.chars().take(max_chars - 1).collect::<String>())
            } else {
                about.clone()
            };
            c.para(
                &desc,
                &RECT { left: r.left + pad, top: r.top + s(76), right: r.right - pad, bottom: r.top + s(116) },
                &self.fonts.small,
                if on { k.dim } else { lerp(k.dim, k.field, 0.35) },
            );
            let mut meta_y = r.top + s(118);
            if errors > 0 {
                let label = trf("{} galat", &[&errors]);
                let bw = c.text_width(&label, &self.fonts.semi) + s(40);
                let badge = rect(r.left + pad, meta_y, bw, s(26));
                c.round(&badge, s(13), 0x33 << 24 | 0xb3543f);
                c.text("\u{E7BA}", &rect(badge.left + s(8), badge.top, s(18), s(26)), &self.fonts.icon, 0xb3543f, CENTER);
                c.text(&label, &RECT { left: badge.left + s(28), top: badge.top, right: badge.right - s(6), bottom: badge.bottom }, &self.fonts.semi, 0xb3543f, LEFT);
                meta_y += s(32);
            }
            if self.set.ext_dev {
                c.text(&id, &RECT { left: r.left + pad, top: meta_y, right: r.right - pad, bottom: meta_y + s(18) }, &self.fonts.small, lerp(k.dim, k.field, 0.25), LEFT);
            }
            // Chân thẻ: chi tiết, tùy chọn, xóa, công tắc.
            let fy = r.bottom - s(52);
            let dw = c.text_width(tr("Detail"), &self.fonts.semi) + s(44);
            self.pill(&c, rect(r.left + pad, fy, dw, s(36)), "\u{E946}", "Detail", Hit::Ext(i, DETAILS), false);
            let mut fx = r.left + pad + dw + s(8);
            if has_options && on {
                self.button(&c, rect(fx, fy + s(1), s(34), s(34)), "\u{E713}", Hit::Ext(i, OPTIONS), true, Some(k.dim));
                fx += s(38);
            }
            if !self.private {
                self.button(&c, rect(fx, fy + s(1), s(34), s(34)), "\u{E74D}", Hit::Ext(i, REMOVE), true, Some(k.dim));
            }
            self.ext_toggle(&c, rect(r.right - pad - s(46), fy + s(5), s(46), s(26)), tog, Hit::Ext(i, SWITCH));
            if t < 1.0 {
                c.shade(&r, (((1.0 - t) * 150.0) as u32) << 24 | (k.page & 0xffffff));
            }
        }
    }

    fn paint_ext_detail(&mut self, buf: &Surface, i: usize) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(880).min(area.right - s(40)).max(s(320));
        let elapsed = self.ext_born.elapsed().as_secs_f32();
        let t = super::ui::ease_out(elapsed / 0.30);
        let x = (area.right - w) / 2 + ((1.0 - t) * s(22) as f32) as i32;
        let e = &self.exts[i];
        let (id, on, tog, pin, unpacked, source, site_access, sites, allow_private, allow_file, info) = (
            e.id.clone(),
            e.on,
            e.tog,
            e.pin,
            e.unpacked,
            e.source.clone(),
            e.site_access,
            e.sites.clone(),
            e.allow_private,
            e.allow_file,
            e.info.clone(),
        );
        let mut y = area.top + s(20) - self.scroll;
        let bw = c.text_width(tr("Kembali"), &self.fonts.semi) + s(58);
        self.pill(&c, rect(x, y, bw, s(38)), "\u{E72B}", "Kembali", Hit::Ext(0, BACK), false);
        y += s(52);

        // Thẻ đầu: biểu tượng, tên, phiên bản, mô tả, lỗi, hành động chính.
        let desc_h = if info.about.is_empty() { 0 } else { c.para_height(&info.about, w - s(36), &self.fonts.small).min(s(72)) };
        let err_h = info.errors.len() as i32 * s(22);
        let head_h = s(118) + desc_h + if err_h > 0 { err_h + s(14) } else { 0 };
        let head = rect(x, y, w, head_h);
        self.card(&c, &head, 0.0);
        match &self.exts[i].icon {
            Some(m) => c.image_round(m, &rect(x + s(22), y + s(22), s(64), s(64)), s(14)),
            None => self.chip(&c, x + s(22), y + s(54), s(64), "\u{EA86}"),
        }
        if !on {
            c.round(&rect(x + s(22), y + s(22), s(64), s(64)), s(14), 0x8c << 24 | (k.field & 0xffffff));
        }
        let tx = x + s(104);
        c.text(&info.name, &RECT { left: tx, top: y + s(20), right: x + w - s(190), bottom: y + s(52) }, &self.fonts.title, if on { k.text } else { k.dim }, LEFT);
        let meta = format!(
            "{} · {} · {}",
            trf("Versi {}", &[&info.version]),
            fmt_size(info.size),
            if unpacked { tr("Belum dikemas (folder lokal)") } else { tr("Dari Chrome Web Store") }
        );
        c.text(&meta, &RECT { left: tx, top: y + s(52), right: x + w - s(190), bottom: y + s(76) }, &self.fonts.small, k.dim, LEFT);
        c.text(&id, &RECT { left: tx, top: y + s(76), right: x + w - s(190), bottom: y + s(96) }, &self.fonts.small, lerp(k.dim, k.field, 0.25), LEFT);
        // Hành động ở góc phải thẻ đầu.
        let mut ax = x + w - s(22);
        self.ext_toggle(&c, rect(ax - s(46), y + s(26), s(46), s(26)), tog, Hit::Ext(i, SWITCH));
        ax -= s(58);
        self.button(&c, rect(ax - s(34), y + s(22), s(34), s(34)), "\u{E718}", Hit::Ext(i, PIN), true, Some(if pin { self.ac() } else { k.dim }));
        ax -= s(40);
        if !self.private {
            self.button(&c, rect(ax - s(34), y + s(22), s(34), s(34)), "\u{E74D}", Hit::Ext(i, REMOVE), true, Some(k.dim));
            ax -= s(40);
            if self.set.ext_dev || unpacked {
                self.button(&c, rect(ax - s(34), y + s(22), s(34), s(34)), "\u{E72C}", Hit::Ext(i, RELOAD), true, Some(k.dim));
            }
        }
        let mut cy = y + s(104);
        if desc_h > 0 {
            c.para(&info.about, &RECT { left: x + s(22), top: cy, right: x + w - s(22), bottom: cy + desc_h }, &self.fonts.small, k.dim);
            cy += desc_h + s(8);
        }
        for err in &info.errors {
            c.text("\u{E7BA}", &rect(x + s(22), cy, s(20), s(22)), &self.fonts.icon, 0xb3543f, CENTER);
            c.text(err, &RECT { left: x + s(48), top: cy, right: x + w - s(22), bottom: cy + s(22) }, &self.fonts.small, 0xb3543f, LEFT);
            cy += s(22);
        }
        y += head_h + s(16);

        // Mục: vẽ thẻ trắng rồi nội dung; chiều cao tính trước từ dữ liệu.
        let section = |this: &mut Self, y: i32, title: &str, body_h: i32| -> i32 {
            let r = rect(x, y, w, s(52) + body_h);
            this.card(&c, &r, 0.0);
            c.text(tr(title), &rect(x + s(22), y + s(14), w - s(44), s(28)), &this.fonts.bold, k.text, LEFT);
            y + s(52)
        };

        // Giới thiệu + liên kết.
        let mut links: Vec<(&str, &str, u8)> = Vec::new();
        if !info.options.is_empty() {
            links.push(("\u{E713}", "Halaman pilihan", OPTIONS));
        }
        if !unpacked {
            links.push(("\u{E719}", "Lihat di Chrome Web Store", STORE_PAGE));
        }
        if !info.homepage.is_empty() {
            links.push(("\u{E80F}", "Halaman beranda", HOMEPAGE));
        }
        if self.set.ext_dev && !self.private {
            links.push(("\u{E7B8}", "Kemas ekstensi", PACK));
        }
        let about_rows = if unpacked && !source.is_empty() { 1 } else { 0 };
        // Đếm trước số hàng nút để chiều cao thẻ khớp nội dung.
        let (mut sim_x, mut sim_rows) = (x + s(22), 0);
        for (_, label, _) in &links {
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
            if sim_x + bw > x + w - s(16) && sim_x > x + s(22) {
                sim_x = x + s(22);
                sim_rows += 1;
            }
            sim_x += bw + s(10);
            sim_rows = sim_rows.max(1);
        }
        let about_body = about_rows * s(24) + if sim_rows == 0 { s(6) } else { (sim_rows - 1) * s(48) + s(58) };
        let mut cy = section(self, y, "Tentang ekstensi ini", about_body);
        if about_rows > 0 {
            c.text(tr("Folder sumber"), &rect(x + s(22), cy, s(150), s(24)), &self.fonts.small, k.dim, LEFT);
            c.text(&source, &RECT { left: x + s(176), top: cy, right: x + w - s(22), bottom: cy + s(24) }, &self.fonts.small, k.text, LEFT);
            cy += s(24);
        }
        let mut bx = x + s(22);
        let mut link_rows = 0;
        for (glyph, label, code) in links {
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
            if bx + bw > x + w - s(16) && bx > x + s(22) {
                bx = x + s(22);
                cy += s(48);
                link_rows += 1;
            }
            self.pill(&c, rect(bx, cy + s(6), bw, s(38)), glyph, label, Hit::Ext(i, code), false);
            bx += bw + s(10);
            link_rows = link_rows.max(1);
        }
        y = cy + if link_rows > 0 { s(58) } else { s(10) } + s(16);

        // Quyền: mô tả dễ hiểu, quyền thô (nhà phát triển), truy cập trang, riêng tư, tệp.
        let access_h = (info.access.len().max(1) as i32) * s(24);
        let raw_h = if self.set.ext_dev && !info.wants.is_empty() {
            c.para_height(&info.wants.join(", "), w - s(44), &self.fonts.small).min(s(66)) + s(26)
        } else {
            0
        };
        let sites_h = if site_access == crx::SITE_SPECIFIC {
            if sites.is_empty() { s(34) } else { (sites.len() as i32 - 1) * s(22) + s(34) }
        } else {
            0
        };
        let (mut sim_x, mut seg_rows) = (x + s(22), 1);
        for label in ["Saat diklik", "Pada situs tertentu", "Pada semua situs"] {
            let chip_w = c.text_width(tr(label), &self.fonts.semi) + s(30);
            if sim_x + chip_w > x + w - s(16) && sim_x > x + s(22) {
                sim_x = x + s(22);
                seg_rows += 1;
            }
            sim_x += chip_w + s(8);
        }
        let perm_body =
            access_h + raw_h + s(10) + s(30) + (seg_rows - 1) * s(42) + s(46) + s(16) + sites_h + s(128) + s(6);
        let mut cy = section(self, y, "Izin", perm_body);
        if info.access.is_empty() {
            c.text(tr("Ekstensi ini tidak meminta izin khusus."), &rect(x + s(22), cy, w - s(44), s(24)), &self.fonts.small, k.dim, LEFT);
            cy += s(24);
        } else {
            for line in &info.access {
                c.text("\u{E73E}", &rect(x + s(22), cy, s(20), s(24)), &self.fonts.icon, self.ac(), CENTER);
                c.text(line, &RECT { left: x + s(48), top: cy, right: x + w - s(22), bottom: cy + s(24) }, &self.fonts.small, k.text, LEFT);
                cy += s(24);
            }
        }
        if raw_h > 0 {
            cy += s(6);
            c.text(tr("Izin mentah"), &rect(x + s(22), cy, w - s(44), s(20)), &self.fonts.small, k.dim, LEFT);
            cy += s(20);
            c.para(&info.wants.join(", "), &RECT { left: x + s(22), top: cy, right: x + w - s(22), bottom: cy + raw_h - s(26) }, &self.fonts.small, lerp(k.dim, k.field, 0.2));
            cy += raw_h - s(26);
        }
        cy += s(10);
        c.text(tr("Akses situs"), &rect(x + s(22), cy, w - s(44), s(24)), &self.fonts.semi, k.text, LEFT);
        cy += s(30);
        let mut sx = x + s(22);
        for (mode, label, code) in [
            (crx::SITE_CLICK, "Saat diklik", SITE_CLICK),
            (crx::SITE_SPECIFIC, "Pada situs tertentu", SITE_SPECIFIC),
            (crx::SITE_ALL, "Pada semua situs", SITE_ALL),
        ] {
            let chip_w = c.text_width(tr(label), &self.fonts.semi) + s(30);
            if sx + chip_w > x + w - s(16) && sx > x + s(22) {
                sx = x + s(22);
                cy += s(42);
            }
            sx += self.ext_chip(&c, sx, cy, tr(label), site_access == mode, Hit::Ext(i, code)) + s(8);
        }
        cy += s(46);
        c.text(
            tr("Perubahan berlaku setelah mesin web dinyalakan ulang."),
            &rect(x + s(22), cy - s(8), w - s(44), s(20)),
            &self.fonts.small,
            k.dim,
            LEFT,
        );
        cy += s(16);
        if site_access == crx::SITE_SPECIFIC {
            if sites.is_empty() {
                c.text(tr("Belum ada situs yang diizinkan."), &rect(x + s(22), cy, w - s(220), s(22)), &self.fonts.small, k.dim, LEFT);
            } else {
                for site in &sites {
                    c.text(site, &RECT { left: x + s(22), top: cy, right: x + w - s(220), bottom: cy + s(22) }, &self.fonts.small, k.dim, LEFT);
                    cy += s(22);
                }
                cy -= s(22);
            }
            if !self.private {
                let label = "Ubah daftar situs";
                let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
                self.pill(&c, rect(x + w - s(22) - bw, cy - s(6), bw, s(36)), "\u{E70F}", label, Hit::Ext(i, SITE_EDIT), false);
            }
            cy += s(34);
        }
        // Hai công tắc kiểu Chrome: riêng tư và URL tệp.
        for (title, sub, value, code) in [
            ("Izinkan di jendela privat", "Hanya ekstensi yang diizinkan yang berjalan di jendela privat.", allow_private, ALLOW_PRIVATE),
            ("Izinkan akses ke URL berkas", "Ekstensi bisa membaca berkas file:// di komputer ini.", allow_file, ALLOW_FILE),
        ] {
            c.text(tr(title), &RECT { left: x + s(22), top: cy + s(4), right: x + w - s(90), bottom: cy + s(28) }, &self.fonts.semi, k.text, LEFT);
            c.text(tr(sub), &RECT { left: x + s(22), top: cy + s(28), right: x + w - s(90), bottom: cy + s(50) }, &self.fonts.small, k.dim, LEFT);
            self.ext_toggle(&c, rect(x + w - s(22) - s(46), cy + s(14), s(46), s(26)), value as u8 as f32, Hit::Ext(i, code));
            cy += s(64);
        }
        if self.private {
            c.text(
                tr("Kelola di jendela biasa untuk mengubah setelan ini."),
                &rect(x + s(22), cy - s(6), w - s(44), s(22)),
                &self.fonts.small,
                k.dim,
                LEFT,
            );
        }
        y = cy + s(24);

        // Phím tắt của tiện ích này.
        let cmd_h = if info.commands.is_empty() { s(24) } else { info.commands.len() as i32 * s(30) };
        let mut cy = section(self, y, "Pintasan papan ketik", cmd_h + s(52));
        if info.commands.is_empty() {
            c.text(tr("Ekstensi ini tidak punya pintasan papan ketik."), &rect(x + s(22), cy, w - s(44), s(24)), &self.fonts.small, k.dim, LEFT);
            cy += s(24);
        } else {
            for (name, key, desc) in &info.commands {
                let label = if desc.is_empty() { name.clone() } else { desc.clone() };
                c.text(&label, &RECT { left: x + s(22), top: cy, right: x + w - s(240), bottom: cy + s(30) }, &self.fonts.small, k.text, LEFT);
                let key_text = if key.is_empty() { tr("Belum ditetapkan").to_string() } else { key.clone() };
                let kw = c.text_width(&key_text, &self.fonts.semi) + s(26);
                let kr = rect(x + w - s(22) - kw, cy + s(2), kw, s(26));
                c.round(&kr, s(8), op(k.page));
                c.text(&key_text, &kr, &self.fonts.semi, if key.is_empty() { k.dim } else { k.text }, CENTER);
                cy += s(30);
            }
        }
        let label = "Semua pintasan papan ketik";
        let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
        self.pill(&c, rect(x + s(22), cy + s(8), bw, s(38)), "\u{E765}", label, Hit::Ext(0, SHORTCUTS), false);
        y = cy + s(62) + s(16);

        // Kiểm tra (inspect).
        let note = tr("Tekan F12 di tab itu untuk membuka DevTools. Service worker tidak bisa diperiksa langsung di Aura; yang dibuka adalah kode sumbernya.");
        let note_h = c.para_height(note, w - s(44), &self.fonts.small).min(s(52));
        let mut cy = section(self, y, "Periksa tampilan", s(52) + note_h + s(10));
        let mut bx = x + s(22);
        for (glyph, label, code) in [("\u{E890}", "Buka halaman ekstensi", INSPECT), ("\u{E943}", "Service worker", INSPECT_SW)] {
            if code == INSPECT_SW && info.bg.is_empty() {
                continue;
            }
            let bw = c.text_width(tr(label), &self.fonts.semi) + s(58);
            self.pill(&c, rect(bx, cy + s(4), bw, s(38)), glyph, label, Hit::Ext(i, code), false);
            bx += bw + s(10);
        }
        cy += s(52);
        c.para(note, &RECT { left: x + s(22), top: cy, right: x + w - s(22), bottom: cy + note_h }, &self.fonts.small, k.dim);
        y = cy + note_h + s(30);
        self.scroll_max = (y + self.scroll - area.bottom).max(0);
        if t < 1.0 {
            c.shade(&rect(x, area.top, w, area.bottom - area.top), (((1.0 - t) * 120.0) as u32) << 24 | (k.page & 0xffffff));
        }
    }

    fn paint_ext_shortcuts(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(880).min(area.right - s(40)).max(s(320));
        let elapsed = self.ext_born.elapsed().as_secs_f32();
        let t = super::ui::ease_out(elapsed / 0.30);
        let x = (area.right - w) / 2 + ((1.0 - t) * s(22) as f32) as i32;
        let mut y = area.top + s(20) - self.scroll;
        let bw = c.text_width(tr("Kembali"), &self.fonts.semi) + s(58);
        self.pill(&c, rect(x, y, bw, s(38)), "\u{E72B}", "Kembali", Hit::Ext(0, BACK), false);
        y += s(52);
        let hero = rect(x, y, w, s(104));
        self.hero(&c, hero, tr("Pintasan papan ketik"), tr("Pintasan dari semua ekstensi yang terpasang"), "\u{E765}");
        y += s(120);
        let groups: Vec<(usize, String, Vec<(String, String, String)>)> = self
            .live_exts()
            .filter(|(_, e)| !e.info.commands.is_empty())
            .map(|(i, e)| (i, e.info.name.clone(), e.info.commands.clone()))
            .collect();
        if groups.is_empty() {
            self.empty(&c, rect(x, y, w, s(160)), "\u{E765}", tr("Belum ada ekstensi dengan pintasan papan ketik."));
            self.scroll_max = (y + s(180) + self.scroll - area.bottom).max(0);
            return;
        }
        for (i, name, commands) in groups {
            let h = s(56) + commands.len() as i32 * s(32) + s(12);
            let r = rect(x, y, w, h);
            if r.top <= area.bottom && r.bottom >= area.top {
                self.card(&c, &r, self.glow(Hit::Ext(i, DETAILS)));
                self.hits.push((r, Hit::Ext(i, DETAILS)));
                match &self.exts[i].icon {
                    Some(m) => c.image_round(m, &rect(x + s(20), y + s(16), s(32), s(32)), s(8)),
                    None => self.chip(&c, x + s(20), y + s(32), s(32), "\u{EA86}"),
                }
                c.text(&name, &RECT { left: x + s(66), top: y + s(16), right: x + w - s(22), bottom: y + s(48) }, &self.fonts.bold, k.text, LEFT);
                let mut cy = y + s(56);
                for (cmd, key, desc) in &commands {
                    let label = if desc.is_empty() { cmd.clone() } else { desc.clone() };
                    c.text(&label, &RECT { left: x + s(22), top: cy, right: x + w - s(240), bottom: cy + s(32) }, &self.fonts.small, k.text, LEFT);
                    let key_text = if key.is_empty() { tr("Belum ditetapkan").to_string() } else { key.clone() };
                    let kw = c.text_width(&key_text, &self.fonts.semi) + s(26);
                    let kr = rect(x + w - s(22) - kw, cy + s(3), kw, s(26));
                    c.round(&kr, s(8), op(k.page));
                    c.text(&key_text, &kr, &self.fonts.semi, if key.is_empty() { k.dim } else { k.text }, CENTER);
                    cy += s(32);
                }
            }
            y += h + s(14);
        }
        self.scroll_max = (y + s(10) + self.scroll - area.bottom).max(0);
        if t < 1.0 {
            c.shade(&rect(x, area.top, w, area.bottom - area.top), (((1.0 - t) * 120.0) as u32) << 24 | (k.page & 0xffffff));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loc_va_tim_kiem() {
        assert!(ext_matches("Chặn Quảng Cáo", "Mô tả", "abcd", true, 0, ""));
        assert!(ext_matches("Chặn Quảng Cáo", "", "abcd", true, 1, "chan quang"));
        assert!(!ext_matches("Chặn Quảng Cáo", "", "abcd", true, 2, ""));
        assert!(!ext_matches("Chặn Quảng Cáo", "", "abcd", false, 1, ""));
        assert!(ext_matches("uBlock", "ad blocker", "ddkjiahejlhfcafbddmgiahcphecmpfh", false, 2, "ddkj"));
        assert!(!ext_matches("uBlock", "ad blocker", "ddkj", true, 0, "khong co"));
        assert_eq!(fmt_size(512), "512 B");
        assert_eq!(fmt_size(2048), "2 KB");
        assert_eq!(fmt_size(5_242_880), "5.0 MB");
    }

    #[test]
    fn du_lieu_cu_van_doc_duoc() {
        // ekstensi.json từ bản cũ không có các trường mới: mặc định an toàn.
        let old: Vec<Saved> = serde_json::from_str(r#"[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","on":true}]"#).unwrap();
        let s = &old[0];
        assert!(s.pin && !s.gone && s.site_access == crx::SITE_ALL && s.sites.is_empty());
        assert!(!s.allow_private && !s.allow_file && !s.unpacked && s.source.is_empty());
    }
}
