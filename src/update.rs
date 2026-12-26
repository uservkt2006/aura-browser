//! Cập nhật: đọc bản phát hành mới nhất trên GitHub, tải trình cài đặt của nó và đối chiếu dấu SHA-256.
//! Địa chỉ repo lấy từ `repository` trong Cargo.toml.
use crate::google::{http, sha256};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct News {
    pub version: String,
    url: String,
    sha: String,
}

pub enum Msg {
    News(News),
    NoNews,
    Ready(PathBuf),
    Failed(String),
}

const SETUP: &str = "Aura-Setup.exe";

/// (địa chỉ API bản phát hành, tiền tố địa chỉ tải xuống đáng tin)
pub fn source() -> Option<(String, String)> {
    if let Some(t) = option_env!("AURA_UJI_UPDATE") {
        return Some((format!("{t}latest"), t.into())); // chỉ cho bản build kiểm thử
    }
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    let path = repo.strip_prefix("https://github.com/")?;
    Some((format!("https://api.github.com/repos/{path}/releases/latest"), format!("{repo}/releases/download/")))
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut n = [0; 3];
    for (i, p) in v.split('.').enumerate() {
        *n.get_mut(i)? = p.parse().ok()?;
    }
    Some(n)
}

/// Đúng khi `new` mới hơn `now`. Phiên bản không đọc được coi là không mới.
fn newer(new: &str, now: &str) -> bool {
    matches!((numbers(new), numbers(now)), (Some(a), Some(b)) if a > b)
}

/// Bản phát hành mới nhất, nếu mới hơn phiên bản này và trình cài đặt của nó có dấu kiểm.
pub fn check(api: &str, trusted: &str) -> Option<News> {
    let raw = http("GET", api, "Accept: application/vnd.github+json", &[]).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    if !newer(tag, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let a = v.get("assets")?.as_array()?.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(SETUP))?;
    let url = a.get("browser_download_url")?.as_str()?;
    let sha = a.get("digest")?.as_str()?.strip_prefix("sha256:")?;
    let ok = url.to_ascii_lowercase().starts_with(&trusted.to_ascii_lowercase());
    ok.then(|| News { version: tag.trim_start_matches(['v', 'V']).into(), url: url.into(), sha: sha.to_ascii_lowercase() })
}

/// Tải trình cài đặt xuống `dir`. Tệp có dấu kiểm không khớp không bao giờ được ghi.
pub fn fetch(n: &News, dir: &Path) -> Result<PathBuf, String> {
    let raw = http("GET", &n.url, "", &[])?;
    let got: String = sha256(&raw).iter().map(|b| format!("{b:02x}")).collect();
    if got != n.sha {
        return Err("SHA-256".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join(SETUP);
    std::fs::write(&file, raw).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
#[path = "update_test.rs"]
mod tests;
