//! Trình quản lý mật khẩu, danh sách đọc sau, chụp màn hình và nhóm tab:
//! phần logic + trang quản lý. Kho mã hóa ở `vault.rs`, lớp phủ chọn vùng
//! ở `shot.rs`, script bắt biểu mẫu ở `engine.rs` (PW_JS), hộp thoại biểu
//! mẫu dùng chung ở `ui.rs` (Kind::Form).
//!
//! Nguyên tắc mật khẩu: không ghi mật khẩu vào log, không hiện mật khẩu rõ
//! khi chưa nhập lại mã PIN của kho, chỉ tự điền đúng host đã lưu và chỉ
//! trên https (hoặc localhost khi thử nghiệm), cửa sổ riêng tư và Tab Tạm
//! không chạm vào kho. Đồng bộ mật khẩu chỉ qua Aura Sync mã hóa đầu cuối
//! khi người dùng tự bật (xem sync.rs), không bao giờ qua Google Drive.
use super::ui::*;
use super::*;
use std::path::PathBuf;

// Mã hộp thoại biểu mẫu (ui::Kind::Form -> Ev::FormDone).
pub(super) const FORM_SAVE: u8 = 1;
pub(super) const FORM_PIN_SET: u8 = 2;
pub(super) const FORM_PIN_ENTER: u8 = 3;
pub(super) const FORM_ENTRY: u8 = 4;
pub(super) const FORM_PIN_CHANGE: u8 = 5;
pub(super) const FORM_SYNC_ON: u8 = 6;
pub(super) const FORM_EXPORT_WARN: u8 = 7;
pub(super) const FORM_DELETE: u8 = 8;
pub(super) const FORM_IMPORT_WARN: u8 = 9;
pub(super) const FORM_STARTUP_URL: u8 = 10;
pub(super) const FORM_ENGINE: u8 = 11;
pub(super) const FORM_BG_LIGHT: u8 = 12;
pub(super) const FORM_BG_DARK: u8 = 13;

/// Đăng nhập vừa gửi, đang chờ đề nghị lưu. Mật khẩu chỉ nằm trong bộ nhớ
/// cho tới khi người dùng bấm Lưu; bỏ qua là quên hẳn.
pub struct PwPending {
    tab: u64,
    url: String,
    host: String,
    username: String,
    password: String,
    /// Đã có mục cho host + tên đăng nhập này với mật khẩu khác.
    update: bool,
    born: Instant,
    /// Trang đã chuyển đi sau khi gửi (dấu hiệu đăng nhập đã xử lý xong).
    navigated: bool,
}

/// Hành động nhạy cảm chờ mở khóa PIN.
pub enum PwAfter {
    Reveal(String),
    Copy(String),
    Edit(String),
    Export,
    Import,
    Delete(String),
}

/// JS tự điền: đặt giá trị qua setter gốc để React/Vue nhận, rồi bắn
/// input/change như người dùng gõ. Không tự gửi biểu mẫu.
fn fill_js(username: &str, password: &str) -> String {
    let (u, p) = (
        serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into()),
        serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into()),
    );
    format!(
        r#"(()=>{{try{{
const U={u},P={p};
const visible=el=>{{const r=el.getBoundingClientRect();const s=getComputedStyle(el);
  return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'&&!el.disabled&&!el.readOnly}};
const pw=[...document.querySelectorAll('input[type=password]')].filter(visible)[0];
if(!pw)return;
const set=(el,v)=>{{const d=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el),'value');
  if(d&&d.set)d.set.call(el,v);else el.value=v;
  el.dispatchEvent(new Event('input',{{bubbles:true}}));
  el.dispatchEvent(new Event('change',{{bubbles:true}}));}};
if(U){{
  const scope=pw.form||document;
  const inputs=[...scope.querySelectorAll('input')].filter(visible);
  const before=inputs.slice(0,inputs.indexOf(pw)).reverse();
  const user=before.find(i=>['text','email','tel',''].includes((i.type||'').toLowerCase())
      &&!/search|otp|code|captcha/i.test((i.name||'')+(i.id||'')+(i.autocomplete||'')))
    ||inputs.find(i=>(i.autocomplete||'').includes('username')||(i.type||'')==='email');
  if(user&&!user.value)set(user,U);
}}
if(!pw.value)set(pw,P);
}}catch(e){{}}}})()"#
    )
}

/// Chỉ tự điền trên https, hoặc localhost/127.0.0.1/file khi thử nghiệm tại máy.
fn fillable(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    url.starts_with("https://") || host == "localhost" || host == "127.0.0.1" || host == "::1"
}

impl App {
    // ---- thông báo nổi ----

    pub(super) fn toast(&mut self, text: String) {
        self.toast_text = text;
        self.toast_born = Some(Instant::now());
        self.toast_until = Some(Instant::now() + Duration::from_millis(3600));
        unsafe {
            // Timer ngắn để toast trượt/mờ vào rồi mờ ra; toast_tick tự tắt.
            SetTimer(Some(self.hwnd), 6, 16, None);
            if !self.toast_hwnd.is_invalid() {
                let mut r = RECT::default();
                let _ = GetClientRect(self.hwnd, &mut r);
                let dc = GetDC(Some(self.hwnd));
                let tw = Canvas::new(dc).text_width(&self.toast_text, &self.fonts.semi);
                ReleaseDC(Some(self.hwnd), dc);
                let w = (tw + self.s(56)).min(r.right - self.s(32)).max(self.s(160));
                let h = self.s(46);
                // Lề an toàn 28px từ đáy cửa sổ: không bao giờ sát/cụt mép.
                let mut p = POINT { x: (r.right - w) / 2, y: r.bottom - h - self.s(28) };
                let _ = ClientToScreen(self.hwnd, &mut p);
                self.toast_rect = rect(p.x, p.y, w, h);
                let _ = SetLayeredWindowAttributes(self.toast_hwnd, COLORREF(0), 0, LWA_ALPHA);
                let _ = SetWindowPos(self.toast_hwnd, Some(HWND_TOP), p.x, p.y + self.s(12), w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h);
                let _ = SetWindowRgn(self.toast_hwnd, Some(rgn), true);
                let _ = InvalidateRect(Some(self.toast_hwnd), None, false);
            }
        }
    }

    /// Vẽ cửa sổ thông báo nổi (main.rs gọi từ WM_PAINT của nó).
    pub fn paint_toast_window(&self, dc: HDC) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.toast_hwnd, &mut r) };
        let c = Canvas::new(dc);
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let k = self.col();
        // Nền than ấm Pearl, viền mảnh màu nhấn đã làm dịu, chữ kem.
        c.fill(&r, 0x211d17);
        c.ring(&inset(&r, 1), s(22), 1, op(lerp(0x211d17, self.ac(), 0.55)), op(lerp(0x211d17, self.ac(), 0.55)));
        c.round(&rect(s(22), r.bottom - s(9), s(30), s(3)), s(2), op(self.ac()));
        let _ = k;
        c.text(&self.toast_text, &RECT { left: s(24), top: 0, right: r.right - s(24), bottom: r.bottom - s(4) }, &self.fonts.semi, 0xf3efe6, CENTER);
    }

    pub(super) fn toast_tick(&mut self) {
        let Some(until) = self.toast_until else { return };
        let now = Instant::now();
        if until <= now {
            self.toast_until = None;
            self.toast_born = None;
            self.toast_text.clear();
            unsafe {
                let _ = KillTimer(Some(self.hwnd), 6);
                if !self.toast_hwnd.is_invalid() {
                    let _ = ShowWindow(self.toast_hwnd, SW_HIDE);
                }
            }
            return;
        }
        // Trượt lên 12px + mờ vào 220ms, mờ ra 300ms cuối.
        let born = self.toast_born.unwrap_or(now);
        let age = now.duration_since(born).as_secs_f32();
        let left = until.duration_since(now).as_secs_f32();
        let fade_in = (age / 0.22).clamp(0.0, 1.0);
        let fade_out = (left / 0.30).clamp(0.0, 1.0);
        let e = ui::ease_out(fade_in.min(fade_out));
        let r = self.toast_rect;
        if !self.toast_hwnd.is_invalid() && r.right > r.left {
            unsafe {
                let _ = SetLayeredWindowAttributes(self.toast_hwnd, COLORREF(0), (e * 255.0) as u8, LWA_ALPHA);
                let dy = (self.s(12) as f32 * (1.0 - ui::ease_out(fade_in))) as i32;
                let _ = SetWindowPos(self.toast_hwnd, Some(HWND_TOP), r.left, r.top + dy,
                    r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    // ---- mật khẩu: nhận tin từ trang ----

    pub(super) fn pw_msg(&mut self, id: u64, src: String, msg: String) {
        if self.private {
            return;
        }
        let Some(i) = self.index(id) else { return };
        if self.tabs[i].burn.is_some() || self.tabs[i].page != Page::Web {
            return;
        }
        let v: serde_json::Value = serde_json::from_str(&msg).unwrap_or_default();
        let host = vault::host_key(&src);
        if host.is_empty() {
            return;
        }
        match v["__aura_pw"].as_str() {
            // Trang có biểu mẫu đăng nhập: tự điền mục mới nhất khớp host.
            Some("form") => {
                if !self.set.pw_autofill || !fillable(&src) {
                    return;
                }
                let Some(entry) = self.vault.matches(&host).first().map(|e| (*e).clone()) else { return };
                let Some(pass) = self.vault.password_of(&entry) else { return };
                if let Some(view) = &self.tabs[i].view {
                    view.exec(&fill_js(&entry.username, &pass));
                }
            }
            // Vừa gửi đăng nhập: xếp hàng đề nghị lưu, hiện sau khi trang
            // chuyển đi (hoặc vài giây nếu là trang một trang SPA).
            Some("submit") => {
                if !self.set.pw_offer || self.vault.is_never(&host) || self.vault.broken {
                    return;
                }
                let username = v["user"].as_str().unwrap_or("").trim().to_string();
                let password = v["pass"].as_str().unwrap_or("").to_string();
                if password.is_empty() || username.chars().count() > 512 || password.chars().count() > 1024 {
                    return;
                }
                let existing = self.vault.find(&host, &username).cloned();
                if let Some(e) = &existing {
                    if self.vault.password_of(e).as_deref() == Some(password.as_str()) {
                        return; // đã lưu đúng mật khẩu này rồi
                    }
                }
                // Xếp hàng: nhiều đăng nhập liên tiếp hiện lần lượt từng bong bóng.
                self.pw_pending.retain(|q| !(q.host == host && q.username == username));
                self.pw_pending.push_back(PwPending {
                    tab: id,
                    url: vault::clean_url(&src),
                    host,
                    username,
                    password,
                    update: existing.is_some(),
                    born: Instant::now(),
                    navigated: false,
                });
            }
            _ => {}
        }
    }

    /// Tab vừa tải xong/chuyển trang: đề nghị lưu được phép hiện.
    pub(super) fn pw_tab_navigated(&mut self, id: u64) {
        for p in &mut self.pw_pending {
            if p.tab == id {
                p.navigated = true;
            }
        }
        self.maybe_show_pw_prompt();
    }

    pub(super) fn maybe_show_pw_prompt(&mut self) {
        if self.pop.is_some() || self.minimized || self.pw_showing.is_some() {
            return;
        }
        let ready = self
            .pw_pending
            .front()
            .is_some_and(|p| p.navigated || p.born.elapsed() > Duration::from_millis(3500));
        if !ready {
            return;
        }
        let Some(p) = self.pw_pending.pop_front() else { return };
        // Bong bóng góc trên phải kiểu Chrome, không hộp thoại giữa màn hình.
        self.open_pw_bubble(p.update, p.host.clone(), &p.username, &p.password);
        self.pw_showing = Some(p);
        self.pw_deadline = Some(Instant::now() + Duration::from_secs(30));
        unsafe { SetTimer(Some(self.hwnd), 7, 1000, None) };
    }

    /// Bong bóng xong: 0 Không bao giờ, 1 đóng/tự hết hạn, 2 Lưu/Cập nhật.
    pub(super) fn pw_bubble_done(&mut self, button: i32, username: String, password: String) {
        self.pw_deadline = None;
        let _ = unsafe { KillTimer(Some(self.hwnd), 7) };
        let Some(p) = self.pw_showing.take() else { return };
        match button {
            2 => {
                let user = username.trim().to_string();
                match self.vault.upsert(&p.url, &user, &password, now()) {
                    Ok(_) => self.toast(format!(
                        "{} mật khẩu cho {}",
                        if p.update { "Đã cập nhật" } else { "Đã lưu" },
                        p.host
                    )),
                    Err(e) => self.modals.push(Modal::Msg(e)),
                }
            }
            0 => {
                self.vault.never_add(&p.host);
                self.toast(format!("Aura sẽ không đề nghị lưu mật khẩu cho {} nữa.", p.host));
            }
            _ => {}
        }
        self.maybe_show_pw_prompt();
    }

    /// Việc định kỳ liên quan mật khẩu: hiện đề nghị lưu còn chờ, khóa PIN
    /// hết hạn thì ẩn mật khẩu đang hiện.
    pub(super) fn pw_tick(&mut self) {
        // Bong bóng tự đóng sau 30 giây không lưu; chuột đang ở trên bong
        // bóng thì gia hạn, tránh đóng ngay lúc người dùng sắp bấm.
        if self.pw_showing.is_some() && self.pop_is_bubble() {
            let mut pt = POINT::default();
            let mut rc = RECT::default();
            let hovering = unsafe {
                GetCursorPos(&mut pt).is_ok()
                    && GetWindowRect(self.menu, &mut rc).is_ok()
                    && pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom
            };
            // Trần tuyệt đối 60 giây: chuột đỗ yên trên bong bóng cũng không
            // giữ nó mãi.
            let capped = self.pw_bubble_age().is_some_and(|a| a > Duration::from_secs(60));
            if hovering && !capped {
                self.pw_deadline = Some(Instant::now() + Duration::from_secs(10));
            } else if capped || self.pw_deadline.is_some_and(|t| t <= Instant::now()) {
                self.close_pop();
                self.pop_closed = None;
                self.pw_bubble_done(1, String::new(), String::new());
                return;
            }
        }
        self.maybe_show_pw_prompt();
        if self.pw_unlocked_until.is_some_and(|t| t <= Instant::now()) {
            self.pw_unlocked_until = None;
            self.pw_revealed = None;
        }
    }

    fn pw_unlocked(&self) -> bool {
        self.pw_unlocked_until.is_some_and(|t| t > Instant::now())
    }

    /// Chạy hành động nhạy cảm ngay nếu PIN còn mở khóa; chưa có PIN thì
    /// bắt đặt PIN trước, có PIN rồi thì nhập lại để xác thực.
    fn pw_require(&mut self, after: PwAfter) {
        if self.private {
            self.modals.push(Modal::Msg("Cửa sổ riêng tư không dùng kho mật khẩu.".into()));
            return;
        }
        if self.pw_unlocked() {
            self.pw_run(after);
            return;
        }
        self.pw_after = Some(after);
        if self.vault.has_pin() {
            self.open_form(
                FORM_PIN_ENTER,
                "Nhập mã PIN của kho".into(),
                "Xem, sao chép, sửa, xóa hoặc xuất mật khẩu cần xác thực lại.".into(),
                vec![("Mã PIN".into(), String::new(), true)],
                vec!["Bỏ qua", "Mở khóa"],
            );
        } else {
            self.open_form(
                FORM_PIN_SET,
                "Đặt mã PIN cho kho mật khẩu".into(),
                "PIN dùng để xác thực lại trước khi xem mật khẩu. Quên PIN thì đặt lại được bằng cách xóa kho, Aura không khôi phục PIN.".into(),
                vec![
                    ("Mã PIN mới (từ 4 ký tự)".into(), String::new(), true),
                    ("Nhập lại mã PIN".into(), String::new(), true),
                ],
                vec!["Bỏ qua", "Đặt PIN"],
            );
        }
    }

    fn pw_run(&mut self, after: PwAfter) {
        match after {
            PwAfter::Reveal(id) => {
                if self.pw_revealed.as_ref().is_some_and(|(i, _)| *i == id) {
                    self.pw_revealed = None;
                    return;
                }
                let pass = self
                    .vault
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .and_then(|e| self.vault.password_of(e));
                match pass {
                    Some(p) => self.pw_revealed = Some((id, p)),
                    None => self.modals.push(Modal::Msg("Không giải mã được mục này.".into())),
                }
            }
            PwAfter::Copy(id) => {
                let pass = self
                    .vault
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .and_then(|e| self.vault.password_of(e));
                match pass {
                    Some(p) if crate::shell::copy_text(&p) => {
                        self.toast("Đã sao chép mật khẩu. Dán xong nên sao chép thứ khác để xóa khỏi bộ nhớ tạm.".into())
                    }
                    _ => self.modals.push(Modal::Msg("Không sao chép được mật khẩu.".into())),
                }
            }
            PwAfter::Edit(id) => {
                let Some(e) = self.vault.entries.iter().find(|e| e.id == id).cloned() else { return };
                let Some(pass) = self.vault.password_of(&e) else {
                    self.modals.push(Modal::Msg("Không giải mã được mục này.".into()));
                    return;
                };
                self.pw_edit_id = Some(id);
                self.open_form(
                    FORM_ENTRY,
                    format!("Sửa mật khẩu {}", e.host),
                    "Mật khẩu được mã hóa lại khi lưu.".into(),
                    vec![
                        ("Trang (https://…)".into(), e.url.clone(), false),
                        ("Tên đăng nhập".into(), e.username.clone(), false),
                        ("Mật khẩu".into(), pass, true),
                    ],
                    vec!["Bỏ qua", "Sinh mật khẩu", "Lưu"],
                );
            }
            PwAfter::Export => {
                self.open_form(
                    FORM_EXPORT_WARN,
                    "Xuất mật khẩu ra CSV?".into(),
                    "Tệp CSV chứa mật khẩu dạng rõ, ai mở được tệp đều đọc được. Chỉ xuất khi cần chuyển sang trình quản lý khác, rồi xóa tệp ngay sau đó.".into(),
                    vec![],
                    vec!["Bỏ qua", "Xuất CSV"],
                );
            }
            PwAfter::Import => {
                self.open_form(
                    FORM_IMPORT_WARN,
                    "Nhập mật khẩu từ CSV?".into(),
                    "Nhận tệp CSV của Chrome/Edge/Brave (name,url,username,password). Mục trùng trang + tên đăng nhập sẽ được cập nhật mật khẩu. Tệp CSV chứa mật khẩu dạng rõ, nhập xong hãy xóa tệp.".into(),
                    vec![],
                    vec!["Bỏ qua", "Chọn tệp CSV"],
                );
            }
            PwAfter::Delete(id) => {
                let host = self
                    .vault
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.host.clone())
                    .unwrap_or_default();
                self.pw_edit_id = Some(id);
                self.open_form(
                    FORM_DELETE,
                    format!("Xóa mật khẩu của {host}?"),
                    "Mục này bị xóa khỏi kho trên máy này và không khôi phục được.".into(),
                    vec![],
                    vec!["Bỏ qua", "Xóa"],
                );
            }
        }
    }

    /// Điền một mục đã lưu vào trang hiện tại (từ menu chìa khóa). Chỉ điền
    /// khi host trang hiện tại khớp đúng host của mục.
    pub(super) fn pw_fill(&mut self, entry_id: &str) {
        let t = &self.tabs[self.active];
        let (url, burn) = (t.url.clone(), t.burn.is_some());
        if burn || t.page != Page::Web || !fillable(&url) {
            self.toast("Trang này không tự điền được (chỉ https hoặc localhost).".into());
            return;
        }
        let host = vault::host_key(&url);
        let Some(e) = self.vault.entries.iter().find(|e| e.id == entry_id && e.host == host).cloned() else {
            self.toast("Mục này không khớp trang hiện tại.".into());
            return;
        };
        let Some(pass) = self.vault.password_of(&e) else { return };
        if let Some(v) = &self.tabs[self.active].view {
            v.exec(&fill_js(&e.username, &pass));
            self.toast(format!("Đã điền đăng nhập {} cho {}", e.username, e.host));
        }
    }

    pub(super) fn pw_gen_copy(&mut self) {
        match vault::generate_password() {
            Some(p) if crate::shell::copy_text(&p) => {
                self.toast("Đã sinh mật khẩu mạnh 20 ký tự và sao chép. Dán vào trang đăng ký, Aura sẽ đề nghị lưu.".into())
            }
            _ => self.modals.push(Modal::Msg("Không sinh được mật khẩu lúc này.".into())),
        }
    }

    /// Cài đặt đề nghị lưu/tự điền đổi: áp ngay cho mọi tab đang mở.
    pub(super) fn pw_cfg_changed(&mut self) {
        engine::set_pw_cfg(self.set.pw_offer && !self.private, self.set.pw_autofill && !self.private);
        for t in &self.tabs {
            if let Some(v) = &t.view {
                v.pw_script_sync();
            }
        }
    }

    pub(super) fn pw_key_shown(&self) -> bool {
        if self.private {
            return false;
        }
        let t = &self.tabs[self.active];
        t.page == Page::Web
            && t.burn.is_none()
            && !self.vault.matches(&vault::host_key(&t.url)).is_empty()
    }

    // ---- hộp thoại biểu mẫu xong ----

    pub(super) fn form_done(&mut self, code: u8, button: i32, values: Vec<String>) {
        let get = |i: usize| values.get(i).cloned().unwrap_or_default();
        match code {
            FORM_SAVE => {
                let Some(p) = self.pw_showing.take() else { return };
                match button {
                    2 => {
                        let (user, pass) = (get(0).trim().to_string(), get(1));
                        match self.vault.upsert(&p.url, &user, &pass, now()) {
                            Ok(_) => self.toast(format!(
                                "{} mật khẩu cho {}",
                                if p.update { "Đã cập nhật" } else { "Đã lưu" },
                                p.host
                            )),
                            Err(e) => self.modals.push(Modal::Msg(e)),
                        }
                    }
                    0 => {
                        self.vault.never_add(&p.host);
                        self.toast(format!("Aura sẽ không đề nghị lưu mật khẩu cho {} nữa.", p.host));
                    }
                    _ => {}
                }
                self.maybe_show_pw_prompt();
            }
            FORM_PIN_SET => {
                if button != 1 {
                    self.pw_after = None;
                    return;
                }
                if get(0) != get(1) {
                    self.modals.push(Modal::Msg("Hai lần nhập PIN chưa khớp.".into()));
                    self.pw_after = None;
                    return;
                }
                match self.vault.set_pin(&get(0)) {
                    Ok(()) => {
                        self.pw_unlocked_until = Some(Instant::now() + Duration::from_secs(300));
                        self.toast("Đã đặt mã PIN cho kho mật khẩu.".into());
                        if let Some(after) = self.pw_after.take() {
                            self.pw_run(after);
                        }
                    }
                    Err(e) => {
                        self.modals.push(Modal::Msg(e));
                        self.pw_after = None;
                    }
                }
            }
            FORM_PIN_ENTER => {
                if button != 1 {
                    self.pw_after = None;
                    return;
                }
                if self.vault.verify_pin(&get(0)) {
                    self.pw_unlocked_until = Some(Instant::now() + Duration::from_secs(300));
                    if let Some(after) = self.pw_after.take() {
                        self.pw_run(after);
                    }
                } else {
                    self.toast("Mã PIN chưa đúng.".into());
                    // Mở lại để nhập lại; hành động chờ vẫn giữ nguyên.
                    self.open_form(
                        FORM_PIN_ENTER,
                        "Nhập mã PIN của kho".into(),
                        "Mã PIN chưa đúng, nhập lại hoặc bỏ qua.".into(),
                        vec![("Mã PIN".into(), String::new(), true)],
                        vec!["Bỏ qua", "Mở khóa"],
                    );
                }
            }
            FORM_PIN_CHANGE => {
                if button != 1 {
                    return;
                }
                if !self.vault.verify_pin(&get(0)) {
                    self.modals.push(Modal::Msg("Mã PIN hiện tại chưa đúng.".into()));
                    return;
                }
                if get(1) != get(2) {
                    self.modals.push(Modal::Msg("Hai lần nhập PIN mới chưa khớp.".into()));
                    return;
                }
                match self.vault.set_pin(&get(1)) {
                    Ok(()) => {
                        self.pw_unlocked_until = Some(Instant::now() + Duration::from_secs(300));
                        self.toast("Đã đổi mã PIN của kho.".into());
                    }
                    Err(e) => self.modals.push(Modal::Msg(e)),
                }
            }
            FORM_ENTRY => {
                match button {
                    1 => {
                        // Sinh mật khẩu vào ô, mở lại hộp thoại với giá trị còn lại.
                        let pass = vault::generate_password().unwrap_or_default();
                        let title = if self.pw_edit_id.is_some() { "Sửa mật khẩu" } else { "Thêm mật khẩu" };
                        self.open_form(
                            FORM_ENTRY,
                            title.into(),
                            "Mật khẩu mạnh vừa sinh đã điền sẵn. Lưu xong Aura mã hóa ngay.".into(),
                            vec![
                                ("Trang (https://…)".into(), get(0), false),
                                ("Tên đăng nhập".into(), get(1), false),
                                ("Mật khẩu".into(), pass, true),
                            ],
                            vec!["Bỏ qua", "Sinh mật khẩu", "Lưu"],
                        );
                    }
                    2 => {
                        let (url, user, pass) = (get(0).trim().to_string(), get(1).trim().to_string(), get(2));
                        let url = if url.contains("://") { url } else { format!("https://{url}") };
                        let r = match self.pw_edit_id.take() {
                            Some(id) => self.vault.update(&id, &url, &user, &pass, now()),
                            None => self.vault.upsert(&url, &user, &pass, now()).map(|_| ()),
                        };
                        match r {
                            Ok(()) => self.toast(format!("Đã lưu mật khẩu cho {}", vault::host_key(&url))),
                            Err(e) => self.modals.push(Modal::Msg(e)),
                        }
                    }
                    _ => self.pw_edit_id = None,
                }
            }
            FORM_SYNC_ON => {
                if button == 1 {
                    self.set.pw_sync = true;
                    self.save_settings();
                    // Buộc một lượt đồng bộ để gộp cả hai chiều ngay.
                    self.aura_hash = 0;
                    self.last_sync = None;
                    if self.aura_code.is_some() {
                        self.start_aura_sync();
                        self.toast("Đã bật đồng bộ mật khẩu qua Aura Sync (mã hóa đầu cuối).".into());
                    } else {
                        self.toast("Đã bật lựa chọn đồng bộ mật khẩu. Hãy bật Aura Sync ở Cài đặt > Tài khoản để bắt đầu.".into());
                    }
                }
            }
            FORM_EXPORT_WARN => {
                if button == 1 {
                    self.modals.push(Modal::ExportCsv);
                }
            }
            FORM_IMPORT_WARN => {
                if button == 1 {
                    self.modals.push(Modal::ImportCsv);
                }
            }
            FORM_DELETE => {
                if button == 1 {
                    if let Some(id) = self.pw_edit_id.take() {
                        if self.vault.remove(&id) {
                            if self.pw_revealed.as_ref().is_some_and(|(i, _)| *i == id) {
                                self.pw_revealed = None;
                            }
                            self.toast("Đã xóa mục mật khẩu.".into());
                        }
                    }
                } else {
                    self.pw_edit_id = None;
                }
            }
            FORM_STARTUP_URL => {
                if button == 1 {
                    self.set.startup_url = get(0).trim().to_string();
                    self.set.startup_mode = 2;
                    self.save_settings();
                    self.toast("Đã lưu trang khởi động.".into());
                }
            }
            FORM_ENGINE => {
                if button == 1 {
                    let (name, tpl) = (get(0).trim().to_string(), get(1).trim().to_string());
                    if !name.is_empty() && (tpl.starts_with("http://") || tpl.starts_with("https://")) {
                        self.set.custom_engines.push((name, tpl));
                        self.set.engine = crate::store::ENGINES.len() + self.set.custom_engines.len() - 1;
                        self.save_settings();
                        self.toast("Đã thêm công cụ tìm kiếm.".into());
                    } else {
                        self.modals.push(Modal::Msg("Tên và địa chỉ tìm kiếm (https://…{}…) chưa hợp lệ.".into()));
                    }
                }
            }
            FORM_BG_LIGHT | FORM_BG_DARK => {
                let dark = code == FORM_BG_DARK;
                match button {
                    1 => {
                        let cur = parse_hex_color(&get(0)).unwrap_or(if dark { 0x171512 } else { 0xe9e4d8 });
                        if let Some(c) = self.choose_color(cur) {
                            self.set_custom_bg(dark, Some(c));
                            self.toast(format!("Đã đổi màu nền {} thành #{:06X}.", if dark { "tối" } else { "sáng" }, c));
                        }
                    }
                    2 => match parse_hex_color(&get(0)) {
                        Some(c) => {
                            self.set_custom_bg(dark, Some(c));
                            self.toast(format!("Đã đổi màu nền {} thành #{:06X}.", if dark { "tối" } else { "sáng" }, c));
                        }
                        None => self.modals.push(Modal::Msg("Mã màu chưa đúng. Nhập dạng #RRGGBB, ví dụ #E9E4D8.".into())),
                    },
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub(super) fn csv_picked(&mut self, export: bool, path: PathBuf) {
        if export {
            match self.vault.export_csv() {
                Ok(text) => match std::fs::write(&path, text) {
                    Ok(()) => self.toast(format!(
                        "Đã xuất {} mục ra {}. Tệp chứa mật khẩu dạng rõ, dùng xong hãy xóa.",
                        self.vault.entries.len(),
                        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                    )),
                    Err(e) => self.modals.push(Modal::Msg(format!("Không ghi được tệp CSV.\n\n{e}"))),
                },
                Err(e) => self.modals.push(Modal::Msg(e)),
            }
        } else {
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                    match self.vault.import_csv(text, now()) {
                        Ok(n) => self.toast(format!("Đã nhập {n} mục mật khẩu từ CSV.")),
                        Err(e) => self.modals.push(Modal::Msg(e)),
                    }
                }
                Err(e) => self.modals.push(Modal::Msg(format!("Không đọc được tệp CSV.\n\n{e}"))),
            }
        }
    }

    // ---- trang Mật khẩu / Đọc sau: nút bấm ----

    fn pw_rows(&self) -> Vec<usize> {
        let q = fold(self.pw_query.trim());
        let mut rows: Vec<usize> = self
            .vault
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                q.is_empty() || fold(&format!("{} {}", e.host, e.username)).contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        rows.sort_by(|a, b| {
            self.vault.entries[*a]
                .host
                .cmp(&self.vault.entries[*b].host)
                .then(self.vault.entries[*a].username.cmp(&self.vault.entries[*b].username))
        });
        rows
    }

    pub(super) fn pw_btn(&mut self, code: u8) {
        if self.private {
            self.toast("Cửa sổ riêng tư không dùng kho mật khẩu.".into());
            return;
        }
        match code {
            0 => {
                self.pw_edit_id = None;
                self.open_form(
                    FORM_ENTRY,
                    "Thêm mật khẩu".into(),
                    "Lưu mã hóa trên máy này, tự điền đúng trang khi đăng nhập.".into(),
                    vec![
                        ("Trang (https://…)".into(), "https://".into(), false),
                        ("Tên đăng nhập".into(), String::new(), false),
                        ("Mật khẩu".into(), String::new(), true),
                    ],
                    vec!["Bỏ qua", "Sinh mật khẩu", "Lưu"],
                );
            }
            1 => self.pw_gen_copy(),
            2 => self.pw_require(PwAfter::Import),
            3 => self.pw_require(PwAfter::Export),
            4 => {
                if self.vault.has_pin() {
                    self.open_form(
                        FORM_PIN_CHANGE,
                        "Đổi mã PIN của kho".into(),
                        "PIN chỉ là cổng xác thực lại trên máy này, không phải khóa mã hóa.".into(),
                        vec![
                            ("Mã PIN hiện tại".into(), String::new(), true),
                            ("Mã PIN mới (từ 4 ký tự)".into(), String::new(), true),
                            ("Nhập lại mã PIN mới".into(), String::new(), true),
                        ],
                        vec!["Bỏ qua", "Đổi PIN"],
                    );
                } else {
                    self.pw_after = None;
                    self.open_form(
                        FORM_PIN_SET,
                        "Đặt mã PIN cho kho mật khẩu".into(),
                        "PIN dùng để xác thực lại trước khi xem mật khẩu.".into(),
                        vec![
                            ("Mã PIN mới (từ 4 ký tự)".into(), String::new(), true),
                            ("Nhập lại mã PIN".into(), String::new(), true),
                        ],
                        vec!["Bỏ qua", "Đặt PIN"],
                    );
                }
            }
            5 => {
                if self.set.pw_sync {
                    self.set.pw_sync = false;
                    self.save_settings();
                    self.toast("Đã tắt đồng bộ mật khẩu trên máy này. Bản mã trên máy chủ không tự xóa; tắt ở mọi máy nếu muốn dừng hẳn.".into());
                } else {
                    self.open_form(
                        FORM_SYNC_ON,
                        "Đồng bộ mật khẩu qua Aura Sync?".into(),
                        "Mật khẩu chỉ đi trong gói Aura Sync mã hóa đầu cuối bằng mã đồng bộ của anh, máy chủ chỉ thấy bản mã, không qua Google Drive. Máy khác cũng phải bật lựa chọn này mới nhận. Xóa mục không đồng bộ sang máy khác.".into(),
                        vec![],
                        vec!["Bỏ qua", "Bật đồng bộ"],
                    );
                }
            }
            _ => {}
        }
    }

    /// Hành động trên hàng mật khẩu: 0 hiện/ẩn, 1 sao chép, 2 sửa, 3 xóa,
    /// 4 gỡ khỏi danh sách không-lưu (i là chỉ số trong danh sách đó).
    pub(super) fn pw_act(&mut self, i: usize, a: u8) {
        if a == 4 {
            if let Some(host) = self.vault.never.get(i).cloned() {
                if self.vault.never_remove(&host) {
                    self.toast(format!("Aura sẽ lại đề nghị lưu mật khẩu cho {host}."));
                }
            }
            return;
        }
        let Some(id) = self.pw_rows().get(i).map(|r| self.vault.entries[*r].id.clone()) else { return };
        match a {
            0 => self.pw_require(PwAfter::Reveal(id)),
            1 => self.pw_require(PwAfter::Copy(id)),
            2 => self.pw_require(PwAfter::Edit(id)),
            3 => self.pw_require(PwAfter::Delete(id)),
            _ => {}
        }
    }

    // ---- danh sách đọc sau ----

    fn save_reading_file(&mut self) {
        if !self.private {
            Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "reading-list.json", &self.reading);
        }
    }

    pub(super) fn save_reading_current(&mut self) {
        let t = &self.tabs[self.active];
        if self.private || t.burn.is_some() {
            self.toast("Cửa sổ riêng tư và Tab Tạm không lưu vào danh sách đọc sau.".into());
            return;
        }
        if t.page != Page::Web || !(t.url.starts_with("http://") || t.url.starts_with("https://")) {
            self.toast("Mở một trang web rồi lưu để đọc sau (Ctrl+Shift+L).".into());
            return;
        }
        let (url, title) = (t.url.clone(), t.label().to_string());
        if reading_add(&mut self.reading, &url, &title, now()) {
            self.save_reading_file();
            self.toast("Đã lưu vào danh sách đọc sau (aura://reading).".into());
        } else {
            self.toast("Trang này đã có trong danh sách đọc sau.".into());
        }
    }

    fn read_rows(&self) -> Vec<usize> {
        let q = fold(self.read_query.trim());
        let mut rows: Vec<usize> = self
            .reading
            .iter()
            .enumerate()
            .filter(|(_, it)| match self.read_filter {
                1 => !it.read,
                2 => it.read,
                _ => true,
            })
            .filter(|(_, it)| q.is_empty() || fold(&format!("{} {}", it.title, it.url)).contains(&q))
            .map(|(i, _)| i)
            .collect();
        // Chưa đọc lên trước, mới lưu lên trước trong từng nhóm.
        rows.sort_by(|a, b| {
            self.reading[*a]
                .read
                .cmp(&self.reading[*b].read)
                .then(self.reading[*b].added.cmp(&self.reading[*a].added))
        });
        rows
    }

    pub(super) fn read_btn(&mut self, code: u8) {
        match code {
            0..=2 => {
                self.read_filter = code;
                self.scroll = 0;
            }
            3 => {
                let before = self.reading.len();
                self.reading.retain(|it| !it.read);
                if self.reading.len() != before {
                    self.save_reading_file();
                    self.toast(format!("Đã xóa {} mục đã đọc.", before - self.reading.len()));
                }
            }
            _ => {}
        }
    }

    /// Hành động hàng đọc sau theo chỉ số hàng đang hiện: 0 mở, 1 đổi đã đọc, 2 xóa.
    pub(super) fn read_act_hit(&mut self, i: usize, a: u8) {
        let Some(url) = self.read_rows().get(i).map(|r| self.reading[*r].url.clone()) else { return };
        self.read_act(&url, a);
    }

    pub(super) fn read_act(&mut self, url: &str, a: u8) {
        match a {
            0 => {
                reading_set_read(&mut self.reading, url, true, now());
                self.save_reading_file();
                self.open_new(url);
            }
            1 => {
                let cur = self.reading.iter().find(|it| it.url == url).map(|it| it.read);
                if let Some(read) = cur {
                    reading_set_read(&mut self.reading, url, !read, now());
                    self.save_reading_file();
                }
            }
            2 => {
                if reading_remove(&mut self.reading, url) {
                    self.save_reading_file();
                    self.toast("Đã xóa khỏi danh sách đọc sau.".into());
                }
            }
            _ => {}
        }
    }

    // ---- chụp màn hình ----

    pub(super) fn shot_start(&mut self, kind: u8) {
        let t = &self.tabs[self.active];
        if t.page != Page::Web || t.view.is_none() {
            self.toast("Mở một trang web rồi chụp màn hình (Ctrl+Shift+S chụp vùng chọn).".into());
            return;
        }
        self.shot_host = host_of(&t.url).to_string();
        self.shot_for_region = kind == 2;
        let view = self.tabs[self.active].view.as_ref().unwrap();
        match kind {
            1 => view.capture_full(),
            _ => view.capture_visible(),
        }
        if kind == 1 {
            self.toast("Đang chụp toàn trang…".into());
        }
    }

    pub(super) fn shot_done(&mut self, kind: u8, bytes: Vec<u8>) {
        // Ảnh vùng nhìn thấy về để mở lớp phủ chọn vùng.
        if kind == 0 && self.shot_for_region {
            self.shot_for_region = false;
            if bytes.is_empty() {
                self.toast("Không chụp được trang để chọn vùng.".into());
                return;
            }
            let mut p = POINT { x: self.content.left, y: self.content.top };
            unsafe {
                let _ = ClientToScreen(self.hwnd, &mut p);
            }
            let area = RECT {
                left: p.x,
                top: p.y,
                right: p.x + (self.content.right - self.content.left),
                bottom: p.y + (self.content.bottom - self.content.top),
            };
            shot::region_overlay(self.hwnd, area, &bytes, self.ac() & 0xffffff);
            return;
        }
        if bytes.is_empty() {
            if kind != 2 {
                self.toast("Chụp màn hình không thành công. Thử lại sau khi trang tải xong.".into());
            }
            return;
        }
        let name = match kind {
            1 => "toan-trang",
            2 => "vung-chon",
            _ => "vung-nhin-thay",
        };
        match shot::save_shot(&bytes, &self.shot_host, name) {
            Ok(path) => {
                let copied = crate::shell::copy_image(&bytes);
                let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.toast(if copied {
                    format!("Đã lưu {file} vào Downloads và sao chép vào bộ nhớ tạm.")
                } else {
                    format!("Đã lưu {file} vào Downloads.")
                });
            }
            Err(e) => self.modals.push(Modal::Msg(format!("Không lưu được ảnh chụp.\n\n{e}"))),
        }
    }

    // ---- nhóm tab ----

    pub(super) fn group_tab_cmd(&mut self) {
        let id = self.tabs[self.active].id;
        if self.tabs[self.active].group != 0 {
            self.modals.push(Modal::GroupMenu(id));
            return;
        }
        self.handle(Ev::NewGroup(id));
        let g = self.groups.len() as u8;
        self.toast("Đã tạo nhóm tab. Đặt tên và chọn màu cho nhóm.".into());
        if g > 0 {
            self.open_rename(g);
        }
    }

    pub(super) fn ungroup_all(&mut self, g: u8) {
        if g == 0 {
            return;
        }
        for t in &mut self.tabs {
            if t.group == g {
                t.group = 0;
            }
        }
        self.reorder();
        self.save_all();
        self.toast("Đã bỏ nhóm tất cả tab trong nhóm.".into());
    }

    pub(super) fn close_group(&mut self, g: u8) {
        if g == 0 {
            return;
        }
        if self.tabs.iter().any(|t| t.group == g && t.downloads > 0) {
            self.toast("Nhóm còn tab đang tải xuống. Chờ tải xong rồi đóng cả nhóm.".into());
            return;
        }
        let name = self.groups.get(g as usize - 1).map(|x| x.name.clone()).unwrap_or_default();
        let active_id = self.tabs[self.active].id;
        let mut closed = 0usize;
        for t in self.tabs.iter().filter(|t| t.group == g) {
            if t.page == Page::Web && t.burn.is_none() {
                self.closed.push((t.url.clone(), t.title.clone()));
            }
            closed += 1;
        }
        if self.closed.len() > 25 {
            let extra = self.closed.len() - 25;
            self.closed.drain(..extra);
        }
        self.tabs.retain(|t| t.group != g);
        if self.tabs.is_empty() {
            self.add_tab("aura://home", "");
        }
        self.active = self.index(active_id).unwrap_or_else(|| self.active.min(self.tabs.len() - 1));
        self.reorder();
        self.activate(self.active);
        self.save_all();
        self.toast(format!("Đã đóng {closed} tab của nhóm {name}."));
    }

    // ---- ô tìm kiếm trang Mật khẩu / Đọc sau ----

    /// Khung ô tìm kiếm trong `area` (tọa độ của bề mặt đang vẽ hoặc cửa sổ).
    pub(super) fn search_box(&self, area: RECT) -> RECT {
        let w = self.s(860).min(area.right - area.left - self.s(40)).max(self.s(200));
        let x = area.left + (area.right - area.left - w) / 2;
        rect(x, area.top + self.s(140) - self.scroll, w, self.s(38))
    }

    pub(super) fn setup_search(&mut self) {
        let (query, hint) = match self.tabs[self.active].page {
            Page::Passwords => (self.pw_query.clone(), "Tìm theo trang hoặc tên đăng nhập…"),
            Page::Reading => (self.read_query.clone(), "Tìm trong danh sách đọc sau…"),
            _ => return,
        };
        if self.search_edit.is_invalid() {
            return;
        }
        SETTING_TEXT.set(true);
        unsafe {
            let _ = SetWindowTextW(self.search_edit, &HSTRING::from(&query));
            // EM_SETCUEBANNER: chữ gợi ý mờ khi ô trống.
            let wide: Vec<u16> = hint.encode_utf16().chain([0]).collect();
            SendMessageW(self.search_edit, 0x1501, Some(WPARAM(1)), Some(LPARAM(wide.as_ptr() as isize)));
            let _ = SetFocus(Some(self.search_edit));
        }
        SETTING_TEXT.set(false);
        self.sync();
    }

    pub(super) fn search_typed(&mut self) {
        let text = win_text(self.search_edit);
        match self.tabs[self.active].page {
            Page::Passwords => self.pw_query = text,
            Page::Reading => self.read_query = text,
            _ => return,
        }
        self.scroll = 0;
    }

    // ---- vẽ trang Mật khẩu ----

    pub(super) fn paint_passwords(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(860).min(area.right - s(40)).max(s(200));
        let x = (area.right - w) / 2;
        let y0 = area.top + s(20) - self.scroll;
        let sub = if self.private {
            "Cửa sổ riêng tư không dùng kho mật khẩu".to_string()
        } else if self.vault.broken {
            "Kho không mở được bằng tài khoản Windows này; Aura giữ nguyên tệp, không ghi đè".to_string()
        } else {
            format!(
                "{} mục · mã hóa trên máy này{}",
                self.vault.entries.len(),
                if self.set.pw_sync { " · đồng bộ E2E đang bật" } else { "" }
            )
        };
        self.hero(&c, rect(x, y0, w, s(104)), "Mật khẩu", &sub, "\u{E72E}");
        // Ô tìm kiếm (EDIT thật nằm trên khung này, sync() đặt vị trí).
        let sb = self.search_box(area);
        self.card(&c, &sb, 0.0);
        c.text("\u{E721}", &rect(sb.left + s(10), sb.top, s(26), s(38)), &self.fonts.icon, k.dim, CENTER);
        // Hàng nút thao tác.
        let mut bx = x;
        let by = y0 + s(168);
        let buttons: [(&str, &str, u8, bool); 6] = [
            ("\u{E710}", "Thêm", 0, true),
            ("\u{E8D7}", "Sinh mật khẩu", 1, false),
            ("\u{E8E5}", "Nhập CSV", 2, false),
            ("\u{E896}", "Xuất CSV", 3, false),
            ("\u{E72E}", if self.vault.has_pin() { "Đổi PIN" } else { "Đặt PIN" }, 4, false),
            (
                "\u{E895}",
                if self.set.pw_sync { "Đồng bộ: bật" } else { "Đồng bộ: tắt" },
                5,
                self.set.pw_sync,
            ),
        ];
        for (glyph, label, code, main) in buttons {
            let bw = c.text_width(label, &self.fonts.semi) + s(58);
            if bx + bw > x + w {
                break;
            }
            self.pill(&c, rect(bx, by, bw, s(38)), glyph, label, Hit::PwBtn(code), main);
            bx += bw + s(8);
        }
        let rows = self.pw_rows();
        let rh = s(64);
        let y1 = y0 + s(222);
        let never = self.vault.never.clone();
        let total_h = if rows.is_empty() { s(160) } else { rows.len() as i32 * rh };
        let never_h = if never.is_empty() { 0 } else { s(44) + never.len() as i32 * s(52) };
        self.scroll_max = (s(242) + total_h + never_h + s(20) - (area.bottom - area.top)).max(0);
        if rows.is_empty() {
            let msg = if self.pw_query.trim().is_empty() {
                "Chưa có mật khẩu nào. Đăng nhập một trang, Aura sẽ đề nghị lưu."
            } else {
                "Không tìm thấy mục nào khớp."
            };
            self.empty(&c, rect(x, y1, w, s(160)), "\u{E72E}", msg);
        }
        // Chép dữ liệu hàng ra trước để vẽ + đăng ký hit không vướng mượn.
        let data: Vec<(String, String, String, String)> = rows
            .iter()
            .map(|r| {
                let e = &self.vault.entries[*r];
                (e.id.clone(), e.host.clone(), e.username.clone(), e.url.clone())
            })
            .collect();
        for (i, (id, host, username, url)) in data.into_iter().enumerate() {
            let y = y1 + i as i32 * rh;
            if y > area.bottom {
                break;
            }
            if y + rh < area.top {
                continue;
            }
            let r = rect(x, y, w, rh - s(8));
            let g = self.glow(Hit::PwRow(i));
            self.card(&c, &r, g);
            self.hits.push((r, Hit::PwRow(i)));
            let cy = (r.top + r.bottom) / 2;
            self.badge(&c, &url, &host, x + s(16), cy - s(15), s(30), self.icons.get(host_of(&url)));
            let l = x + s(60);
            // Nút hành động bên phải: hiện/ẩn, sao chép, sửa, xóa.
            let revealed = self.pw_revealed.as_ref().filter(|(rid, _)| *rid == id).map(|(_, p)| p.clone());
            let mut end = r.right - s(12);
            for (a, glyph) in [(3u8, "\u{E74D}"), (2, "\u{E70F}"), (1, "\u{E8C8}"), (0, "\u{E890}")] {
                end -= s(36);
                let hit = Hit::PwAct(i, a);
                let on = a == 0 && revealed.is_some();
                self.button(&c, rect(end, cy - s(17), s(34), s(34)), glyph, hit, true, Some(if on { self.ac() } else { k.dim }));
            }
            let pass_text = revealed.unwrap_or_else(|| "••••••••••".to_string());
            let pw_w = c.text_width(&pass_text, &self.fonts.ui) + s(16);
            c.text(
                &pass_text,
                &RECT { left: end - pw_w, top: r.top, right: end - s(6), bottom: r.bottom },
                &self.fonts.ui,
                if self.pw_revealed.as_ref().is_some_and(|(rid, _)| *rid == id) { self.ac() } else { k.dim },
                RIGHT,
            );
            let text_end = end - pw_w - s(8);
            c.text(&host, &RECT { left: l, top: cy - s(21), right: text_end, bottom: cy + s(1) }, &self.fonts.bold, k.text, LEFT);
            let user = if username.is_empty() { "(không có tên đăng nhập)" } else { &username };
            c.text(user, &RECT { left: l, top: cy, right: text_end, bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
        }
        // Danh sách không bao giờ đề nghị lưu.
        if !never.is_empty() {
            let mut y = y1 + total_h + s(16);
            c.text(
                "Không bao giờ đề nghị lưu cho các trang này",
                &rect(x + s(4), y, w, s(24)),
                &self.fonts.bold,
                k.dim,
                LEFT,
            );
            y += s(32);
            for (i, host) in never.into_iter().enumerate() {
                let r = rect(x, y + i as i32 * s(52), w, s(44));
                if r.top > area.bottom {
                    break;
                }
                self.card(&c, &r, 0.0);
                let cy = (r.top + r.bottom) / 2;
                self.chip(&c, x + s(14), cy, s(30), "\u{E72E}");
                c.text(&host, &RECT { left: x + s(58), top: r.top, right: r.right - s(120), bottom: r.bottom }, &self.fonts.ui, k.text, LEFT);
                let bw = c.text_width("Đề nghị lại", &self.fonts.semi) + s(36);
                self.pill(&c, rect(r.right - s(12) - bw, cy - s(16), bw, s(32)), "", "Đề nghị lại", Hit::PwAct(i, 4), false);
            }
        }
    }

    // ---- vẽ trang Đọc sau ----

    pub(super) fn paint_reading(&mut self, buf: &Surface) {
        let c = Canvas::new(buf.dc);
        let k = self.col();
        let (dpi_, den_) = (self.dpi, self.set.density); let s = move |v: i32| { let f = match den_ { 0 => 0.92f32, 2 => 1.08, _ => 1.0 }; ((v as f32 * f) as i32) * dpi_ / 96 };
        let area = self.content;
        c.fill(&area, k.page);
        let w = s(860).min(area.right - s(40)).max(s(200));
        let x = (area.right - w) / 2;
        let y0 = area.top + s(20) - self.scroll;
        let unread = self.reading.iter().filter(|it| !it.read).count();
        let sub = if self.private {
            "Cửa sổ riêng tư không lưu danh sách đọc sau".to_string()
        } else {
            format!("{} trang · {} chưa đọc · Ctrl+Shift+L để lưu trang đang xem", self.reading.len(), unread)
        };
        self.hero(&c, rect(x, y0, w, s(104)), "Đọc sau", &sub, "\u{E736}");
        let sb = self.search_box(area);
        self.card(&c, &sb, 0.0);
        c.text("\u{E721}", &rect(sb.left + s(10), sb.top, s(26), s(38)), &self.fonts.icon, k.dim, CENTER);
        // Lọc + xóa mục đã đọc.
        let mut bx = x;
        let by = y0 + s(168);
        for (code, label) in [(0u8, "All time"), (1, "Chưa đọc"), (2, "Đã đọc")] {
            let bw = c.text_width(label, &self.fonts.semi) + s(40);
            self.pill(&c, rect(bx, by, bw, s(38)), "", label, Hit::ReadBtn(code), self.read_filter == code);
            bx += bw + s(8);
        }
        if self.reading.iter().any(|it| it.read) {
            let label = "Xóa mục đã đọc";
            let bw = c.text_width(label, &self.fonts.semi) + s(58);
            self.pill(&c, rect(x + w - bw, by, bw, s(38)), "\u{E74D}", label, Hit::ReadBtn(3), false);
        }
        let rows = self.read_rows();
        let rh = s(64);
        let y1 = y0 + s(222);
        self.scroll_max = (s(242) + rows.len().max(1) as i32 * rh + s(20) - (area.bottom - area.top)).max(0);
        if rows.is_empty() {
            let msg = if self.reading.is_empty() {
                "Chưa lưu trang nào. Bấm Ctrl+Shift+L ở trang muốn đọc sau."
            } else {
                "Không có mục nào trong bộ lọc này."
            };
            self.empty(&c, rect(x, y1, w, s(160)), "\u{E736}", msg);
            return;
        }
        let data: Vec<(String, String, bool, u64)> = rows
            .iter()
            .map(|r| {
                let it = &self.reading[*r];
                (it.url.clone(), it.title.clone(), it.read, it.added)
            })
            .collect();
        for (i, (url, title, read, added)) in data.into_iter().enumerate() {
            let y = y1 + i as i32 * rh;
            if y > area.bottom {
                break;
            }
            if y + rh < area.top {
                continue;
            }
            let r = rect(x, y, w, rh - s(8));
            let g = self.glow(Hit::ReadRow(i));
            self.card(&c, &r, g);
            self.hits.push((r, Hit::ReadRow(i)));
            let cy = (r.top + r.bottom) / 2;
            if !read {
                c.round(&rect(x + s(8), cy - s(4), s(8), s(8)), s(4), op(self.ac()));
            }
            self.badge(&c, &url, &title, x + s(24), cy - s(15), s(30), self.icons.get(host_of(&url)));
            let l = x + s(68);
            // Xóa + đổi trạng thái đọc bên phải.
            let mut end = r.right - s(12);
            end -= s(36);
            self.button(&c, rect(end, cy - s(17), s(34), s(34)), "\u{E74D}", Hit::ReadAct(i, 2), true, Some(k.dim));
            let label = if read { "Chưa đọc" } else { "Đã đọc" };
            let bw = c.text_width(label, &self.fonts.semi) + s(52);
            end -= bw + s(6);
            self.pill(
                &c,
                rect(end, cy - s(16), bw, s(32)),
                if read { "\u{E7A7}" } else { "\u{E73E}" },
                label,
                Hit::ReadAct(i, 1),
                false,
            );
            let title_fg = if read { k.dim } else { k.text };
            c.text(&title, &RECT { left: l, top: cy - s(21), right: end - s(10), bottom: cy + s(1) }, &self.fonts.bold, title_fg, LEFT);
            let sub = format!("{} · {}", host_of(&url), when(added));
            c.text(&sub, &RECT { left: l, top: cy, right: end - s(10), bottom: cy + s(20) }, &self.fonts.small, k.dim, LEFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tu_dien_an_toan() {
        // Mật khẩu chứa dấu nháy/backslash/xuống dòng không phá được JS.
        let js = fill_js("anh\"x", "p@ss'\"\\\nword");
        assert!(js.contains(r#"const U="anh\"x""#));
        assert!(js.contains(r#"P="p@ss'\"\\\nword""#));
        assert!(!js.contains("submit()")); // không tự gửi biểu mẫu
        assert!(fillable("https://example.com/login"));
        assert!(fillable("http://127.0.0.1:8080/login"));
        assert!(fillable("http://localhost/login"));
        assert!(!fillable("http://example.com/login"));
        assert!(!fillable("file:///C:/login.html"));
    }
}
