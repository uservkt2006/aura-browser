//! Bản dịch giao diện. Khóa trong mã dùng tiếng Indonesia; từ điển của nó là `assets/lang.txt`.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Tên ngôn ngữ và mã khu vực của nó. Thứ tự này được lưu trong cài đặt; 0 = mặc định.
pub const LANGS: [(&str, &str); 6] =
    [("English", "en-US"), ("Indonesia", "id-ID"), ("Español", "es-ES"), ("中文", "zh-CN"), ("العربية", "ar-AE"), ("Tiếng Việt", "vi-VN")];

static LANG: AtomicUsize = AtomicUsize::new(0);

pub fn set(i: usize) {
    LANG.store(i.min(LANGS.len() - 1), Ordering::Relaxed);
}

pub fn code() -> &'static str {
    LANGS[LANG.load(Ordering::Relaxed)].1
}

/// Ngôn ngữ mà văn bản viết từ phải sang trái. Bố cục vẫn giống ngôn ngữ khác.
pub fn rtl() -> bool {
    code().starts_with("ar")
}

fn table() -> &'static HashMap<&'static str, [&'static str; 6]> {
    static T: OnceLock<HashMap<&'static str, [&'static str; 6]>> = OnceLock::new();
    T.get_or_init(|| {
        include_str!("../assets/lang.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut p = l.split('|');
                let (en, id, es, zh, ar, vi) = (p.next()?, p.next()?, p.next()?, p.next()?, p.next()?, p.next()?);
                Some((en, [en, id, es, zh, ar, vi]))
            })
            .collect()
    })
}

/// Dịch văn bản cố định. Văn bản không có trong từ điển được trả lại nguyên trạng.
pub fn tr(s: &str) -> &str {
    table().get(s).map_or(s, |t| t[LANG.load(Ordering::Relaxed)])
}

/// Dịch rồi điền mỗi `{}` theo thứ tự.
pub fn trf(s: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = tr(s).split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for (i, p) in parts.enumerate() {
        if let Some(a) = args.get(i) {
            out.push_str(&a.to_string());
        }
        out.push_str(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_complete() {
        for (n, l) in include_str!("../assets/lang.txt").lines().enumerate().filter(|(_, l)| !l.starts_with('#')) {
            let p: Vec<&str> = l.split('|').collect();
            assert_eq!(p.len(), LANGS.len(), "baris {}: {l}", n + 1);
            let holes = p[0].matches("{}").count();
            assert!(p.iter().all(|t| !t.is_empty() && t.matches("{}").count() == holes), "baris {}: {l}", n + 1);
        }
    }

    /// Mọi văn bản truyền qua tr/trf trong mã phải có trong từ điển.
    #[test]
    fn all_keys_present() {
        for src in [include_str!("app.rs"), include_str!("ui.rs"), include_str!("dl.rs"), include_str!("intro.rs"), include_str!("../setup/src/main.rs")] {
            for part in src.split("tr(\"").skip(1).chain(src.split("trf(\"").skip(1)) {
                let key = part.split('"').next().unwrap_or("").replace("\\u{", "");
                assert!(table().contains_key(key.as_str()), "belum diterjemahkan: {key}");
            }
        }
        assert_eq!(trf("{} min {} s", &[&1, &2]), "1 min 2 s");
        assert_eq!(tr("https://contoh.id"), "https://contoh.id");
    }
}
