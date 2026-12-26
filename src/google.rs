//! Đăng nhập Google (OAuth 2.0 cho ứng dụng máy tính để bàn, với PKCE).
//! Đăng nhập được mở trong trình duyệt mặc định của người dùng, vì Google từ chối đăng nhập từ trình duyệt nhúng.
//! Token chỉ dùng một lần để lấy hồ sơ rồi bị loại bỏ; không bao giờ ghi xuống đĩa.
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub email: String,
}

pub struct Config {
    id: String,
    secret: String,
    auth: String,
    token: String,
    user: String,
}

/// google.json được nhúng lúc build (trống nếu không có), để người dùng không cần chuẩn bị gì.
static BUILT_IN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/google.json"));

/// Đọc Client ID từ google.json (tệp từ Google Cloud): trong thư mục dữ liệu, bên cạnh exe, hoặc bản được nhúng.
pub fn config(dir: &Path) -> Option<Config> {
    let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("google.json")));
    let raw = [Some(dir.join("google.json")), exe].into_iter().flatten().find_map(|p| std::fs::read(p).ok()).unwrap_or_else(|| BUILT_IN.to_vec());
    let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let v = v.get("installed")?;
    Some(Config {
        id: v.get("client_id")?.as_str()?.into(),
        secret: v.get("client_secret").and_then(|s| s.as_str()).unwrap_or("").into(),
        auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
        token: FAKE.map_or("https://oauth2.googleapis.com/token".into(), |f| format!("{f}/token")),
        user: "https://openidconnect.googleapis.com/v1/userinfo".into(),
    })
}

fn b64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn random() -> Result<String, String> {
    random_bytes(32).map(|b| b64url(&b)).ok_or_else(|| "angka acak".into())
}

/// Byte ngẫu nhiên từ RNG hệ thống (mã đồng bộ, nonce mã hóa).
pub fn random_bytes(n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then_some(b)
}

pub fn sha256(s: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, s, &mut out) };
    out
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

pub fn http(method: &str, url: &str, headers: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    http_max(method, url, headers, body, 20_000_000)
}

pub fn http_max(method: &str, url: &str, headers: &str, body: &[u8], max: usize) -> Result<Vec<u8>, String> {
    let (code, out) = http_status(method, url, headers, body, max)?;
    if code != 200 {
        return Err(format!("HTTP {code}"));
    }
    Ok(out)
}

/// Như http_max nhưng trả cả mã trạng thái (404/409 là kết quả bình thường với Aura Sync).
pub fn http_status(method: &str, url: &str, headers: &str, body: &[u8], max: usize) -> Result<(u32, Vec<u8>), String> {
    let (scheme, rest) = url.split_once("://").ok_or("alamat")?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let tls = scheme == "https";
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "port")?),
        None => (host, if tls { 443 } else { 80 }),
    };
    let e = |e: windows::core::Error| e.to_string();
    unsafe {
        let s = H(WinHttpOpen(w!("Aura"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 15_000);
        let c = H(WinHttpConnect(s.0, &HSTRING::from(host), port, 0));
        let flags = if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = H(WinHttpOpenRequest(
            c.0, &HSTRING::from(method), &HSTRING::from(if path.is_empty() { "/" } else { path }),
            PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags,
        ));
        if r.0.is_null() {
            return Err("koneksi".into());
        }
        let h: Vec<u16> = headers.encode_utf16().collect();
        let data = (!body.is_empty()).then_some(body.as_ptr() as *const c_void);
        WinHttpSendRequest(r.0, (!h.is_empty()).then_some(&h[..]), data, body.len() as u32, body.len() as u32, 0).map_err(e)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(e)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(
            r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(),
            Some(&mut code as *mut _ as *mut _), &mut n, std::ptr::null_mut(),
        )
        .map_err(e)?;
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut got = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut got).map_err(e)?;
            if got == 0 {
                break;
            }
            out.extend_from_slice(&buf[..got as usize]);
            if out.len() > max {
                return Err("jawaban terlalu besar".into());
            }
        }
        Ok((code, out))
    }
}

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(dec)
}

/// Chờ trình duyệt quay lại địa chỉ cục bộ mang theo mã đăng nhập.
fn wait_code(l: &TcpListener, state: &str, stop: &AtomicBool) -> Result<String, String> {
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(300);
    while Instant::now() < end && !stop.load(Ordering::Relaxed) {
        let Ok((mut c, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = c.set_nonblocking(false);
        let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
        let (mut req, mut buf) = (Vec::new(), [0u8; 2048]);
        while req.len() < 16_384 && !req.windows(4).any(|w| w == b"\r\n\r\n") {
            match c.read(&mut buf) {
                Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
                _ => break,
            }
        }
        let text = String::from_utf8_lossy(&req).into_owned();
        let query = text.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map_or("", |p| p.1);
        // Yêu cầu không có state khớp (favicon, trang khác) bị bỏ qua.
        let ours = param(query, "state").as_deref() == Some(state);
        let msg = if ours { "Aura: OK. You can close this tab. / Tab ini boleh ditutup." } else { "Aura" };
        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}", msg.len());
        if ours {
            return param(query, "code").ok_or_else(|| "ditolak".into());
        }
    }
    Err("waktu habis".into())
}

/// Chạy toàn bộ luồng đăng nhập. `open` mở địa chỉ trong trình duyệt của người dùng.
/// Quyền Google Drive chỉ được yêu cầu khi `drive`. Kết quả là tài khoản, nội dung tệp ảnh (có thể trống) và refresh token.
pub fn login(cfg: &Config, stop: &AtomicBool, drive: bool, open: impl FnOnce(&str)) -> Result<(Account, Vec<u8>, String), String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let back = format!("http://127.0.0.1:{}", l.local_addr().map_err(|e| e.to_string())?.port());
    let (state, verifier) = (random()?, random()?);
    // Scope drive.appdata: kho lưu trữ ẩn dành riêng cho Aura trong Google Drive của người dùng (để đồng bộ).
    // access_type=offline + prompt=consent để Google trả về refresh token (để đồng bộ mà không đăng nhập lại).
    let extra = if drive { "%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.appdata&access_type=offline&prompt=consent" } else { "&prompt=select_account" };
    open(&format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope=openid%20email%20profile{extra}&state={state}&code_challenge={}&code_challenge_method=S256",
        cfg.auth, enc(&cfg.id), enc(&back), b64url(&sha256(verifier.as_bytes())),
    ));
    let code = wait_code(&l, &state, stop)?;
    let form = format!(
        "client_id={}&client_secret={}&code={}&code_verifier={verifier}&grant_type=authorization_code&redirect_uri={}",
        enc(&cfg.id), enc(&cfg.secret), enc(&code), enc(&back),
    );
    let raw = http("POST", &cfg.token, "Content-Type: application/x-www-form-urlencoded", form.as_bytes())?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let token = v.get("access_token").and_then(|t| t.as_str()).ok_or("token")?;
    // Refresh token chỉ được trả về khi access_type=offline + prompt=consent (có thể trống).
    let refresh = v.get("refresh_token").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let raw = http("GET", &cfg.user, &format!("Authorization: Bearer {token}"), &[])?;
    let u: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let get = |k: &str| u.get(k).and_then(|t| t.as_str()).unwrap_or("").to_string();
    let (name, email, pic) = (get("name"), get("email"), get("picture"));
    let name = if name.is_empty() { email.clone() } else { name };
    if name.is_empty() {
        return Err("profil kosong".into());
    }
    let photo = if pic.is_empty() { vec![] } else { http("GET", &pic, "", &[]).unwrap_or_default() };
    Ok((Account { name, email }, photo, refresh))
}

/// Đổi refresh token lấy access token mới (dùng khi đồng bộ, không đăng nhập lại).
pub fn access_from_refresh(cfg: &Config, refresh: &str) -> Result<String, String> {
    let form = format!(
        "client_id={}&client_secret={}&refresh_token={}&grant_type=refresh_token",
        enc(&cfg.id), enc(&cfg.secret), enc(refresh),
    );
    let raw = http("POST", &cfg.token, "Content-Type: application/x-www-form-urlencoded", form.as_bytes())?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    v.get("access_token").and_then(|t| t.as_str()).map(String::from).ok_or_else(|| "token".into())
}

/// Máy chủ Google giả lập, chỉ cho bản build kiểm thử. Được đặt lúc build, không đọc lúc chạy,
/// để chương trình khác không thể lái token của người dùng qua biến môi trường.
const FAKE: Option<&str> = option_env!("AURA_UJI_GOOGLE");

/// Địa chỉ REST Google Drive.
fn drive_base() -> String {
    FAKE.unwrap_or("https://www.googleapis.com").into()
}

/// Tìm id tệp đồng bộ trong appDataFolder (None nếu chưa có).
fn drive_id(base: &str, token: &str, name: &str) -> Result<Option<String>, String> {
    let url = format!("{base}/drive/v3/files?spaces=appDataFolder&q=name%3D%27{}%27&fields=files(id)", enc(name));
    let raw = http("GET", &url, &format!("Authorization: Bearer {token}"), &[])?;
    let v: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    Ok(v.get("files")
        .and_then(|f| f.as_array())
        .and_then(|a| a.first())
        .and_then(|f| f.get("id"))
        .and_then(|i| i.as_str())
        .map(String::from))
}

/// Tải nội dung tệp đồng bộ từ appDataFolder (None nếu chưa có).
pub fn drive_download(token: &str, name: &str) -> Result<Option<Vec<u8>>, String> {
    let base = drive_base();
    let Some(id) = drive_id(&base, token, name)? else { return Ok(None) };
    let url = format!("{base}/drive/v3/files/{id}?alt=media");
    Ok(Some(http("GET", &url, &format!("Authorization: Bearer {token}"), &[])?))
}

/// Tải tệp đồng bộ lên appDataFolder: tạo nếu chưa có, cập nhật nếu đã có.
pub fn drive_upload(token: &str, name: &str, data: &[u8]) -> Result<(), String> {
    let base = drive_base();
    let auth = format!("Authorization: Bearer {token}");
    match drive_id(&base, token, name)? {
        Some(id) => {
            let url = format!("{base}/upload/drive/v3/files/{id}?uploadType=media");
            http("PATCH", &url, &format!("{auth}\r\nContent-Type: application/json"), data)?;
        }
        None => {
            let bound = "aurasync8b3f1";
            let meta = format!("{{\"name\":{},\"parents\":[\"appDataFolder\"]}}", serde_json::Value::String(name.into()));
            let mut body = Vec::new();
            body.extend_from_slice(
                format!("--{bound}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{bound}\r\nContent-Type: application/json\r\n\r\n").as_bytes(),
            );
            body.extend_from_slice(data);
            body.extend_from_slice(format!("\r\n--{bound}--\r\n").as_bytes());
            let url = format!("{base}/upload/drive/v3/files?uploadType=multipart");
            http("POST", &url, &format!("{auth}\r\nContent-Type: multipart/related; boundary={bound}"), &body)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding() {
        // Ví dụ chính thức PKCE từ RFC 7636 phụ lục B.
        assert_eq!(b64url(&sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(dec("4%2F0Ab+c%zz"), "4/0Ab c%zz");
        assert_eq!(enc("a b/ñ"), "a%20b%2F%C3%B1");
    }

    /// Luồng đầy đủ dùng máy chủ giả lập cục bộ thay cho Google.
    #[test]
    fn fake_login_flow() {
        let srv = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", srv.local_addr().unwrap());
        let pic = format!("{base}/foto");
        let server = std::thread::spawn(move || {
            let mut seen = vec![];
            for _ in 0..3 {
                let (mut c, _) = srv.accept().unwrap();
                let (mut req, mut buf) = (String::new(), [0u8; 4096]);
                loop {
                    let n = c.read(&mut buf).unwrap();
                    req.push_str(&String::from_utf8_lossy(&buf[..n]));
                    let done = req.split_once("\r\n\r\n").is_some_and(|(h, b)| {
                        let len = h.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |v| v.trim().parse().unwrap());
                        b.len() >= len
                    });
                    if done || n == 0 {
                        break;
                    }
                }
                let body = if req.starts_with("POST /token") {
                    r#"{"access_token":"rahasia","refresh_token":"segar"}"#.to_string()
                } else if req.starts_with("GET /user") {
                    format!(r#"{{"name":"Uji Coba","email":"uji@contoh.test","picture":"{pic}"}}"#)
                } else {
                    "GAMBAR".into()
                };
                write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                seen.push(req);
            }
            seen
        });
        let cfg = Config {
            id: "id-uji".into(), secret: "s".into(), auth: "http://x/auth".into(), token: format!("{base}/token"), user: format!("{base}/user"),
        };
        let r = login(&cfg, &AtomicBool::new(false), false, |url| {
            assert!(!url.contains("drive") && !url.contains("offline"), "login biasa tidak meminta izin Drive");
            let q = url.split_once('?').unwrap().1.to_string();
            std::thread::spawn(move || {
                let (back, state) = (param(&q, "redirect_uri").unwrap(), param(&q, "state").unwrap());
                // state giả phải bị bỏ qua
                let _ = http("GET", &format!("{back}/?state=palsu&code=jahat"), "", &[]);
                http("GET", &format!("{back}/?state={state}&code=4%2Fkode"), "", &[]).unwrap();
            });
        });
        let (a, photo, refresh) = r.unwrap();
        assert_eq!((a.name.as_str(), a.email.as_str(), &photo[..], refresh.as_str()), ("Uji Coba", "uji@contoh.test", &b"GAMBAR"[..], "segar"));
        let seen = server.join().unwrap();
        assert!(seen[0].contains("code=4%2Fkode") && seen[0].contains("code_verifier="));
        assert!(seen[1].contains("Authorization: Bearer rahasia"));
    }
}
