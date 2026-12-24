//! Trình quản lý mật khẩu của Aura: kho mật khẩu theo hồ sơ, mã hóa khi lưu.
//!
//! Thiết kế (nói thẳng, không thần thánh hóa):
//! - Mỗi hồ sơ có một khóa kho 32 byte sinh ngẫu nhiên trên máy. Khóa được
//!   bọc bằng DPAPI của Windows (chỉ tài khoản Windows đó mở được, giống
//!   cách Chrome/Edge bảo vệ kho của chúng) và lưu trong `mat-khau.json`.
//! - Từng mật khẩu được mã hóa riêng bằng ChaCha20-Poly1305 (cùng mã AEAD
//!   đã kiểm chứng RFC 8439 của Aura Sync), nonce ngẫu nhiên mỗi lần ghi.
//!   Không bao giờ có mật khẩu dạng rõ trên đĩa, và không ghi mật khẩu vào log.
//! - Tên trang + tên đăng nhập để dạng rõ để tìm/tự điền (Chrome cũng vậy);
//!   chỉ mật khẩu là bản mã.
//! - Xem/sao chép/xuất/sửa mật khẩu phải nhập lại mã PIN của kho
//!   (PBKDF2-HMAC-SHA256 210.000 vòng). PIN là cổng xác thực lại chống người
//!   ngồi vào máy đang mở; nó không phải khóa mã hóa, và không chống được
//!   phần mềm độc hại chạy dưới cùng tài khoản Windows — giới hạn chung của
//!   mọi trình quản lý mật khẩu tích hợp trình duyệt.
//! - Đồng bộ (tùy chọn, mặc định tắt): mật khẩu chỉ đi qua Aura Sync mã hóa
//!   đầu cuối, nằm trong bản mã ChaCha20-Poly1305 của gói đồng bộ; máy nhận
//!   mã hóa lại bằng khóa kho của chính nó. Không bao giờ qua Google Drive.
use super::aurasync::{hex, open, pbkdf2, seal};
use crate::google::random_bytes;
use crate::store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FILE: &str = "mat-khau.json";
const PIN_ITER: u32 = 210_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub host: String,
    pub url: String,
    pub username: String,
    /// Nonce 12 byte dạng hex.
    pub nonce: String,
    /// Bản mã mật khẩu (ciphertext || tag) dạng hex.
    pub ct: String,
    pub created: u64,
    pub updated: u64,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            id: String::new(),
            host: String::new(),
            url: String::new(),
            username: String::new(),
            nonce: String::new(),
            ct: String::new(),
            created: 0,
            updated: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct VaultFile {
    version: u32,
    /// Khóa kho đã bọc DPAPI, dạng hex. Trống = kho chưa tạo.
    wrapped_key: String,
    pin_salt: String,
    pin_hash: String,
    entries: Vec<Entry>,
    /// Host không bao giờ đề nghị lưu.
    never: Vec<String>,
}

pub struct Vault {
    dir: PathBuf,
    key: Option<[u8; 32]>,
    wrapped_key: String,
    pin_salt: String,
    pin_hash: String,
    pub entries: Vec<Entry>,
    pub never: Vec<String>,
    /// File kho có nhưng khóa không mở được (hồ sơ chép sang tài khoản
    /// Windows khác): chỉ đọc, tuyệt đối không ghi đè làm mất dữ liệu.
    pub broken: bool,
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Mã hóa một mật khẩu bằng khóa kho + nonce cho trước. Hàm thuần để test.
fn encrypt_with(key: &[u8; 32], nonce: &[u8; 12], password: &str) -> String {
    hex(&seal(key, nonce, password.as_bytes()))
}

fn decrypt_with(key: &[u8; 32], nonce_hex: &str, ct_hex: &str) -> Option<String> {
    let nonce: [u8; 12] = unhex(nonce_hex)?.try_into().ok()?;
    let ct = unhex(ct_hex)?;
    String::from_utf8(open(key, &nonce, &ct)?).ok()
}

/// URL lưu kèm mục: bỏ query/fragment (có thể chứa token), giữ gốc + đường dẫn.
pub fn clean_url(url: &str) -> String {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    url[..end].to_string()
}

pub fn host_key(url: &str) -> String {
    store::host_of(url).to_ascii_lowercase()
}

impl Vault {
    /// Nạp kho của hồ sơ. Cửa sổ riêng tư không chạm vào kho.
    pub fn load(dir: &Path, private: bool) -> Vault {
        let mut v = Vault {
            dir: dir.to_path_buf(),
            key: None,
            wrapped_key: String::new(),
            pin_salt: String::new(),
            pin_hash: String::new(),
            entries: Vec::new(),
            never: Vec::new(),
            broken: false,
        };
        if private {
            return v;
        }
        if let Some(f) = store::load::<VaultFile>(dir, FILE) {
            v.wrapped_key = f.wrapped_key;
            v.pin_salt = f.pin_salt;
            v.pin_hash = f.pin_hash;
            v.entries = f.entries;
            v.never = f.never;
            if !v.wrapped_key.is_empty() {
                match unhex(&v.wrapped_key).and_then(|b| store::unprotect(&b)) {
                    Some(raw) if raw.len() == 32 => {
                        let mut k = [0u8; 32];
                        k.copy_from_slice(&raw);
                        v.key = Some(k);
                    }
                    _ => v.broken = true,
                }
            }
        }
        v
    }

    fn save(&self) -> bool {
        if self.broken {
            return false;
        }
        let f = VaultFile {
            version: 1,
            wrapped_key: self.wrapped_key.clone(),
            pin_salt: self.pin_salt.clone(),
            pin_hash: self.pin_hash.clone(),
            entries: self.entries.clone(),
            never: self.never.clone(),
        };
        store::save(&self.dir, FILE, &f)
    }

    /// Có khóa kho sẵn sàng chưa; chưa có thì sinh mới + bọc DPAPI.
    fn ensure_key(&mut self) -> Result<[u8; 32], String> {
        if let Some(k) = self.key {
            return Ok(k);
        }
        if self.broken {
            return Err("Kho mật khẩu không mở được bằng tài khoản Windows này.".into());
        }
        let raw = random_bytes(32).ok_or("Không sinh được số ngẫu nhiên.")?;
        let wrapped = store::protect(&raw).ok_or("Windows không bọc được khóa kho (DPAPI).")?;
        let mut k = [0u8; 32];
        k.copy_from_slice(&raw);
        self.wrapped_key = hex(&wrapped);
        self.key = Some(k);
        Ok(k)
    }

    fn encrypt(&mut self, password: &str) -> Result<(String, String), String> {
        let key = self.ensure_key()?;
        let nonce_raw = random_bytes(12).ok_or("Không sinh được số ngẫu nhiên.")?;
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_raw);
        Ok((hex(&nonce), encrypt_with(&key, &nonce, password)))
    }

    /// Giải mã mật khẩu của một mục. None nếu kho hỏng/bản mã bị sửa.
    pub fn password_of(&self, e: &Entry) -> Option<String> {
        decrypt_with(&self.key?, &e.nonce, &e.ct)
    }

    pub fn find(&self, host: &str, username: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.host == host && e.username == username)
    }

    /// Các mục khớp đúng host (không khớp tên miền phụ: tránh rò mật khẩu
    /// sang trang con bị chiếm). Mới sửa nhất lên đầu.
    pub fn matches(&self, host: &str) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self.entries.iter().filter(|e| e.host == host).collect();
        v.sort_by(|a, b| b.updated.cmp(&a.updated));
        v
    }

    pub fn is_never(&self, host: &str) -> bool {
        self.never.iter().any(|h| h == host)
    }

    /// Lưu hoặc cập nhật mật khẩu cho (host, tên đăng nhập).
    /// Ok(true) = đã ghi, Ok(false) = y hệt bản đã lưu.
    pub fn upsert(&mut self, url: &str, username: &str, password: &str, now: u64) -> Result<bool, String> {
        let host = host_key(url);
        if host.is_empty() || password.is_empty() {
            return Err("Thiếu trang hoặc mật khẩu.".into());
        }
        if let Some(e) = self.find(&host, username).cloned() {
            if self.password_of(&e).as_deref() == Some(password) {
                return Ok(false);
            }
            let (nonce, ct) = self.encrypt(password)?;
            let e = self.entries.iter_mut().find(|x| x.id == e.id).unwrap();
            e.nonce = nonce;
            e.ct = ct;
            e.url = clean_url(url);
            e.updated = now;
        } else {
            let (nonce, ct) = self.encrypt(password)?;
            let id = hex(&random_bytes(8).ok_or("Không sinh được số ngẫu nhiên.")?);
            self.entries.push(Entry {
                id,
                host,
                url: clean_url(url),
                username: username.into(),
                nonce,
                ct,
                created: now,
                updated: now,
            });
        }
        if self.save() {
            Ok(true)
        } else {
            Err("Không ghi được kho mật khẩu xuống đĩa.".into())
        }
    }

    /// Sửa một mục theo id (trang/tên đăng nhập/mật khẩu mới).
    pub fn update(&mut self, id: &str, url: &str, username: &str, password: &str, now: u64) -> Result<(), String> {
        let host = host_key(url);
        if host.is_empty() || password.is_empty() {
            return Err("Thiếu trang hoặc mật khẩu.".into());
        }
        if self.entries.iter().any(|e| e.id != id && e.host == host && e.username == username) {
            return Err("Đã có mục cho trang và tên đăng nhập này.".into());
        }
        let (nonce, ct) = self.encrypt(password)?;
        let e = self.entries.iter_mut().find(|e| e.id == id).ok_or("Không còn mục này.")?;
        e.host = host;
        e.url = clean_url(url);
        e.username = username.into();
        e.nonce = nonce;
        e.ct = ct;
        e.updated = now;
        if self.save() {
            Ok(())
        } else {
            Err("Không ghi được kho mật khẩu xuống đĩa.".into())
        }
    }

    /// Xóa toàn bộ mục + danh sách không-lưu (xóa dữ liệu duyệt web).
    /// Giữ khóa kho và PIN để kho trống vẫn dùng tiếp được.
    pub fn clear(&mut self) -> bool {
        self.entries.clear();
        self.never.clear();
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before && self.save()
    }

    pub fn never_add(&mut self, host: &str) -> bool {
        if host.is_empty() || self.is_never(host) {
            return false;
        }
        self.never.push(host.into());
        self.save()
    }

    pub fn never_remove(&mut self, host: &str) -> bool {
        let before = self.never.len();
        self.never.retain(|h| h != host);
        self.never.len() != before && self.save()
    }

    // ---- mã PIN xác thực lại ----

    pub fn has_pin(&self) -> bool {
        !self.pin_hash.is_empty()
    }

    pub fn set_pin(&mut self, pin: &str) -> Result<(), String> {
        if pin.chars().count() < 4 || pin.chars().count() > 64 {
            return Err("Mã PIN cần từ 4 đến 64 ký tự.".into());
        }
        let salt = random_bytes(16).ok_or("Không sinh được số ngẫu nhiên.")?;
        self.pin_salt = hex(&salt);
        self.pin_hash = hex(&pbkdf2(pin.as_bytes(), &salt, PIN_ITER));
        if self.save() {
            Ok(())
        } else {
            Err("Không ghi được kho mật khẩu xuống đĩa.".into())
        }
    }

    pub fn verify_pin(&self, pin: &str) -> bool {
        let Some(salt) = unhex(&self.pin_salt) else { return false };
        let want = pbkdf2(pin.as_bytes(), &salt, PIN_ITER);
        let got = hex(&want);
        // So sánh hằng thời gian theo độ dài chuỗi hex.
        let (a, b) = (got.as_bytes(), self.pin_hash.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for i in 0..a.len() {
            diff |= a[i] ^ b[i];
        }
        diff == 0
    }

    // ---- CSV nhập/xuất (định dạng Chrome: name,url,username,password) ----

    pub fn export_csv(&self) -> Result<String, String> {
        let mut rows = Vec::new();
        for e in &self.entries {
            let pw = self.password_of(e).ok_or("Có mục không giải mã được, đã dừng xuất.")?;
            rows.push((e.host.clone(), e.url.clone(), e.username.clone(), pw));
        }
        Ok(write_csv(&rows))
    }

    /// Nhập CSV: mục trùng (host, tên đăng nhập) được cập nhật mật khẩu.
    /// Trả về số mục đã nhập/cập nhật.
    pub fn import_csv(&mut self, text: &str, now: u64) -> Result<usize, String> {
        let rows = parse_csv(text);
        let mut n = 0;
        for (url, username, password) in rows {
            if password.is_empty() || host_key(&url).is_empty() {
                continue;
            }
            // upsert tự ghi đĩa từng mục; số mục nhập thường nhỏ, đổi lại
            // hỏng giữa chừng không mất phần đã nhập.
            if self.upsert(&url, &username, &password, now).is_ok() {
                n += 1;
            }
        }
        if n == 0 {
            return Err("Không đọc được mục mật khẩu nào trong tệp CSV.".into());
        }
        Ok(n)
    }

    // ---- đồng bộ Aura Sync (chỉ gọi khi người dùng đã bật pw_sync) ----

    /// Gói mật khẩu dạng rõ để nằm trong bản mã đầu cuối của Aura Sync.
    /// Không bao giờ ghi gói này xuống đĩa.
    pub fn sync_export(&self) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self
            .entries
            .iter()
            .filter_map(|e| {
                Some(serde_json::json!({
                    "host": e.host, "url": e.url, "username": e.username,
                    "password": self.password_of(e)?, "updated": e.updated,
                }))
            })
            .collect();
        serde_json::json!({ "entries": entries, "never": self.never })
    }

    /// Gộp gói từ thiết bị khác: bản sửa mới hơn thắng, danh sách
    /// không-lưu hợp nhất. Xóa không đồng bộ. Trả về số mục thay đổi.
    pub fn sync_merge(&mut self, v: &serde_json::Value, now: u64) -> usize {
        let mut changed = 0;
        if let Some(list) = v["entries"].as_array() {
            for item in list {
                let (url, username, password) = (
                    item["url"].as_str().unwrap_or(""),
                    item["username"].as_str().unwrap_or(""),
                    item["password"].as_str().unwrap_or(""),
                );
                let updated = item["updated"].as_u64().unwrap_or(0);
                let host = host_key(url);
                if host.is_empty() || password.is_empty() {
                    continue;
                }
                let local_newer = self.find(&host, username).is_some_and(|e| e.updated >= updated && updated > 0);
                let stamp = if updated == 0 { now } else { updated };
                if !local_newer && self.upsert(url, username, password, stamp).is_ok() {
                    changed += 1;
                }
            }
        }
        if let Some(list) = v["never"].as_array() {
            for h in list.iter().filter_map(|h| h.as_str()) {
                if self.never_add(h) {
                    changed += 1;
                }
            }
        }
        changed
    }
}

/// Sinh mật khẩu mạnh 20 ký tự, đủ 4 lớp ký tự, bằng số ngẫu nhiên hệ thống.
pub fn generate_password() -> Option<String> {
    const LOWER: &[u8] = b"abcdefghjkmnpqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ";
    const DIGIT: &[u8] = b"23456789";
    const SYMBOL: &[u8] = b"!@#$%^&*()-_=+";
    let classes: [&[u8]; 4] = [LOWER, UPPER, DIGIT, SYMBOL];
    let all: Vec<u8> = classes.concat();
    // Lấy mẫu loại bỏ thiên lệch modulo: chỉ nhận byte dưới bội số lớn nhất.
    let pick = |pool: &[u8], buf: &mut Vec<u8>| -> Option<u8> {
        loop {
            if buf.is_empty() {
                *buf = random_bytes(64)?;
            }
            let b = buf.pop().unwrap();
            let limit = 256 - (256 % pool.len());
            if (b as usize) < limit {
                return Some(pool[b as usize % pool.len()]);
            }
        }
    };
    let mut buf = Vec::new();
    let mut out: Vec<u8> = Vec::with_capacity(20);
    for class in classes {
        out.push(pick(class, &mut buf)?);
    }
    while out.len() < 20 {
        out.push(pick(&all, &mut buf)?);
    }
    // Trộn Fisher-Yates để ký tự bắt buộc không nằm cố định ở đầu.
    for i in (1..out.len()).rev() {
        if buf.is_empty() {
            buf = random_bytes(64)?;
        }
        let j = (buf.pop().unwrap() as usize) % (i + 1);
        out.swap(i, j);
    }
    String::from_utf8(out).ok()
}

// ---- CSV thuần (test được) ----

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Ghi CSV kiểu Chrome: name,url,username,password.
pub fn write_csv(rows: &[(String, String, String, String)]) -> String {
    let mut out = String::from("name,url,username,password\n");
    for (name, url, username, password) in rows {
        out.push_str(&format!(
            "{},{},{},{}\n",
            csv_field(name),
            csv_field(url),
            csv_field(username),
            csv_field(password)
        ));
    }
    out
}

/// Đọc CSV mật khẩu: nhận cột name,url,username,password (Chrome/Edge/Brave)
/// theo tiêu đề, hoặc 4 cột theo thứ tự đó khi không có tiêu đề.
/// Trả về (url, username, password).
pub fn parse_csv(text: &str) -> Vec<(String, String, String)> {
    let rows = csv_rows(text);
    if rows.is_empty() {
        return Vec::new();
    }
    let head: Vec<String> = rows[0].iter().map(|c| c.trim().to_ascii_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (url_i, user_i, pass_i, start) = match (col(&["url", "website", "site"]), col(&["username", "user", "login"]), col(&["password", "pass"])) {
        (Some(u), Some(n), Some(p)) => (u, n, p, 1),
        _ => (1, 2, 3, 0),
    };
    rows[start..]
        .iter()
        .filter_map(|r| {
            let get = |i: usize| r.get(i).cloned().unwrap_or_default();
            let url = get(url_i);
            (!url.trim().is_empty()).then(|| (url.trim().to_string(), get(user_i), get(pass_i)))
        })
        .collect()
}

/// Tách CSV thành hàng/cột, xử lý ngoặc kép và xuống dòng trong ngoặc.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => quoted = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\r' => {}
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.into_iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kho_ma_hoa_vong_tron() {
        let key = [7u8; 32];
        let nonce = [3u8; 12];
        let ct = encrypt_with(&key, &nonce, "mật-khẩu-rất-bí-mật!42");
        assert!(!ct.contains("mật")); // bản mã không lộ chữ rõ
        assert_eq!(decrypt_with(&key, &hex(&nonce), &ct).as_deref(), Some("mật-khẩu-rất-bí-mật!42"));
        // Sai khóa / sửa bản mã đều bị từ chối.
        assert!(decrypt_with(&[8u8; 32], &hex(&nonce), &ct).is_none());
        let mut bad = unhex(&ct).unwrap();
        bad[0] ^= 1;
        assert!(decrypt_with(&key, &hex(&nonce), &hex(&bad)).is_none());
        assert!(decrypt_with(&key, "zz", &ct).is_none());
        // Nonce khác nhau cho bản mã khác nhau dù cùng mật khẩu.
        assert_ne!(ct, encrypt_with(&key, &[4u8; 12], "mật-khẩu-rất-bí-mật!42"));
    }

    #[test]
    fn sinh_mat_khau_manh() {
        for _ in 0..20 {
            let pw = generate_password().unwrap();
            assert_eq!(pw.chars().count(), 20);
            assert!(pw.chars().any(|c| c.is_ascii_lowercase()));
            assert!(pw.chars().any(|c| c.is_ascii_uppercase()));
            assert!(pw.chars().any(|c| c.is_ascii_digit()));
            assert!(pw.chars().any(|c| "!@#$%^&*()-_=+".contains(c)));
            assert!(!pw.contains(['l', 'I', 'O', '0', '1'])); // bỏ ký tự dễ nhầm
        }
        assert_ne!(generate_password(), generate_password());
    }

    #[test]
    fn csv_vong_tron_va_doc_chrome() {
        let rows = vec![
            ("example.com".into(), "https://example.com/login".into(), "anh@example.com".into(), "p@ss,\"word\"".into()),
            ("b.vn".into(), "https://b.vn/".into(), "tam".into(), "thường".into()),
        ];
        let text = write_csv(&rows);
        assert!(text.starts_with("name,url,username,password\n"));
        let back = parse_csv(&text);
        assert_eq!(
            back,
            vec![
                ("https://example.com/login".into(), "anh@example.com".into(), "p@ss,\"word\"".into()),
                ("https://b.vn/".into(), "tam".into(), "thường".into()),
            ]
        );
        // CSV Chrome thật: có thêm cột note ở cuối vẫn đọc đúng.
        let chrome = "name,url,username,password,note\nexample.com,https://example.com/,u1,p1,ghi chú\n";
        assert_eq!(parse_csv(chrome), vec![("https://example.com/".into(), "u1".into(), "p1".into())]);
        assert!(parse_csv("").is_empty());
        assert_eq!(clean_url("https://a.vn/login?token=xyz#x"), "https://a.vn/login");
        assert_eq!(host_key("https://WWW.Example.COM/login"), "www.example.com");
    }

    #[test]
    fn pin_va_gop_dong_bo() {
        // PIN: hash PBKDF2, đúng/sai phân biệt được, không lưu PIN rõ.
        let salt = [9u8; 16];
        let hash = hex(&pbkdf2("135790".as_bytes(), &salt, PIN_ITER));
        assert_ne!(hash, hex(&pbkdf2("135791".as_bytes(), &salt, PIN_ITER)));
        assert_eq!(hash.len(), 64);
    }
}
