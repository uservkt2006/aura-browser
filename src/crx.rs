//! Ekstensi dari Chrome Web Store: unduh paketnya, cocokkan pemiliknya, bongkar, dan baca manifestnya.
use crate::google::{http_max, sha256};
use crate::lang::{tr, trf};
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

pub const STORE: &str = "https://chromewebstore.google.com/category/extensions";
const MAX: usize = 120_000_000;

#[derive(Clone, Default)]
pub struct Info {
    pub name: String,
    pub version: String,
    pub about: String,
    /// Halaman tombol dan halaman pilihan, relatif terhadap folder ekstensi.
    pub popup: String,
    pub options: String,
    /// Halaman panel samping (manifest `side_panel.default_path`), kosong bila tidak ada.
    pub side_panel: String,
    /// Perintah papan ketik manifest: (nama, pintasan bawaan mis. "Alt+Shift+C", keterangan).
    /// Pintasan kosong berarti belum ditetapkan.
    pub commands: Vec<(String, String, String)>,
    /// Kata kunci omnibox manifest (`omnibox.keyword`), kosong bila tidak ada.
    pub omnibox: String,
    pub icon: Option<PathBuf>,
    /// Punya tombol tanpa halaman: kliknya diteruskan ke ekstensi.
    pub click: bool,
    /// Yang bisa dilakukan ekstensi ini, dalam bahasa pengguna.
    pub access: Vec<String>,
    /// Untuk pengelola skrip pengguna: nama-nama yang mungkin dipakai dunia terpisahnya.
    pub worlds: Vec<String>,
    /// Izin mentah, untuk mengetahui apakah pembaruan meminta lebih dan untuk mode pengembang.
    pub wants: Vec<String>,
    /// Ukuran folder ekstensi di disk, byte.
    pub size: u64,
    /// Galat dan peringatan manifest: berkas yang hilang, format lama, dsb.
    pub errors: Vec<String>,
    /// Halaman beranda dari manifest (`homepage_url`), kosong bila tidak ada.
    pub homepage: String,
    /// Service worker atau halaman latar, untuk pemeriksaan (inspect).
    pub bg: String,
    /// `host_permissions` yang sedang berlaku di manifest (sesudah penyesuaian akses situs).
    pub hosts: Vec<String>,
}

impl Info {
    /// Mengambil suara atau gambar tab, misalnya pengeras volume.
    pub fn captures(&self) -> bool {
        self.wants.iter().any(|w| w == "tabCapture")
    }
}

pub enum Msg {
    /// Mesin web yang lama sudah berhenti; yang baru boleh dinyalakan.
    EngineOff,
    /// Bookmark (None: tidak terbaca) dan riwayat dari browser lain.
    Imported(Option<Vec<crate::store::Bookmark>>, Vec<crate::store::Visit>),
    /// Logo sebuah situs (nama host) baru saja disimpan.
    Icon(String),
    Ready(String, Info),
    Failed(String),
    /// Kabar untuk pengguna dari pekerjaan latar (kemas, perbarui, muat folder).
    Note(String),
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Id ekstensi bila alamat ini halaman ekstensi di Chrome Web Store.
pub fn store_id(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix("https://chromewebstore.google.com/")
        .or_else(|| url.strip_prefix("https://chrome.google.com/webstore/"))?;
    let path = path.split(['?', '#']).next()?;
    path.split('/').any(|p| p == "detail").then(|| path.split('/').find(|p| valid(p)))?
}

pub fn folder(dir: &Path, id: &str) -> PathBuf {
    dir.join("ekstensi").join(id)
}

/// Sinyal dari shim ekstensi: navigasi ke `chrome-extension://<id>/aura-panel.html`
/// atau `aura-popup.html` (boleh kèm `?p=<halaman>`). Mengembalikan (id, jenis, halaman).
pub fn signal(url: &str) -> Option<(String, &'static str, String)> {
    let rest = url.strip_prefix("chrome-extension://")?;
    let (id, tail) = rest.split_once('/')?;
    if !valid(id) {
        return None;
    }
    let (file, query) = tail.split_once('?').map_or((tail, ""), |(f, q)| (f, q));
    let kind = match file {
        "aura-panel.html" => "panel",
        "aura-popup.html" => "popup",
        "aura-bridge.html" => "bridge",
        _ => return None,
    };
    let mut path = String::new();
    let mut kind = kind;
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("p=") {
            path = pct_decode(v);
        } else if let Some(v) = pair.strip_prefix("d=") {
            path = pct_decode(v);
        } else if pair == "c=1" && kind == "panel" {
            kind = "panel-close";
        }
    }
    if kind == "bridge" {
        // Muatan jembatan adalah JSON dari shim; batasi ukurannya.
        if path.len() > 262_144 {
            path.clear();
        }
        return Some((id.to_string(), kind, path));
    }
    // Halaman tujuan harus tetap di dalam folder ekstensi.
    if path.contains("..") || path.contains(':') || path.contains('\\') {
        path.clear();
    }
    Some((id.to_string(), kind, path.trim_start_matches('/').to_string()))
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Id ekstensi bila sebuah unduhan sebenarnya paket CRX dari Chrome Web Store.
/// Dikenali dari nama berkas `<id>_<versi>.crx` atau dari alamat layanan CRX,
/// supaya paket ekstensi langsung dipasang, bukan diunduh sebagai berkas (lalu gagal).
pub fn download_id(uri: &str, file: &str) -> Option<String> {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file).to_ascii_lowercase();
    let crx = name.ends_with(".crx") || uri.contains("/service/update2/crx") || uri.contains("/crx/blobs/");
    if !crx {
        return None;
    }
    let from_name = name.split(['_', '.']).next().unwrap_or("").to_string();
    let from_uri = uri
        .rsplit_once("id%3D")
        .or_else(|| uri.rsplit_once("id="))
        .map(|(_, r)| r.chars().take(32).collect::<String>().to_ascii_lowercase())
        .unwrap_or_default();
    [from_name, from_uri].into_iter().find(|c| valid(c))
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0;
    for i in 0..10 {
        let (x, rest) = b.split_first()?;
        *b = rest;
        v |= ((x & 0x7f) as u64) << (7 * i);
        if x & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Isian bertipe byte dari satu pesan protobuf: (nomor, isi).
fn fields(mut b: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = vec![];
    while !b.is_empty() {
        let tag = varint(&mut b)?;
        if tag & 7 != 2 {
            return None;
        }
        let n = varint(&mut b)? as usize;
        out.push((tag >> 3, b.get(..n)?));
        b = &b[n..];
    }
    Some(out)
}

/// Pisahkan paket CRX3 menjadi kunci publik pemiliknya dan arsip ZIP-nya.
/// Paket yang kuncinya bukan milik `id` ditolak.
fn split<'a>(raw: &'a [u8], id: &str) -> Option<(&'a [u8], &'a [u8])> {
    let num = |at: usize| Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?) as usize);
    if !raw.starts_with(b"Cr24") || num(4)? != 3 {
        return None;
    }
    let end = num(8)?.checked_add(12)?;
    let (head, zip) = (raw.get(12..end)?, raw.get(end..)?);
    let key = fields(head)?.into_iter().filter(|f| f.0 == 2 || f.0 == 3).find_map(|(_, proof)| {
        let key = fields(proof)?.into_iter().find(|f| f.0 == 1)?.1;
        let own: String = sha256(key)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect();
        (own == id).then_some(key)
    })?;
    zip.starts_with(b"PK").then_some((key, zip))
}

fn b64(b: &[u8]) -> String {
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

fn json(file: &Path) -> Option<Value> {
    let raw = std::fs::read(file).ok()?;
    serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)).ok()
}

/// Teks manifest; `__MSG_nama__` diambil dari folder bahasa ekstensi.
fn text(dir: &Path, m: &Value, s: &str) -> String {
    let Some(key) = s.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) else { return s.into() };
    let code = crate::lang::code().replace('-', "_");
    let own = m["default_locale"].as_str().unwrap_or("en");
    for l in [code.as_str(), code.split('_').next().unwrap_or("en"), own, "en"] {
        let Some(v) = json(&dir.join("_locales").join(l).join("messages.json")) else { continue };
        let hit = v.as_object().and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)));
        if let Some(t) = hit.and_then(|(_, v)| v["message"].as_str()) {
            return t.into();
        }
    }
    key.into()
}

/// Semua nama ekstensi dalam bahasa apa pun yang disediakannya. Mesin web memakai salah satunya.
fn names(dir: &Path, m: &Value) -> Vec<String> {
    let raw = m["name"].as_str().unwrap_or_default();
    let mut out = vec![text(dir, m, raw)];
    if let Some(key) = raw.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) {
        for l in std::fs::read_dir(dir.join("_locales")).into_iter().flatten().flatten() {
            let Some(v) = json(&l.path().join("messages.json")) else { continue };
            let hit = v.as_object().and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)));
            out.extend(hit.and_then(|(_, v)| v["message"].as_str()).map(String::from));
        }
    }
    out.retain(|n| !n.is_empty());
    out.sort();
    out.dedup();
    out
}

/// Berkas di dalam folder ekstensi; alamat yang keluar dari folder itu tidak dipakai.
fn page(v: &Value) -> String {
    let p = v.as_str().unwrap_or("").trim_start_matches('/');
    if p.contains("..") || p.contains(':') || p.contains('\\') { String::new() } else { p.into() }
}

fn access(wants: &[String]) -> Vec<String> {
    let host = |w: &&String| w.contains("://") || *w == "<all_urls>";
    let every = |w: &String| w == "<all_urls>" || w.split_once("://").is_some_and(|(_, r)| r.starts_with("*/"));
    let mut out = vec![];
    if wants.iter().any(every) {
        out.push(tr("Membaca dan mengubah isi semua situs yang kamu buka").to_string());
    } else {
        let mut sites: Vec<&str> = wants.iter().filter(host).filter_map(|w| w.split("://").nth(1)?.split('/').next()).map(|h| h.trim_start_matches("*.")).collect();
        sites.sort();
        sites.dedup();
        if !sites.is_empty() {
            let more = if sites.len() > 3 { ", …" } else { "" };
            out.push(trf("Membaca dan mengubah isi {}", &[&format!("{}{more}", sites[..sites.len().min(3)].join(", "))]));
        }
    }
    let has = |n: &[&str]| wants.iter().any(|w| n.contains(&w.as_str()));
    for (names, line) in [
        (&["tabs", "webNavigation", "history"][..], "Melihat alamat yang kamu kunjungi"),
        (&["downloads"][..], "Mengatur unduhan"),
        (&["clipboardRead"][..], "Membaca papan klip"),
        (&["proxy"][..], "Mengendalikan koneksi atau halaman"),
        (&["nativeMessaging"][..], "Berbicara dengan aplikasi lain di komputer ini"),
        (&["management"][..], "Mengatur ekstensi lain"),
        (&["userScripts"][..], "Menjalankan skrip tambahan yang kamu pasang di dalamnya"),
        (&["notifications"][..], "Menampilkan pemberitahuan"),
        (&["identity"][..], "Masuk dengan akun Google"),
        (&["debugger"][..], "Mengendalikan halaman yang dibuka untukmu"),
    ] {
        if has(names) {
            out.push(tr(line).into());
        }
    }
    out
}

/// Baca manifest ekstensi yang sudah dibongkar.
pub fn read(dir: &Path) -> Result<Info, String> {
    let m = json(&dir.join("manifest.json")).ok_or_else(|| tr("Paket ekstensinya rusak.").to_string())?;
    if m.get("theme").is_some() || m.get("app").is_some() {
        return Err(tr("Ini tema atau aplikasi Chrome, bukan ekstensi.").into());
    }
    // MV3 adalah standar sekarang; MV2 diterima juga (mesin Chromium di WebView2
    // masih memuatnya untuk banyak ekstensi lama) — lihat adapt() untuk latar MV2.
    if !matches!(m["manifest_version"].as_u64(), Some(2) | Some(3)) {
        return Err(tr("Ekstensi ini memakai format lama (Manifest V2) yang sudah tidak didukung mesin Chromium.").into());
    }
    let list = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect() };
    let mut wants = list(&m["permissions"]);
    wants.extend(list(&m["host_permissions"]));
    wants.extend(m["content_scripts"].as_array().into_iter().flatten().flat_map(|c| list(&c["matches"])));
    wants.sort();
    wants.dedup();
    let icon = m["icons"].as_object().and_then(|o| {
        let mut all: Vec<(i32, &Value)> = o.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect();
        all.sort_by_key(|(n, _)| if *n >= 48 { *n } else { 10_000 - n });
        let p = page(all.first()?.1);
        (!p.is_empty()).then(|| dir.join(p))
    });
    let options = page(&m["options_ui"]["page"]);
    // MV2 memakai browser_action/page_action; MV3 memakai action.
    let mut popup = page(&m["action"]["default_popup"]);
    if popup.is_empty() {
        popup = page(&m["browser_action"]["default_popup"]);
    }
    if popup.is_empty() {
        popup = page(&m["page_action"]["default_popup"]);
    }
    let side_panel = page(&m["side_panel"]["default_path"]);
    let options = if options.is_empty() { page(&m["options_page"]) } else { options };
    let mut commands: Vec<(String, String, String)> = m["commands"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, v)| {
            let key = v["suggested_key"]["default"]
                .as_str()
                .or_else(|| v["suggested_key"]["windows"].as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            (name.clone(), key, text(dir, &m, v["description"].as_str().unwrap_or("")))
        })
        .collect();
    commands.sort();
    let bg = {
        let sw = page(&m["background"]["service_worker"]);
        if sw.is_empty() { page(&m["background"]["page"]) } else { sw }
    };
    let homepage = m["homepage_url"].as_str().or_else(|| m["homepage"].as_str()).unwrap_or("").trim().to_string();
    let homepage = if homepage.starts_with("https://") || homepage.starts_with("http://") { homepage } else { String::new() };
    // Galat yang bisa dilihat pengguna di kartu dan halaman detail, seperti Chrome.
    let mut errors = Vec::new();
    if m["manifest_version"].as_u64() == Some(2) {
        errors.push(tr("Manifest V2 lama; sebagian fitur mungkin tidak berjalan.").to_string());
    }
    if m["name"].as_str().is_none_or(|n| n.trim().is_empty()) {
        errors.push(tr("Manifest tidak punya nama.").to_string());
    }
    if m["version"].as_str().is_none_or(|n| n.trim().is_empty()) {
        errors.push(tr("Manifest tidak punya versi.").to_string());
    }
    let mut check = |p: &str| {
        if !p.is_empty() && !dir.join(p).is_file() {
            errors.push(trf("Berkas {} tidak ditemukan.", &[&p]));
        }
    };
    check(&popup);
    check(&options);
    check(&side_panel);
    check(&bg);
    if let Some(o) = m["icons"].as_object() {
        for v in o.values() {
            check(&page(v));
        }
    }
    for c in m["content_scripts"].as_array().into_iter().flatten() {
        for f in list(&c["js"]).into_iter().chain(list(&c["css"])) {
            check(&page(&Value::from(f)));
        }
    }
    errors.sort();
    errors.dedup();
    Ok(Info {
        name: text(dir, &m, m["name"].as_str().unwrap_or("?")),
        version: m["version"].as_str().unwrap_or("0").into(),
        about: text(dir, &m, m["description"].as_str().unwrap_or("")),
        click: popup.is_empty()
            && side_panel.is_empty()
            && (m["action"].is_object() || m["browser_action"].is_object())
            && (m["background"]["service_worker"].is_string() || m["background"].is_object()),
        popup,
        side_panel,
        commands,
        omnibox: m["omnibox"]["keyword"].as_str().unwrap_or("").trim().to_ascii_lowercase(),
        options,
        icon,
        access: access(&wants),
        worlds: if wants.iter().any(|w| w == "userScripts") { names(dir, &m) } else { Vec::new() },
        wants,
        size: dir_size(dir),
        errors,
        homepage,
        bg,
        hosts: list(&m["host_permissions"]),
    })
}

/// Tổng dung lượng thư mục tiện ích, có trần số tệp để không quét vô hạn.
fn dir_size(dir: &Path) -> u64 {
    fn walk(dir: &Path, depth: u8, budget: &mut usize) -> u64 {
        let mut total = 0;
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            match f.file_type() {
                Ok(t) if t.is_dir() && depth < 12 => total += walk(&f.path(), depth + 1, budget),
                Ok(t) if t.is_file() => total += f.metadata().map_or(0, |m| m.len()),
                _ => {}
            }
        }
        total
    }
    walk(dir, 0, &mut 20_000)
}

fn address(id: &str, version: &str, response: &str) -> String {
    let engine = crate::engine::version().split(' ').next().unwrap_or("120.0.0.0");
    format!(
        "https://clients2.google.com/service/update2/crx?response={response}&os=win&arch=x64&os_arch=x86_64&prod=chromiumcrx\
         &prodchannel=&prodversion={engine}&lang={}&acceptformat=crx3&x=id%3D{id}{version}%26uc",
        crate::lang::code()
    )
}

/// Id ekstensi dari header CRX3 (signed_header_data → crx_id), untuk berkas `.crx` mana pun.
fn header_id(raw: &[u8]) -> Option<String> {
    let num = |at: usize| Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?) as usize);
    if !raw.starts_with(b"Cr24") || num(4)? != 3 {
        return None;
    }
    let head = raw.get(12..num(8)?.checked_add(12)?)?;
    let signed = fields(head)?.into_iter().find(|f| f.0 == 10000)?.1;
    let cid = fields(signed)?.into_iter().find(|f| f.0 == 1)?.1;
    (cid.len() == 16).then(|| cid.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect())
}

/// Siapkan ekstensi dari berkas `.crx` yang dipilih pengguna (bukan dari toko).
/// Id diambil dari header paket, lalu kuncinya dicocokkan dan paketnya dibongkar.
pub fn open_file(dir: &Path, file: &Path) -> Result<(String, Info), String> {
    let bad = || tr("Paket ekstensinya rusak.").to_string();
    // Ukuran dicek dulu supaya berkas raksasa tidak dimuat ke memori.
    if std::fs::metadata(file).map_err(|e| e.to_string())?.len() > MAX as u64 {
        return Err(bad());
    }
    let raw = std::fs::read(file).map_err(|e| e.to_string())?;
    let id = header_id(&raw).ok_or_else(bad)?;
    let (key, zip) = split(&raw, &id).ok_or_else(bad)?;
    let info = unpack(dir, &id, key, zip, true)?;
    Ok((id, info))
}

/// Penyesuai API tab untuk ekstensi. WebView2 tidak menyuntikkan skrip ke halaman ekstensi,
/// jadi `adapt` menaruhnya di berkas ekstensi itu sendiri.
const SHIM: &str = include_str!("../assets/ekstensi.js");

fn shim_hash() -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in SHIM.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// Alamat shim berpenanda isi: mesin web meng-cache modul service worker,
/// jadi shim baru hanya terbaca bila alamat impornya ikut berubah.
fn shim_url() -> String {
    format!("/aura-ekstensi.js?v={}", shim_hash())
}

/// Nama berkas pembungkus worker, ikut berubah bersama shim supaya mesin
/// mendaftarkan service worker baru dan tidak menjalankan shim lama dari cache.
fn worker_name() -> String {
    format!("aura-latar-{}.js", shim_hash())
}

fn is_wrapper(name: &str) -> bool {
    name == "aura-latar.js" || (name.starts_with("aura-latar-") && name.ends_with(".js"))
}

fn tag() -> String {
    format!("<script src=\"{}\"></script>", shim_url())
}

/// Tulis hanya bila isinya berubah; true bila berubah.
fn put(file: &Path, text: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(file).is_ok_and(|b| b == text) {
        return Ok(false);
    }
    std::fs::write(file, text)?;
    Ok(true)
}

/// Halaman dengan penyesuai sebagai skrip pertamanya. None bila tidak perlu diubah.
fn tagged(html: &[u8]) -> Option<Vec<u8>> {
    let low = html.to_ascii_lowercase();
    let find = |w: &str, from: usize| low[from..].windows(w.len()).position(|x| x == w.as_bytes()).map(|n| n + from);
    let script = find("<script", 0)?;
    if let Some(at) = find("/aura-ekstensi.js", 0) {
        // Sudah terpasang: segarkan penanda isinya bila shim berubah.
        let end = html[at..].iter().position(|b| *b == b'"' || *b == b'\'').map(|n| at + n)?;
        let want = shim_url();
        if &html[at..end] == want.as_bytes() {
            return None;
        }
        return Some([&html[..at], want.as_bytes(), &html[end..]].concat());
    }
    let mut from = 0;
    let head = loop {
        let Some(at) = find("<head", from) else { break None };
        if low.get(at + 5).is_some_and(|c| *c == b'>' || c.is_ascii_whitespace()) {
            break find(">", at).map(|n| n + 1);
        }
        from = at + 5; // <header>
    };
    let at = head.filter(|h| *h <= script).unwrap_or(script);
    Some([&html[..at], tag().as_bytes(), &html[at..]].concat())
}

fn pages(dir: &Path, depth: u8, changed: &mut bool) -> std::io::Result<()> {
    for f in std::fs::read_dir(dir)?.flatten() {
        let (p, kind) = (f.path(), f.file_type()?);
        if kind.is_dir() && depth < 12 {
            pages(&p, depth + 1, changed)?;
        } else if kind.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")) {
            if let Some(new) = tagged(&std::fs::read(&p)?) {
                *changed |= put(&p, &new)?;
            }
        }
    }
    Ok(())
}

/// Versi sedikit lebih tinggi: mesin web hanya membaca ulang service worker bila versinya berubah.
fn bump(v: &str) -> String {
    let mut n: Vec<u32> = v.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let full = n.len() >= 4;
    match n.last_mut() {
        Some(l) if full => *l = if *l < 65535 { *l + 1 } else { 0 },
        _ => n.push(1),
    }
    n.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".")
}

/// Pasang penyesuai Aura di folder ekstensi. Aman dijalankan berulang kali.
/// `known`: ekstensinya sudah pernah dimuat mesin web.
pub fn adapt(dir: &Path, known: bool) -> std::io::Result<()> {
    let file = dir.join("manifest.json");
    let Some(mut m) = json(&file) else { return Ok(()) };
    let mut changed = put(&dir.join("aura-ekstensi.js"), SHIM.as_bytes())?;
    changed |= put(&dir.join("aura-klik.html"), format!("<!doctype html><title>Aura</title>{}", tag()).as_bytes())?;
    // Halaman sinyal: shim menavigasi ke sini untuk meminta Aura membuka panel
    // samping / popup (chrome.sidePanel.open dan action.openPopup tidak punya
    // tuan rumah UI di WebView2). Navigasinya dicegat mesin sebelum dimuat.
    for signal in ["aura-panel.html", "aura-popup.html", "aura-bridge.html"] {
        changed |= put(&dir.join(signal), format!("<!doctype html><title>Aura</title>{}", tag()).as_bytes())?;
    }
    // MV2: skrip latar dibungkus halaman latar supaya shim ikut berjalan di sana.
    if m["manifest_version"].as_u64() == Some(2) {
        if let Some(scripts) = m["background"]["scripts"].as_array().cloned() {
            let mut html = format!("<!doctype html><title>Aura</title>{}", tag());
            for s in scripts.iter().filter_map(|s| s.as_str()) {
                let p = page(&Value::from(s));
                if !p.is_empty() {
                    html.push_str(&format!("<script src=\"/{}\"></script>", p.replace('"', "%22")));
                }
            }
            put(&dir.join("aura-latar.html"), html.as_bytes())?;
            let persistent = m["background"]["persistent"].as_bool().unwrap_or(true);
            m["background"] = serde_json::json!({ "page": "aura-latar.html", "persistent": persistent });
            changed = true;
        }
    }
    if m["permissions"].as_array().is_some_and(|l| l.iter().any(|x| x == "userScripts")) {
        changed |= put(&dir.join("aura-skrip.js"), include_bytes!("../assets/skrip.js"))?;
        changed |= put(&dir.join("aura-kode.js"), include_bytes!("../assets/kode.js"))?;
    }
    pages(dir, 0, &mut changed)?;
    let own = page(&m["background"]["service_worker"]);
    let (base, name) = own.rsplit_once('/').map_or(("", own.as_str()), |(b, n)| (b, n));
    if !own.is_empty() {
        // Pembungkusnya di folder yang sama, supaya alamat relatif di dalam kode ekstensi tidak berubah.
        // Bila sudah terbungkus, nama worker aslinya dibaca kembali dari pembungkus lama,
        // dan pembungkus ditulis ulang supaya penanda isi shim selalu segar.
        let original = if is_wrapper(name) {
            std::fs::read_to_string(dir.join(base).join(name)).ok().and_then(|old| {
                old.split('"').find(|s| s.starts_with("./")).map(|s| s[2..].to_string())
            })
        } else {
            Some(name.replace('%', "%25").replace('#', "%23").replace('?', "%3F"))
        };
        if let Some(original) = original {
            let url = Value::from(format!("./{original}"));
            let code = if m["background"]["type"] == "module" {
                format!("import \"{}\";\nimport {url};\n", shim_url())
            } else {
                format!("importScripts(\"{}\", {url});\n", shim_url())
            };
            let worker = worker_name();
            changed |= put(&dir.join(base).join(&worker), code.as_bytes())?;
            if name != worker {
                m["background"]["service_worker"] = if base.is_empty() { worker.into() } else { format!("{base}/{worker}").into() };
                changed = true;
            }
        }
    }
    // Quyền truy cập trang + URL tệp do người dùng chọn ở trang chi tiết:
    // viết lại manifest từ bản gốc đã lưu trong aura-site.json (xem write_site).
    if let Some(cfg) = json(&dir.join("aura-site.json")) {
        changed |= apply_site(&mut m, &cfg);
    }
    if changed {
        if known {
            m["version"] = bump(m["version"].as_str().unwrap_or("0")).into();
        }
        put(&file, m.to_string().as_bytes())?;
    }
    Ok(())
}

// ---- Quyền truy cập trang (site access) kiểu Chrome/Brave ----

/// 0 = mọi trang (mặc định của manifest), 1 = khi bấm, 2 = trang cụ thể.
pub const SITE_ALL: u8 = 0;
pub const SITE_CLICK: u8 = 1;
pub const SITE_SPECIFIC: u8 = 2;

fn is_host_pattern(s: &str) -> bool {
    s == "<all_urls>" || s.contains("://")
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect()
}

/// Chuẩn hoá danh sách trang người dùng gõ thành match pattern của Chrome.
/// "example.com" -> "*://*.example.com/*" (khớp cả example.com lẫn tên miền con);
/// pattern đầy đủ chứa "://" giữ nguyên; "file" -> "file:///*".
pub fn parse_sites(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let t = raw.trim().trim_end_matches('/');
        if t.is_empty() {
            continue;
        }
        let p = if t.eq_ignore_ascii_case("file") || t.eq_ignore_ascii_case("file://") {
            "file:///*".to_string()
        } else if t.contains("://") {
            if t.ends_with("/*") || t == "<all_urls>" { t.to_string() } else { format!("{t}/*") }
        } else if t == "<all_urls>" {
            t.to_string()
        } else {
            let host = t.trim_start_matches("*.").trim_start_matches('.');
            if host.is_empty() || !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-*".contains(c)) {
                continue;
            }
            format!("*://*.{host}/*")
        };
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Ghi lựa chọn truy cập trang vào aura-site.json trong thư mục tiện ích.
/// Lần đầu ghi thì chụp lại host_permissions / quyền host / content_scripts
/// gốc của manifest; các lần sau giữ nguyên bản gốc đó để khôi phục được
/// khi người dùng chọn lại "mọi trang". adapt() áp lựa chọn này vào manifest.
pub fn write_site(dir: &Path, mode: u8, sites: &[String], allow_file: bool) -> std::io::Result<()> {
    let file = dir.join("aura-site.json");
    let old = json(&file);
    let orig = |key: &str, capture: &dyn Fn() -> Value| -> Value {
        old.as_ref().and_then(|o| o.get(key)).cloned().unwrap_or_else(capture)
    };
    let m = json(&dir.join("manifest.json")).unwrap_or_default();
    let cfg = serde_json::json!({
        "mode": mode.min(2),
        "sites": sites,
        "allow_file": allow_file,
        "orig_host": orig("orig_host", &|| m.get("host_permissions").cloned().unwrap_or(Value::Null)),
        "orig_perm_hosts": orig("orig_perm_hosts", &|| {
            Value::from(str_list(&m["permissions"]).into_iter().filter(|p| is_host_pattern(p)).collect::<Vec<_>>())
        }),
        "orig_content": orig("orig_content", &|| m.get("content_scripts").cloned().unwrap_or(Value::Null)),
    });
    put(&file, cfg.to_string().as_bytes())?;
    Ok(())
}

/// Áp lựa chọn truy cập trang vào manifest (hàm thuần, có kiểm thử).
/// - Khi bấm: bỏ host_permissions, quyền host trong permissions và
///   content_scripts (WebView2 không có activeTab thật, nên tiện ích chỉ
///   chạy khi người dùng mở popup của nó; script trang không tự chạy nữa).
/// - Trang cụ thể: host_permissions và matches của content_scripts thu về
///   đúng danh sách đã chọn.
/// - Mọi trang: khôi phục nguyên bản gốc đã chụp.
/// allow_file=false luôn gỡ file:///* khỏi host_permissions và matches,
/// kể cả khi manifest gốc xin sẵn (đúng mặc định của Chrome).
/// Trả về true nếu manifest thay đổi.
pub fn apply_site(m: &mut Value, cfg: &Value) -> bool {
    let before = m.clone();
    let mode = cfg["mode"].as_u64().unwrap_or(0).min(2) as u8;
    let sites = str_list(&cfg["sites"]);
    let allow_file = cfg["allow_file"].as_bool().unwrap_or(false);
    let mut hosts: Vec<String> = match mode {
        SITE_CLICK => Vec::new(),
        SITE_SPECIFIC => sites.clone(),
        _ => str_list(&cfg["orig_host"]),
    };
    hosts.retain(|h| allow_file || !h.starts_with("file:"));
    if allow_file && !hosts.iter().any(|h| h == "file:///*") {
        hosts.push("file:///*".into());
    }
    match m.as_object_mut() {
        Some(o) => {
            if hosts.is_empty() {
                o.remove("host_permissions");
            } else {
                o.insert("host_permissions".into(), Value::from(hosts.clone()));
            }
        }
        None => return false,
    }
    // Quyền dạng host lẫn trong permissions (kiểu MV2) cũng theo lựa chọn.
    if m["permissions"].is_array() {
        let mut perms: Vec<String> = str_list(&m["permissions"]).into_iter().filter(|p| !is_host_pattern(p)).collect();
        let extra: Vec<String> = match mode {
            SITE_CLICK => Vec::new(),
            SITE_SPECIFIC => sites.clone(),
            _ => str_list(&cfg["orig_perm_hosts"]),
        };
        for p in extra.into_iter().filter(|p| allow_file || !p.starts_with("file:")) {
            if !perms.contains(&p) {
                perms.push(p);
            }
        }
        m["permissions"] = Value::from(perms);
    }
    // content_scripts: matches quyết định script tự chạy trên trang nào.
    let orig_content = cfg.get("orig_content").cloned().unwrap_or(Value::Null);
    let mut content: Option<Value> = match mode {
        SITE_CLICK => None,
        SITE_SPECIFIC => match orig_content.as_array() {
            Some(list) if !sites.is_empty() => {
                let mut list = list.clone();
                for c in list.iter_mut() {
                    c["matches"] = Value::from(sites.clone());
                }
                Some(Value::Array(list))
            }
            _ => None,
        },
        _ => (!orig_content.is_null()).then_some(orig_content),
    };
    if !allow_file {
        if let Some(list) = content.as_mut().and_then(|c| c.as_array_mut()) {
            list.retain_mut(|c| {
                let matches: Vec<String> =
                    str_list(&c["matches"]).into_iter().filter(|p| !p.starts_with("file:")).collect();
                if matches.is_empty() {
                    false
                } else {
                    c["matches"] = Value::from(matches);
                    true
                }
            });
            if list.is_empty() {
                content = None;
            }
        }
    }
    if let Some(o) = m.as_object_mut() {
        match content {
            Some(c) => {
                o.insert("content_scripts".into(), c);
            }
            None => {
                o.remove("content_scripts");
            }
        }
    }
    *m != before
}

// ---- Tiện ích chưa đóng gói (load unpacked) và đóng gói ----

/// ID ổn định cho thư mục chưa đóng gói: băm đường dẫn tuyệt đối (chữ thường)
/// thành 32 ký tự a-p. Chỉ dùng làm dự phòng khi không sinh được khóa:
/// máy web tự gán ID theo khóa trong manifest (hoặc theo đường dẫn thư mục
/// đã cài), nên ID theo đường dẫn nguồn thường không khớp ID của máy.
pub fn unpacked_id(path: &Path) -> String {
    let norm = path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
    id_from_der(norm.as_bytes())
}

/// ID tiện ích từ khóa công khai DER (hoặc bất kỳ dữ liệu nào): SHA-256,
/// 16 byte đầu, mỗi nửa byte thành một ký tự a-p. Đúng cách Chrome sinh ID.
pub fn id_from_der(der: &[u8]) -> String {
    sha256(der)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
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
    let clean: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let pad = chunk.iter().filter(|c| **c == b'=').count();
        let mut n: u32 = 0;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c).unwrap_or(0) << (18 - 6 * i);
            if *c != b'=' && val(*c).is_none() {
                return None;
            }
        }
        out.push((n >> 16) as u8);
        if pad < 2 && chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 && chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// Khóa "key" hiện có trong manifest của thư mục, kèm ID suy ra từ nó.
pub fn manifest_key(dir: &Path) -> Option<(String, String)> {
    let key = json(&dir.join("manifest.json"))?["key"].as_str()?.to_string();
    let der = b64_decode(&key)?;
    Some((id_from_der(&der), key))
}

/// Dựng SubjectPublicKeyInfo DER cho khóa RSA từ modulus/exponent (ASN.1).
/// Đây là dạng Chrome chờ trong trường "key" của manifest.
fn spki_der(modulus: &[u8], exponent: &[u8]) -> Vec<u8> {
    fn len(out: &mut Vec<u8>, n: usize) {
        if n < 128 {
            out.push(n as u8);
        } else if n < 256 {
            out.extend([0x81, n as u8]);
        } else {
            out.extend([0x82, (n >> 8) as u8, n as u8]);
        }
    }
    fn tlv(out: &mut Vec<u8>, tag: u8, body: &[u8]) {
        out.push(tag);
        len(out, body.len());
        out.extend(body);
    }
    fn int(out: &mut Vec<u8>, v: &[u8]) {
        let v = v.iter().skip_while(|b| **b == 0).copied().collect::<Vec<_>>();
        let v = if v.is_empty() { vec![0] } else { v };
        let mut body = Vec::new();
        if v[0] & 0x80 != 0 {
            body.push(0);
        }
        body.extend(v);
        tlv(out, 0x02, &body);
    }
    let mut rsa = Vec::new();
    int(&mut rsa, modulus);
    int(&mut rsa, exponent);
    let mut rsa_seq = Vec::new();
    tlv(&mut rsa_seq, 0x30, &rsa);
    let mut bit = vec![0u8];
    bit.extend(rsa_seq);
    // AlgorithmIdentifier: OID rsaEncryption (1.2.840.113549.1.1.1) + NULL.
    let alg = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
    let mut body = alg.to_vec();
    tlv(&mut body, 0x03, &bit);
    let mut out = Vec::new();
    tlv(&mut out, 0x30, &body);
    out
}

/// Sinh cặp khóa RSA bằng BCrypt của Windows, trả (ID, khóa công khai base64)
/// để ghi vào manifest tiện ích chưa đóng gói. Nhờ khóa này máy web gán đúng
/// ID Aura đang quản lý, giống tiện ích từ cửa hàng. Khóa riêng không lưu lại.
pub fn make_unpacked_key() -> Option<(String, String)> {
    use windows::Win32::Security::Cryptography::{
        BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptExportKey, BCryptFinalizeKeyPair, BCryptGenerateKeyPair,
        BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_KEY_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
        BCRYPT_RSAPUBLIC_BLOB, BCRYPT_RSA_ALGORITHM,
    };
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_RSA_ALGORITHM, None, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0)).is_err() {
            return None;
        }
        let mut key = BCRYPT_KEY_HANDLE::default();
        let ok = BCryptGenerateKeyPair(alg, &mut key, 2048, 0).is_ok() && BCryptFinalizeKeyPair(key, 0).is_ok();
        let result = ok.then(|| {
            let mut need = 0u32;
            if BCryptExportKey(key, None, BCRYPT_RSAPUBLIC_BLOB, None, &mut need, 0).is_err() {
                return None;
            }
            let mut blob = vec![0u8; need as usize];
            let mut got = 0u32;
            if BCryptExportKey(key, None, BCRYPT_RSAPUBLIC_BLOB, Some(&mut blob), &mut got, 0).is_err() {
                return None;
            }
            blob.truncate(got as usize);
            // BCRYPT_RSAKEY_BLOB: 6 u32 đầu, rồi exponent, rồi modulus.
            let field = |at: usize| -> Option<usize> {
                Some(u32::from_le_bytes(blob.get(at..at + 4)?.try_into().ok()?) as usize)
            };
            let (exp_len, mod_len) = (field(8)?, field(12)?);
            let exp = blob.get(24..24 + exp_len)?;
            let modulus = blob.get(24 + exp_len..24 + exp_len + mod_len)?;
            let der = spki_der(modulus, exp);
            Some((id_from_der(&der), b64(&der)))
        });
        let _ = BCryptDestroyKey(key);
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        result.flatten()
    }
}

/// Chép đệ quy một thư mục tiện ích vào nơi Aura quản lý. Bỏ .git và
/// node_modules (nặng, không cần khi chạy); giữ nguyên mọi thứ còn lại.
pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for f in std::fs::read_dir(src)?.flatten() {
        let name = f.file_name();
        if name == ".git" || name == "node_modules" {
            continue;
        }
        let (from, to) = (f.path(), dst.join(&name));
        match f.file_type() {
            Ok(t) if t.is_dir() => copy_dir(&from, &to)?,
            Ok(t) if t.is_file() => {
                std::fs::copy(&from, &to)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Thư mục Downloads của người dùng Windows.
pub fn downloads_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(p).join("Downloads");
    }
    std::env::temp_dir()
}

/// Đóng gói thư mục tiện ích thành .zip trong Downloads bằng tar của Windows
/// (manifest nằm ở gốc zip). Đây không phải .crx có chữ ký; Aura nói rõ vậy.
pub fn pack_zip(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let safe = safe.trim();
    let out = downloads_dir().join(format!("{}.zip", if safe.is_empty() { "extension" } else { safe }));
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\tar.exe");
    let run = std::process::Command::new(tar)
        .arg("-a")
        .arg("-cf")
        .arg(&out)
        .arg("--exclude")
        .arg(".git")
        .arg("--exclude")
        .arg("node_modules")
        // Tệp shim Aura chèn vào thư mục đã cài không thuộc về tiện ích.
        .args([
            "--exclude", "aura-ekstensi.js", "--exclude", "aura-klik.html", "--exclude", "aura-panel.html",
            "--exclude", "aura-popup.html", "--exclude", "aura-bridge.html", "--exclude", "aura-latar*.js",
            "--exclude", "aura-latar.html", "--exclude", "aura-skrip.js", "--exclude", "aura-kode.js",
            "--exclude", "aura-site.json",
        ])
        .arg("-C")
        .arg(folder)
        .arg(".")
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if run.status.success() && out.is_file() {
        Ok(out)
    } else {
        Err(tr("Mengemas ekstensi gagal.").to_string())
    }
}

/// Izin `activeTab` baru berlaku setelah klik di tombol asli peramban, yang tidak ada di WebView2.
/// Gantinya akses situs biasa, yang ikut ditampilkan di pertanyaan sebelum memasang.
fn widen(m: &mut Value) {
    let has = |m: &Value, k: &str, w: &str| m[k].as_array().is_some_and(|l| l.iter().any(|x| x == w));
    if has(m, "permissions", "activeTab") && has(m, "permissions", "scripting") && !has(m, "host_permissions", "<all_urls>") {
        match m["host_permissions"].as_array_mut() {
            Some(l) => l.push("<all_urls>".into()),
            None => m["host_permissions"] = serde_json::json!(["<all_urls>"]),
        }
    }
}

/// Unduh ekstensi dan siapkan di `<id>.baru`. Belum dipasang ke mesin.
/// Unduhannya lewat HTTPS dari Google, dan kunci di paketnya harus cocok dengan `id`.
pub fn fetch(dir: &Path, id: &str, wide: bool) -> Result<Info, String> {
    let bad = || tr("Paket ekstensinya rusak.").to_string();
    if !valid(id) {
        return Err(bad());
    }
    let raw = http_max("GET", &address(id, "%26installsource%3Dondemand", "redirect"), "", &[], MAX).map_err(|e| match e.as_str() {
        "HTTP 204" | "HTTP 404" => tr("Chrome Web Store tidak menyediakan ekstensi ini untuk Aura.").into(),
        _ => e,
    })?;
    let (key, zip) = split(&raw, id).ok_or_else(bad)?;
    unpack(dir, id, key, zip, wide)
}

fn unpack(dir: &Path, id: &str, key: &[u8], zip: &[u8], wide: bool) -> Result<Info, String> {
    let e = |e: std::io::Error| e.to_string();
    let new = dir.join("ekstensi").join(format!("{id}.baru"));
    if new.exists() {
        std::fs::remove_dir_all(&new).map_err(e)?;
    }
    std::fs::create_dir_all(&new).map_err(e)?;
    let out = (|| {
        let file = new.join("paket.zip");
        std::fs::write(&file, zip).map_err(e)?;
        // tar bawaan Windows membaca ZIP dan menolak nama berkas yang keluar dari folder tujuan.
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\tar.exe");
        let run = std::process::Command::new(tar).arg("-xf").arg(&file).arg("-C").arg(&new).creation_flags(0x0800_0000).output().map_err(e)?;
        std::fs::remove_file(&file).map_err(e)?;
        if !run.status.success() {
            return Err(tr("Paket ekstensinya rusak.").to_string());
        }
        // Folder tanda tangan toko tidak diterima mesin untuk ekstensi yang dimuat dari folder.
        let _ = std::fs::remove_dir_all(new.join("_metadata"));
        read(&new)?;
        // Dengan kunci aslinya, id ekstensi sama seperti di Chrome.
        let file = new.join("manifest.json");
        let mut m = json(&file).unwrap_or_default();
        m["key"] = b64(key).into();
        if let Some(o) = m.as_object_mut() {
            o.remove("update_url");
        }
        if wide {
            widen(&mut m);
        }
        std::fs::write(&file, m.to_string()).map_err(e)?;
        adapt(&new, false).map_err(e)?;
        read(&new)
    })();
    if out.is_err() {
        let _ = std::fs::remove_dir_all(&new);
    }
    out
}

/// Pasang folder yang sudah disiapkan. Folder lama baru dihapus setelah penggantinya di tempat.
pub fn swap(dir: &Path, id: &str) -> std::io::Result<()> {
    let base = dir.join("ekstensi");
    let (now, new, old) = (base.join(id), base.join(format!("{id}.baru")), base.join(format!("{id}.lama")));
    if new.join("manifest.json").is_file() {
        if now.exists() {
            if old.exists() {
                std::fs::remove_dir_all(&old)?;
            }
            std::fs::rename(&now, &old)?;
        }
        if let Err(e) = std::fs::rename(&new, &now) {
            let _ = std::fs::rename(&old, &now);
            return Err(e);
        }
    }
    let _ = std::fs::remove_dir_all(old);
    Ok(())
}

pub fn discard(dir: &Path, id: &str) {
    let _ = std::fs::remove_dir_all(dir.join("ekstensi").join(format!("{id}.baru")));
}

fn offered(xml: &str) -> Option<&str> {
    let t = &xml[xml.find("<updatecheck")?..];
    let t = &t[..t.find('>')?];
    let v = t.split(" version=\"").nth(1)?.split('"').next()?;
    (t.contains("status=\"ok\"") && !v.is_empty()).then_some(v)
}

/// Siapkan versi baru sebuah ekstensi; dipakai saat Aura dibuka berikutnya.
/// Versi yang meminta izin tambahan tidak dipasang diam-diam.
pub fn refresh(dir: &Path, id: &str, now: &Info) {
    let ask = address(id, &format!("%26v%3D{}", now.version), "updatecheck");
    let Ok(raw) = http_max("GET", &ask, "", &[], 1_000_000) else { return };
    let xml = String::from_utf8_lossy(&raw);
    if offered(&xml).is_none_or(|v| v == now.version) {
        return;
    }
    // Ekstensi dari versi Aura lama belum disetujui untuk akses pengganti `activeTab`.
    let wide = now.wants.iter().any(|w| w == "<all_urls>");
    if fetch(dir, id, wide).is_ok_and(|i| i.wants.iter().any(|w| !now.wants.contains(w))) {
        discard(dir, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_toko() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en")), Some(id));
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/{id}")), Some(id));
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/u/0/detail/ublock-origin-lite/{id}")), Some(id));
        assert_eq!(store_id(&format!("https://chrome.google.com/webstore/detail/ublock-origin-lite/{id}")), Some(id));
        assert_eq!(store_id("https://chromewebstore.google.com/category/extensions"), None);
        assert_eq!(store_id(&format!("https://palsu.com/detail/x/{id}")), None);
    }

    #[test]
    fn paket_crx() {
        let key = b"kunci-publik";
        let id: String = sha256(key)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect();
        let mut proof = vec![0x0a, key.len() as u8];
        proof.extend(key);
        let mut head = vec![0x12, proof.len() as u8];
        head.extend(&proof);
        let mut raw = b"Cr24\x03\0\0\0".to_vec();
        raw.extend((head.len() as u32).to_le_bytes());
        raw.extend(&head);
        raw.extend(b"PK isi");
        assert_eq!(split(&raw, &id), Some((&key[..], &b"PK isi"[..])));
        assert_eq!(split(&raw, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), None);
        for n in 0..raw.len() - 6 {
            assert_eq!(split(&raw[..n], &id), None);
        }
        assert_eq!((b64(b"abcd"), b64(b"abc")), ("YWJjZA==".into(), "YWJj".into()));
    }

    #[test]
    fn izin_dan_versi() {
        let w = |v: &[&str]| access(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).len();
        assert_eq!((w(&["storage"]), w(&["<all_urls>", "*://*/*", "tabs"]), w(&["https://a.com/*"])), (0, 2, 1));
        assert_eq!(offered("<app><updatecheck codebase=\"x\" version=\"1.2\" status=\"ok\"/></app>"), Some("1.2"));
        assert_eq!(offered("<app><updatecheck status=\"noupdate\"/></app>"), None);
        assert_eq!(page(&"../x.html".into()), "");
    }

    #[test]
    fn penyesuai() {
        let dir = std::env::temp_dir().join(format!("aura-adapt-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("js")).unwrap();
        let manifest = |s: &str| std::fs::write(dir.join("manifest.json"), s).unwrap();
        manifest(r#"{"manifest_version":3,"version":"1.2","action":{},"background":{"service_worker":"js/a.js"},"permissions":["tabCapture"]}"#);
        std::fs::write(dir.join("js/p.html"), "<!DOCTYPE html><html><HEAD lang=x><script src=a></script>").unwrap();
        adapt(&dir, false).unwrap();
        adapt(&dir, true).unwrap(); // kedua kali tidak ada yang berubah, versinya pun tidak
        assert_eq!(json(&dir.join("manifest.json")).unwrap()["version"], "1.2");
        assert_eq!(std::fs::read_to_string(dir.join("js/p.html")).unwrap(), format!("<!DOCTYPE html><html><HEAD lang=x>{}<script src=a></script>", tag()));
        assert_eq!(json(&dir.join("manifest.json")).unwrap()["background"]["service_worker"], format!("js/{}", worker_name()));
        assert_eq!(std::fs::read_to_string(dir.join("js").join(worker_name())).unwrap(), format!("importScripts(\"{}\", \"./a.js\");\n", shim_url()));
        let i = read(&dir).unwrap();
        assert!(i.click && i.captures());
        manifest(r#"{"manifest_version":3,"background":{"service_worker":"b.js","type":"module"}}"#);
        adapt(&dir, true).unwrap();
        assert_eq!(json(&dir.join("manifest.json")).unwrap()["version"], "0.1");
        assert_eq!(std::fs::read_to_string(dir.join(worker_name())).unwrap(), format!("import \"{}\";\nimport \"./b.js\";\n", shim_url()));
        assert!(!read(&dir).unwrap().click);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((bump("1.2").as_str(), bump("1.2.3.4").as_str()), ("1.2.1", "1.2.3.5"));
        assert_eq!(tagged(b"<header></header><script>1</script>").unwrap(), format!("<header></header>{}<script>1</script>", tag()).into_bytes());
        assert!(tagged(b"<p>tanpa skrip").is_none());

        let mut m = serde_json::json!({"permissions": ["activeTab", "scripting"]});
        widen(&mut m);
        widen(&mut m);
        assert_eq!(m["host_permissions"], serde_json::json!(["<all_urls>"]));
        let mut m = serde_json::json!({"permissions": ["activeTab"]});
        widen(&mut m);
        assert!(m.get("host_permissions").is_none_or(|v| v.is_null()));
    }

    #[test]
    fn unduhan_crx() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        // Nama berkas <id>_<versi>.crx dari panel unduhan (alamat sudah dibuang).
        assert_eq!(
            download_id("permanently-removed.invalid", &format!("C:\\Users\\a\\Downloads\\{id}_62114.crx")),
            Some(id.to_string())
        );
        // Nama berkas huruf besar dari blob redirect.
        assert_eq!(download_id("", &format!("{}_2026.crx", id.to_uppercase())), Some(id.to_string()));
        // Dari alamat layanan CRX langsung.
        assert_eq!(
            download_id(&format!("https://clients2.google.com/service/update2/crx?x=id%3D{id}%26uc"), "berkas"),
            Some(id.to_string())
        );
        // Unduhan biasa tidak disentuh.
        assert_eq!(download_id("https://contoh.com/a.zip", "a.zip"), None);
        assert_eq!(download_id("https://contoh.com/report.pdf", "report.pdf"), None);
    }

    #[test]
    fn sinyal_panel() {
        let id = "jnakhhjmpmoohbjgfccbccfoifnmbdjd";
        assert_eq!(
            signal(&format!("chrome-extension://{id}/aura-panel.html?p=panel%2Findex.html")),
            Some((id.into(), "panel", "panel/index.html".into()))
        );
        assert_eq!(signal(&format!("chrome-extension://{id}/aura-panel.html?&c=1")).map(|s| s.1), Some("panel-close"));
        assert_eq!(signal(&format!("chrome-extension://{id}/aura-popup.html")).map(|s| s.1), Some("popup"));
        assert_eq!(signal(&format!("chrome-extension://{id}/aura-panel.html?p=../jahat")).map(|s| s.2), Some(String::new()));
        assert_eq!(signal("https://contoh.com/aura-panel.html"), None);
        assert_eq!(
            signal(&format!("chrome-extension://{id}/aura-bridge.html?d=%7B%22t%22%3A%22menus%22%7D")),
            Some((id.into(), "bridge", "{\"t\":\"menus\"}".into()))
        );
        assert_eq!(signal(&format!("chrome-extension://{id}/panel/index.html")), None);
    }

    #[test]
    fn akses_situs() {
        let orig = serde_json::json!({
            "manifest_version": 3, "name": "X", "version": "1",
            "permissions": ["storage", "https://lama.com/*"],
            "host_permissions": ["<all_urls>", "file:///*"],
            "content_scripts": [{ "matches": ["<all_urls>", "file:///*"], "js": ["a.js"] }]
        });
        let cfg = |mode: u8, sites: Vec<&str>, allow_file: bool| {
            serde_json::json!({
                "mode": mode, "sites": sites, "allow_file": allow_file,
                "orig_host": ["<all_urls>", "file:///*"],
                "orig_perm_hosts": ["https://lama.com/*"],
                "orig_content": [{ "matches": ["<all_urls>", "file:///*"], "js": ["a.js"] }]
            })
        };
        // Mọi trang + không cho tệp: gỡ file:///* ở cả host lẫn matches.
        let mut m = orig.clone();
        assert!(apply_site(&mut m, &cfg(SITE_ALL, vec![], false)));
        assert_eq!(m["host_permissions"], serde_json::json!(["<all_urls>"]));
        assert_eq!(m["content_scripts"][0]["matches"], serde_json::json!(["<all_urls>"]));
        assert!(!apply_site(&mut m, &cfg(SITE_ALL, vec![], false))); // idempotent
        // Cho phép tệp thì khôi phục đúng bản gốc.
        assert!(apply_site(&mut m, &cfg(SITE_ALL, vec![], true)));
        assert_eq!(m["host_permissions"], serde_json::json!(["<all_urls>", "file:///*"]));
        // Khi bấm: không còn quyền host nào, content script không tự chạy.
        assert!(apply_site(&mut m, &cfg(SITE_CLICK, vec![], false)));
        assert!(m.get("host_permissions").is_none() && m.get("content_scripts").is_none());
        assert_eq!(m["permissions"], serde_json::json!(["storage"]));
        // Trang cụ thể: thu về đúng danh sách, kể cả từ trạng thái khi-bấm.
        let sites = parse_sites("example.com, https://a.id/*; file");
        assert_eq!(sites, ["*://*.example.com/*", "https://a.id/*", "file:///*"]);
        assert!(apply_site(&mut m, &cfg(SITE_SPECIFIC, sites.iter().map(String::as_str).collect(), true)));
        assert_eq!(m["host_permissions"], serde_json::json!(sites));
        assert_eq!(m["content_scripts"][0]["matches"], serde_json::json!(sites));
        // Quay lại mọi trang từ bất kỳ trạng thái nào cũng ra bản gốc (trừ file khi tắt).
        assert!(apply_site(&mut m, &cfg(SITE_ALL, vec![], true)));
        assert_eq!(m["host_permissions"], orig["host_permissions"]);
        assert_eq!(m["content_scripts"], orig["content_scripts"]);
        assert_eq!(parse_sites("  "), Vec::<String>::new());
        assert_eq!(parse_sites("*.contoh.id"), ["*://*.contoh.id/*"]);
    }

    #[test]
    fn id_chua_dong_goi() {
        let a = unpacked_id(Path::new("C:\\Dev\\My Ext\\"));
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|b| (b'a'..=b'p').contains(&b)));
        // Cùng thư mục, khác cách viết hoa/thường và dấu gạch: cùng ID.
        assert_eq!(a, unpacked_id(Path::new("c:/dev/my ext")));
        assert_ne!(a, unpacked_id(Path::new("C:\\Dev\\Other")));
        // SPKI DER: SEQUENCE ngoài, AlgorithmIdentifier RSA, BIT STRING chứa
        // SEQUENCE(modulus, exponent); số có bit cao nhất được đệm 0.
        let der = spki_der(&[0x80, 0x01], &[0x01, 0x00, 0x01]);
        assert_eq!(der[0], 0x30);
        assert_eq!(&der[2..17], &[0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00]);
        assert!(der.windows(4).any(|w| w == [0x02, 0x03, 0x00, 0x80]));
        assert_eq!(b64_decode(&b64(&der)), Some(der.clone()));
        assert_eq!(id_from_der(&der).len(), 32);
        assert_eq!(b64_decode("!!!"), None);
    }

    #[test]
    fn id_dari_berkas() {
        let cid: Vec<u8> = (0u8..16).collect();
        let mut signed = vec![0x0a, 16u8]; // SignedData: field 1 (crx_id), panjang 16
        signed.extend(&cid);
        let mut head = vec![0x82u8, 0xf1, 0x04]; // tag field 10000, wire type 2
        head.push(signed.len() as u8);
        head.extend(&signed);
        let mut raw = b"Cr24\x03\0\0\0".to_vec();
        raw.extend((head.len() as u32).to_le_bytes());
        raw.extend(&head);
        raw.extend(b"PK isi");
        let want: String = cid.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect();
        assert_eq!(header_id(&raw), Some(want));
        assert_eq!(header_id(b"bukan crx sama sekali"), None);
    }
}
