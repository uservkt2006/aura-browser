//! Bộ máy lọc Aura Shield kiểu Brave/uBlock: đọc danh sách EasyList,
//! EasyPrivacy và ABPVN (cú pháp Adblock Plus), chặn yêu cầu mạng và ẩn
//! phần tử quảng cáo (cosmetic). Chỉ hỗ trợ tập rule phổ biến; rule dùng
//! tính năng không hỗ trợ (scriptlet, redirect, csp, removeparam...) bị bỏ
//! qua thay vì áp dụng sai.
use std::collections::{HashMap, HashSet};

/// Loại yêu cầu, khớp COREWEBVIEW2_WEB_RESOURCE_CONTEXT.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ctx {
    Document,
    Stylesheet,
    Image,
    Media,
    Font,
    Script,
    Xhr,
    Fetch,
    TextTrack,
    EventSource,
    WebSocket,
    Manifest,
    SignedExchange,
    Ping,
    CspReport,
    Other,
}

const T_SCRIPT: u32 = 1;
const T_IMAGE: u32 = 2;
const T_STYLESHEET: u32 = 4;
const T_OBJECT: u32 = 8;
const T_XMLHTTP: u32 = 16;
const T_SUBDOC: u32 = 32;
const T_DOCUMENT: u32 = 64;
const T_MEDIA: u32 = 128;
const T_FONT: u32 = 256;
const T_WEBSOCKET: u32 = 512;
const T_PING: u32 = 1024;
const T_OTHER: u32 = 2048;

fn ctx_bit(c: Ctx) -> u32 {
    match c {
        Ctx::Document => T_DOCUMENT,
        Ctx::Stylesheet => T_STYLESHEET,
        Ctx::Image => T_IMAGE,
        Ctx::Media => T_MEDIA,
        Ctx::Font => T_FONT,
        Ctx::Script => T_SCRIPT,
        Ctx::Xhr | Ctx::Fetch | Ctx::EventSource => T_XMLHTTP,
        Ctx::WebSocket => T_WEBSOCKET,
        Ctx::Ping | Ctx::CspReport => T_PING,
        _ => T_OTHER,
    }
}

#[derive(Clone, Debug)]
struct Rule {
    /// Mẫu đã hạ chữ thường, bỏ tiền tố `||`/`|` (ghi riêng ở cờ).
    pattern: String,
    /// `||domain` — khớp từ đầu host, kể cả subdomain.
    domain_anchor: bool,
    /// `|http://...` — khớp từ đầu URL.
    start_anchor: bool,
    /// Mẫu kết thúc bằng `|` — khớp tới cuối URL.
    end_anchor: bool,
    /// Bit loại yêu cầu được phép; 0 = mọi loại.
    types: u32,
    /// Bit loại yêu cầu bị loại trừ (`~script`...).
    not_types: u32,
    /// Some(true) = chỉ bên thứ ba, Some(false) = chỉ cùng phía.
    third_party: Option<bool>,
    /// `domain=a.com|~b.com`: (là ngoại lệ, host).
    domains: Vec<(bool, String)>,
    important: bool,
}

impl Rule {
    fn applies(&self, url_host: &str, src_host: &str, ctx: Ctx) -> bool {
        let bit = ctx_bit(ctx);
        if self.types != 0 && self.types & bit == 0 {
            return false;
        }
        if self.not_types & bit != 0 {
            return false;
        }
        if let Some(tp) = self.third_party {
            let third = !same_site(url_host, src_host);
            if third != tp {
                return false;
            }
        }
        if !self.domains.is_empty() {
            let mut included = false;
            let mut has_positive = false;
            for (neg, d) in &self.domains {
                if host_matches(src_host, d) {
                    if *neg {
                        return false;
                    }
                    included = true;
                }
                if !neg {
                    has_positive = true;
                }
            }
            if has_positive && !included {
                return false;
            }
        }
        true
    }

    fn matches(&self, url: &str, url_host: &str) -> bool {
        if self.domain_anchor {
            // pattern dạng "domain.com^/path" hoặc "domain.com/path" hoặc "domain.com"
            let (dom, rest) = split_domain_pattern(&self.pattern);
            if !host_matches(url_host, dom) {
                return false;
            }
            if rest.is_empty() {
                return true;
            }
            // Phần còn lại phải khớp ngay sau host trong URL.
            let after = url_after_host(url);
            return wildcard_match(rest, after, self.end_anchor);
        }
        if self.start_anchor {
            return wildcard_match(&self.pattern, url, self.end_anchor);
        }
        // Mẫu thường: khớp bất cứ đâu trong URL.
        wildcard_contains(&self.pattern, url, self.end_anchor)
    }
}

/// host == domain hoặc host là subdomain của domain.
pub fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// Cùng site xấp xỉ: bằng nhau hoặc một bên là subdomain của bên kia.
/// (Không có danh sách hậu tố công khai; đủ dùng cho third-party.)
fn same_site(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return true; // không rõ nguồn: coi như cùng phía, tránh chặn nhầm điều hướng
    }
    host_matches(a, b) || host_matches(b, a) || registrable(a) == registrable(b)
}

/// Hai nhãn cuối của host (ba nếu nhãn cuối là mã quốc gia 2 chữ và nhãn
/// trước ngắn, kiểu com.vn).
fn registrable(host: &str) -> &str {
    let parts: Vec<&str> = host.rsplit('.').collect();
    if parts.len() <= 2 {
        return host;
    }
    let take = if parts[0].len() == 2 && parts[1].len() <= 3 { 3 } else { 2 };
    let mut idx = host.len();
    for _ in 0..take {
        idx = host[..idx].rfind('.').unwrap_or(0);
        if idx == 0 {
            return host;
        }
    }
    &host[idx + 1..]
}

fn split_domain_pattern(p: &str) -> (&str, &str) {
    // Domain kết thúc ở ký tự đầu tiên không thuộc host.
    let end = p
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '*'))
        .unwrap_or(p.len());
    (&p[..end], &p[end..])
}

fn url_after_host(url: &str) -> &str {
    let Some(i) = url.find("://") else { return url };
    let rest = &url[i + 3..];
    match rest.find(['/', '?', '#', ':']) {
        Some(j) => &rest[j..],
        None => "",
    }
}

/// Khớp mẫu Adblock (`*` = bất kỳ, `^` = ký tự phân tách) với chuỗi từ đầu.
/// `end` = mẫu phải khớp tới hết chuỗi.
fn wildcard_match(pattern: &str, text: &str, end: bool) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    match_here(&p, 0, &t, 0, end)
}

fn wildcard_contains(pattern: &str, text: &str, end: bool) -> bool {
    // Mẫu không neo: thử mọi vị trí bắt đầu, nhưng neo theo đoạn đầu cố định
    // để tránh O(n^2) trên URL dài.
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    if p.is_empty() {
        return false;
    }
    for start in 0..=t.len() {
        if match_here(&p, 0, &t, start, end) {
            return true;
        }
        // Đoạn cố định đầu tiên không khớp ở đâu nữa thì dừng sớm được xử lý
        // bởi token index ở tầng trên; URL thực tế ngắn nên quét thẳng vẫn rẻ.
        if start > 4096 {
            break;
        }
    }
    false
}

fn is_separator(c: char) -> bool {
    !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '%')
}

fn match_here(p: &[char], mut pi: usize, t: &[char], mut ti: usize, end: bool) -> bool {
    while pi < p.len() {
        match p[pi] {
            '*' => {
                // Gộp nhiều * liên tiếp.
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                if pi == p.len() {
                    return true;
                }
                for skip in ti..=t.len() {
                    if match_here(p, pi, t, skip, end) {
                        return true;
                    }
                }
                return false;
            }
            '^' => {
                if ti >= t.len() {
                    pi += 1; // ^ khớp cả cuối chuỗi
                } else if is_separator(t[ti]) {
                    pi += 1;
                    ti += 1;
                } else {
                    return false;
                }
            }
            c => {
                if ti >= t.len() || t[ti] != c {
                    return false;
                }
                pi += 1;
                ti += 1;
            }
        }
    }
    !end || ti == t.len()
}

/// Token dài nhất (chữ/số, >= 3) trong mẫu, dùng làm khóa chỉ mục.
fn best_token(pattern: &str) -> Option<String> {
    let mut best = String::new();
    let mut cur = String::new();
    for c in pattern.chars() {
        if c.is_ascii_alphanumeric() {
            cur.push(c);
        } else {
            if cur.len() > best.len() {
                best = std::mem::take(&mut cur);
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() > best.len() {
        best = cur;
    }
    (best.len() >= 3).then_some(best)
}

#[derive(Default)]
pub struct Filters {
    /// Rule `||domain...` theo domain.
    by_domain: HashMap<String, Vec<Rule>>,
    /// Rule thường theo token dài nhất.
    by_token: HashMap<String, Vec<Rule>>,
    /// Rule không có token dùng được (rất ít).
    plain: Vec<Rule>,
    /// Ngoại lệ `@@...` cùng cách chỉ mục.
    exc_domain: HashMap<String, Vec<Rule>>,
    exc_token: HashMap<String, Vec<Rule>>,
    exc_plain: Vec<Rule>,
    /// Host được miễn toàn bộ (`@@||host^$document`).
    pub exempt_hosts: HashSet<String>,
    /// Host miễn selector generic (`@@||host^$generichide`, vd www.youtube.com):
    /// chỉ selector riêng domain mới áp dụng, tránh ẩn nhầm khung ứng dụng.
    pub generic_hide_exempt: HashSet<String>,
    /// Host miễn mọi selector cosmetic (`$elemhide`).
    pub elem_hide_exempt: HashSet<String>,
    /// Host miễn selector riêng domain (`$specifichide`).
    pub specific_hide_exempt: HashSet<String>,
    /// Selector ẩn phần tử dùng cho mọi trang.
    generic_cosmetic: Vec<String>,
    /// Selector theo domain trang.
    cosmetic: HashMap<String, Vec<String>>,
    /// Ngoại lệ cosmetic `#@#` theo domain.
    cosmetic_exc: HashMap<String, Vec<String>>,
    pub network_rules: usize,
    pub cosmetic_rules: usize,
    pub skipped: usize,
    /// Phiên bản/ngày của từng danh sách, để hiện trong Cài đặt.
    pub versions: Vec<(String, String)>,
}

pub struct ListSource {
    pub name: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bundled: &'static str,
}

pub const LISTS: [ListSource; 3] = [
    ListSource {
        name: "EasyList",
        file: "easylist.txt",
        url: "https://easylist-downloads.adblockplus.org/easylist.txt",
        bundled: include_str!("../assets/filters/easylist.txt"),
    },
    ListSource {
        name: "EasyPrivacy",
        file: "easyprivacy.txt",
        url: "https://easylist-downloads.adblockplus.org/easyprivacy.txt",
        bundled: include_str!("../assets/filters/easyprivacy.txt"),
    },
    ListSource {
        name: "ABPVN (Việt Nam)",
        file: "abpvn.txt",
        url: "https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn.txt",
        bundled: include_str!("../assets/filters/abpvn.txt"),
    },
];

fn parse_options(opts: &str, rule: &mut Rule) -> bool {
    // Trả false nếu rule dùng tính năng không hỗ trợ -> bỏ rule.
    for opt in opts.split(',') {
        let opt = opt.trim();
        if opt.is_empty() {
            continue;
        }
        let (neg, name) = match opt.strip_prefix('~') {
            Some(rest) => (true, rest),
            None => (false, opt),
        };
        let (key, val) = match name.split_once('=') {
            Some((k, v)) => (k, v),
            None => (name, ""),
        };
        match key {
            "script" | "image" | "stylesheet" | "object" | "xmlhttprequest" | "subdocument"
            | "document" | "media" | "font" | "websocket" | "ping" | "other" | "object-subrequest" => {
                let bit = match key {
                    "script" => T_SCRIPT,
                    "image" => T_IMAGE,
                    "stylesheet" => T_STYLESHEET,
                    "object" | "object-subrequest" => T_OBJECT,
                    "xmlhttprequest" => T_XMLHTTP,
                    "subdocument" => T_SUBDOC,
                    "document" => T_DOCUMENT,
                    "media" => T_MEDIA,
                    "font" => T_FONT,
                    "websocket" => T_WEBSOCKET,
                    "ping" => T_PING,
                    _ => T_OTHER,
                };
                if neg {
                    rule.not_types |= bit;
                } else {
                    rule.types |= bit;
                }
            }
            "third-party" | "3p" => rule.third_party = Some(!neg),
            "first-party" | "1p" => rule.third_party = Some(neg),
            "domain" => {
                for d in val.split('|') {
                    let d = d.trim().to_ascii_lowercase();
                    if let Some(rest) = d.strip_prefix('~') {
                        rule.domains.push((true, rest.to_string()));
                    } else if !d.is_empty() {
                        rule.domains.push((false, d));
                    }
                }
            }
            "important" => rule.important = true,
            "match-case" => return false, // mẫu đã hạ chữ thường; bỏ để khỏi chặn nhầm
            // Tính năng không hỗ trợ: bỏ rule thay vì áp dụng nửa vời.
            "redirect" | "redirect-rule" | "csp" | "cookie" | "removeparam" | "rewrite"
            | "denyallow" | "badfilter" | "generichide" | "elemhide" | "specifichide"
            | "ghide" | "ehide" | "shide" | "header" | "replace" | "urltransform"
            | "queryprune" | "permissions" | "mp4" | "empty" | "inline-script"
            | "inline-font" | "popup" | "popunder" | "app" | "method" | "to" | "from"
            | "ipaddress" | "stealth" | "content" | "jsinject" | "jsonprune" => return false,
            _ => return false,
        }
    }
    true
}

impl Filters {
    pub fn parse(lists: &[(&str, &str)]) -> Filters {
        let mut f = Filters::default();
        for (name, text) in lists {
            f.versions.push((name.to_string(), list_version(text)));
            for line in text.lines() {
                f.add_line(line.trim());
            }
        }
        f
    }

    fn add_line(&mut self, line: &str) {
        if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
            return;
        }
        // Cosmetic: ##, #@#, #?# (procedural - bỏ), ##+js (scriptlet - bỏ),
        // #$# / #%$# (style - bỏ).
        if let Some(i) = line.find("##") {
            let (domains, sel) = (&line[..i], &line[i + 2..]);
            if sel.starts_with("+js(") || sel.contains(":style(") || sel.contains(":has-text(")
                || sel.contains(":xpath(") || sel.contains(":matches-css") || sel.contains(":min-text-length")
            {
                self.skipped += 1;
                return;
            }
            self.add_cosmetic(domains, sel, false);
            return;
        }
        if let Some(i) = line.find("#@#") {
            let (domains, sel) = (&line[..i], &line[i + 3..]);
            self.add_cosmetic(domains, sel, true);
            return;
        }
        if line.contains("#?#") || line.contains("#$#") || line.contains("#%#") {
            self.skipped += 1;
            return;
        }
        // Rule mạng.
        let (exception, rest) = match line.strip_prefix("@@") {
            Some(r) => (true, r),
            None => (false, line),
        };
        // Tách options ở $ cuối cùng không nằm trong mẫu regex /.../.
        if rest.starts_with('/') && rest.ends_with('/') && rest.len() > 2 {
            self.skipped += 1; // rule regex: bỏ (rất ít, tốn kém)
            return;
        }
        let (pattern_raw, opts) = match rest.rfind('$') {
            Some(i) if !rest[..i].contains("://") || i > rest.find("://").unwrap_or(0) + 3 => {
                // Chỉ coi là options khi phần sau $ trông như options.
                let after = &rest[i + 1..];
                if after.chars().all(|c| c.is_ascii_alphanumeric() || ",=|~.-_".contains(c)) && !after.is_empty() {
                    (&rest[..i], Some(after))
                } else {
                    (rest, None)
                }
            }
            _ => (rest, None),
        };
        let mut rule = Rule {
            pattern: String::new(),
            domain_anchor: false,
            start_anchor: false,
            end_anchor: false,
            types: 0,
            not_types: 0,
            third_party: None,
            domains: Vec::new(),
            important: false,
        };
        // Ngoại lệ ẩn phần tử: @@||host^$generichide|elemhide|specifichide.
        // Phải tôn trọng, nếu không selector generic có thể ẩn khung ứng dụng
        // của trang (YouTube khai báo generichide chính vì lý do này).
        if exception {
            if let Some(o) = opts {
                let hide = o.split(',').map(|x| x.trim()).find_map(|x| match x {
                    "generichide" | "ghide" => Some(0),
                    "elemhide" | "ehide" => Some(1),
                    "specifichide" | "shide" => Some(2),
                    _ => None,
                });
                if let Some(kind) = hide {
                    if let Some(rest) = pattern_raw.strip_prefix("||") {
                        let (dom, tail) = split_domain_pattern(rest);
                        if tail.is_empty() || tail == "^" {
                            let set = match kind {
                                0 => &mut self.generic_hide_exempt,
                                1 => &mut self.elem_hide_exempt,
                                _ => &mut self.specific_hide_exempt,
                            };
                            set.insert(dom.to_ascii_lowercase());
                            return;
                        }
                    }
                    self.skipped += 1;
                    return;
                }
            }
        }
        if let Some(o) = opts {
            if !parse_options(o, &mut rule) {
                self.skipped += 1;
                return;
            }
        }
        let mut pat = pattern_raw;
        if let Some(r) = pat.strip_prefix("||") {
            rule.domain_anchor = true;
            pat = r;
        } else if let Some(r) = pat.strip_prefix('|') {
            rule.start_anchor = true;
            pat = r;
        }
        if let Some(r) = pat.strip_suffix('|') {
            rule.end_anchor = true;
            pat = r;
        }
        if pat.is_empty() {
            self.skipped += 1;
            return;
        }
        rule.pattern = pat.to_ascii_lowercase();
        // Miễn toàn bộ trang: @@||host^$document
        if exception && rule.domain_anchor && rule.types & T_DOCUMENT != 0 {
            let (dom, rest) = split_domain_pattern(&rule.pattern);
            if rest.is_empty() || rest == "^" {
                self.exempt_hosts.insert(dom.to_string());
                return;
            }
        }
        self.network_rules += 1;
        let (by_domain, by_token, plain) = if exception {
            (&mut self.exc_domain, &mut self.exc_token, &mut self.exc_plain)
        } else {
            (&mut self.by_domain, &mut self.by_token, &mut self.plain)
        };
        if rule.domain_anchor {
            let (dom, _) = split_domain_pattern(&rule.pattern);
            // Domain chứa * thì không chỉ mục theo domain được.
            if !dom.contains('*') && dom.contains('.') {
                by_domain.entry(dom.to_string()).or_default().push(rule);
                return;
            }
        }
        match best_token(&rule.pattern) {
            Some(tok) => by_token.entry(tok).or_default().push(rule),
            None => plain.push(rule),
        }
    }

    fn add_cosmetic(&mut self, domains: &str, sel: &str, exception: bool) {
        let sel = sel.trim();
        if sel.is_empty() || sel.len() > 512 {
            self.skipped += 1;
            return;
        }
        self.cosmetic_rules += 1;
        if domains.is_empty() {
            if !exception {
                self.generic_cosmetic.push(sel.to_string());
            }
            return;
        }
        for d in domains.split(',') {
            let d = d.trim().to_ascii_lowercase();
            if d.is_empty() || d.starts_with('~') {
                continue; // ~domain trong cosmetic: bỏ qua phần loại trừ
            }
            if exception {
                self.cosmetic_exc.entry(d).or_default().push(sel.to_string());
            } else {
                self.cosmetic.entry(d).or_default().push(sel.to_string());
            }
        }
    }

    fn candidates<'a>(
        by_domain: &'a HashMap<String, Vec<Rule>>,
        by_token: &'a HashMap<String, Vec<Rule>>,
        plain: &'a [Rule],
        url: &str,
        url_host: &str,
    ) -> Vec<&'a Rule> {
        let mut out = Vec::new();
        // Domain và mọi hậu tố của nó.
        let mut host = url_host;
        loop {
            if let Some(rules) = by_domain.get(host) {
                out.extend(rules.iter());
            }
            match host.find('.') {
                Some(i) => host = &host[i + 1..],
                None => break,
            }
        }
        // Token trong URL.
        let mut seen: HashSet<&str> = HashSet::new();
        let mut cur_start = None;
        let bytes = url.as_bytes();
        for i in 0..=bytes.len() {
            let alnum = i < bytes.len() && bytes[i].is_ascii_alphanumeric();
            if alnum && cur_start.is_none() {
                cur_start = Some(i);
            } else if !alnum {
                if let Some(s) = cur_start.take() {
                    let tok = &url[s..i];
                    if tok.len() >= 3 && seen.insert(tok) {
                        if let Some(rules) = by_token.get(tok) {
                            out.extend(rules.iter());
                        }
                    }
                }
            }
        }
        out.extend(plain.iter());
        out
    }

    /// URL có bị chặn không. `src_host` là host trang đang tải yêu cầu.
    pub fn should_block(&self, url: &str, src_host: &str, ctx: Ctx) -> bool {
        if ctx == Ctx::Document {
            return false; // không bao giờ chặn điều hướng chính
        }
        let lower = url.to_ascii_lowercase();
        let url_host = host_of_url(&lower);
        if url_host.is_empty() {
            return false;
        }
        let src = src_host.to_ascii_lowercase();
        let mut important_block = false;
        let mut blocked = false;
        for r in Self::candidates(&self.by_domain, &self.by_token, &self.plain, &lower, &url_host) {
            if r.applies(&url_host, &src, ctx) && r.matches(&lower, &url_host) {
                if r.important {
                    important_block = true;
                    break;
                }
                blocked = true;
                break;
            }
        }
        if important_block {
            return true;
        }
        if !blocked {
            return false;
        }
        for r in Self::candidates(&self.exc_domain, &self.exc_token, &self.exc_plain, &lower, &url_host) {
            if r.applies(&url_host, &src, ctx) && r.matches(&lower, &url_host) {
                return false;
            }
        }
        true
    }

    /// CSS ẩn phần tử cho một host: generic + riêng domain, trừ ngoại lệ.
    #[allow(dead_code)]
    fn hide_exempt(set: &HashSet<String>, host: &str) -> bool {
        let mut h = host;
        loop {
            if set.contains(h) {
                return true;
            }
            match h.find('.') {
                Some(i) => h = &h[i + 1..],
                None => return false,
            }
        }
    }

    pub fn cosmetic_css(&self, host: &str) -> String {
        let host = host.to_ascii_lowercase();
        if Self::hide_exempt(&self.elem_hide_exempt, &host) {
            return String::new();
        }
        let no_generic = Self::hide_exempt(&self.generic_hide_exempt, &host);
        let no_specific = Self::hide_exempt(&self.specific_hide_exempt, &host);
        let mut exc: HashSet<&str> = HashSet::new();
        let mut specific: Vec<&str> = Vec::new();
        let mut h = host.as_str();
        loop {
            if let Some(sels) = self.cosmetic.get(h) {
                specific.extend(sels.iter().map(|s| s.as_str()));
            }
            if let Some(sels) = self.cosmetic_exc.get(h) {
                exc.extend(sels.iter().map(|s| s.as_str()));
            }
            match h.find('.') {
                Some(i) => h = &h[i + 1..],
                None => break,
            }
        }
        let mut seen: HashSet<&str> = HashSet::new();
        let mut parts: Vec<&str> = Vec::new();
        let generic: &[String] = if no_generic { &[] } else { &self.generic_cosmetic };
        let specific: Vec<&str> = if no_specific { Vec::new() } else { specific };
        for sel in generic.iter().map(|s| s.as_str()).chain(specific) {
            if !exc.contains(sel) && seen.insert(sel) {
                parts.push(sel);
            }
        }
        if parts.is_empty() {
            return String::new();
        }
        // Chia khối để một selector hỏng không làm hỏng cả khối CSS.
        let mut css = String::new();
        for chunk in parts.chunks(256) {
            css.push_str(&chunk.join(","));
            css.push_str("{display:none!important}\n");
        }
        css
    }

    /// Dữ liệu cosmetic thô để engine nhúng vào script trang:
    /// (selector generic, selector theo domain, ngoại lệ theo domain).
    #[allow(clippy::type_complexity)]
    pub fn cosmetic_data(
        &self,
    ) -> (
        &[String],
        &HashMap<String, Vec<String>>,
        &HashMap<String, Vec<String>>,
        &HashSet<String>,
        &HashSet<String>,
        &HashSet<String>,
    ) {
        (
            &self.generic_cosmetic,
            &self.cosmetic,
            &self.cosmetic_exc,
            &self.generic_hide_exempt,
            &self.elem_hide_exempt,
            &self.specific_hide_exempt,
        )
    }

    pub fn is_exempt(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let mut h = host.as_str();
        loop {
            if self.exempt_hosts.contains(h) {
                return true;
            }
            match h.find('.') {
                Some(i) => h = &h[i + 1..],
                None => return false,
            }
        }
    }
}

pub fn host_of_url(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some((_, r)) => r,
        None => return String::new(),
    };
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let auth = auth.rsplit_once('@').map_or(auth, |x| x.1);
    let host = auth.split(':').next().unwrap_or("");
    host.trim_matches(['[', ']']).to_ascii_lowercase()
}

fn list_version(text: &str) -> String {
    let head: Vec<&str> = text.lines().take(20).collect();
    for key in ["! Last modified:", "! Version:"] {
        for line in &head {
            if let Some(v) = line.strip_prefix(key) {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Filters {
        Filters::parse(&[(
            "test",
            "\
! comment
||ads.example.com^
||tracker.net^$third-party
||cdn.example.com/banner.js$script
/ads/popunder-$image
*doubleclick.net/ad*
@@||ads.example.com/allowed.js$script
@@||safe.example.com^$document
example.com##.ad-banner
##.generic-ad
example.com#@#.generic-ad
dantri.com.vn###bannerMasthead
||only-script.com^$script
||firstparty.com^$~third-party
||domained.com^$domain=news.vn|~sub.news.vn
||important.com^$important
@@||important.com^
||unsupported.com^$redirect=noop.js
example.com##+js(noeval)
",
        )])
    }

    #[test]
    fn domain_rules() {
        let f = sample();
        assert!(f.should_block("https://ads.example.com/x.js", "news.vn", Ctx::Script));
        assert!(f.should_block("https://sub.ads.example.com/x.js", "news.vn", Ctx::Script));
        assert!(!f.should_block("https://notads.example.com/x.js", "news.vn", Ctx::Script));
        assert!(!f.should_block("https://example.com/page", "example.com", Ctx::Document));
    }

    #[test]
    fn options_and_exceptions() {
        let f = sample();
        // third-party
        assert!(f.should_block("https://tracker.net/p.gif", "news.vn", Ctx::Image));
        assert!(!f.should_block("https://tracker.net/p.gif", "tracker.net", Ctx::Image));
        // type option
        assert!(f.should_block("https://cdn.example.com/banner.js", "news.vn", Ctx::Script));
        assert!(!f.should_block("https://cdn.example.com/banner.js", "news.vn", Ctx::Image));
        assert!(f.should_block("https://only-script.com/a", "news.vn", Ctx::Script));
        assert!(!f.should_block("https://only-script.com/a", "news.vn", Ctx::Image));
        // exception
        assert!(!f.should_block("https://ads.example.com/allowed.js", "news.vn", Ctx::Script));
        // ~third-party
        assert!(f.should_block("https://firstparty.com/x", "firstparty.com", Ctx::Script));
        assert!(!f.should_block("https://firstparty.com/x", "news.vn", Ctx::Script));
        // domain=
        assert!(f.should_block("https://domained.com/x", "news.vn", Ctx::Script));
        assert!(!f.should_block("https://domained.com/x", "sub.news.vn", Ctx::Script));
        assert!(!f.should_block("https://domained.com/x", "other.vn", Ctx::Script));
        // important thắng exception
        assert!(f.should_block("https://important.com/x", "news.vn", Ctx::Script));
        // unsupported bị bỏ
        assert!(!f.should_block("https://unsupported.com/x", "news.vn", Ctx::Script));
    }

    #[test]
    fn pattern_rules() {
        let f = sample();
        assert!(f.should_block("https://x.vn/ads/popunder-1.jpg", "x.vn", Ctx::Image));
        assert!(!f.should_block("https://x.vn/ads/popunder-1.jpg", "x.vn", Ctx::Script));
        assert!(f.should_block("https://ad.doubleclick.net/ad/123", "news.vn", Ctx::Script));
    }

    #[test]
    fn generichide_exempts_generic_only() {
        let f = Filters::parse(&[(
            "t",
            "##.ad-banner\nyoutube.com##ytd-ad-slot-renderer\n@@||www.youtube.com^$generichide\n@@||example.com^$elemhide\n",
        )]);
        let yt = f.cosmetic_css("www.youtube.com");
        assert!(!yt.contains(".ad-banner"), "{yt}");
        assert!(yt.contains("ytd-ad-slot-renderer"), "{yt}");
        assert!(f.cosmetic_css("example.com").is_empty());
        assert!(f.cosmetic_css("dantri.com.vn").contains(".ad-banner"));
    }

    #[test]
    fn cosmetic() {
        let f = sample();
        let css = f.cosmetic_css("www.example.com");
        assert!(css.contains(".ad-banner"));
        assert!(!css.contains(".generic-ad")); // có ngoại lệ #@#
        let css2 = f.cosmetic_css("dantri.com.vn");
        assert!(css2.contains("#bannerMasthead"));
        assert!(css2.contains(".generic-ad"));
        assert!(f.is_exempt("safe.example.com"));
        assert!(f.is_exempt("www.safe.example.com"));
        assert!(!f.is_exempt("example.com"));
    }

    #[test]
    fn bundled_lists_parse() {
        let lists: Vec<(&str, &str)> = LISTS.iter().map(|l| (l.name, l.bundled)).collect();
        let f = Filters::parse(&lists);
        assert!(f.network_rules > 15_000, "network {}", f.network_rules);
        assert!(f.cosmetic_rules > 10_000, "cosmetic {}", f.cosmetic_rules);
        // Quảng cáo Google điển hình phải bị chặn.
        assert!(f.should_block(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "dantri.com.vn",
            Ctx::Script
        ));
        assert!(f.should_block(
            "https://www.google-analytics.com/analytics.js",
            "dantri.com.vn",
            Ctx::Script
        ));
        // Trang thường không bị chặn nhầm.
        assert!(!f.should_block("https://dantri.com.vn/the-thao.htm", "dantri.com.vn", Ctx::Xhr));
        assert!(!f.cosmetic_css("dantri.com.vn").is_empty());
    }
}
