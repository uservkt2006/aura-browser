//! Lưu trang web thành ứng dụng desktop kiểu Brave/Chrome (PWA):
//! lối tắt trên Desktop + Start Menu mở Aura ở chế độ ứng dụng (`--app=`),
//! cửa sổ riêng, giao diện tối giản, dùng chung dữ liệu hồ sơ.
//! Danh sách ứng dụng đã cài nằm ở `apps.json` trong thư mục hồ sơ.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InstalledApp {
    pub name: String,
    pub url: String,
    /// File .ico trong `dir/apps/`; trống = dùng icon Aura.
    pub icon: String,
    pub added: u64,
}

impl Default for InstalledApp {
    fn default() -> Self {
        Self { name: String::new(), url: String::new(), icon: String::new(), added: 0 }
    }
}

/// Thông tin manifest của trang đang mở (nếu trang khai báo PWA).
#[derive(Clone, Default)]
pub struct PwaInfo {
    pub name: String,
    pub start_url: String,
    pub icon_url: String,
}

pub fn load(dir: &Path) -> Vec<InstalledApp> {
    crate::store::load(dir, "apps.json").unwrap_or_default()
}

pub fn save(dir: &Path, apps: &[InstalledApp]) -> bool {
    crate::store::save(dir, "apps.json", &apps)
}

/// Tên file an toàn từ tên ứng dụng (giữ chữ có dấu, bỏ ký tự cấm của Windows).
pub fn safe_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32 { ' ' } else { c })
        .collect();
    out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out = out.trim().trim_end_matches('.').chars().take(60).collect();
    if out.is_empty() { "Ứng dụng web".into() } else { out }
}

fn desktop_dir() -> PathBuf {
    // Known folder: đúng cả khi Desktop được chuyển hướng (OneDrive).
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) {
            let path = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            if !path.is_empty() {
                return PathBuf::from(path);
            }
        }
    }
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Desktop")
}

fn start_menu_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Microsoft\\Windows\\Start Menu\\Programs\\Aura Apps")
}

/// Hai lối tắt của một ứng dụng: Desktop và Start Menu.
pub fn shortcut_paths(name: &str) -> [PathBuf; 2] {
    let file = format!("{}.lnk", safe_name(name));
    [desktop_dir().join(&file), start_menu_dir().join(&file)]
}

fn make_shortcut(at: &Path, exe: &Path, app: &InstalledApp, icon: &Path) -> Result<(), String> {
    if let Some(parent) = at.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    unsafe {
        // Cài từ thread nền: COM chưa khởi tạo trên thread này.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(&HSTRING::from(exe)).map_err(|e| e.to_string())?;
        // --app=<url> mở cửa sổ ứng dụng; --app-name giữ tên trên thanh tiêu đề.
        let args = format!("--app={} --app-name={}", app.url, app.name.replace(' ', "\u{00a0}"));
        link.SetArguments(&HSTRING::from(args)).map_err(|e| e.to_string())?;
        if let Some(parent) = exe.parent() {
            let _ = link.SetWorkingDirectory(&HSTRING::from(parent));
        }
        let _ = link.SetDescription(&HSTRING::from(format!("{} — ứng dụng web chạy bằng Aura", app.name)));
        if !icon.as_os_str().is_empty() && icon.exists() {
            let _ = link.SetIconLocation(&HSTRING::from(icon), 0);
        }
        link.cast::<IPersistFile>().map_err(|e| e.to_string())?.Save(&HSTRING::from(at), true).map_err(|e| e.to_string())
    }
}

/// Bọc PNG thành file .ico (ICO chứa PNG nguyên vẹn, Windows Vista+ đọc được).
/// Trả về None nếu byte không phải PNG.
pub fn png_to_ico(png: &[u8]) -> Option<Vec<u8>> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    let mut out = Vec::with_capacity(22 + png.len());
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]); // reserved, type=icon, count=1
    out.push(if w >= 256 { 0 } else { w as u8 });
    out.push(if h >= 256 { 0 } else { h as u8 });
    out.extend_from_slice(&[0, 0, 1, 0, 32, 0]); // palette, planes, bpp
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(png);
    Some(out)
}

/// Cài một ứng dụng: lưu icon (nếu tải được PNG), tạo lối tắt, ghi danh sách.
/// `icon_png` là byte icon đã tải sẵn (rỗng nếu không có).
pub fn install(dir: &Path, name: &str, url: &str, icon_png: &[u8]) -> Result<InstalledApp, String> {
    let name = safe_name(name);
    let mut app = InstalledApp { name, url: url.to_string(), icon: String::new(), added: crate::store::now() };
    if let Some(ico) = png_to_ico(icon_png) {
        let folder = dir.join("apps");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let file = format!("{}.ico", app.name);
        std::fs::write(folder.join(&file), ico).map_err(|e| e.to_string())?;
        let _ = std::fs::write(folder.join(format!("{}.png", app.name)), icon_png);
        app.icon = file;
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let icon_path = if app.icon.is_empty() { PathBuf::new() } else { dir.join("apps").join(&app.icon) };
    for at in shortcut_paths(&app.name) {
        make_shortcut(&at, &exe, &app, &icon_path)?;
    }
    let mut apps = load(dir);
    apps.retain(|a| a.url != app.url);
    apps.push(app.clone());
    if !save(dir, &apps) {
        return Err("Không lưu được danh sách ứng dụng".into());
    }
    Ok(app)
}

/// Gỡ một ứng dụng: xóa lối tắt + icon + khỏi danh sách. Dữ liệu trang giữ nguyên.
pub fn uninstall(dir: &Path, url: &str) -> bool {
    let mut apps = load(dir);
    let Some(pos) = apps.iter().position(|a| a.url == url) else { return false };
    let app = apps.remove(pos);
    for at in shortcut_paths(&app.name) {
        let _ = std::fs::remove_file(at);
    }
    if !app.icon.is_empty() {
        let _ = std::fs::remove_file(dir.join("apps").join(&app.icon));
        let _ = std::fs::remove_file(dir.join("apps").join(format!("{}.png", app.name)));
    }
    save(dir, &apps)
}

/// Mở ứng dụng đã cài trong cửa sổ ứng dụng riêng.
pub fn open(app: &InstalledApp) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg(format!("--app={}", app.url))
        .arg(format!("--app-name={}", app.name.replace(' ', "\u{00a0}")))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_an_toan() {
        assert_eq!(safe_name("YouTube: Music / Premium"), "YouTube Music Premium");
        assert_eq!(safe_name("  "), "Ứng dụng web");
        assert_eq!(safe_name("Zalo Web."), "Zalo Web");
    }

    #[test]
    fn ico_tu_png() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&192u32.to_be_bytes());
        png.extend_from_slice(&192u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        let ico = png_to_ico(&png).unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(ico[6], 192);
        assert_eq!(&ico[22..], &png[..]);
        assert!(png_to_ico(b"khong phai png").is_none());
    }
}
