//! Aura Sync: đồng bộ mã hóa đầu cuối bằng mã đồng bộ (không tài khoản email/mật khẩu).
//! Máy chủ chỉ giữ bản mã; khóa suy ra từ mã đồng bộ ngay trên máy người dùng.
//! Thuật toán: PBKDF2-HMAC-SHA256 (210.000 vòng) + ChaCha20-Poly1305 (RFC 8439).
use crate::google::{http_status, random_bytes, sha256};

pub const DEFAULT_SERVER: &str = "https://sync.tmtools.io.vn";
const ITER: u32 = 210_000;

// ---------- HMAC / PBKDF2 trên SHA-256 của hệ thống ----------

fn hmac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(msg);
    let ih = sha256(&inner);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&ih);
    sha256(&outer)
}

pub(crate) fn pbkdf2(password: &[u8], salt: &[u8], iter: u32) -> [u8; 32] {
    let mut msg = salt.to_vec();
    msg.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &msg);
    let mut out = u;
    for _ in 1..iter {
        u = hmac(password, &u);
        for i in 0..32 {
            out[i] ^= u[i];
        }
    }
    out
}

// ---------- ChaCha20-Poly1305 (RFC 8439) ----------

fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] ^= s[a];
    s[d] = s[d].rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] ^= s[c];
    s[b] = s[b].rotate_left(7);
}

fn chacha_block(key: &[u8; 32], nonce: &[u8; 12], counter: u32) -> [u8; 64] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]);
    for i in 0..8 {
        s[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    s[12] = counter;
    for i in 0..3 {
        s[13 + i] = u32::from_le_bytes(nonce[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let orig = s;
    for _ in 0..10 {
        quarter(&mut s, 0, 4, 8, 12);
        quarter(&mut s, 1, 5, 9, 13);
        quarter(&mut s, 2, 6, 10, 14);
        quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15);
        quarter(&mut s, 1, 6, 11, 12);
        quarter(&mut s, 2, 7, 8, 13);
        quarter(&mut s, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        out[i * 4..i * 4 + 4].copy_from_slice(&s[i].wrapping_add(orig[i]).to_le_bytes());
    }
    out
}

fn chacha_xor(key: &[u8; 32], nonce: &[u8; 12], counter: u32, data: &mut [u8]) {
    for (i, chunk) in data.chunks_mut(64).enumerate() {
        let ks = chacha_block(key, nonce, counter + i as u32);
        for (b, k) in chunk.iter_mut().zip(ks) {
            *b ^= k;
        }
    }
}

/// Poly1305 với số nguyên 26-bit (kiểu ref10 rút gọn, dùng u64/u128).
fn poly1305(msg: &[u8], key: &[u8; 32]) -> [u8; 16] {
    let load = |b: &[u8]| -> u128 {
        let mut v = 0u128;
        for (i, x) in b.iter().enumerate() {
            v |= (*x as u128) << (8 * i);
        }
        v
    };
    // r bị clamp theo RFC 8439 mục 2.5.2
    let mut rb = [0u8; 16];
    rb.copy_from_slice(&key[..16]);
    rb[3] &= 15;
    rb[7] &= 15;
    rb[11] &= 15;
    rb[15] &= 15;
    rb[4] &= 252;
    rb[8] &= 252;
    rb[12] &= 252;
    let r = load(&rb);
    let s = load(&key[16..]);
    // acc modulo 2^130-5 bằng cách tách cao/thấp 128 bit.
    let mut acc: u128 = 0;
    let mut acc_hi: u128 = 0; // phần vượt 128 bit (chỉ 2 bit thấp có nghĩa)
    for chunk in msg.chunks(16) {
        let mut block = [0u8; 17];
        block[..chunk.len()].copy_from_slice(chunk);
        block[chunk.len()] = 1;
        // acc += block (17 byte)
        let lo = load(&block[..16]);
        let hi = block[16] as u128;
        let (sum, carry) = acc.overflowing_add(lo);
        acc = sum;
        acc_hi += hi + carry as u128;
        // acc = acc * r mod (2^130 - 5): nhân tách r thành 64-bit halves.
        let (r_lo, r_hi) = (r as u64 as u128, r >> 64);
        let (a_lo, a_hi) = (acc as u64 as u128, acc >> 64);
        // tích 256-bit dạng [u128; 4] theo limb 64
        let mut t = [0u128; 4];
        let mul = |x: u128, y: u128| -> (u128, u128) {
            let p = x * y;
            (p as u64 as u128, p >> 64)
        };
        let (l, h) = mul(a_lo, r_lo);
        t[0] += l;
        t[1] += h;
        let (l, h) = mul(a_lo, r_hi);
        t[1] += l;
        t[2] += h;
        let (l, h) = mul(a_hi, r_lo);
        t[1] += l;
        t[2] += h;
        let (l, h) = mul(a_hi, r_hi);
        t[2] += l;
        t[3] += h;
        // cộng acc_hi * r ở bậc 2^128 (acc_hi < 4, r < 2^124)
        let extra = acc_hi * r;
        t[2] += extra as u64 as u128;
        t[3] += extra >> 64;
        // chuẩn hóa carry limb 64
        for i in 0..3 {
            t[i + 1] += t[i] >> 64;
            t[i] &= u64::MAX as u128;
        }
        // rút gọn mod 2^130-5: phần >= 2^130 nhân 5 cộng lại
        // giá trị = t0 + t1*2^64 + t2*2^128 + t3*2^192
        // 2^130 ≡ 5, nên bit 130 trở lên: high = (t2 >> 2) + (t3 << 62)
        let high = (t[2] >> 2) + (t[3] << 62);
        let mut low = t[0] | (t[1] << 64);
        let low_hi = t[2] & 3;
        // acc = low + low_hi*2^128 + high*5
        let add = high * 5;
        let (sum, carry) = low.overflowing_add(add);
        low = sum;
        acc = low;
        acc_hi = low_hi + carry as u128;
        // một vòng rút gọn nữa nếu acc_hi >= 4 (tức >= 2^130)
        if acc_hi >= 4 {
            let over = acc_hi >> 2;
            acc_hi &= 3;
            let (sum, carry) = acc.overflowing_add(over * 5);
            acc = sum;
            acc_hi += carry as u128;
        }
    }
    // tag = (acc + s) mod 2^128
    let tag = acc.wrapping_add(s);
    tag.to_le_bytes()
}

fn pad16(n: usize) -> usize {
    if n % 16 == 0 { 0 } else { 16 - n % 16 }
}

/// Mã hóa AEAD, AAD rỗng. Trả về ciphertext || tag(16).
pub fn seal(key: &[u8; 32], nonce: &[u8; 12], plain: &[u8]) -> Vec<u8> {
    let poly_key_full = chacha_block(key, nonce, 0);
    let mut poly_key = [0u8; 32];
    poly_key.copy_from_slice(&poly_key_full[..32]);
    let mut ct = plain.to_vec();
    chacha_xor(key, nonce, 1, &mut ct);
    let mut mac_data = Vec::with_capacity(ct.len() + 64);
    mac_data.extend_from_slice(&ct);
    mac_data.resize(mac_data.len() + pad16(ct.len()), 0);
    mac_data.extend_from_slice(&0u64.to_le_bytes()); // aad len
    mac_data.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    let tag = poly1305(&mac_data, &poly_key);
    ct.extend_from_slice(&tag);
    ct
}

/// Giải mã AEAD; None nếu tag sai (dữ liệu bị sửa hoặc sai mã).
pub fn open(key: &[u8; 32], nonce: &[u8; 12], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < 16 {
        return None;
    }
    let (ct, tag) = sealed.split_at(sealed.len() - 16);
    let poly_key_full = chacha_block(key, nonce, 0);
    let mut poly_key = [0u8; 32];
    poly_key.copy_from_slice(&poly_key_full[..32]);
    let mut mac_data = Vec::with_capacity(ct.len() + 64);
    mac_data.extend_from_slice(ct);
    mac_data.resize(mac_data.len() + pad16(ct.len()), 0);
    mac_data.extend_from_slice(&0u64.to_le_bytes());
    mac_data.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    let want = poly1305(&mac_data, &poly_key);
    // so sánh hằng thời gian
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= want[i] ^ tag[i];
    }
    if diff != 0 {
        return None;
    }
    let mut pt = ct.to_vec();
    chacha_xor(key, nonce, 1, &mut pt);
    Some(pt)
}

// ---------- Mã đồng bộ ----------

const B32: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // bỏ I, O, 0, 1 cho dễ đọc

/// Tạo mã đồng bộ mới: 20 byte ngẫu nhiên -> 32 ký tự, nhóm 4: XXXX-XXXX-...
pub fn new_code() -> Option<String> {
    let raw = random_bytes(20)?;
    Some(encode_code(&raw))
}

fn encode_code(raw: &[u8]) -> String {
    // 20 byte = 160 bit = 32 ký tự base32
    let mut chars = Vec::with_capacity(32);
    let mut buf: u32 = 0;
    let mut bits = 0;
    for b in raw {
        buf = (buf << 8) | *b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            chars.push(B32[((buf >> bits) & 31) as usize] as char);
        }
    }
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// Chuẩn hóa mã người dùng nhập: bỏ gạch/khoảng trắng, viết hoa. None nếu không hợp lệ.
pub fn normalize_code(input: &str) -> Option<String> {
    let clean: String = input.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_uppercase()).collect();
    if clean.len() != 32 || !clean.bytes().all(|b| B32.contains(&b)) {
        return None;
    }
    Some(clean.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-"))
}

/// Khóa + định danh tài khoản + token xác thực suy ra từ mã. Máy chủ không thấy mã/khóa.
pub struct Keys {
    pub account: String, // hex 32 ký tự, định danh blob trên máy chủ
    pub auth: String,    // token xác thực gửi kèm; máy chủ chỉ lưu hash của nó
    pub key: [u8; 32],
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn keys(code: &str) -> Keys {
    let clean: String = code.chars().filter(|c| *c != '-').collect();
    let key = pbkdf2(clean.as_bytes(), b"aura-sync-key-v1", ITER);
    let account = hex(&sha256(format!("aura-sync-account-v1:{clean}").as_bytes())[..16]);
    let auth = hex(&hmac(&key, b"aura-sync-auth-v1"));
    Keys { account, auth, key }
}

// ---------- Giao thức máy chủ ----------
// GET  /v1/blob/<account>  -> 200 {version, blob(base64)} | 404
// PUT  /v1/blob/<account>  header X-Aura-Base: <version đã dựa vào>, body = bản mã
//      -> 200 {version} | 409 {version} (đã có bản mới hơn) | 401
// Blob trên dây: nonce(12) || ciphertext||tag, base64 chuẩn.

pub(crate) fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub(crate) fn unb64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::new();
    for c in bytes.chunks(4) {
        let pad = c.iter().filter(|x| **x == b'=').count();
        let mut n = 0u32;
        for (i, x) in c.iter().enumerate() {
            n |= val(if *x == b'=' { b'A' } else { *x })? << (18 - 6 * i);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

pub enum Remote {
    /// Chưa có dữ liệu trên máy chủ.
    Empty,
    /// (version, plaintext đã giải mã)
    Data(u64, Vec<u8>),
}

pub fn pull(server: &str, k: &Keys) -> Result<Remote, String> {
    let url = format!("{}/v1/blob/{}", server.trim_end_matches('/'), k.account);
    let (code, body) = http_status("GET", &url, &format!("X-Aura-Auth: {}", k.auth), &[], 16_000_000)?;
    match code {
        404 => Ok(Remote::Empty),
        200 => {
            let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
            let version = v["version"].as_u64().unwrap_or(0);
            let blob = unb64(v["blob"].as_str().unwrap_or("")).ok_or("blob hỏng")?;
            if blob.len() < 12 {
                return Err("blob hỏng".into());
            }
            let (nonce, sealed) = blob.split_at(12);
            let mut n = [0u8; 12];
            n.copy_from_slice(nonce);
            let plain = open(&k.key, &n, sealed).ok_or("sai mã đồng bộ hoặc dữ liệu bị sửa")?;
            Ok(Remote::Data(version, plain))
        }
        401 => Err("máy chủ từ chối xác thực".into()),
        c => Err(format!("HTTP {c}")),
    }
}

/// Đẩy bản mã. Ok(version mới); Err("409:<version>") nếu máy chủ đã có bản mới hơn base.
pub fn push(server: &str, k: &Keys, base: u64, plain: &[u8]) -> Result<u64, String> {
    let nonce_raw = random_bytes(12).ok_or("số ngẫu nhiên")?;
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_raw);
    let mut blob = nonce_raw;
    blob.extend_from_slice(&seal(&k.key, &nonce, plain));
    let url = format!("{}/v1/blob/{}", server.trim_end_matches('/'), k.account);
    let headers = format!("X-Aura-Auth: {}\r\nX-Aura-Base: {base}\r\nContent-Type: text/plain", k.auth);
    let (code, body) = http_status("PUT", &url, &headers, b64(&blob).as_bytes(), 1_000_000)?;
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    match code {
        200 => Ok(v["version"].as_u64().unwrap_or(base + 1)),
        409 => Err(format!("409:{}", v["version"].as_u64().unwrap_or(0))),
        401 => Err("máy chủ từ chối xác thực".into()),
        c => Err(format!("HTTP {c}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn aead_rfc8439() {
        // Vector kiểm tra RFC 8439 mục A.5 (không AAD thì khác; dùng vector 2.8.2 bỏ AAD bằng cách
        // kiểm tra vòng seal/open + vector Poly1305 độc lập bên dưới).
        let key: [u8; 32] = unhex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f").try_into().unwrap();
        let nonce: [u8; 12] = unhex("070000004041424344454647").try_into().unwrap();
        let plain = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let sealed = seal(&key, &nonce, plain);
        // Ciphertext của RFC 8439 2.8.2 (AAD không ảnh hưởng ciphertext).
        // Bản mã + tag đầy đủ (AAD rỗng), đối chiếu bản tham chiếu độc lập.
        let want = unhex("d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b61166a23a4681fd59456aea1d29f82477216");
        assert_eq!(sealed, want);
        assert_eq!(open(&key, &nonce, &sealed).unwrap(), plain);
        let mut bad = sealed.clone();
        bad[0] ^= 1;
        assert!(open(&key, &nonce, &bad).is_none());
        assert!(open(&key, &nonce, &sealed[..sealed.len() - 1]).is_none());
        // rỗng và dài
        assert_eq!(open(&key, &nonce, &seal(&key, &nonce, b"")).unwrap(), b"");
        let long = vec![7u8; 100_000];
        assert_eq!(open(&key, &nonce, &seal(&key, &nonce, &long)).unwrap(), long);
    }

    #[test]
    fn poly1305_rfc8439() {
        // RFC 8439 mục 2.5.2
        let key: [u8; 32] = unhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b").try_into().unwrap();
        let tag = poly1305(b"Cryptographic Forum Research Group", &key);
        assert_eq!(hex(&tag), "a8061dc1305136c6c22b8baf0c0127a9");
    }

    #[test]
    fn ma_dong_bo() {
        let code = encode_code(&[0u8; 20]);
        assert_eq!(code, "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA");
        assert_eq!(normalize_code(&code.to_lowercase().replace('-', " ")).as_deref(), Some(code.as_str()));
        assert!(normalize_code("AAAA").is_none());
        assert!(normalize_code("IIII-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA").is_none());
        let k1 = keys(&code);
        let k2 = keys(&code);
        assert_eq!((k1.account, k1.auth, k1.key), (k2.account, k2.auth, k2.key));
        assert_eq!(b64(b"hello?"), "aGVsbG8/");
        assert_eq!(unb64("aGVsbG8/").unwrap(), b"hello?");
        assert_eq!(unb64(&b64(&[1, 2, 3, 4, 5])).unwrap(), [1, 2, 3, 4, 5]);
    }
}
