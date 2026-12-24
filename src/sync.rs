//! Sinkronisasi data (bookmark, pengaturan, riwayat) lewat Google Drive appDataFolder.
//! Satu berkas `aura-sync.json` di Drive. Versi Drive yang lebih baru dipakai, tetapi bookmark dan
//! riwayat yang belum sempat terkirim dari perangkat ini digabungkan dulu, tidak ditimpa.
use super::*;
use super::aurasync::{self, Remote};
use crate::store::{self, Bookmark, Settings, Visit, ENGINES};
use crate::{engine, google, lang};

/// Berkas yang ikut disinkron. Sesi, jendela, dan unduhan tidak ikut: itu khas per-perangkat.
/// Ekstensi juga tidak: daftarnya tanpa folder ekstensinya akan dibaca sebagai "sudah dihapus".
const SYNC_FILES: &[&str] = &["bookmark.json", "pengaturan.json", "riwayat.json"];
/// Aura Sync thêm phiên tab (tab đang mở) để thiết bị khác xem được và
/// danh sách đọc sau. Mật khẩu không nằm trong danh sách tệp này: nó đi
/// qua mục ảo `mat-khau-sync.json` chỉ khi người dùng bật pw_sync, và chỉ
/// trong gói Aura Sync mã hóa đầu cuối (không bao giờ qua Google Drive).
const AURA_FILES: &[&str] = &["bookmark.json", "pengaturan.json", "riwayat.json", "sesi.json", "doc-sau.json"];
const PW_SYNC_KEY: &str = "mat-khau-sync.json";
const SYNC_NAME: &str = "aura-sync.json";

pub enum SyncMsg {
    /// Data lebih baru ada di Drive: (stempel waktu, isi berkas). Diterapkan di thread utama.
    Pulled(u64, serde_json::Value),
    /// Data lokal didorong ke Drive: (stempel waktu, sidik jari).
    Pushed(u64, u64),
    UpToDate,
    Failed(String),
    /// Aura Sync: (phiên bản máy chủ, nội dung đã giải mã).
    AuraPulled(u64, serde_json::Value),
    AuraPushed(u64, u64),
    AuraUpToDate,
    AuraFailed(String),
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Marker {
    updated_at: u64,
    hash: u64,
}

/// Sidik jari isi semua berkas sync (untuk mendeteksi perubahan tanpa melacak tiap simpan).
fn hash_files(dir: &std::path::Path) -> u64 {
    hash_of(dir, SYNC_FILES)
}

/// Sidik jari Aura Sync gồm cả gói mật khẩu (khi bật pw_sync) để đổi mật
/// khẩu cũng kích hoạt một lượt đẩy.
fn aura_hash(dir: &std::path::Path, pw: &Option<serde_json::Value>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    hash_of(dir, AURA_FILES).hash(&mut h);
    if let Some(pw) = pw {
        pw.to_string().hash(&mut h);
    }
    h.finish()
}

fn hash_of(dir: &std::path::Path, files: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for name in files {
        name.hash(&mut h);
        std::fs::read(dir.join(name)).unwrap_or_default().hash(&mut h);
    }
    h.finish()
}

/// Bookmark Drive ditambah milik perangkat ini yang belum ada di sana.
fn merge_marks(mut remote: Vec<Bookmark>, local: &[Bookmark]) -> Vec<Bookmark> {
    for b in local {
        if !remote.iter().any(|r| r.url == b.url) {
            remote.push(b.clone());
        }
    }
    remote
}

/// Gabungan riwayat urut waktu tanpa kunjungan kembar, dibatasi `HISTORY_MAX` yang terbaru.
pub(super) fn merge_history(mut remote: Vec<Visit>, local: &[Visit]) -> Vec<Visit> {
    remote.extend_from_slice(local);
    remote.sort_by(|a, b| (a.time, &a.url).cmp(&(b.time, &b.url)));
    remote.dedup_by(|a, b| a.time == b.time && a.url == b.url);
    let extra = remote.len().saturating_sub(HISTORY_MAX);
    remote.drain(..extra);
    remote
}

impl App {
    /// Muat refresh token terenkripsi + penanda sync dari disk (saat mulai).
    pub(super) fn load_sync(&mut self) {
        if self.private {
            return;
        }
        self.refresh = std::fs::read(self.dir.join("akun-token"))
            .ok()
            .and_then(|b| store::unprotect(&b))
            .and_then(|b| String::from_utf8(b).ok());
        let m: Marker = store::load(&self.dir, "sync.json").unwrap_or_default();
        self.synced_at = m.updated_at;
        self.sync_hash = m.hash;
        self.aura_code = std::fs::read(self.dir.join("aura-sync-code"))
            .ok()
            .and_then(|b| store::unprotect(&b))
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|c| aurasync::normalize_code(&c));
        let m: Marker = store::load(&self.dir, "aura-sync.json").unwrap_or_default();
        self.aura_version = m.updated_at;
        self.aura_hash = m.hash;
    }

    fn save_aura_marker(&mut self) {
        let m = Marker { updated_at: self.aura_version, hash: self.aura_hash };
        store::save(&self.dir, "aura-sync.json", &m);
    }

    pub(super) fn sync_server(&self) -> String {
        let s = self.set.sync_server.trim();
        if s.is_empty() { aurasync::DEFAULT_SERVER.into() } else { s.into() }
    }

    /// Bật Aura Sync với mã cho trước (mới tạo hoặc nhập từ thiết bị khác).
    pub(super) fn enable_aura_sync(&mut self, code: String) {
        if self.private {
            return;
        }
        if let Some(enc) = store::protect(code.as_bytes()) {
            let _ = std::fs::write(self.dir.join("aura-sync-code"), enc);
        }
        self.aura_code = Some(code);
        self.aura_version = 0;
        self.aura_hash = 0;
        self.set.aura_sync = true;
        self.save_settings();
        self.last_sync = None;
        self.start_aura_sync();
    }

    pub(super) fn disable_aura_sync(&mut self) {
        self.aura_code = None;
        self.aura_version = 0;
        self.aura_hash = 0;
        self.aura_state = 0;
        self.set.aura_sync = false;
        let _ = std::fs::remove_file(self.dir.join("aura-sync-code"));
        let _ = std::fs::remove_file(self.dir.join("aura-sync.json"));
        self.save_settings();
    }

    /// Gói mật khẩu để đồng bộ, chỉ khi người dùng đã bật pw_sync.
    fn pw_sync_export(&self) -> Option<serde_json::Value> {
        (self.set.pw_sync && !self.private).then(|| self.vault.sync_export())
    }

    fn aura_hash_now(&self) -> u64 {
        aura_hash(&self.dir, &self.pw_sync_export())
    }

    pub(super) fn start_aura_sync(&mut self) {
        let Some(code) = self.aura_code.clone().filter(|_| self.set.aura_sync) else { return };
        if self.private || self.syncing.is_some() {
            return;
        }
        self.save_all();
        let (tx, rx) = std::sync::mpsc::channel();
        self.syncing = Some(rx);
        self.aura_state = 1;
        let (dir, server, version, hash, hwnd) =
            (self.dir.clone(), self.sync_server(), self.aura_version, self.aura_hash, self.hwnd.0 as isize);
        let pw = self.pw_sync_export();
        std::thread::spawn(move || {
            let msg = run_aura_sync(&server, &code, &dir, version, hash, pw);
            let _ = tx.send(msg);
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_SYNC, WPARAM(0), LPARAM(0)) };
        });
    }

    /// Lệnh gõ ở thanh địa chỉ: `sync:XXXX-...` để nhập mã từ thiết bị khác.
    pub(super) fn typed_sync(&mut self, t: &str) -> bool {
        let Some(v) = t.trim().strip_prefix("sync:") else { return false };
        match aurasync::normalize_code(v) {
            Some(code) => {
                self.enable_aura_sync(code);
                self.section = 6;
                self.open_page(Page::Settings);
                self.modals.push(Modal::Msg(tr("Aura Sync đã bật. Dấu trang, lịch sử, cài đặt và tab đang mở sẽ đồng bộ mã hóa đầu cuối.").into()));
            }
            None => self.modals.push(Modal::Msg(tr("Mã đồng bộ gồm 32 ký tự, dạng XXXX-XXXX-... Hãy kiểm tra lại.").into())),
        }
        self.typed = false;
        self.shown_url.1 = "\0".into();
        true
    }

    /// Simpan refresh token terenkripsi (DPAPI). Dipanggil setelah login berhasil.
    pub(super) fn save_refresh(&mut self, refresh: &str) {
        if refresh.is_empty() || self.private {
            return;
        }
        if let Some(enc) = store::protect(refresh.as_bytes()) {
            let _ = std::fs::write(self.dir.join("akun-token"), enc);
            self.refresh = Some(refresh.into());
        }
    }

    /// Lupakan sync (saat logout): token + penanda dihapus. Berkas sync di Drive dibiarkan.
    pub(super) fn forget_sync(&mut self) {
        self.refresh = None;
        self.synced_at = 0;
        self.sync_hash = 0;
        self.sync_state = 0;
        self.syncing = None; // hasil sync yang masih berjalan milik akun lama, jangan dipakai
        self.last_sync = None;
        let _ = std::fs::remove_file(self.dir.join("akun-token"));
        let _ = std::fs::remove_file(self.dir.join("sync.json"));
    }

    fn save_marker(&mut self) {
        let m = Marker { updated_at: self.synced_at, hash: self.sync_hash };
        store::save(&self.dir, "sync.json", &m);
    }

    /// Mulai sinkronisasi di latar belakang, bila sudah login dan tidak ada yang sedang jalan.
    pub(super) fn start_sync(&mut self) {
        let Some(refresh) = self.refresh.clone().filter(|_| self.set.drive_sync) else { return };
        if self.private || self.syncing.is_some() {
            return;
        }
        let Some(cfg) = google::config(&self.dir) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        self.syncing = Some(rx);
        self.sync_state = 1;
        let (dir, synced_at, sync_hash, hwnd) =
            (self.dir.clone(), self.synced_at, self.sync_hash, self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let msg = run_sync(&cfg, &refresh, &dir, synced_at, sync_hash);
            let _ = tx.send(msg);
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_SYNC, WPARAM(0), LPARAM(0)) };
        });
    }

    /// Dipanggil berkala (dari tick): dorong perubahan / tarik yang baru, tiap beberapa menit.
    pub(super) fn maybe_sync(&mut self) {
        if self.syncing.is_some() {
            return;
        }
        let drive = self.set.drive_sync && self.refresh.is_some();
        let aura = self.set.aura_sync && self.aura_code.is_some();
        if !drive && !aura {
            return;
        }
        if self.last_sync.is_none_or(|t| t.elapsed() > Duration::from_secs(180)) {
            self.last_sync = Some(Instant::now());
            if aura {
                self.start_aura_sync();
            } else {
                self.start_sync();
            }
        }
    }

    pub(super) fn sync_done(&mut self) {
        let Some(msg) = self.syncing.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.syncing = None;
        match msg {
            SyncMsg::Pulled(at, files) => {
                self.sync_state = if self.apply_remote(at, &files, false) { 2 } else { 3 };
            }
            SyncMsg::Pushed(at, h) => {
                self.synced_at = at;
                self.sync_hash = h;
                self.sync_state = 2;
                self.save_marker();
            }
            SyncMsg::UpToDate => self.sync_state = 2,
            SyncMsg::Failed(_e) => self.sync_state = 3,
            SyncMsg::AuraPulled(version, files) => {
                let dirty = self.aura_hash_now() != self.aura_hash;
                if self.apply_remote(version, &files, true) {
                    self.aura_version = version;
                    // Đã gộp dữ liệu local chưa gửi: đẩy lại ở lượt kế.
                    self.aura_hash = if dirty { 0 } else { self.aura_hash_now() };
                    if dirty {
                        self.last_sync = None;
                    }
                    self.save_aura_marker();
                    self.aura_state = 2;
                } else {
                    self.aura_state = 3;
                }
            }
            SyncMsg::AuraPushed(version, h) => {
                self.aura_version = version;
                self.aura_hash = h;
                self.aura_state = 2;
                self.save_aura_marker();
            }
            SyncMsg::AuraUpToDate => self.aura_state = 2,
            SyncMsg::AuraFailed(_e) => self.aura_state = 3,
        }
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Terapkan data dari Drive. Bagian yang hilang atau tidak terbaca dilewati, bukan mengosongkan data.
    fn apply_remote(&mut self, at: u64, files: &serde_json::Value, aura: bool) -> bool {
        fn part<T: serde::de::DeserializeOwned>(files: &serde_json::Value, name: &str) -> Option<T> {
            serde_json::from_value(files.get(name)?.clone()).ok()
        }
        self.save_all(); // riwayat terbaru mungkin masih di memori saja
        let dirty = if aura { self.aura_hash_now() != self.aura_hash } else { hash_files(&self.dir) != self.sync_hash };
        let mut ok = true;
        if let Some(v) = part::<Vec<Bookmark>>(files, "bookmark.json") {
            self.marks = if dirty { merge_marks(v, &self.marks) } else { v };
            ok &= store::save(&self.dir, "bookmark.json", &self.marks);
        }
        if let Some(v) = part::<Vec<Visit>>(files, "riwayat.json") {
            self.history = if dirty { merge_history(v, &self.history) } else { v };
            ok &= store::save(&self.dir, "riwayat.json", &self.history);
        }
        if let Some(mut set) = part::<Settings>(files, "pengaturan.json") {
            // Gambar wallpaper sendiri hanya ada di perangkat pembuatnya.
            if set.wallpaper.starts_with("file:") || self.set.wallpaper.starts_with("file:") {
                set.wallpaper = self.set.wallpaper.clone();
            }
            set.welcomed |= self.set.welcomed;
            // Pilihan per perangkat, tidak ikut perangkat lain.
            (set.drive_sync, set.ram_cache) = (self.set.drive_sync, self.set.ram_cache);
            (set.aura_sync, set.sync_server) = (self.set.aura_sync, self.set.sync_server.clone());
            // Lựa chọn đồng bộ mật khẩu là của từng máy, không theo máy khác.
            set.pw_sync = self.set.pw_sync;
            self.use_settings(set);
            ok &= store::save(&self.dir, "pengaturan.json", &self.set);
        }
        // Danh sách đọc sau + mật khẩu chỉ qua Aura Sync (E2E), không qua Drive.
        if aura {
            if let Some(v) = part::<Vec<store::ReadingItem>>(files, "doc-sau.json") {
                self.reading = store::reading_merge(v, &self.reading);
                ok &= store::save(&self.dir, "doc-sau.json", &self.reading);
            }
            if self.set.pw_sync {
                if let Some(pw) = files.get(PW_SYNC_KEY) {
                    self.vault.sync_merge(pw, store::now());
                }
            }
        }
        // Tab đang mở của thiết bị khác: lưu riêng để xem, không thay phiên của máy này.
        if let Some(tabs) = files.get("sesi.json") {
            let _ = store::save(&self.dir, "tabs-thiet-bi-khac.json", tabs);
        }
        self.load_icons();
        if !ok {
            return false; // penanda tidak dimajukan, jadi tarikan ini diulang nanti
        }
        if !aura {
            self.synced_at = at;
            // Hasil gabungan belum ada di Drive: sidik 0 membuatnya didorong pada tick berikutnya.
            self.sync_hash = if dirty { 0 } else { hash_files(&self.dir) };
            if dirty {
                self.last_sync = None;
            }
            self.save_marker();
        }
        true
    }

    /// Pakai pengaturan baru, meniru langkah App::new.
    fn use_settings(&mut self, mut set: Settings) {
        set.sleep_secs = set.sleep_secs.clamp(5, 3600);
        set.burn_min = set.burn_min.clamp(1, 240);
        set.engine = set.engine.min(ENGINES.len() - 1);
        engine::ADBLOCK.set(set.adblock);
        engine::set_pw_cfg(set.pw_offer && !self.private, set.pw_autofill && !self.private);
        lang::set(set.lang);
        engine::set_translate_cfg(&set.tr_lang, set.tr_quick);
        self.tog = [set.adblock, set.bookmark_bar, set.restore, set.live_wall, set.updates, set.side_tabs, set.ram_cache, set.drive_sync, set.bar_home, set.side_slim]
            .map(|b| b as u8 as f32);
        self.set = set;
        self.set_edit_font();
        self.apply_mode();
    }
}

/// Logika sinkronisasi; berjalan di thread terpisah dan tidak menyentuh state App.
fn run_sync(cfg: &google::Config, refresh: &str, dir: &std::path::Path, synced_at: u64, sync_hash: u64) -> SyncMsg {
    let token = match google::access_from_refresh(cfg, refresh) {
        Ok(t) => t,
        Err(e) => return SyncMsg::Failed(e),
    };
    let remote = match google::drive_download(&token, SYNC_NAME) {
        Ok(r) => r,
        Err(e) => return SyncMsg::Failed(e),
    };
    let remote_val: Option<serde_json::Value> = remote.as_deref().and_then(|b| serde_json::from_slice(b).ok());
    let remote_at = remote_val.as_ref().and_then(|v| v.get("updated_at")?.as_u64()).unwrap_or(0);

    // Tarik: versi di Drive lebih baru dari yang kita tahu.
    if remote_at > synced_at {
        let files = remote_val.and_then(|mut v| Some(v.get_mut("files")?.take())).unwrap_or_default();
        return SyncMsg::Pulled(remote_at, files);
    }

    // Dorong: isi lokal berubah sejak dorong terakhir, atau Drive masih kosong.
    let local_hash = hash_files(dir);
    if local_hash != sync_hash || remote.is_none() {
        let now = store::now().max(remote_at + 1);
        let mut files = serde_json::Map::new();
        for name in SYNC_FILES {
            if let Ok(raw) = std::fs::read(dir.join(name)) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                    files.insert((*name).into(), v);
                }
            }
        }
        let blob = serde_json::json!({ "updated_at": now, "files": files });
        let Ok(bytes) = serde_json::to_vec(&blob) else { return SyncMsg::Failed("serialisasi".into()) };
        return match google::drive_upload(&token, SYNC_NAME, &bytes) {
            Ok(()) => SyncMsg::Pushed(now, local_hash),
            Err(e) => SyncMsg::Failed(e),
        };
    }
    SyncMsg::UpToDate
}

/// Aura Sync: kéo bản mã, giải mã tại máy; đẩy khi local đổi. Máy chủ chỉ thấy bản mã.
fn run_aura_sync(
    server: &str,
    code: &str,
    dir: &std::path::Path,
    version: u64,
    hash: u64,
    pw: Option<serde_json::Value>,
) -> SyncMsg {
    let k = aurasync::keys(code);
    let remote = match aurasync::pull(server, &k) {
        Ok(r) => r,
        Err(e) => return SyncMsg::AuraFailed(e),
    };
    let (remote_version, remote_files) = match &remote {
        Remote::Empty => (0, None),
        Remote::Data(v, plain) => {
            let val: Option<serde_json::Value> = serde_json::from_slice(plain).ok();
            (*v, val.and_then(|mut x| x.get_mut("files").map(|f| f.take())))
        }
    };
    if remote_version > version {
        return SyncMsg::AuraPulled(remote_version, remote_files.unwrap_or_default());
    }
    let local_hash = aura_hash(dir, &pw);
    if local_hash == hash && remote_version > 0 {
        return SyncMsg::AuraUpToDate;
    }
    let mut files = serde_json::Map::new();
    for name in AURA_FILES {
        if let Ok(raw) = std::fs::read(dir.join(name)) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                files.insert((*name).into(), v);
            }
        }
    }
    match &pw {
        // Gói mật khẩu dạng rõ chỉ tồn tại trong bộ nhớ và trong bản mã E2E.
        Some(pw) => {
            files.insert(PW_SYNC_KEY.into(), pw.clone());
        }
        // Máy này chưa bật đồng bộ mật khẩu: giữ nguyên gói của máy khác
        // trong bản đẩy, không xóa mất mật khẩu đã đồng bộ của họ.
        None => {
            if let Some(old) = remote_files.as_ref().and_then(|f| f.get(PW_SYNC_KEY)) {
                files.insert(PW_SYNC_KEY.into(), old.clone());
            }
        }
    }
    let blob = serde_json::json!({ "updated_at": store::now(), "files": files });
    let Ok(bytes) = serde_json::to_vec(&blob) else { return SyncMsg::AuraFailed("serialisasi".into()) };
    match aurasync::push(server, &k, remote_version, &bytes) {
        Ok(v) => SyncMsg::AuraPushed(v, local_hash),
        // Thiết bị khác vừa đẩy trước: kéo về gộp, lượt sau đẩy lại.
        Err(e) if e.starts_with("409:") => match aurasync::pull(server, &k) {
            Ok(Remote::Data(v, plain)) => {
                let files = serde_json::from_slice::<serde_json::Value>(&plain)
                    .ok()
                    .and_then(|mut x| x.get_mut("files").map(|f| f.take()))
                    .unwrap_or_default();
                SyncMsg::AuraPulled(v, files)
            }
            _ => SyncMsg::AuraFailed(e),
        },
        Err(e) => SyncMsg::AuraFailed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gabung_tanpa_kehilangan() {
        let b = |u: &str| Bookmark { url: u.into(), title: u.into(), ..Default::default() };
        let m = merge_marks(vec![b("https://a"), b("https://b")], &[b("https://b"), b("https://c")]);
        assert_eq!(m.iter().map(|x| x.url.as_str()).collect::<Vec<_>>(), ["https://a", "https://b", "https://c"]);

        let v = |u: &str, time| Visit { url: u.into(), title: String::new(), time };
        let h = merge_history(vec![v("x", 1), v("y", 5)], &[v("y", 5), v("z", 3)]);
        assert_eq!(h.iter().map(|x| (x.url.as_str(), x.time)).collect::<Vec<_>>(), [("x", 1), ("z", 3), ("y", 5)]);

        let many: Vec<Visit> = (0..HISTORY_MAX as u64 + 10).map(|t| v("q", t)).collect();
        let h = merge_history(many, &[]);
        assert_eq!((h.len(), h[0].time), (HISTORY_MAX, 10));
    }
}
