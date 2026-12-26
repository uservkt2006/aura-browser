//! Trạng thái ứng dụng, xử lý sự kiện, và vẽ giao diện.
//!
//! Quy tắc quan trọng: mọi sự kiện vào hàng đợi và được xử lý từng cái một trong `drain`.
//! Menu và hộp thoại (vốn tự chạy message loop) được chạy dưới dạng `Modal`
//! sau khi việc mượn `APP` được thả, nên không có mượn đôi.
use crate::engine::{self, Env, View};
use crate::gfx::*;
use crate::google::Account;
use crate::icon;
use crate::lang::{self, tr, trf};
use crate::update;
use crate::scene;
use crate::store::{self, *};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller, ICoreWebView2DownloadOperation};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "dl.rs"]
mod dl;
#[path = "ext.rs"]
mod ext;
#[path = "intro.rs"]
mod intro;
#[path = "ui.rs"]
mod ui;
#[path = "sync.rs"]
mod sync;
#[path = "aurasync.rs"]
mod aurasync;
#[path = "vault.rs"]
mod vault;
#[path = "shot.rs"]
mod shot;
#[path = "pw.rs"]
mod pw;
#[path = "pwa.rs"]
pub mod pwa;

thread_local! {
    pub static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    pub static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// Cửa sổ menu/dialog, để main.rs biết phím đang ở trong hộp thoại biểu mẫu.
    pub static MENU_HWND: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// Đúng trong lúc chữ trong ô địa chỉ được chương trình thay đổi, không phải người dùng.
    pub static SETTING_TEXT: Cell<bool> = const { Cell::new(false) };
    /// Toàn màn hình đang hoạt động, nên Esc nghĩa là thoát khỏi nó.
    static FULL: Cell<bool> = const { Cell::new(false) };
    /// Màu chữ, nền, và cọ của ô địa chỉ. Tách khỏi `APP` vì Windows
    /// cũng yêu cầu chúng trong khi `APP` đang được mượn (nếu thất bại, ô thành màu trắng).
    pub static EDIT_COLORS: Cell<(COLORREF, COLORREF, HBRUSH)> =
        const { Cell::new((COLORREF(0), COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
}

pub const WM_DRAIN: u32 = WM_APP + 1;
/// Được thread vẽ gửi khi hình nền xong.
pub const WM_SCENE: u32 = WM_APP + 2;
/// Được thread đăng nhập Google gửi khi xong.
pub const WM_LOGIN: u32 = WM_APP + 3;
/// Được thread cập nhật gửi khi có tin.
pub const WM_UPDATE: u32 = WM_APP + 4;
/// Được thread tiện ích gửi khi lượt tải xuống của nó xong.
pub const WM_EXT: u32 = WM_APP + 5;

pub const WM_SYNC: u32 = WM_APP + 6;
/// Được thread dịch gửi khi phản hồi của nó sẵn sàng.
pub const WM_TRANSLATE: u32 = WM_APP + 7;
/// Bấm biểu tượng khay hệ thống (chạy nền).
pub const WM_TRAY: u32 = WM_APP + 8;
type Painted = (String, i32, i32, Vec<u32>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    NewTab, CloseTab, Reopen, NextTab, PrevTab, TabN(usize), FocusUrl, Reload, Back, Forward, Home,
    Star, History, Bookmarks, Downloads, Settings, Memory, Private, ToggleBar, Fullscreen, Print,
    ZoomIn, ZoomOut, ZoomReset, Quit, Burn, Unfull,
    Pip, SideTabs, Extensions, Reader, Translate, CopyClean,
    /// Ctrl+Shift+A: tìm tab đang mở. Ctrl+Shift+D: đóng tab trùng URL.
    TabSearch, CloseDuplicates,
    /// Trang Mật khẩu / Đọc sau; Ctrl+Shift+L lưu trang để đọc sau;
    /// Ctrl+Shift+S chụp vùng chọn; Ctrl+Shift+G nhóm tab hiện tại.
    Passwords, Reading, SaveReading, ShotRegion, GroupTab,
    /// Trang ứng dụng đã cài / cài trang này thành ứng dụng / hộp xóa dữ liệu.
    Apps, InstallApp, ClearDataDlg, MediaDownload, Privacy,
    /// Phím tắt lệnh tiện ích (manifest `commands`), chỉ số vào danh sách đã đăng ký.
    ExtCmd(usize),
}

pub enum ExtEv {
    /// Người dùng đồng ý cài tiện ích đã được chuẩn bị.
    Install(String),
    /// Máy nạp xong nó, hoặc từ chối nó.
    Added(String, windows::core::Result<bool>),
    Remove(String),
    Gone(String),
    Open(String),
    /// Ghim / bỏ ghim biểu tượng tiện ích khỏi thanh công cụ.
    Pin(String),
    /// Bật hoặc tắt tiện ích.
    Switch(String),
    /// Khởi động lại máy web để quyền âm thanh tab có hiệu lực.
    Restart,
    /// Yêu cầu xác nhận trước khi xóa tiện ích.
    Confirm(String),
    /// Cửa sổ nhỏ của nó bị rời khỏi.
    Blur(isize),
    Size(i32, i32),
    /// Shim yêu cầu Aura mở panel bên/popup: (id tiện ích, loại, trang).
    Signal(String, &'static str, String),
    /// Mục menu chuột phải của tiện ích được chọn: (id, menuItemId, info json).
    MenuClick(String, String, String),
}

pub enum Ev {
    EnvReady(windows::core::Result<Env>),
    ViewReady(u64, windows::core::Result<ICoreWebView2Controller>),
    EngineDied,
    Title(u64, String),
    Source(u64, String, bool),
    Loading(u64),
    /// Nạp xong: thành công hay không, và mã lỗi của máy.
    Loaded(u64, bool, i32),
    Nav(u64, bool, bool),
    Favicon(u64, Option<Image>, Vec<u8>),
    Audio(u64, bool),
    Download(u64, i32),
    PageFullscreen(u64, bool),
    OpenTab(u64, String),
    CloseTab(u64),
    ForceClose(u64),
    CloseOthers(u64),
    Duplicate(u64),
    Mute(u64),
    Pin(u64),
    Group(u64, u8),
    GroupMenu(u64),
    NewGroup(u64),
    Recolor(u8, u8),
    RenameGroup(u8),
    Collapse(u8),
    /// Mở menu con hồ sơ người dùng.
    ProfileMenu,
    /// Chuyển (relaunch) sang hồ sơ có tên; "default" = hồ sơ chính.
    SwitchProfile(String),
    /// Hộp thoại tạo hồ sơ mới.
    NewProfile,
    DelBookmark(usize),
    OpenMark(String),
    /// Mở trang Dấu trang tại thư mục này.
    MarkDir(String),
    MoveMenu(usize),
    MoveMark(usize, String),
    FolderNew(usize),
    FolderRename(usize),
    FolderOpen(String),
    /// Đưa toàn bộ nội dung thư mục ra ngoài.
    FolderFree(String),
    FolderAsk(String),
    FolderDel(String),
    DelHistory(usize),
    Wallpaper(String),
    PickedImage(PathBuf),
    ClearHistory,
    ClearData,
    Cmd(Cmd),
    Go(String),
    Size(bool),
    Moved,
    Dpi(u32),
    Focus,
    Save,
    Tick,
    SceneReady,
    MouseDown(i32, i32, u8),
    MouseUp(i32, i32),
    MouseMove(i32, i32, bool),
    MouseLeave,
    Wheel(i32),
    UrlTyped,
    UrlEnter,
    UrlEsc,
    UrlArrow(i32),
    UrlBlur,
    SuggestClick(i32),
    Anim,
    Theme,
    /// Cho mọi tab khác ngủ ngay bây giờ.
    Douse,
    /// Mở Cài đặt tại mục nhất định.
    Section(usize),
    /// Gia hạn thời gian tab Than hồng.
    Refuel(u64),
    PickImage,
    ForceQuit,
    PopMove(i32, i32),
    PopClick(i32, i32),
    PopKey(u16),
    PopBlur,
    DlNew(u64, ICoreWebView2DownloadOperation),
    DlTick,
    /// Thanh tab bên cần mở rộng hoặc thu hẹp.
    SideTick,
    /// Nút bên của chuột "quay lại" được nhấn trên trang web, tại điểm này.
    WebBack(i32, i32),
    LoginDone,
    SyncDone,
    Update,
    /// Nội dung trang đầu tiên đã có: nền trở về màu trắng mặc định của web.
    Dom(u64),
    /// Kiểm tra xem con trỏ có chạm mép trên khi toàn màn hình không.
    Peek,
    Key(u16),
    /// Kết quả picture-in-picture: đang bật, hoặc đã tắt. Cả hai đều false nghĩa là thất bại.
    Pip(u64, bool, bool),
    /// Nhập dấu trang từ tệp của trình duyệt khác.
    Import(PathBuf),
    /// Chọn tệp dấu trang để nhập, và lưu dấu trang vào tệp.
    ImportFile,
    ExportMarks(PathBuf),
    Ext(ExtEv),
    ExtMsg,
    /// Gói `.crx` bị chặn từ lượt tải xuống: cài qua đường tiện ích.
    InstallCrx(String),
    /// Mở hộp thoại để chọn tệp `.crx` từ máy tính.
    LoadCrx,
    /// Yêu cầu hoặc tin từ script dịch trong trang, và phản hồi cho nó.
    TrReq(u64, String),
    TrMsg,
    TrPage,
    TrRestore,
    TrQuick,
    TrLang(String),
    /// Tệp `.crx` đã được chọn: đọc và cài.
    CrxPicked(PathBuf),
    /// Thư mục tiện ích chưa đóng gói đã được chọn (chế độ nhà phát triển).
    UnpackedPicked(PathBuf),
    /// Thư mục sẽ đóng gói thành .zip đã được chọn (chế độ nhà phát triển).
    PackPicked(PathBuf),
    /// Gợi ý Google trực tuyến về từ thread mạng: (số thứ tự, truy vấn, [(gợi ý, mô tả)]).
    GoogleSugg(u64, String, Vec<(String, String)>),
    /// Panel Shields theo trang: 0 shield, 1 quảng cáo, 2 cookie, 3 https,
    /// 4 chế độ vân tay, 5 đặt lại mặc định.
    ShieldSite(u8),
    /// Thông tin trang: 0..3 quyền camera/mic/vị trí/thông báo (xoay Hỏi→Cho phép→Chặn), 4 xóa dữ liệu trang này, 5 mở Shields, 6 số cookie đếm được.
    SitePerm(u8),
    SiteCookies(usize),
    /// Cập nhật bộ lọc quảng cáo xong: thành công hay không.
    FiltersUpdated(bool),
    /// Đóng cửa sổ ngay (sau khi xóa dữ liệu lúc thoát).
    DestroyNow,
    /// Tin từ script mật khẩu trong trang: (tab, URL khung gửi thật, JSON).
    PwMsg(u64, String, String),
    /// Cử chỉ chuột từ trang: chuỗi hướng L/R/U/D.
    Gesture(u64, String),
    /// Kéo thả siêu tốc từ trang: JSON {kind,url|text}.
    SuperDrag(u64, String),
    /// Danh sách tệp video/âm thanh trực tiếp trên trang: JSON.
    MediaList(u64, String),
    /// Yêu cầu chụp màn hình: 0 vùng nhìn thấy, 1 toàn trang, 2 chọn vùng.
    Shot(u8),
    /// Ảnh chụp xong: (loại, byte PNG; rỗng = hỏng hoặc người dùng hủy vùng).
    ShotDone(u8, Vec<u8>),
    /// Điền một mục mật khẩu vào trang hiện tại theo id mục.
    PwFill(String),
    /// Bỏ nhóm mọi tab trong nhóm / đóng mọi tab trong nhóm.
    UngroupAll(u8),
    CloseGroup(u8),
    /// Tệp CSV đã chọn: (true = xuất, false = nhập, đường dẫn).
    CsvPicked(bool, PathBuf),
    /// Gõ trong ô tìm kiếm của trang Mật khẩu/Đọc sau.
    SearchTyped,
    /// Hết giờ thông báo nổi.
    ToastTick,
    PwTick,
    /// Sinh mật khẩu mạnh và sao chép (menu chìa khóa).
    PwGen,
    /// Mở menu chụp màn hình.
    ShotMenuOpen,
    /// Mở dấu trang theo cách: 0 tab này, 1 tab mới, 2 cửa sổ mới, 3 riêng tư, 4 nhóm tab mới.
    MarkOpen(usize, u8),
    FolderOpenMode(String, u8),
    MarkEdit(usize),
    /// Cắt (true) hoặc sao chép (false) dấu trang/thư mục vào bộ nhớ tạm của Aura.
    MarkClip(usize, bool),
    FolderClip(String, bool),
    /// Dán vào thư mục này (trống = cấp cao nhất).
    MarkPaste(String),
    AddPageHere(String),
    AddFolderHere(String),
    MarkSort(String),
    BookmarkTab(u64),
    /// Đánh dấu một liên kết từ menu chuột phải trên trang: (url, tiêu đề).
    BookmarkUrl(String, String),
    /// Manifest PWA của tab: (tab, JSON).
    PwaFound(u64, String),
    InstallAppDone(Result<String, String>),
    AppOpen(usize),
    AppRemove(usize),
    /// Xóa dữ liệu theo lựa chọn trong hộp thoại (khoảng thời gian + mục).
    ClearDo,
    ThemeExport,
    ThemeImport(PathBuf),
    CustomColor,
    CheckUpdate,
    Tray(u32),
    ResetSettings,
    /// Chọn thư mục tải xuống xong.
    DownloadDirPicked(PathBuf),
}

pub enum Modal {
    MainMenu,
    TabMenu(u64, bool),
    GroupMenu(u64),
    ProfileMenu,
    MarkMenu(usize),
    /// Nội dung thư mục, lựa chọn thư mục, và lựa chọn thư mục đích.
    FolderList(usize),
    FolderMenu(usize),
    MoveMenu(usize),
    /// Dấu trang không vừa thanh, bắt đầu từ vị trí này.
    MoreMarks(usize),
    AskFolder(String),
    WallMenu,
    ImportMenu,
    ImportFile,
    ExportMarks,
    AskEngineRestart,
    RowMenu(usize),
    ExtMenu,
    TranslateMenu,
    /// Menu chuột phải của một biểu tượng tiện ích trên thanh công cụ.
    ExtOne(usize),
    AskExt(String, crate::crx::Info),
    AskExtRestart(String),
    AskExtGone(String),
    /// Tải lại / thay đổi quyền truy cập trang web cần khởi động lại máy web.
    AskExtReload(String),
    Meter,
    PickImage,
    LoadCrx,
    /// Hộp thoại chọn thư mục tiện ích chưa đóng gói (chế độ nhà phát triển).
    LoadUnpacked,
    /// Hộp thoại chọn thư mục sẽ đóng gói (chế độ nhà phát triển).
    PackFolder,
    Msg(String),
    ConfirmClose(u64),
    ConfirmQuit,
    ConfirmClearHistory,
    ConfirmClearData,
    ShieldPanel,
    Private,
    Destroy,
    /// Menu chụp màn hình (vùng nhìn thấy/toàn trang/chọn vùng).
    ShotMenu,
    /// Menu chìa khóa trên thanh địa chỉ: các đăng nhập khớp trang này.
    PwMenu,
    /// Menu chuột phải lên chip nhóm tab.
    GroupChipMenu(u8),
    /// Hộp thoại chọn tệp CSV mật khẩu để nhập/xuất.
    ImportCsv,
    ExportCsv,
    /// Menu chuột phải vùng trống thanh dấu trang / trình quản lý (thư mục hiện tại).
    BarMenu(String),
    ClearDialog,
    PickThemeFile,
    PickDownloadDir,
    ConfirmReset,
    SiteInfo,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Hit {
    Tab(u64), TabClose(u64), TabAudio(u64), NewTab, Back, Forward, Reload, Home, Star, Translate, Menu, Omni,
    Mark(usize), Folder(usize), MoreMarks(usize), Wall, Row(usize), RowDel(usize), ClearHistory, AddMark,
    Close, Max, Min, Meter, Burn, Shield, ShieldPanel, Nav(usize), Set(u8, u8), Group(u8),
    Downloads, PickDns, Upgrade, NoNews, Dl(usize, u8), Ext(usize, u8), Intro(u8), Login, Logout, PanelClose,
    /// Nút chìa khóa mật khẩu trong ô địa chỉ.
    PwKey,
    /// Nút đầu trang Mật khẩu/Đọc sau theo mã; hàng và nút hành động từng hàng.
    PwBtn(u8), PwRow(usize), PwAct(usize, u8),
    ReadBtn(u8), ReadRow(usize), ReadAct(usize, u8),
    InstallApp, AppRow(usize), AppAct(usize, u8), SiteInfo,
}

#[derive(Clone, Copy, PartialEq)]
enum Page { Web, Home, History, Bookmarks, Settings, Memory, Downloads, Extensions, Passwords, Reading, Apps, Privacy }

impl Page {
    const INTERNAL: [(Page, &'static str, &'static str); 11] = [
        (Page::Home, "aura://home", "New tab"),
        (Page::History, "aura://history", "History"),
        (Page::Bookmarks, "aura://bookmarks", "Bookmarks"),
        (Page::Settings, "aura://settings", "Settings"),
        (Page::Memory, "aura://memory", "Memory usage"),
        (Page::Downloads, "aura://downloads", "Downloads"),
        (Page::Extensions, "aura://extensions", "Extensions"),
        (Page::Passwords, "aura://passwords", "Mật khẩu"),
        (Page::Reading, "aura://reading", "Đọc sau"),
        (Page::Apps, "aura://apps", "Ứng dụng"),
        (Page::Privacy, "aura://privacy", "Quyền riêng tư"),
    ];
    fn from_url(u: &str) -> Page {
        let u = u.trim_end_matches('/').to_ascii_lowercase();
        // aura:// là bí danh của madify:// (tên hiển thị mới, URL nội bộ cũ vẫn chạy).
        let u = match u.strip_prefix("madify://") {
            Some(rest) => format!("aura://{rest}"),
            None => u,
        };
        // Tên cũ từ bản tiền phát hành, để tab đã lưu vẫn mở được.
        let u = match u.as_str() {
            "aura://riwayat" => "aura://history",
            "aura://bookmark" => "aura://bookmarks",
            "aura://pengaturan" => "aura://settings",
            "aura://memori" => "aura://memory",
            "aura://unduhan" => "aura://downloads",
            "aura://mat-khau" => "aura://passwords",
            "aura://doc-sau" => "aura://reading",
            u => u,
        };
        Self::INTERNAL.iter().find(|p| p.1 == u).map_or(Page::Home, |p| p.0)
    }
    fn info(self) -> Option<&'static (Page, &'static str, &'static str)> {
        Self::INTERNAL.iter().find(|p| p.0 == self)
    }
}

/// Chuẩn hoá URL nội bộ: `aura://x` và `madify://x` đều thành `aura://x`.
/// None nếu không phải URL nội bộ.
fn internal_url(u: &str) -> Option<String> {
    let lower = u.trim().to_ascii_lowercase();
    for prefix in ["aura://", "madify://"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return Some(format!("aura://{rest}"));
        }
    }
    None
}

struct Tab {
    id: u64,
    page: Page,
    url: String,
    title: String,
    icon: Option<Rc<Image>>,
    view: Option<View>,
    creating: bool,
    shown: bool,
    /// Trang mở thất bại: tiêu đề và mô tả của nó.
    err: Option<(&'static str, &'static str)>,
    loading: bool,
    back: bool,
    fwd: bool,
    audio: bool,
    muted: bool,
    downloads: i32,
    seen: Instant,
    /// Video đang hiện trong cửa sổ nhỏ, nên tab này không bị cho ngủ.
    pip: bool,
    /// Tab Than hồng: thời điểm tab này cháy hết.
    burn: Option<Instant>,
    /// Tab đã ghim: hiện gọn ở bên trái và không bao giờ bị cho ngủ.
    pinned: bool,
    /// Nhóm màu, 0 = không nhóm, 1..=6 = màu.
    group: u8,
    /// Trang đang hiện bản dịch, hoặc vẫn đang được dịch.
    translated: bool,
    translating: bool,
    /// Còn bao nhiêu nhịp nữa tới khi phần bộ nhớ còn lại của việc tải trang được dọn; 0 = không có.
    tidy: u8,
    tidied: Option<Instant>,
}

impl Tab {
    fn can_sleep(&self) -> bool {
        !self.shown && !self.pinned && !self.audio && !self.pip && !self.loading && self.downloads == 0 && self.view.as_ref().is_some_and(|v| !v.suspended)
    }
    fn address(&self) -> &str {
        match self.page.info() {
            Some((Page::Home, ..)) => "",
            Some(p) => p.1,
            None if self.url == "about:blank" => "",
            None => &self.url,
        }
    }
    fn label(&self) -> &str {
        match self.page.info() {
            Some(p) => tr(p.2),
            None if self.title.is_empty() => &self.url,
            None => &self.title,
        }
    }
}

#[derive(Clone, Copy)]
struct Colors { bar: u32, field: u32, text: u32, dim: u32, hover: u32, page: u32 }

/// Hệ màu Aura Pearl: nền sứ ấm (sáng) / than ấm (tối), trung tính ấm gần như
/// không nhuốm màu chủ đạo — màu chủ đạo chỉ là điểm nhấn nhỏ. Khác hẳn nền
/// xám tím + gradient bão hòa của Aura gốc.
fn colors(theme: usize, dark: bool) -> Colors {
    colors_tint(ui::THEMES[theme.min(ui::THEMES.len() - 1)].3, dark)
}

fn colors_tint(tint: u32, dark: bool) -> Colors {
    let m = |base: u32, t: f32| ui::lerp(base, tint, t);
    if dark {
        Colors { bar: m(0x171512, 0.03), field: m(0x221f1a, 0.04), text: 0xf3efe6, dim: m(0xa79e8f, 0.05), hover: m(0x2e2a24, 0.06), page: m(0x100f0d, 0.02) }
    } else {
        Colors { bar: m(0xe9e4d8, 0.03), field: m(0xfaf7f0, 0.02), text: 0x24211b, dim: m(0x71695b, 0.05), hover: m(0xddd5c6, 0.05), page: m(0xf1ece1, 0.02) }
    }
}

/// Bảng màu suy từ màu nền người dùng chọn: thanh tab/công cụ dùng đúng màu
/// đã chọn, trang/cài đặt lệch nhẹ, ô nhập và hover nổi lên vừa đủ, chữ tự
/// đổi sáng/tối theo độ tương phản thật của màu nền.
fn colors_bg(bg: u32) -> Colors {
    let bg = bg & 0xffffff;
    let text = ui::readable_on(bg);
    let light = ui::luminance(bg) > 0.42;
    let lift = if light { 0xffffff } else { 0xffffff };
    let sink = if light { 0x2a2114 } else { 0x000000 };
    Colors {
        bar: bg,
        field: ui::lerp(bg, lift, if light { 0.58 } else { 0.13 }),
        text,
        dim: ui::lerp(bg, text, 0.62),
        hover: ui::lerp(bg, if light { sink } else { lift }, if light { 0.10 } else { 0.18 }),
        page: ui::lerp(bg, if light { lift } else { sink }, if light { 0.34 } else { 0.28 }),
    }
}

/// Phân tích mã màu hex người dùng nhập: #RRGGBB, RRGGBB hoặc #RGB.
pub(super) fn parse_hex_color(raw: &str) -> Option<u32> {
    let h = raw.trim().trim_start_matches('#');
    let full = match h.len() {
        6 => h.to_string(),
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        _ => return None,
    };
    u32::from_str_radix(&full, 16).ok().map(|v| v & 0xffffff)
}
/// Chiều cao thẻ thông báo dưới thanh công cụ.
const NOTICE: i32 = 66;

struct Fonts { ui: Font, semi: Font, title: Font, hello: Font, big: Font, bold: Font, small: Font, icon: Font, clock: Font, head: Font, tiny: Font }

impl Fonts {
    fn new(d: i32) -> Self {
        Self::scaled(d, 1)
    }
    /// `scale`: 0 nhỏ, 1 vừa, 2 lớn (cỡ chữ giao diện trong Cài đặt).
    fn scaled(d: i32, scale: u8) -> Self {
        let f = match scale { 0 => 0.92, 2 => 1.10, _ => 1.0 };
        let s = |v: i32| ((v as f32 * f) as i32).max(8) * d / 96;
        Self {
            ui: Font::new(s(13), 400, false),
            semi: Font::new(s(13), 400, false),
            title: Font::new(s(18), 400, false),
            hello: Font::new(s(42), 300, false),
            big: Font::new(s(30), 400, true),
            bold: Font::new(s(14), 400, false),
            small: Font::new(s(12), 400, false),
            icon: Font::new(s(14), 400, true),
            clock: Font::new(s(96), 300, false),
            tiny: Font::new(s(10), 400, true),
            head: Font::new(s(26), 350, false),
        }
    }
}

pub struct App {
    hwnd: HWND,
    pub edit: HWND,
    popup: HWND,
    dir: PathBuf,
    private: bool,
    set: Settings,
    marks: Vec<Bookmark>,
    /// Thư mục đang mở trong trang Dấu trang; trống cho cấp cao nhất.
    mark_dir: String,
    /// Dấu trang đang được di chuyển hoặc thư mục của nó được đổi tên qua hộp thoại.
    mark_for: usize,
    history: Vec<Visit>,
    history_dirty: bool,
    saved_session: String,
    save_warned: bool,
    env: Option<Env>,
    env_creating: bool,
    last_death: Option<Instant>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    closed: Vec<(String, String)>,
    icons: HashMap<String, Rc<Image>>,
    /// Host mà logo của nó đã được yêu cầu kể từ khi Aura mở.
    icons_asked: std::collections::HashSet<String>,
    /// Byte PNG favicon mới nhất theo từng host, để lưu khi trang web được đánh dấu.
    fav_bytes: HashMap<String, Vec<u8>>,
    /// Danh sách nhóm tab (chỉ số = id nhóm - 1).
    groups: Vec<store::Group>,
    modals: Vec<Modal>,
    dpi: i32,
    fonts: Fonts,
    pub dark: bool,
    edit_brush: HBRUSH,
    hits: Vec<(RECT, Hit)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    tab_w: i32,
    scroll: i32,
    typed: bool,
    shown_url: (u64, String),
    sugg: Vec<Sugg>,
    sugg_sel: i32,
    /// Nội dung gõ gốc của người dùng trước khi tự hoàn thành domain, để Enter/mũi tên quay về đúng chữ đã gõ.
    sugg_query: String,
    prev_typed: String,
    /// Số thứ tự truy vấn gợi ý Google; thread mạng so sánh để bỏ kết quả cũ (debounce).
    sugg_seq: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Cache kết quả Google của truy vấn gần nhất, tránh gọi mạng lại khi gõ lui/tới.
    sugg_cache: Option<(String, Vec<(String, String)>)>,
    sugg_tx: std::sync::mpsc::Sender<(u64, String, Vec<(String, String)>)>,
    sugg_rx: std::sync::mpsc::Receiver<(u64, String, Vec<(String, String)>)>,
    /// Đang tìm tab đang mở (Ctrl+Shift+A): danh sách gợi ý chỉ gồm tab + bookmark/lịch sử.
    tab_search: bool,
    minimized: bool,
    page_full: bool,
    user_full: bool,
    windowed: Option<(isize, WINDOWPLACEMENT)>,
    wall: Option<(String, Surface)>,
    painting: Option<std::sync::mpsc::Receiver<Painted>>,
    mem: Vec<(String, u64)>,
    minute: u16,
    content: RECT,
    menu: HWND,
    pop: Option<ui::Pop>,
    pop_closed: Option<(u8, Instant)>,
    anim: HashMap<Hit, f32>,
    /// Vị trí công tắc 0..1: chặn quảng cáo, thanh dấu trang, khôi phục tab, Aura sống.
    tog: [f32; 10],
    /// Con trỏ trên thanh tab bên dạng gọn, và thanh có đang được mở rộng hay không.
    side_hot: bool,
    side_open: bool,
    side_scroll: i32,
    /// Chiều rộng nút "Cài vào Aura" trong ô địa chỉ.
    offer_w: i32,
    /// Tab cuối cùng được đảm bảo nhìn thấy trên thanh bên.
    side_seen: u64,
    place: Option<Place>,
    is_default: bool,
    spin: f32,
    /// Khoảng timer hoạt hình đang bật; 0 = tắt.
    anim_ms: u32,
    section: usize,
    scroll_max: i32,
    thumbs: Vec<Surface>,
    own_thumb: Option<(String, Surface)>,
    /// Bộ nhớ trước khi tắt, số MB tiết kiệm được (sau khi đo), thời điểm bắt đầu.
    doused: Option<(u64, Option<u64>, Instant)>,
    /// Mức dung nham của Aura sống, 0 đến 4.
    lava: i32,
    /// Thanh hiện tạm thời ở chế độ toàn màn hình vì con trỏ chạm mép trên.
    peek: bool,
    timers: (bool, bool),
    dls: Vec<dl::Dl>,
    intro: Option<intro::Intro>,
    account: Option<Account>,
    photo: Option<Rc<Image>>,
    login: Option<intro::Login>,
    /// Refresh token Google (cho sync qua Drive), nạp ở dạng mã hóa từ `akun-token`.
    refresh: Option<String>,
    syncing: Option<std::sync::mpsc::Receiver<sync::SyncMsg>>,
    /// Dấu thời gian của phiên bản dữ liệu cuối cùng mà ta biết có trên Drive.
    synced_at: u64,
    /// Vân tay nội dung tệp sync ở lần đẩy/kéo cuối cùng (phát hiện thay đổi).
    sync_hash: u64,
    /// 0 im lặng, 1 đang sync, 2 xong, 3 thất bại.
    sync_state: u8,
    /// Lần sync định kỳ cuối cùng chạy khi nào. None = chạy ở tick tiếp theo.
    last_sync: Option<Instant>,
    /// Mã Aura Sync (nạp từ tệp mã hóa DPAPI); None = chưa bật.
    aura_code: Option<String>,
    /// Phiên bản blob Aura Sync gần nhất đã biết trên máy chủ.
    aura_version: u64,
    aura_hash: u64,
    /// 0 im lặng, 1 đang chạy, 2 xong, 3 thất bại (Aura Sync).
    aura_state: u8,
    /// Phiên bản mới được đề xuất, và trình cài đặt của nó có đang được tải xuống hay không.
    news: Option<update::News>,
    fetching: bool,
    upd: Option<std::sync::mpsc::Receiver<update::Msg>>,
    asked: Option<Instant>,
    exts: Vec<ext::Ext>,
    ext_pop: Option<ext::ExtPop>,
    /// Panel bên của tiện ích đang mở (một tại một thời điểm).
    ext_panel: Option<ext::ExtPanel>,
    /// Omnibox tiện ích đang hoạt động: (id tiện ích, từ khóa, nội dung hiện tại).
    omni_ext: Option<(String, String, String)>,
    /// Tiến độ trượt panel bên 0..1 và trạng thái đang đóng.
    panel_anim: f32,
    panel_closing: bool,
    /// Mốc khung hình animation trước, để bước theo thời gian thật.
    last_frame: Option<Instant>,
    /// Khoảng cách khung hình gần nhất (ms), cho đo độ mượt.
    frame_ms: Vec<f32>,
    /// Yêu cầu mở panel/popup tiện ích trong khi máy web chưa bật:
    /// (id, trang, panel?). Chạy ngay khi khung nhìn đầu tiên sẵn sàng.
    pending_ext: Option<(String, String, bool)>,
    /// Tiện ích được phép lấy âm thanh tab trên máy đang bật.
    pub(super) grab: String,
    /// Máy đang bật không lưu cache web xuống đĩa.
    pub(super) lean: bool,
    /// Proxy mà máy đang bật dùng; trống = trực tiếp.
    pub(super) proxy_on: String,
    /// Tiện ích đang được tải xuống.
    ext_busy: Option<String>,
    /// Trang tiện ích: ID đang xem chi tiết (None = lưới thẻ), đang xem phím tắt,
    /// bộ lọc 0 tất cả / 1 đang bật / 2 đang tắt, và từ khóa tìm (gõ ext: ở thanh địa chỉ).
    ext_detail: Option<String>,
    ext_shortcuts: bool,
    ext_filter: u8,
    ext_query: String,
    /// Mốc bắt đầu chuyển cảnh trang tiện ích + khóa của cảnh hiện tại,
    /// để thẻ trượt/mờ vào mượt thay vì nhảy cứng.
    ext_born: Instant,
    ext_scene: String,
    /// Tiến độ mở thanh nhà phát triển 0..1 (trượt mượt).
    ext_dev_anim: f32,
    /// Danh sách tiện ích đã được khớp với máy đang bật.
    ext_synced: bool,
    ext_asked: Option<Instant>,
    ext_tx: std::sync::mpsc::Sender<crate::crx::Msg>,
    ext_rx: std::sync::mpsc::Receiver<crate::crx::Msg>,
    tr_tx: std::sync::mpsc::Sender<(u64, String)>,
    tr_rx: std::sync::mpsc::Receiver<(u64, String)>,
    filt_tx: std::sync::mpsc::Sender<bool>,
    filt_rx: std::sync::mpsc::Receiver<bool>,
    /// Đang tải bộ lọc quảng cáo mới.
    pub(super) filters_busy: bool,
    /// Đang chờ xóa dữ liệu để đóng cửa sổ (xóa khi đóng).
    quitting_clear: bool,
    /// Kho mật khẩu của hồ sơ (rỗng trong cửa sổ riêng tư).
    vault: vault::Vault,
    /// Danh sách đọc sau; lọc 0 tất cả, 1 chưa đọc, 2 đã đọc.
    reading: Vec<ReadingItem>,
    read_filter: u8,
    /// Ô tìm kiếm trong trang Mật khẩu/Đọc sau + nội dung đang gõ.
    search_edit: HWND,
    pw_query: String,
    read_query: String,
    /// Đăng nhập đang chờ đề nghị lưu / hành động chờ mở khóa PIN.
    pw_pending: VecDeque<pw::PwPending>,
    /// Đề nghị lưu đang hiện hộp thoại (tách khỏi hàng chờ).
    pw_showing: Option<pw::PwPending>,
    /// Hạn tự đóng bong bóng đề nghị lưu mật khẩu.
    pw_deadline: Option<Instant>,
    pw_after: Option<pw::PwAfter>,
    /// Mục đang sửa (None = thêm mới) khi hộp thoại mục mật khẩu mở.
    pw_edit_id: Option<String>,
    /// Mở khóa PIN còn hạn tới lúc này; mục đang hiện mật khẩu rõ.
    pw_unlocked_until: Option<Instant>,
    pw_revealed: Option<(String, String)>,
    /// Chụp màn hình: host trang đang chụp + đang chờ ảnh để chọn vùng.
    shot_host: String,
    shot_for_region: bool,
    /// Thông báo nổi tự đóng lúc này.
    toast_until: Option<Instant>,
    toast_born: Option<Instant>,
    toast_rect: RECT,
    toast_text: String,
    /// Cửa sổ nổi cho thông báo (hiện trên cả WebView2).
    toast_hwnd: HWND,
    /// Tab vừa được kéo đổi vị trí (để xếp lại nhóm + lưu khi thả chuột).
    tab_dragged: bool,
    /// Bộ nhớ tạm dấu trang: (các mục, cắt hay sao chép).
    mark_clip: Option<(Vec<Bookmark>, bool)>,
    /// Chế độ ứng dụng (PWA): tên ứng dụng; cửa sổ tối giản một trang.
    app_mode: Option<String>,
    /// Cửa sổ phụ (cửa sổ mới/ứng dụng) dùng chung hồ sơ: không ghi phiên/cài đặt.
    secondary: bool,
    /// Manifest PWA theo tab.
    pwa: HashMap<u64, pwa::PwaInfo>,
    /// Ứng dụng web đã cài (apps.json).
    apps: Vec<pwa::InstalledApp>,
    /// Lựa chọn hộp xóa dữ liệu: khoảng (0 giờ,1 ngày,2 tuần,3 tháng,4 tất cả)
    /// và mục [lịch sử, cookie, cache, tải xuống, mật khẩu, tự điền].
    clear_range: u8,
    clear_cats: [bool; 6],
    /// Thư mục cha khi tạo thư mục dấu trang mới từ menu chuột phải.
    pending_folder_parent: String,
    upd_manual: bool,
    tray_on: bool,
    force_quit: bool,
}

/// Giải mã base64 cho engine (ảnh chụp toàn trang từ DevTools Protocol).
pub fn unb64_pub(s: &str) -> Option<Vec<u8>> {
    aurasync::unb64(s)
}

/// Ô tìm kiếm trang Mật khẩu/Đọc sau (main.rs cần phân biệt phím của nó).
pub fn is_search_edit(hwnd: HWND) -> bool {
    APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.search_edit == hwnd && !hwnd.is_invalid()))).unwrap_or(false)
}

pub fn post(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    let _ = unsafe { PostMessageW(Some(MAIN.get()), WM_DRAIN, WPARAM(0), LPARAM(0)) };
}

pub fn dispatch(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    drain();
}

pub fn drain() {
    loop {
        let modals = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return None };
            let app = a.as_mut()?;
            let ev = QUEUE.with_borrow_mut(|q| q.pop_front())
                .or_else(|| app.sugg_rx.try_recv().ok().map(|(seq, q, r)| Ev::GoogleSugg(seq, q, r)))
                .or_else(|| app.filt_rx.try_recv().ok().map(Ev::FiltersUpdated))?;
            app.handle(ev);
            // Khi thoát, thông báo hiện dưới dạng hộp thoại Windows vì cửa sổ sắp đóng.
            if !app.modals.iter().any(|m| matches!(m, Modal::Destroy)) {
                app.flush_modals();
            }
            Some(std::mem::take(&mut app.modals))
        });
        let Some(modals) = modals else { return };
        for m in modals {
            run_modal(m);
        }
    }
}

/// Phím tắt lệnh tiện ích đã đăng ký: (vk, ctrl, shift, alt, id tiện ích, tên lệnh).
/// Nạp lại mỗi khi danh sách tiện ích thay đổi; đọc từ bất kỳ đường bàn phím nào.
pub static EXT_KEYS: std::sync::Mutex<Vec<(u16, bool, bool, bool, String, String)>> =
    std::sync::Mutex::new(Vec::new());

/// Mục menu chuột phải tiện ích: (id tiện ích, tên, danh sách mục JSON).
/// Đọc từ callback menu của máy web, nạp lại khi shim gửi registry.
pub static EXT_MENUS: std::sync::Mutex<Vec<(String, String, serde_json::Value)>> =
    std::sync::Mutex::new(Vec::new());

pub fn key_to_cmd(vk: u16) -> Option<Cmd> {
    if VIRTUAL_KEY(vk) == VK_ESCAPE && FULL.get() {
        return Some(Cmd::Unfull);
    }
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
    // Phím tắt tiện ích (ví dụ Alt+Shift+C cho panel Muse) thắng mặc định
    // chỉ khi Aura không tự dùng tổ hợp đó.
    if map_key(vk, ctrl, shift, alt).is_none() {
        if let Ok(keys) = EXT_KEYS.lock() {
            if let Some(i) = keys.iter().position(|k| k.0 == vk && k.1 == ctrl && k.2 == shift && k.3 == alt) {
                return Some(Cmd::ExtCmd(i));
            }
        }
    }
    map_key(vk, ctrl, shift, alt)
}

fn map_key(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<Cmd> {
    use Cmd::*;
    let v = VIRTUAL_KEY(vk);
    Some(match (ctrl, shift, alt) {
        (true, false, false) => match v {
            VK_T | VK_N => NewTab,
            VK_W | VK_F4 => CloseTab,
            VK_L | VK_K => FocusUrl,
            VK_R => Reload,
            VK_D => Star,
            VK_H => History,
            VK_J => Downloads,
            VK_TAB | VK_NEXT => NextTab,
            VK_PRIOR => PrevTab,
            _ if (0x31..=0x39).contains(&vk) => TabN((vk - 0x31) as usize),
            _ => return None,
        },
        (true, true, false) => match v {
            VK_T => Reopen,
            VK_N => Private,
            VK_B => ToggleBar,
            VK_O => Bookmarks,
            VK_E => Burn,
            VK_C => CopyClean,
            VK_A => TabSearch,
            VK_D => CloseDuplicates,
            VK_S => ShotRegion,
            VK_L => SaveReading,
            VK_G => GroupTab,
            VK_OEM_COMMA => SideTabs,
            VK_TAB => PrevTab,
            _ => return None,
        },
        (false, false, true) => match v {
            VK_LEFT => Back,
            VK_RIGHT => Forward,
            VK_HOME => Home,
            VK_D => FocusUrl,
            VK_P => Pip,
            VK_T => Translate,
            _ => return None,
        },
        (false, false, false) => match v {
            VK_F5 => Reload,
            VK_F6 => FocusUrl,
            VK_F11 => Fullscreen,
            _ => return None,
        },
        _ => return None,
    })
}

impl App {
    pub fn new(hwnd: HWND, edit: HWND, popup: HWND, menu: HWND, dir: PathBuf, private: bool, dpi: u32, app_mode: Option<String>, secondary: bool) -> Self {
        let mut set: Settings = load(&dir, "settings.json").unwrap_or_default();
        // Giá trị hình nền cũ "tema:N" (trước 1.4.0) chuẩn hoá thành "theme:N".
        if let Some(rest) = set.wallpaper.strip_prefix("tema:") {
            set.wallpaper = format!("theme:{rest}");
        }
        set.sleep_secs = set.sleep_secs.clamp(5, 3600);
        set.burn_min = set.burn_min.clamp(1, 240);
        set.engine = set.engine.min((ENGINES.len() + set.custom_engines.len()).saturating_sub(1));
        engine::set_download_cfg(&set.download_dir, set.dl_ask);
        engine::set_hw_accel(set.hw_accel);
        engine::ADBLOCK.set(set.adblock);
        engine::set_privacy_cfg(set.privacy_shield, set.block_3p_cookies, set.https_upgrade, set.fingerprint_guard, set.shield_mode);
        engine::load_filters(&dir);
        engine::set_site_overrides(set.shield_sites.clone());
        engine::set_site_perms(set.site_perms.clone());
        let marks = load(&dir, "bookmarks.json").unwrap_or_else(|| {
            [("Google", "https://www.google.com/"), ("YouTube", "https://www.youtube.com/"), ("Gmail", "https://mail.google.com/")]
                .map(|(t, u)| Bookmark { url: u.into(), title: t.into(), ..Default::default() })
                .to_vec()
        });
        let tog = [set.adblock, set.bookmark_bar, set.restore, set.live_wall, set.updates, set.side_tabs, set.ram_cache, set.drive_sync, set.bar_home, set.side_slim].map(|b| b as u8 as f32);
        let (ext_tx, ext_rx) = std::sync::mpsc::channel();
        let (tr_tx, tr_rx) = std::sync::mpsc::channel();
        let (sugg_tx, sugg_rx) = std::sync::mpsc::channel();
        let (filt_tx, filt_rx) = std::sync::mpsc::channel();
        let vault = vault::Vault::load(&dir, private);
        let apps = if private { Vec::new() } else { pwa::load(&dir) };
        let reading: Vec<ReadingItem> = if private { Vec::new() } else { load(&dir, "reading-list.json").unwrap_or_default() };
        let font_scale = set.font_scale;
        let mut app = Self {
            hwnd, edit, popup, private, set, marks,
            mark_dir: String::new(),
            mark_for: 0,
            history: if private { vec![] } else { load(&dir, "history.json").unwrap_or_default() },
            dir,
            history_dirty: false,
            saved_session: String::new(),
            save_warned: false,
            env: None,
            env_creating: false,
            last_death: None,
            tabs: vec![],
            active: 0,
            next_id: 1,
            closed: vec![],
            icons: HashMap::new(),
            icons_asked: Default::default(),
            fav_bytes: HashMap::new(),
            groups: Vec::new(),
            modals: vec![],
            dpi: dpi as i32,
            fonts: Fonts::scaled(dpi as i32, font_scale),
            dark: true,
            edit_brush: HBRUSH::default(),
            hits: vec![],
            hover: None,
            pressed: None,
            tab_w: 1,
            scroll: 0,
            typed: false,
            shown_url: (0, "\0".into()),
            sugg: vec![],
            sugg_sel: -1,
            sugg_query: String::new(),
            prev_typed: String::new(),
            sugg_seq: Default::default(),
            sugg_cache: None,
            sugg_tx,
            sugg_rx,
            tab_search: false,
            minimized: false,
            page_full: false,
            user_full: false,
            windowed: None,
            wall: None,
            painting: None,
            mem: vec![],
            minute: 99,
            content: RECT::default(),
            menu,
            pop: None,
            pop_closed: None,
            anim: HashMap::new(),
            tog,
            side_hot: false,
            side_open: false,
            side_scroll: 0,
            offer_w: 0,
            side_seen: 0,
            place: None,
            is_default: false,
            spin: 0.0,
            anim_ms: 0,
            section: 0,
            scroll_max: 0,
            thumbs: vec![],
            own_thumb: None,
            doused: None,
            lava: 0,
            peek: false,
            timers: (false, false),
            dls: vec![],
            intro: None,
            account: None,
            photo: None,
            login: None,
            refresh: None,
            syncing: None,
            synced_at: 0,
            sync_hash: 0,
            sync_state: 0,
            last_sync: None,
            aura_code: None,
            aura_version: 0,
            aura_hash: 0,
            aura_state: 0,
            news: None,
            fetching: false,
            upd: None,
            asked: None,
            exts: vec![],
            ext_pop: None, ext_panel: None, omni_ext: None, panel_anim: 0.0, panel_closing: false, last_frame: None, frame_ms: Vec::new(), pending_ext: None, grab: String::new(), lean: false, proxy_on: String::new(),
            ext_busy: None,
            ext_detail: None,
            ext_shortcuts: false,
            ext_filter: 0,
            ext_query: String::new(),
            ext_born: Instant::now(),
            ext_scene: String::new(),
            ext_dev_anim: 0.0,
            ext_synced: false,
            ext_asked: None,
            ext_tx,
            ext_rx,
            tr_tx,
            tr_rx,
            filt_tx,
            filt_rx,
            filters_busy: false,
            quitting_clear: false,
            vault,
            reading,
            read_filter: 0,
            search_edit: HWND(std::ptr::null_mut()),
            pw_query: String::new(),
            read_query: String::new(),
            pw_pending: VecDeque::new(),
            pw_showing: None,
            pw_deadline: None,
            pw_after: None,
            pw_edit_id: None,
            pw_unlocked_until: None,
            pw_revealed: None,
            shot_host: String::new(),
            shot_for_region: false,
            toast_until: None,
            toast_born: None,
            toast_rect: RECT::default(),
            toast_text: String::new(),
            toast_hwnd: HWND(std::ptr::null_mut()),
            tab_dragged: false,
            mark_clip: None,
            app_mode,
            secondary,
            pwa: HashMap::new(),
            apps,
            clear_range: 4,
            clear_cats: [true, true, true, false, false, false],
            pending_folder_parent: String::new(),
            upd_manual: false,
            tray_on: false,
            force_quit: false,
        };
        app.ext_dev_anim = app.set.ext_dev as u8 as f32;
        lang::set(app.set.lang);
        engine::set_translate_cfg(&app.set.tr_lang, app.set.tr_quick);
        engine::set_pw_cfg(app.set.pw_offer && !app.private, app.set.pw_autofill && !app.private);
        engine::set_gesture_cfg(app.set.mouse_gestures, app.set.super_drag);
        MENU_HWND.set(app.menu);
        // Ô tìm kiếm của trang Mật khẩu/Đọc sau (id 2), ẩn cho tới khi vào trang.
        unsafe {
            let inst = HINSTANCE(GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) as *mut core::ffi::c_void);
            if let Ok(e) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                None,
                WS_CHILD | WS_CLIPSIBLINGS | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0, 0, 10, 10,
                Some(hwnd),
                Some(HMENU(2 as *mut core::ffi::c_void)),
                Some(inst),
                None,
            ) {
                SendMessageW(e, WM_SETFONT, Some(WPARAM(app.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
                app.search_edit = e;
            }
        }
        // Cửa sổ thông báo nổi: trong suốt với chuột, không lấy focus,
        // thuộc cửa sổ chính nên chỉ nổi trên Aura.
        unsafe {
            let inst = HINSTANCE(GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) as *mut core::ffi::c_void);
            if let Ok(t) = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED,
                w!("AuraToast"),
                None,
                WS_POPUP,
                0, 0, 10, 10,
                Some(hwnd),
                None,
                Some(inst),
                None,
            ) {
                app.toast_hwnd = t;
            }
        }
        app.load_dls();
        app.load_exts();
        app.load_icons();
        app.load_account();
        app.load_sync();
        app.start_sync();
        app.mem = engine::memory_report(None);
        app.set_edit_font();
        app.apply_mode();
        // Bộ lọc quảng cáo tự cập nhật mỗi tuần; lần đầu (chưa có mốc) cũng tải
        // để thay bản đóng gói bằng bản mới nhất. Lỗi mạng thì giữ bản cũ.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if !app.private && app.set.filter_update && app.set.adblock && now.saturating_sub(app.set.filters_updated) > 7 * 24 * 3600 {
            app.update_filters();
        }
        app
    }

    /// Tải EasyList/EasyPrivacy/ABPVN mới trong thread riêng, kiểm tra đủ
    /// dung lượng mới ghi đè bản cache; xong báo qua Ev::FiltersUpdated.
    pub(super) fn update_filters(&mut self) {
        if self.filters_busy || self.private {
            return;
        }
        self.filters_busy = true;
        let (tx, dir, hwnd) = (self.filt_tx.clone(), self.dir.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let mut ok = true;
            let cache = dir.join("filters");
            let _ = std::fs::create_dir_all(&cache);
            for list in crate::filters::LISTS {
                // Kiểm tra dung lượng tối thiểu + dấu hiệu danh sách Adblock:
                // tải cụt/hỏng thì giữ bản cache cũ, không ghi đè.
                let min = if list.file == "abpvn.txt" { 20_000 } else { 700_000 };
                match crate::google::http_max("GET", list.url, "Accept: text/plain", &[], 8_000_000) {
                    Ok(raw) if raw.len() > min && raw.starts_with(b"[Adblock") => {
                        let tmp = cache.join(format!("{}.tmp", list.file));
                        if std::fs::write(&tmp, &raw).is_ok() {
                            let _ = std::fs::rename(&tmp, cache.join(list.file));
                        } else {
                            ok = false;
                        }
                    }
                    _ => ok = false,
                }
            }
            if tx.send(ok).is_ok() {
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_DRAIN, WPARAM(0), LPARAM(0)) };
            }
        });
    }

    /// Áp dụng ghi đè Shields của trang hiện tại từ panel: lưu, nối vào
    /// engine, đăng ký lại script và tải lại trang.
    fn shield_site(&mut self, action: u8) {
        let host = store::host_of(&self.tabs[self.active].url).to_ascii_lowercase();
        if host.is_empty() {
            return;
        }
        let eff = engine::effective_shield(&host);
        if action == 5 {
            self.set.shield_sites.remove(&host);
        } else {
            let o = self.set.shield_sites.entry(host.clone()).or_default();
            match action {
                0 => o.shield = Some(!eff.0),
                1 => o.ads = Some(!eff.1),
                2 => o.cookies3p = Some(!eff.2),
                3 => o.https = Some(!eff.3),
                _ => o.mode = Some(1 - eff.4),
            }
            if o.is_default() {
                self.set.shield_sites.remove(&host);
            }
        }
        self.save_settings();
        engine::set_site_overrides(self.set.shield_sites.clone());
        for t in &self.tabs {
            if let Some(v) = &t.view {
                v.refresh_shield_scripts();
            }
        }
        if let Some(v) = &self.tabs[self.active].view {
            v.reload();
        }
    }

    /// Popup thông tin trang: xoay quyền / xóa cookie trang / mở Shields.
    fn site_perm(&mut self, action: u8) {
        let (host, url) = {
            let t = &self.tabs[self.active];
            (store::host_of(&t.url).to_ascii_lowercase(), t.url.clone())
        };
        if host.is_empty() {
            return;
        }
        match action {
            0..=3 => {
                let e = self.set.site_perms.entry(host.clone()).or_insert([-1; 4]);
                e[action as usize] = match e[action as usize] { -1 => 1, 1 => 0, _ => -1 };
                if *e == [-1; 4] {
                    self.set.site_perms.remove(&host);
                }
                self.save_settings();
            }
            4 => {
                if let Some(v) = &self.tabs[self.active].view {
                    v.clear_site_cookies(&url);
                }
            }
            _ => self.modals.push(Modal::ShieldPanel),
        }
    }

    pub fn start(&mut self, url: Option<String>) {
        self.start_urls(url.into_iter().collect());
    }

    pub fn start_urls(&mut self, urls: Vec<String>) {
        let url = urls.first().cloned();
        let restore = self.set.restore && self.set.startup_mode == 0 && self.app_mode.is_none() && !self.secondary;
        let sess = if self.private || !restore { None } else { load::<Session>(&self.dir, "session.json") };
        if let Some(s) = sess {
            for t in &s.tabs {
                let i = self.add_tab(&t.url, &t.title);
                self.tabs[i].pinned = t.pinned;
                self.tabs[i].group = t.group;
            }
            self.groups = s.groups;
            self.regroup();
            self.active = s.active.min(self.tabs.len().saturating_sub(1));
        }
        if url.is_some() {
            for u in &urls {
                self.add_tab(&internal_url(u).unwrap_or_else(|| store::resolve_in(u, self.set.engine, &self.set.custom_engines)), "");
            }
            self.active = self.tabs.len() - 1;
        } else if self.app_mode.is_none() && !self.private && self.set.startup_mode == 2 && !self.set.startup_url.trim().is_empty() {
            let u = self.set.startup_url.clone();
            self.add_tab(&internal_url(&u).unwrap_or_else(|| store::resolve_in(&u, self.set.engine, &self.set.custom_engines)), "");
            self.active = self.tabs.len() - 1;
        }
        if self.tabs.is_empty() {
            self.add_tab("aura://home", "");
        }
        self.activate(self.active);
        if !self.private && !self.secondary && !self.set.welcomed {
            self.intro_start();
        }
        self.sync();
        self.drive();
    }

    fn s(&self, v: i32) -> i32 {
        // Mật độ giao diện: gọn/vừa/thoáng nhân nhẹ mọi kích thước chrome.
        let f = match self.set.density { 0 => 0.92, 2 => 1.08, _ => 1.0 };
        (v as f32 * f) as i32 * self.dpi / 96
    }
    /// Bán kính bo góc theo cài đặt, cho khung địa chỉ/thẻ/menu.
    pub(super) fn corner(&self, base: i32) -> i32 {
        let f = match self.set.corner { 0 => 0.45, 2 => 1.6, _ => 1.0 };
        ((base as f32 * f) as i32).max(2)
    }
    fn col(&self) -> Colors {
        let bg = if self.dark { self.set.custom_bg_dark } else { self.set.custom_bg_light };
        if bg & 0x0100_0000 != 0 {
            return colors_bg(bg);
        }
        if self.set.accent >= ui::THEMES.len() && self.set.custom_accent != 0 {
            colors_tint(self.set.custom_accent, self.dark)
        } else {
            colors(self.set.accent, self.dark)
        }
    }
    /// Màu nền tùy chỉnh đang lưu cho một chế độ (None = mặc định Pearl).
    pub(super) fn custom_bg(&self, dark: bool) -> Option<u32> {
        let v = if dark { self.set.custom_bg_dark } else { self.set.custom_bg_light };
        (v & 0x0100_0000 != 0).then_some(v & 0xffffff)
    }
    /// Áp chủ đề tối/sáng theo cài đặt hoặc Windows.
    fn apply_mode(&mut self) {
        self.dark = match self.set.mode {
            1 => true,
            2 => false,
            _ => crate::system_dark(),
        };
        unsafe {
            let brush = CreateSolidBrush(cr(self.col().field));
            let old = std::mem::replace(&mut self.edit_brush, brush);
            EDIT_COLORS.set((cr(self.col().text), cr(self.col().field), self.edit_brush));
            let _ = DeleteObject(old.into());
            engine::LOOK.set((self.dark, self.col().page));
            crate::inspect::colors(self.dark, self.col().bar, self.col().text);
            for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                v.scheme();
            }
            self.sync_translate_cfg();
            crate::frame_mode(self.hwnd, self.dark, self.col().bar);
            let _ = SetWindowTheme(self.edit, if self.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
    }
    /// Bộ nhớ của toàn bộ quy trình, tính bằng MB.
    fn mem_total(&self) -> u64 {
        self.mem.iter().map(|m| m.1).sum::<u64>() / 1_048_576
    }
    /// Mức dùng bộ nhớ so với giới hạn, 0 đến 1.
    fn heat(&self) -> f32 {
        let limit = if self.set.mem_limit == 0 { 800 } else { self.set.mem_limit };
        (self.mem_total() as f32 / limit as f32).clamp(0.0, 1.0)
    }
    fn sleepable(&self) -> usize {
        self.tabs.iter().filter(|t| t.can_sleep()).count()
    }
    /// Nội dung thanh tab tại một điểm: 0 = không phải thanh tab, 1 = trống (để kéo cửa sổ),
    /// 2 = nút phóng to, 3 = nút khác.
    pub fn strip_at(&self, x: i32, y: i32) -> u8 {
        // Ở chế độ toàn màn hình, cửa sổ không bị kéo hay đổi kích thước; mọi cú nhấp thuộc về ứng dụng.
        if self.full() || y >= self.s(if self.set.side_tabs { 40 } else { 34 }) {
            return 0;
        }
        match self.find(x, y) {
            None => 1,
            Some(Hit::Max) => 2,
            Some(_) => 3,
        }
    }
    fn set_edit_font(&self) {
        unsafe {
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
        }
    }
    fn index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn cur(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    fn full(&self) -> bool {
        self.page_full || self.user_full
    }
    /// Thanh công cụ bị ẩn: toàn màn hình không hé nhìn, hoặc đang ở màn hình chào.
    fn bar_hidden(&self) -> bool {
        self.intro.is_some() || self.full() && !self.peek
    }
    fn chrome_h(&self) -> i32 {
        if self.bar_hidden() {
            0
        } else if self.app_mode.is_some() {
            self.s(44)
        } else {
            self.s(74) - self.lift() + if self.bar_on() { self.s(32) } else { 0 } + if self.news.is_some() { self.s(NOTICE) } else { 0 }
        }
    }

    fn sync_translate_cfg(&self) {
        engine::set_translate_cfg(&self.set.tr_lang, self.set.tr_quick);
        for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
            v.translate_cfg();
        }
    }

    fn bar_on(&self) -> bool {
        self.app_mode.is_none() && self.set.bookmark_bar && !self.marks.is_empty() && (!self.set.bar_home || self.tabs[self.active].page == Page::Home)
    }

    /// Với tab dọc, thanh công cụ nâng lên lấp chỗ của thanh tab.
    fn lift(&self) -> i32 {
        if self.set.side_tabs && self.app_mode.is_none() { self.s(34) } else { 0 }
    }
    /// Chiều rộng thanh tab bên. Trong cửa sổ hẹp chỉ có biểu tượng.
    fn side_w(&self, w: i32) -> i32 {
        match self.set.side_tabs && self.app_mode.is_none() && !self.bar_hidden() {
            false => 0,
            true if self.set.side_slim || w < self.s(760) => self.s(60),
            true => self.s(224),
        }
    }

    /// Con trỏ vào hoặc ra khỏi thanh tab bên dạng gọn. Trì hoãn một chút để không nhấp nháy.
    fn side_hover(&mut self, on: bool) {
        let on = on && self.set.side_slim && self.set.side_tabs;
        if on != self.side_hot {
            self.side_hot = on;
            unsafe { SetTimer(Some(self.hwnd), 5, if on { 140 } else { 260 }, None) };
        }
    }

    /// Vị trí cửa sổ từ lần dùng cuối cùng.
    pub fn saved_place(&mut self) -> Option<Place> {
        self.place = load(&self.dir, "window.json");
        self.place
    }
    fn save_place(&mut self) {
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // Trong lúc toàn màn hình, thứ được ghi nhớ là vị trí trước đó.
        match &self.windowed {
            Some((_, w)) => wp = *w,
            None if unsafe { GetWindowPlacement(self.hwnd, &mut wp) }.is_err() => return,
            None => {}
        }
        let show = SHOW_WINDOW_CMD(wp.showCmd as i32);
        let big = show == SW_SHOWMAXIMIZED || show == SW_SHOWMINIMIZED && wp.flags.contains(WPF_RESTORETOMAXIMIZED);
        let r = wp.rcNormalPosition;
        let p = Some(Place(r.left, r.top, r.right, r.bottom, big));
        if p != self.place && Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "window.json", &p) {
            self.place = p;
        }
    }

    // ---- tab ----

    fn add_tab(&mut self, url: &str, title: &str) -> usize {
        let internal = internal_url(url).is_some();
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            page: if internal { Page::from_url(url) } else { Page::Web },
            url: if internal { String::new() } else { url.into() },
            title: if internal { String::new() } else if title.is_empty() { host_of(url).into() } else { title.into() },
            icon: self.icons.get(host_of(url)).cloned(),
            view: None, creating: false, shown: false, err: None, loading: false, back: false, fwd: false,
            audio: false, muted: false, downloads: 0, seen: Instant::now(), pip: false, burn: None, pinned: false, group: 0,
            translated: false, translating: false, tidy: 0, tidied: None,
        });
        self.tabs.len() - 1
    }

    fn activate(&mut self, i: usize) {
        let i = i.min(self.tabs.len() - 1);
        self.cur().seen = Instant::now();
        self.active = i;
        if self.tabs[i].group != 0 {
            if let Some(g) = self.groups.get_mut(self.tabs[i].group as usize - 1) {
                g.collapsed = false;
            }
        }
        self.scroll = 0;
        self.typed = false;
        self.page_full = false;
        if self.tabs[i].page != Page::Passwords {
            self.pw_revealed = None;
        }
        self.hide_suggest();
        self.cur().seen = Instant::now();
        self.entered_page();
        self.apply_zoom(self.active);
        self.focus_content();
    }

    fn entered_page(&mut self) {
        match self.cur().page {
            Page::Web => self.ensure_view(self.active),
            Page::Memory => self.mem = engine::memory_report(self.env.as_ref()),
            Page::Extensions => self.ext_born = Instant::now(),
            Page::Passwords | Page::Reading => self.setup_search(),
            _ => {}
        }
    }

    fn focus_content(&mut self) {
        self.sync();
        match (self.cur().page, &self.tabs[self.active].view) {
            (Page::Web, Some(v)) => v.focus(),
            (Page::Home, _) => self.focus_url(),
            (Page::Passwords | Page::Reading, _) if !self.search_edit.is_invalid() => unsafe {
                let _ = SetFocus(Some(self.search_edit));
            },
            _ => unsafe {
                let _ = SetFocus(Some(self.hwnd));
            },
        }
    }

    fn focus_url(&mut self) {
        unsafe {
            let _ = SetFocus(Some(self.edit));
            SendMessageW(self.edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn ensure_view(&mut self, i: usize) {
        if self.tabs[i].view.is_some() || self.tabs[i].creating {
            return;
        }
        self.tabs[i].creating = true;
        self.tabs[i].loading = true;
        if let Some(env) = &self.env {
            if let Err(e) = engine::create_view(env, self.hwnd, self.tabs[i].id, self.private || self.tabs[i].burn.is_some()) {
                self.view_failed(i, &e);
            }
        } else if !self.env_creating {
            self.env_creating = true;
            if let Err(e) = self.start_env() {
                self.env_failed(&e);
            }
        }
    }

    /// Đóng máy web rồi bật lại, để lựa chọn DNS được áp dụng. Tab khác được nạp khi mở.
    fn restart_engine(&mut self) {
        if self.dl_running() {
            self.modals.push(Modal::Msg(tr("Wait for the downloads to finish, then try again.").into()));
            return;
        }
        let pid = self.tabs.iter().find_map(|t| t.view.as_ref()).map_or(0, |v| v.process());
        for t in &mut self.tabs {
            t.view = None;
            t.creating = false;
            t.shown = false;
            t.loading = false;
            t.audio = false;
        }
        self.ext_pop = None;
        self.ext_synced = false;
        self.page_full = false;
        self.env = None;
        self.env_creating = true;
        // Cài đặt mới bị từ chối trong khi quy trình máy cũ còn sống.
        self.ext_job(move || {
            engine::wait_exit(pid, 5000);
            Some(crate::crx::Msg::EngineOff)
        });
    }

    pub(super) fn engine_off(&mut self) {
        if let Err(e) = self.start_env() {
            self.env_failed(&e);
        } else if !self.private && (self.grab != self.want_grab() || self.lean != self.set.ram_cache || self.proxy_on != self.set.proxy_url()) {
            self.modals.push(Modal::Msg(tr("The web engine setting is not active yet because a private window is still open. Close the private window, then reopen Aura.").replace("Aura", "Aura")));
        }
    }

    /// Bật máy web. Cửa sổ riêng tư và cửa sổ thường dùng chung một máy, và WebView2 treo
    /// mà không báo lỗi nếu cài đặt của chúng khác nhau. Vậy nên trong khi máy còn sống, quyền cũ được dùng tiếp.
    fn start_env(&mut self) -> windows::core::Result<()> {
        // Tệp cũ chứa (grab, lean); tệp mới thêm địa chỉ proxy.
        let used = load::<(String, bool, String)>(&self.dir, "engine-settings.json")
            .or_else(|| load::<(String, bool)>(&self.dir, "engine-settings.json").map(|(g, l)| (g, l, String::new())))
            .unwrap_or_default();
        let want = if self.private || engine::running(&self.dir) {
            used.clone()
        } else {
            (self.want_grab(), self.set.ram_cache, self.set.proxy_url())
        };
        (self.grab, self.lean, self.proxy_on) = want.clone();
        if want != used {
            Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "engine-settings.json", &want);
        }
        // Thông tin đăng nhập chỉ được gửi nếu proxy đang bật đúng là proxy được chọn cho hồ sơ này.
        let (user, pass) = if self.proxy_on == self.set.proxy_url() {
            (self.set.proxy_user.as_str(), self.set.proxy_pass.as_str())
        } else {
            ("", "")
        };
        engine::create_env(&self.dir, &self.dns_url(), &self.grab, self.lean, (&self.proxy_on, user, pass))
    }

    // ---- cập nhật ----

    /// Chạy công việc cập nhật ở thread khác; kết quả đến qua WM_UPDATE.
    fn update_job(&mut self, f: impl FnOnce() -> Option<update::Msg> + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.upd = Some(rx);
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            if let Some(m) = f() {
                let _ = tx.send(m);
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_UPDATE, WPARAM(0), LPARAM(0)) };
            }
        });
    }

    /// Hỏi phiên bản mới ngay sau khi mở, rồi mỗi sáu giờ.
    /// Kiểm tra cập nhật ngay khi người dùng bấm (Cài đặt > Giới thiệu).
    fn check_update_manual(&mut self) {
        if crate::store::package().is_some() {
            self.modals.push(Modal::Msg(tr("The Microsoft Store version updates through the Store.").into()));
            return;
        }
        match update::source() {
            Some((api, trusted)) => {
                self.upd_manual = true;
                self.asked = Some(Instant::now());
                self.toast(tr("Checking GitHub for a new version…").into());
                self.update_job(move || Some(update::check(&api, &trusted).map(update::Msg::News).unwrap_or(update::Msg::NoNews)));
            }
            None => self.modals.push(Modal::Msg(tr("This build has no update source connected.").into())),
        }
    }

    fn ask_update(&mut self) {
        let due = self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(6 * 3600));
        // Bản Store được Microsoft Store cập nhật.
        if self.private || !self.set.updates || !due || self.fetching || crate::store::package().is_some() {
            return;
        }
        self.asked = Some(Instant::now());
        if let Some((api, trusted)) = update::source() {
            self.update_job(move || update::check(&api, &trusted).map(update::Msg::News));
        }
    }

    fn upgrade(&mut self) {
        let (Some(n), false) = (self.news.clone(), self.fetching) else { return };
        if self.dl_running() {
            self.modals.push(Modal::Msg(tr("Wait for the downloads to finish, then try again.").into()));
            return;
        }
        self.fetching = true;
        let dir = std::env::temp_dir().join("Aura-Update");
        self.update_job(move || {
            Some(match update::fetch(&n, &dir) {
                Ok(f) => update::Msg::Ready(f),
                Err(e) => update::Msg::Failed(e),
            })
        });
    }

    fn update_msg(&mut self) {
        let Some(m) = self.upd.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        let fail = |e: String| Modal::Msg(format!("{}\n\n{e}", tr("The update failed. Try again later.")));
        match m {
            update::Msg::News(n) => {
                if self.upd_manual {
                    self.upd_manual = false;
                    self.toast(trf("Aura {} is available.", &[&n.version]));
                }
                self.news = Some(n);
            }
            update::Msg::NoNews => {
                if self.upd_manual {
                    self.upd_manual = false;
                    self.modals.push(Modal::Msg(trf("Aura {} is the latest version.", &[&env!("CARGO_PKG_VERSION")])));
                }
            }
            update::Msg::Ready(setup) => {
                // Trình cài đặt chờ Aura đóng, thay exe này, rồi mở lại.
                self.fetching = false;
                let r = std::env::current_exe().and_then(|e| std::process::Command::new(setup).arg("--update").arg(e).spawn());
                match r {
                    Ok(_) => self.handle(Ev::ForceQuit),
                    Err(e) => self.modals.push(fail(e.to_string())),
                }
            }
            update::Msg::Failed(e) => {
                self.fetching = false;
                self.modals.push(fail(e));
            }
        }
    }

    fn view_failed(&mut self, i: usize, e: &windows::core::Error) {
        self.tabs[i].creating = false;
        self.tabs[i].loading = false;
        self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("The page could not be opened."))));
    }

    fn env_failed(&mut self, e: &windows::core::Error) {
        self.env_creating = false;
        for t in &mut self.tabs {
            t.creating = false;
            t.loading = false;
        }
        self.modals.push(Modal::Msg(format!(
            "{}\n\n{e}",
            tr("The web engine (WebView2 Runtime) could not start. Make sure it is installed and the disk is not full.")
        )));
    }

    fn open_new(&mut self, url: &str) {
        self.open_with(url, None);
    }

    fn open_with(&mut self, url: &str, burn: Option<Instant>) {
        let i = self.add_tab(url, "");
        self.tabs[i].burn = burn;
        // Đặt cạnh tab đang hoạt động, như các trình duyệt khác.
        let t = self.tabs.remove(i);
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, t);
        self.activate(at);
    }

    fn navigate(&mut self, url: &str) {
        self.typed = false;
        self.hide_suggest();
        self.scroll = 0;
        if let Some(internal) = internal_url(url) {
            self.cur().page = Page::from_url(&internal);
            self.entered_page();
        } else {
            let icon = self.icons.get(host_of(url)).cloned();
            let t = self.cur();
            t.page = Page::Web;
            t.url = url.into();
            t.title = host_of(url).into();
            t.icon = icon;
            t.loading = true;
            t.err = None;
            match &t.view {
                Some(v) => {
                    if !v.go(url) {
                        t.loading = false;
                        self.modals.push(Modal::Msg(format!("{}\n{url}", tr("Invalid address:"))));
                    }
                }
                None => self.ensure_view(self.active),
            }
        }
        self.apply_zoom(self.active);
        self.focus_content();
    }

    fn open_page(&mut self, p: Page) {
        let url = p.info().map_or("aura://home", |x| x.1);
        if let Some(i) = self.tabs.iter().position(|t| t.page == p) {
            self.activate(i);
        } else if self.cur().page == Page::Home && self.cur().view.is_none() && self.cur().burn.is_none() {
            self.navigate(url);
        } else {
            self.open_new(url);
        }
    }

    fn close(&mut self, i: usize, force: bool) {
        if !force && self.tabs[i].downloads > 0 {
            self.modals.push(Modal::ConfirmClose(self.tabs[i].id));
            return;
        }
        if self.tabs.len() == 1 {
            self.quit();
            return;
        }
        let t = self.tabs.remove(i);
        if t.page == Page::Web && t.burn.is_none() {
            self.closed.push((t.url.clone(), t.title.clone()));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        drop(t);
        if i == self.active {
            self.active = i.min(self.tabs.len() - 1);
            self.activate(self.active);
        } else if i < self.active {
            self.active -= 1;
        }
    }

    fn quit(&mut self) {
        // Chạy nền: đóng cửa sổ chính là thu xuống khay hệ thống.
        if self.set.bg_mode && !self.force_quit && !self.private && !self.secondary && self.app_mode.is_none() {
            self.save_all();
            self.tray_hide();
            return;
        }
        if self.tabs.iter().any(|t| t.downloads > 0) {
            self.modals.push(Modal::ConfirmQuit);
        } else {
            self.finish_quit();
        }
    }

    fn tray_hide(&mut self) {
        use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW};
        if !self.tray_on {
            let mut tip = [0u16; 128];
            for (d, c) in tip.iter_mut().zip("Aura — bấm để mở lại, chuột phải để thoát".encode_utf16()) {
                *d = c;
            }
            let icon = unsafe { GetClassLongPtrW(self.hwnd, GCLP_HICON) };
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                hIcon: HICON(icon as _),
                szTip: tip,
                ..Default::default()
            };
            self.tray_on = unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool();
        }
        if self.tray_on {
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.toast("Aura vẫn chạy nền ở khay hệ thống".into());
        } else {
            self.force_quit = true;
            self.quit();
        }
    }

    fn tray_show(&mut self) {
        use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
        if self.tray_on {
            let data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() };
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
            self.tray_on = false;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Thoát thật: lưu phiên, và nếu bật "xóa khi đóng" thì xóa lịch sử +
    /// cookie/cache rồi mới đóng cửa sổ (có hẹn giờ dự phòng 3 giây).
    fn finish_quit(&mut self) {
        self.tray_show();
        if self.set.clear_on_close && !self.private {
            self.history.clear();
            self.history_dirty = true;
            self.closed.clear();
        }
        self.save_all();
        if self.set.clear_on_close && !self.private {
            if let Some(v) = self.tabs.iter().find_map(|t| t.view.as_ref()) {
                self.quitting_clear = true;
                v.clear_data_then(|| post(Ev::DestroyNow));
                // Dự phòng 3 giây nếu API xóa không gọi lại: gửi qua kênh
                // bộ lọc, Ev::FiltersUpdated thấy quitting_clear sẽ đóng.
                let (tx, hwnd) = (self.filt_tx.clone(), self.hwnd.0 as isize);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(3));
                    if tx.send(false).is_ok() {
                        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_DRAIN, WPARAM(0), LPARAM(0)) };
                    }
                });
                return;
            }
        }
        self.modals.push(Modal::Destroy);
    }

    // ---- lưu trữ ----

    fn store<T: serde::Serialize + ?Sized>(dir: &std::path::Path, warned: &mut bool, modals: &mut Vec<Modal>, name: &str, v: &T) -> bool {
        let ok = store::save(dir, name, v);
        if !ok && !*warned {
            *warned = true;
            modals.push(Modal::Msg(tr("Aura could not save its data. Check the free disk space.").replace("Aura", "Aura")));
        }
        ok
    }
    fn save_settings(&mut self) {
        engine::set_download_cfg(&self.set.download_dir, self.set.dl_ask);
        engine::set_pw_cfg(self.set.pw_offer && !self.private, self.set.pw_autofill && !self.private);
        engine::set_gesture_cfg(self.set.mouse_gestures, self.set.super_drag);
        engine::set_privacy_cfg(self.set.privacy_shield, self.set.block_3p_cookies, self.set.https_upgrade, self.set.fingerprint_guard, self.set.shield_mode);
        engine::set_site_overrides(self.set.shield_sites.clone());
        engine::set_site_perms(self.set.site_perms.clone());
        if !self.private && !self.secondary {
            Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "settings.json", &self.set);
        }
    }
    fn save_marks(&mut self) {
        if self.private {
            return;
        }
        if self.secondary {
            // Cửa sổ phụ dùng chung hồ sơ: gộp với bản trên đĩa để không ghi
            // đè dấu trang cửa sổ chính vừa thêm. Xóa ở cửa sổ phụ có thể bị
            // gộp lại nếu cửa sổ chính chưa lưu — chấp nhận để không mất dữ liệu.
            if let Some(disk) = load::<Vec<Bookmark>>(&self.dir, "bookmarks.json") {
                for m in disk {
                    if !self.marks.iter().any(|x| x.url == m.url && x.folder == m.folder) {
                        self.marks.push(m);
                    }
                }
            }
        }
        Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "bookmarks.json", &self.marks);
    }
    /// Sắp xếp lại tab: tab đã ghim sang trái, rồi nhóm theo màu nhóm, phần còn lại theo sau.
    /// Bỏ nhóm trống và đánh số lại id của chúng theo thứ tự xuất hiện.
    fn regroup(&mut self) {
        let mut map = [0u8; 256];
        let mut newg: Vec<store::Group> = Vec::new();
        for t in &self.tabs {
            let g = t.group as usize;
            if g != 0 && map[g] == 0 {
                if let Some(info) = self.groups.get(g - 1) {
                    newg.push(info.clone());
                    map[g] = newg.len() as u8;
                }
            }
        }
        for t in &mut self.tabs {
            if t.group != 0 {
                t.group = map[t.group as usize];
            }
        }
        self.groups = newg;
    }

    fn reorder(&mut self) {
        self.regroup();
        let aid = self.tabs[self.active].id;
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|&i| (!self.tabs[i].pinned, self.tabs[i].group));
        if order.iter().enumerate().all(|(n, &i)| n == i) {
            return;
        }
        let mut old: Vec<Option<Tab>> = self.tabs.drain(..).map(Some).collect();
        self.tabs = order.into_iter().map(|i| old[i].take().unwrap()).collect();
        self.active = self.index(aid).unwrap_or(0);
    }

    fn save_all(&mut self) {
        if self.private || self.secondary {
            return;
        }
        self.save_place();
        if self.history_dirty {
            self.history_dirty =
                !Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "history.json", &self.history);
        }
        // Tab Than hồng không bao giờ được ghi xuống đĩa.
        let s = Session {
            tabs: self
                .tabs
                .iter()
                .filter(|t| t.burn.is_none())
                .map(|t| store::SavedTab {
                    url: t.page.info().map_or(t.url.clone(), |p| p.1.into()),
                    title: t.title.clone(),
                    pinned: t.pinned,
                    group: t.group,
                })
                .collect(),
            active: self.tabs[..self.active].iter().filter(|t| t.burn.is_none()).count(),
            groups: self.groups.clone(),
        };
        let raw = serde_json::to_string(&s).unwrap_or_default();
        if raw != self.saved_session
            && Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "session.json", &s)
        {
            self.saved_session = raw;
        }
    }

    /// Nạp logo dấu trang đã lưu, rồi lấy logo chưa có hoặc đã cũ từ trang web của nó.
    pub(super) fn load_icons(&mut self) {
        if self.private {
            return;
        }
        self.read_icons();
        if !self.set.favicon_fetch {
            return;
        }
        let mut want: Vec<String> = Vec::new();
        for b in self.marks.iter().filter(|b| b.url.starts_with("http")) {
            let host = host_of(&b.url);
            if icon::stale(&self.dir, host) && self.icons_asked.insert(host.to_string()) {
                want.push(b.url.clone());
            }
        }
        if want.is_empty() {
            return;
        }
        let (dir, tx, hwnd) = (self.dir.clone(), self.ext_tx.clone(), self.hwnd.0 as isize);
        let next = std::sync::Arc::new((want, std::sync::atomic::AtomicUsize::new(0)));
        for _ in 0..next.0.len().min(3) {
            let (dir, tx, next) = (dir.clone(), tx.clone(), next.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1)); // trang đầu tiên được ưu tiên
                while let Some(url) = next.0.get(next.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    if icon::fetch(&dir, url) && tx.send(crate::crx::Msg::Icon(host_of(url).to_string())).is_ok() {
                        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_EXT, WPARAM(0), LPARAM(0)) };
                    }
                }
            });
        }
    }

    pub(super) fn read_icons(&mut self) {
        let hosts: std::collections::HashSet<String> = self.marks.iter().map(|b| host_of(&b.url).to_string()).collect();
        for h in hosts {
            if !self.icons.contains_key(&h) {
                if let Some(img) = std::fs::read(store::icon_file(&self.dir, &h)).ok().and_then(|b| Image::from_bytes(&b)) {
                    self.icons.insert(h, Rc::new(img));
                }
            }
        }
    }

    fn visit(&mut self, i: usize) {
        let t = &self.tabs[i];
        if self.private || t.burn.is_some() || !t.url.starts_with("http") {
            return;
        }
        if self.history.last().is_some_and(|v| v.url == t.url) {
            return;
        }
        self.history.push(Visit { url: t.url.clone(), title: t.title.clone(), time: now() });
        if self.history.len() > HISTORY_MAX {
            let n = self.history.len() - HISTORY_MAX;
            self.history.drain(..n);
        }
        self.history_dirty = true;
    }


    /// Mở một loạt địa chỉ theo cách của menu dấu trang kiểu Brave:
    /// 0 tab hiện tại, 1 tab mới, 2 cửa sổ mới, 3 cửa sổ riêng tư, 4 nhóm tab mới.
    fn open_urls(&mut self, urls: Vec<String>, mode: u8, group_name: &str) {
        let urls: Vec<String> = urls.into_iter().filter(|u| !u.is_empty() && !u.starts_with("aura://folder/")).take(20).collect();
        if urls.is_empty() {
            return;
        }
        match mode {
            0 => self.navigate(&urls[0].clone()),
            2 | 3 => {
                if let Ok(exe) = std::env::current_exe() {
                    let mut cmd = std::process::Command::new(exe);
                    cmd.arg(if mode == 3 { "--private" } else { "--window" });
                    cmd.arg(format!("--profile={}", self.current_profile()));
                    for u in &urls {
                        cmd.arg(u);
                    }
                    let _ = cmd.spawn();
                }
            }
            4 => {
                let color = (self.groups.len() % 6) as u8 + 1;
                let name = if group_name.is_empty() { format!("Nhóm {}", self.groups.len() + 1) } else { group_name.to_string() };
                self.groups.push(store::Group { color, name, collapsed: false });
                let gid = self.groups.len() as u8;
                for u in &urls {
                    let i = self.add_tab(u, "");
                    self.tabs[i].group = gid;
                }
                self.active = self.tabs.len() - 1;
                self.reorder();
                self.activate(self.active);
                self.save_all();
            }
            _ => {
                for u in &urls {
                    self.open_new(u);
                }
            }
        }
    }

    fn folder_urls(&self, f: &str) -> Vec<String> {
        self.marks.iter().filter(|m| m.folder == f && !store::is_placeholder(m)).map(|m| m.url.clone()).collect()
    }

    /// Thêm dấu trang nếu chưa có; trả về true nếu đã thêm.
    fn add_bookmark(&mut self, url: &str, title: &str, folder: &str) -> bool {
        if url.is_empty() || self.private || self.marks.iter().any(|m| m.url == url && !store::is_placeholder(m)) {
            return false;
        }
        if let Some(bytes) = self.fav_bytes.get(host_of(url)) {
            let _ = std::fs::write(store::icon_file(&self.dir, host_of(url)), bytes);
        }
        let title = if title.trim().is_empty() { host_of(url).to_string() } else { title.trim().to_string() };
        self.marks.push(Bookmark { url: url.into(), title, folder: folder.into() });
        self.save_marks();
        self.load_icons();
        true
    }

    /// Cài trang hiện tại thành ứng dụng desktop (PWA nếu có manifest,
    /// không thì lối tắt ứng dụng cho trang bất kỳ như Brave "Tạo lối tắt").
    fn install_app(&mut self) {
        let t = &self.tabs[self.active];
        if t.page != Page::Web || !t.url.starts_with("http") {
            self.modals.push(Modal::Msg(tr("Open a website first, then install it as an app.").into()));
            return;
        }
        if self.private {
            self.modals.push(Modal::Msg(tr("Private windows cannot install apps.").into()));
            return;
        }
        let info = self.pwa.get(&t.id).cloned().unwrap_or_default();
        let name = if !info.name.is_empty() {
            info.name.clone()
        } else if !t.title.is_empty() {
            t.title.clone()
        } else {
            host_of(&t.url).to_string()
        };
        let url = if info.start_url.is_empty() { t.url.clone() } else { info.start_url.clone() };
        if self.apps.iter().any(|a| a.url == url) {
            self.modals.push(Modal::Msg(trf("The {} app is already installed. Open it from the Apps page.", &[&name])));
            return;
        }
        let fav = self.fav_bytes.get(host_of(&t.url)).cloned().unwrap_or_default();
        let (dir, icon_url) = (self.dir.clone(), info.icon_url.clone());
        std::thread::spawn(move || {
            let mut icon = fav;
            if !icon_url.is_empty() {
                if let Ok(raw) = crate::google::http_max("GET", &icon_url, "Accept: image/png", &[], 2_000_000) {
                    if raw.starts_with(b"\x89PNG") {
                        icon = raw;
                    }
                }
            }
            let r = pwa::install(&dir, &name, &url, &icon).map(|a| a.name);
            post(Ev::InstallAppDone(r));
        });
        self.toast(tr("Installing app…").into());
    }

    /// Nút cài ứng dụng trong thanh địa chỉ hiện khi trang web thật, không
    /// riêng tư, không phải cửa sổ ứng dụng và chưa cài với URL này.
    pub(super) fn install_shown(&self) -> bool {
        if self.private || self.app_mode.is_some() {
            return false;
        }
        let t = &self.tabs[self.active];
        if t.page != Page::Web || !t.url.starts_with("http") {
            return false;
        }
        let start = self.pwa.get(&t.id).map(|i| i.start_url.as_str()).unwrap_or(&t.url);
        !self.apps.iter().any(|a| a.url == start || a.url == t.url)
    }

    /// Hộp chọn màu của Windows với 16 màu mẫu Aura Pearl sẵn trong palette.
    fn choose_color(&self, cur: u32) -> Option<u32> {
        use windows::Win32::UI::Controls::Dialogs::{ChooseColorW, CHOOSECOLORW, CC_FULLOPEN, CC_RGBINIT};
        let to_ref = |c: u32| COLORREF((c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff));
        let presets = [
            0xf3efe6, 0xe9e4d8, 0xdfe8dd, 0xdbe7ee, 0xf0dfd3, 0xe8dff0, 0xf7f3ea, 0xffffff,
            0x171512, 0x1d2420, 0x1a2230, 0x2a2114, 0x241c2e, 0x10201c, 0x2e2a24, 0x000000,
        ];
        let mut custom: [COLORREF; 16] = presets.map(to_ref);
        let mut cc = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.hwnd,
            rgbResult: to_ref(cur & 0xffffff),
            lpCustColors: custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        if unsafe { ChooseColorW(&mut cc) }.as_bool() {
            let v = cc.rgbResult.0;
            Some((v & 0xff) << 16 | (v & 0xff00) | (v >> 16 & 0xff))
        } else {
            None
        }
    }

    /// Chọn màu chủ đạo tùy chỉnh bằng hộp màu của Windows.
    fn pick_custom_color(&mut self) {
        let cur = if self.set.custom_accent != 0 { self.set.custom_accent } else { self.ac() };
        if let Some(c) = self.choose_color(cur) {
            self.set.custom_accent = c;
            self.set.accent = ui::THEMES.len();
            self.apply_mode();
            self.save_settings();
        }
    }

    /// Áp màu nền tùy chỉnh cho chế độ sáng (dark=false) hoặc tối.
    pub(super) fn set_custom_bg(&mut self, dark: bool, color: Option<u32>) {
        let v = color.map_or(0, |c| 0x0100_0000 | (c & 0xffffff));
        if dark { self.set.custom_bg_dark = v; } else { self.set.custom_bg_light = v; }
        self.wall = None;
        self.apply_mode();
        self.save_settings();
    }

    /// Mở hộp nhập mã hex + chọn màu cho màu nền một chế độ.
    pub(super) fn open_bg_form(&mut self, dark: bool) {
        let cur = self.custom_bg(dark).unwrap_or(if dark { 0x171512 } else { 0xe9e4d8 });
        self.open_form(
            if dark { pw::FORM_BG_DARK } else { pw::FORM_BG_LIGHT },
            if dark { "Màu nền tối".into() } else { "Màu nền sáng".into() },
            "Nhập mã hex (ví dụ #E9E4D8) rồi bấm Áp dụng, hoặc bấm Chọn màu để mở bảng màu có sẵn màu mẫu Aura Pearl. Chữ tự đổi sáng/tối cho dễ đọc.".into(),
            vec![("Mã màu hex".into(), format!("#{:06X}", cur), false)],
            vec!["Hủy", "Chọn màu", "Áp dụng"],
        );
    }

    /// Xóa dữ liệu duyệt web theo hộp thoại: khoảng thời gian + từng mục.
    fn clear_do(&mut self) {
        let now = store::now();
        let span: u64 = match self.clear_range {
            0 => 3600,
            1 => 24 * 3600,
            2 => 7 * 24 * 3600,
            3 => 30 * 24 * 3600,
            _ => 0,
        };
        let cats = self.clear_cats;
        if cats[0] {
            if span == 0 {
                self.history.clear();
                self.closed.clear();
            } else {
                self.history.retain(|v| v.time + span < now);
            }
            self.history_dirty = true;
            self.save_all();
        }
        if cats[3] {
            self.clear_downloads(span, now);
        }
        if cats[4] && span == 0 {
            self.vault.clear();
            self.pw_revealed = None;
            self.pw_pending.clear();
            self.pw_showing = None;
        }
        // Cookie/cache/tự điền nằm trong máy web: xóa theo khoảng thời gian thật.
        let mut kinds = 0i32;
        if cats[1] {
            kinds |= engine::DATA_COOKIES | engine::DATA_SITE;
        }
        if cats[2] {
            kinds |= engine::DATA_CACHE;
        }
        if cats[5] {
            kinds |= engine::DATA_AUTOFILL;
        }
        if kinds != 0 {
            match self.tabs.iter().filter(|t| t.burn.is_none()).find_map(|t| t.view.as_ref()) {
                Some(v) => v.clear_kinds(kinds, span),
                None => {
                    self.modals.push(Modal::Msg(tr("Open any website first, then try again. The web engine is not running.").into()));
                    return;
                }
            }
        }
        self.toast(tr("Selected data cleared.").into());
    }

    /// Xuất giao diện hiện tại thành file JSON trong thư mục Downloads.
    fn theme_export(&mut self) {
        let theme = serde_json::json!({
            "aura_theme": 1,
            "accent": self.set.accent,
            "custom_accent": self.set.custom_accent,
            "custom_bg_light": self.set.custom_bg_light,
            "custom_bg_dark": self.set.custom_bg_dark,
            "mode": self.set.mode,
            "wallpaper": self.set.wallpaper,
            "density": self.set.density,
            "corner": self.set.corner,
            "font_scale": self.set.font_scale,
            "wall_dim": self.set.wall_dim,
            "wall_blur": self.set.wall_blur,
            "home_layout": self.set.home_layout,
            "auto_time_mode": self.set.auto_time_mode,
            "auto_start_hour": self.set.auto_start_hour,
            "auto_end_hour": self.set.auto_end_hour,
            "widgets": [self.set.widget_clock, self.set.widget_greeting, self.set.widget_search,
                        self.set.widget_shortcuts, self.set.widget_tasks, self.set.widget_notes, self.set.widget_news],
        });
        let dir = if self.set.download_dir.is_empty() {
            std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Downloads")
        } else {
            PathBuf::from(&self.set.download_dir)
        };
        let file = dir.join("aura-theme.json");
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, theme.to_string())) {
            Ok(_) => self.modals.push(Modal::Msg(trf("Theme exported to {}", &[&file.display()]))),
            Err(e) => self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Could not export the theme.")))),
        }
    }

    fn theme_import(&mut self, file: &std::path::Path) {
        let Ok(raw) = std::fs::read_to_string(file) else {
            self.modals.push(Modal::Msg(tr("Could not read the theme file.").into()));
            return;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            self.modals.push(Modal::Msg(tr("That file is not an Aura theme.").into()));
            return;
        };
        let num = |k: &str| v.get(k).and_then(|x| x.as_u64());
        if let Some(n) = num("accent") { self.set.accent = (n as usize).min(ui::THEMES.len()); }
        if let Some(n) = num("custom_accent") { self.set.custom_accent = n as u32; }
        if let Some(n) = num("custom_bg_light") { self.set.custom_bg_light = n as u32 & 0x01ff_ffff; }
        if let Some(n) = num("custom_bg_dark") { self.set.custom_bg_dark = n as u32 & 0x01ff_ffff; }
        if let Some(n) = num("mode") { self.set.mode = (n as u8).min(2); }
        if let Some(w) = v.get("wallpaper").and_then(|x| x.as_str()) {
            if w.starts_with("theme:") || w == "grad" {
                self.set.wallpaper = w.into();
                self.wall = None;
            }
        }
        if let Some(n) = num("density") { self.set.density = (n as u8).min(2); }
        if let Some(n) = num("corner") { self.set.corner = (n as u8).min(2); }
        if let Some(n) = num("font_scale") { self.set.font_scale = (n as u8).min(2); }
        if let Some(n) = num("wall_dim") { self.set.wall_dim = (n as u8).min(3); }
        if let Some(n) = num("wall_blur") { self.set.wall_blur = (n as u8).min(3); }
        if let Some(n) = num("home_layout") { self.set.home_layout = (n as u8).min(2); }
        if let Some(b) = v.get("auto_time_mode").and_then(|x| x.as_bool()) { self.set.auto_time_mode = b; }
        if let Some(n) = num("auto_start_hour") { self.set.auto_start_hour = (n as u8).min(23); }
        if let Some(n) = num("auto_end_hour") { self.set.auto_end_hour = (n as u8).min(23); }
        if let Some(w) = v.get("widgets").and_then(|x| x.as_array()) {
            let get = |i: usize, cur: bool| w.get(i).and_then(|x| x.as_bool()).unwrap_or(cur);
            self.set.widget_clock = get(0, self.set.widget_clock);
            self.set.widget_greeting = get(1, self.set.widget_greeting);
            self.set.widget_search = get(2, self.set.widget_search);
            self.set.widget_shortcuts = get(3, self.set.widget_shortcuts);
            self.set.widget_tasks = get(4, self.set.widget_tasks);
            self.set.widget_notes = get(5, self.set.widget_notes);
            self.set.widget_news = get(6, self.set.widget_news);
        }
        self.fonts = Fonts::scaled(self.dpi, self.set.font_scale);
        self.set_edit_font();
        self.apply_mode();
        self.save_settings();
        self.toast(tr("Theme imported.").into());
    }

    /// Đặt lại cài đặt về mặc định, giữ dấu trang/lịch sử/mật khẩu/hồ sơ.
    fn reset_settings(&mut self) {
        let lang = self.set.lang;
        let proxy = (self.set.proxy_mode, self.set.proxy_host.clone(), self.set.proxy_port, self.set.proxy_user.clone(), self.set.proxy_pass.clone());
        self.set = Settings::default();
        self.set.lang = lang;
        (self.set.proxy_mode, self.set.proxy_host, self.set.proxy_port, self.set.proxy_user, self.set.proxy_pass) = proxy;
        self.set.welcomed = true;
        self.wall = None;
        self.fonts = Fonts::scaled(self.dpi, self.set.font_scale);
        self.set_edit_font();
        engine::ADBLOCK.set(self.set.adblock);
        self.apply_mode();
        self.save_settings();
        self.toast(tr("Settings reset to defaults.").into());
    }

    // ---- sự kiện ----

    fn handle(&mut self, ev: Ev) {
        let mut paint = true;
        match ev {
            Ev::EnvReady(Ok(env)) => {
                self.env_creating = false;
                self.env = Some(env);
                for i in 0..self.tabs.len() {
                    if std::mem::take(&mut self.tabs[i].creating) {
                        self.ensure_view(i);
                    }
                }
            }
            Ev::EnvReady(Err(e)) => self.env_failed(&e),
            Ev::ViewReady(id, r) => self.view_ready(id, r),
            Ev::EngineDied => {
                if self.env.take().is_some() {
                    self.ext_pop = None;
                    self.ext_panel = None;
                    self.ext_synced = false;
                    for t in &mut self.tabs {
                        t.view = None;
                        t.creating = false;
                        t.shown = false;
                        t.loading = false;
                        t.downloads = 0;
                        t.audio = false;
                        t.translated = false;
                        t.translating = false;
                    }
                    self.page_full = false;
                    let again = self.last_death.is_some_and(|d| d.elapsed() < Duration::from_secs(20));
                    self.last_death = Some(Instant::now());
                    if again {
                        self.cur().page = Page::Home;
                        self.modals.push(Modal::Msg(tr("The web engine keeps stopping. The tab went back to the home page.").into()));
                    } else {
                        self.entered_page();
                    }
                }
            }
            Ev::Title(id, t) => {
                if let Some(i) = self.index(id) {
                    let url = self.tabs[i].url.clone();
                    let burn = self.tabs[i].burn.is_some();
                    if let Some(v) = self.history.iter_mut().rev().take(20).find(|v| !burn && v.url == url) {
                        v.title = t.clone();
                        self.history_dirty = true;
                    }
                    self.tabs[i].title = t;
                }
            }
            Ev::Source(id, url, new_doc) => {
                if new_doc {
                    engine::reset_blocked(id);
                }
                if let Some(i) = self.index(id) {
                    if host_of(&url) != host_of(&self.tabs[i].url) {
                        self.tabs[i].icon = self.icons.get(host_of(&url)).cloned();
                    }
                    // Trang web như YouTube chuyển trang mà không nạp lại.
                    let t = &mut self.tabs[i];
                    if !new_doc && t.tidy == 0 && url != t.url && t.tidied.is_none_or(|a| a.elapsed() > Duration::from_secs(60)) {
                        t.tidy = 3;
                    }
                    self.tabs[i].url = url;
                    if !new_doc {
                        self.visit(i);
                    } else {
                        self.apply_zoom(i);
                    }
                }
            }
            Ev::Loading(id) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].loading = true;
                    self.tabs[i].err = None;
                    self.tabs[i].pip = false;
                }
            }
            Ev::Loaded(engine::POP_ID, ..) => self.ext_loaded(),
            Ev::Loaded(engine::PANEL_ID, ..) => {}
            Ev::Loaded(id, ok, code) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].loading = false;
                    self.tabs[i].err = if ok { None } else { engine::why_failed(code) };
                    if ok {
                        self.tabs[i].tidy = 2;
                        self.visit(i);
                        self.apply_zoom(i);
                        if let Some(v) = &self.tabs[i].view {
                            v.pwa_probe();
                        }
                    }
                    self.pw_tab_navigated(id);
                }
            }
            Ev::Nav(id, b, f) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].back = b;
                    self.tabs[i].fwd = f;
                }
            }
            Ev::Favicon(id, img, bytes) => {
                if let Some(i) = self.index(id) {
                    let host = host_of(&self.tabs[i].url).to_string();
                    let img = img.map(Rc::new);
                    let marked = self.marks.iter().any(|b| host_of(&b.url) == host);
                    // Logo dấu trang sắc nét hơn không bị ghi đè bởi bản nhỏ từ trang.
                    let sharper = marked && matches!((self.icons.get(&host), &img), (Some(a), Some(b)) if a.size().0 > b.size().0);
                    if let Some(m) = &img {
                        if self.icons.len() > 200 {
                            let marks = &self.marks;
                            self.icons.retain(|h, _| marks.iter().any(|b| host_of(&b.url) == h));
                        }
                        if !sharper {
                            self.icons.insert(host.clone(), m.clone());
                        }
                    }
                    // Lưu logo trang web để dấu trang vẫn có logo sau khi Aura mở lại.
                    if !self.private && !bytes.is_empty() {
                        if marked && !sharper {
                            let _ = std::fs::write(store::icon_file(&self.dir, &host), &bytes);
                        }
                        if self.fav_bytes.len() > 60 {
                            self.fav_bytes.clear();
                        }
                        self.fav_bytes.insert(host, bytes);
                    }
                    self.tabs[i].icon = img;
                }
            }
            Ev::Audio(id, on) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].audio = on;
                    self.tabs[i].seen = Instant::now();
                }
            }
            Ev::Download(id, d) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].downloads = (self.tabs[i].downloads + d).max(0);
                }
                self.dl_poll();
            }
            Ev::PageFullscreen(id, on) => {
                if self.tabs[self.active].id == id {
                    self.page_full = on;
                }
            }
            Ev::OpenTab(id, u) => {
                // Tín hiệu shim tiện ích qua cửa sổ mới: không phải tab thật.
                if let Some((ext, kind, path)) = crate::crx::signal(&u) {
                    self.ext_event(ExtEv::Signal(ext, kind, path));
                } else if self.app_mode.is_some() {
                    // Chế độ ứng dụng: cùng host thì mở trong cửa sổ ứng dụng,
                    // khác host thì mở cửa sổ Aura đầy đủ như Brave PWA.
                    let same = self.index(id).is_some_and(|i| host_of(&self.tabs[i].url) == host_of(&u));
                    if same {
                        self.open_new(&u);
                    } else if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe)
                            .arg("--window")
                            .arg(format!("--profile={}", self.current_profile()))
                            .arg(&u)
                            .spawn();
                    }
                } else {
                    // Liên kết từ tab Than hồng vẫn ở trong tab Than hồng, với thời gian còn lại như cũ.
                    let burn = self.index(id).and_then(|i| self.tabs[i].burn);
                    self.open_with(&u, burn);
                }
            }
            Ev::CloseTab(engine::POP_ID) => self.ext_pop = None,
            Ev::CloseTab(engine::PANEL_ID) => self.close_panel(),
            Ev::CloseTab(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            Ev::ForceClose(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, true);
                }
            }
            Ev::CloseOthers(id) => {
                if let Some(i) = self.index(id) {
                    self.activate(i);
                    // Tab đang tải xuống không bị đóng theo.
                    self.tabs.retain(|t| t.id == id || t.downloads > 0);
                    self.active = self.index(id).unwrap_or(0);
                }
            }
            Ev::Duplicate(id) => {
                if let Some(i) = self.index(id) {
                    let t = &self.tabs[i];
                    let u = t.page.info().map_or(t.url.clone(), |p| p.1.into());
                    let burn = t.burn;
                    self.open_with(&u, burn);
                }
            }
            Ev::Mute(id) => {
                if let Some(i) = self.index(id) {
                    let t = &mut self.tabs[i];
                    t.muted = !t.muted;
                    if let Some(v) = &t.view {
                        v.mute(t.muted);
                    }
                }
            }
            Ev::GroupMenu(id) => {
                if self.index(id).is_some() {
                    self.modals.push(Modal::GroupMenu(id));
                }
            }
            Ev::Pin(id) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].pinned = !self.tabs[i].pinned;
                    if self.tabs[i].pinned {
                        self.tabs[i].group = 0;
                    }
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::Group(id, g) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].group = if self.tabs[i].group == g { 0 } else { g };
                    if self.tabs[i].group != 0 {
                        self.tabs[i].pinned = false;
                    }
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::NewGroup(id) => {
                if let Some(i) = self.index(id) {
                    let color = (self.groups.len() % 6) as u8 + 1;
                    let name = format!("Nhóm {}", self.groups.len() + 1);
                    self.groups.push(store::Group { color, name, collapsed: false });
                    self.tabs[i].group = self.groups.len() as u8;
                    self.tabs[i].pinned = false;
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::Recolor(g, c) => {
                if let Some(info) = self.groups.get_mut(g as usize - 1) {
                    info.color = c;
                    self.save_all();
                }
            }
            Ev::Collapse(g) => {
                let collapsing = self.groups.get(g as usize - 1).is_some_and(|i| !i.collapsed);
                if collapsing && self.tabs[self.active].group == g {
                    match (0..self.tabs.len()).find(|&j| self.tabs[j].group != g) {
                        Some(j) => self.activate(j),
                        None => return,
                    }
                }
                if let Some(info) = self.groups.get_mut(g as usize - 1) {
                    info.collapsed = collapsing;
                    self.save_all();
                }
            }
            Ev::RenameGroup(g) => self.open_rename(g),
            Ev::ProfileMenu => self.modals.push(Modal::ProfileMenu),
            Ev::SwitchProfile(name) => self.switch_profile(&name),
            Ev::NewProfile => self.open_new_profile(),
            Ev::OpenMark(u) => self.navigate(&u),
            Ev::MarkDir(f) => {
                self.mark_dir = f;
                self.scroll = 0;
                self.open_page(Page::Bookmarks);
            }
            Ev::MoveMenu(i) => self.modals.push(Modal::MoveMenu(i)),
            Ev::MoveMark(i, f) => {
                if self.marks.get(i).is_some_and(|m| m.folder != f) {
                    store::move_mark(&mut self.marks, i, f);
                    self.save_marks();
                }
            }
            Ev::FolderNew(i) => {
                self.mark_for = i;
                self.open_name(ui::FOLDER_NEW, "");
            }
            Ev::FolderRename(i) => {
                if let Some(f) = self.marks.get(i).map(|m| m.folder.clone()) {
                    self.mark_for = i;
                    self.open_name(ui::FOLDER_NAME, &f);
                }
            }
            Ev::FolderOpen(f) => {
                // Giới hạn để thư mục lớn không mở hàng trăm tab cùng lúc.
                let l: Vec<String> = self.marks.iter().filter(|m| m.folder == f && !store::is_placeholder(m)).take(20).map(|m| m.url.clone()).collect();
                l.iter().for_each(|u| self.open_new(u));
            }
            Ev::FolderFree(f) => {
                self.marks.retain(|m| !(m.folder == f && store::is_placeholder(m)));
                self.marks.iter_mut().filter(|m| m.folder == f).for_each(|m| m.folder.clear());
                self.save_marks();
            }
            Ev::FolderAsk(f) => self.modals.push(Modal::AskFolder(f)),
            Ev::FolderDel(f) => {
                self.marks.retain(|m| m.folder != f);
                self.save_marks();
            }
            Ev::DelBookmark(i) => {
                if i < self.marks.len() {
                    self.marks.remove(i);
                    self.save_marks();
                }
            }
            Ev::DelHistory(i) => {
                let n = self.history.len();
                if i < n {
                    self.history.remove(n - 1 - i);
                    self.history_dirty = true;
                    self.save_all();
                }
            }
            Ev::Wallpaper(w) => {
                self.set.wallpaper = w;
                self.wall = None;
                self.save_settings();
            }
            Ev::PickedImage(p) => self.use_image(p),
            Ev::ClearHistory => {
                self.history.clear();
                self.history_dirty = true;
                self.closed.clear();
                self.scroll = 0;
                self.save_all();
            }
            Ev::ClearData => {
                // Hộp xác nhận hứa xóa cả mật khẩu đã lưu: xóa kho thật.
                self.vault.clear();
                self.pw_revealed = None;
                self.pw_pending.clear();
                self.pw_showing = None;
                self.pw_deadline = None;
                if self.pop_is_bubble() {
                    self.close_pop();
                }
                match self.tabs.iter().filter(|t| t.burn.is_none()).find_map(|t| t.view.as_ref()) {
                Some(v) => {
                    v.clear_data();
                    self.modals.push(Modal::Msg(tr("Cookies, cache, and site data were cleared.").into()));
                }
                None => self.modals.push(Modal::Msg(tr("Open any website first, then try again. The web engine is not running.").into())),
                }
            }
            Ev::MarkOpen(i, mode) => {
                if let Some(u) = self.marks.get(i).map(|m| m.url.clone()) {
                    self.open_urls(vec![u], mode, "");
                }
            }
            Ev::FolderOpenMode(f, mode) => {
                let urls = self.folder_urls(&f);
                self.open_urls(urls, mode, &f.clone());
            }
            Ev::MarkEdit(i) => self.open_edit_mark(i),
            Ev::MarkClip(i, cut) => {
                if let Some(m) = self.marks.get(i).cloned() {
                    let _ = crate::shell::copy_text(&m.url);
                    self.mark_clip = Some((vec![m], cut));
                    if cut {
                        self.marks.remove(i);
                        self.save_marks();
                    }
                }
            }
            Ev::FolderClip(f, cut) => {
                let items: Vec<Bookmark> = self.marks.iter().filter(|m| m.folder == f).cloned().collect();
                if !items.is_empty() {
                    self.mark_clip = Some((items, cut));
                    if cut {
                        self.marks.retain(|m| m.folder != f);
                        if self.mark_dir == f {
                            self.mark_dir.clear();
                        }
                        self.save_marks();
                    }
                }
            }
            Ev::MarkPaste(folder) => {
                let mut added = 0;
                if let Some((items, cut)) = self.mark_clip.clone() {
                    // Dán cả thư mục: thư mục gốc thành thư mục con của đích.
                    let folder_clip = items.iter().find(|m| store::is_placeholder(m)).map(|m| m.folder.clone());
                    for mut m in items {
                        let dest = match &folder_clip {
                            Some(orig) if folder.is_empty() => orig.clone(),
                            Some(orig) => format!("{folder}/{orig}"),
                            None => folder.clone(),
                        };
                        if store::is_placeholder(&m) {
                            m.folder = dest.clone();
                            m.url = format!("aura://folder/{dest}");
                            if !self.marks.iter().any(|x| x.folder == m.folder) {
                                self.marks.push(m);
                            }
                            continue;
                        }
                        m.folder = dest;
                        if !self.marks.iter().any(|x| x.url == m.url && x.folder == m.folder) {
                            self.marks.push(m);
                            added += 1;
                        }
                    }
                    if cut {
                        self.mark_clip = None;
                    }
                } else if let Some(text) = crate::shell::clipboard_text() {
                    let text = text.trim().to_string();
                    if text.starts_with("http://") || text.starts_with("https://") {
                        if self.add_bookmark(&text, "", &folder) {
                            added = 1;
                        }
                    }
                }
                if added > 0 {
                    self.save_marks();
                    self.load_icons();
                    self.toast(trf("Pasted {} bookmarks.", &[&added]));
                }
            }
            Ev::AddPageHere(folder) => self.open_add_mark_in(&folder, true),
            Ev::AddFolderHere(parent) => {
                // Thư mục con trong mô hình phẳng thành "Cha/Con" để giữ cấp bậc hiển thị.
                self.mark_for = usize::MAX;
                self.pending_folder_parent = parent;
                self.open_name(ui::FOLDER_CREATE, "");
            }
            Ev::MarkSort(dir) => {
                store::sort_marks(&mut self.marks, &dir);
                self.save_marks();
                self.toast(tr("Sorted by name.").into());
            }
            Ev::BookmarkTab(id) => {
                if let Some(i) = self.index(id) {
                    let (u, t) = (self.tabs[i].url.clone(), self.tabs[i].label().to_string());
                    if self.tabs[i].page == Page::Web && self.add_bookmark(&u, &t, "") {
                        self.toast(tr("Bookmark added.").into());
                    }
                }
            }
            Ev::BookmarkUrl(u, t) => {
                if self.add_bookmark(&u, &t, "") {
                    self.toast(tr("Bookmark added.").into());
                } else {
                    self.toast(tr("This page is already bookmarked.").into());
                }
            }
            Ev::PwaFound(id, json) => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
                    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
                    let info = pwa::PwaInfo { name: get("name"), start_url: get("start_url"), icon_url: get("icon") };
                    if !info.start_url.is_empty() {
                        self.pwa.insert(id, info);
                    }
                }
            }
            Ev::InstallAppDone(r) => match r {
                Ok(name) => {
                    self.apps = pwa::load(&self.dir);
                    self.modals.push(Modal::Msg(trf("Installed {}. Shortcuts are on the Desktop and Start menu.", &[&name])));
                }
                Err(e) => self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Could not install the app.")))),
            },
            Ev::AppOpen(i) => {
                if let Some(app) = self.apps.get(i).cloned() {
                    if let Err(e) = pwa::open(&app) {
                        self.modals.push(Modal::Msg(e));
                    }
                }
            }
            Ev::AppRemove(i) => {
                if let Some(app) = self.apps.get(i).cloned() {
                    pwa::uninstall(&self.dir, &app.url);
                    self.apps = pwa::load(&self.dir);
                    self.toast(trf("Removed {}.", &[&app.name]));
                }
            }
            Ev::ClearDo => self.clear_do(),
            Ev::ThemeExport => self.theme_export(),
            Ev::ThemeImport(f) => self.theme_import(&f),
            Ev::CustomColor => self.pick_custom_color(),
            Ev::CheckUpdate => self.check_update_manual(),
            Ev::Tray(m) => {
                if m == WM_RBUTTONUP {
                    self.force_quit = true;
                    self.quit();
                } else if m == WM_LBUTTONUP || m == WM_LBUTTONDBLCLK {
                    self.tray_show();
                }
            }
            Ev::ResetSettings => self.reset_settings(),
            Ev::DownloadDirPicked(d) => {
                self.set.download_dir = d.display().to_string();
                self.save_settings();
            }
            Ev::Cmd(c) => self.command(c),
            Ev::Gesture(id, seq) => self.gesture(id, &seq),
            Ev::SuperDrag(id, msg) => self.super_drag(id, &msg),
            Ev::MediaList(id, msg) => self.media_list(id, &msg),
            Ev::Go(t) => {
                let u = internal_url(&t).unwrap_or_else(|| store::resolve_in(&t, self.set.engine, &self.set.custom_engines));
                self.open_new(&u);
            }
            Ev::Size(min) => {
                self.minimized = min;
                self.reanchor_pw_bubble();
                self.cur().seen = Instant::now();
                self.hide_suggest();
                // Cửa sổ bị thu nhỏ: không còn gì nhìn thấy, nên cho tab ngủ ngay
                // và giải phóng bộ nhớ của chúng để Aura nhẹ khi làm việc trong ứng dụng khác.
                // sync() trước để view không còn nhìn thấy (điều kiện của TrySuspend), rồi mới suspend.
                if min {
                    self.sync();
                    self.sleep_all_now();
                } else {
                    self.ext_msg(); // việc cài đặt hoàn tất trong khi cửa sổ bị thu nhỏ
                }
            }
            Ev::Moved => {
                self.hide_suggest();
                self.reanchor_pw_bubble();
                if let Some(v) = &self.cur().view {
                    v.moved();
                }
                paint = false;
            }
            Ev::Dpi(d) => {
                self.dpi = d as i32;
                self.fonts = Fonts::scaled(self.dpi, self.set.font_scale);
                self.set_edit_font();
                if !self.search_edit.is_invalid() {
                    unsafe { SendMessageW(self.search_edit, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1))) };
                }
            }
            Ev::Focus => {
                // Người dùng có thể vừa trở về từ Cài đặt Windows.
                self.is_default = crate::shell::is_default();
                if self.cur().page == Page::Web && !self.minimized {
                    if let Some(v) = &self.cur().view {
                        v.focus();
                    }
                }
                paint = false;
            }
            Ev::Save => self.save_all(),
            Ev::Tick => {
                self.ask_update();
                self.refresh_exts();
                paint = self.tick();
            }
            Ev::Update => self.update_msg(),
            Ev::SceneReady => {
                if let Some((key, w, h, px)) = self.painting.take().and_then(|r| r.try_recv().ok()) {
                    let dc = unsafe { GetDC(Some(self.hwnd)) };
                    self.wall = Some((key, Surface::from_pixels(dc, &px, w, h)));
                    unsafe { ReleaseDC(Some(self.hwnd), dc) };
                }
            }
            Ev::MouseDown(x, y, b) => self.mouse_down(x, y, b),
            Ev::MouseUp(x, y) => self.mouse_up(x, y),
            Ev::MouseMove(x, y, left) => paint = self.mouse_move(x, y, left),
            Ev::MouseLeave => {
                self.side_hover(false);
                paint = self.hover.take().is_some();
            }
            Ev::Pip(id, on, off) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].pip = on;
                }
                if !on && !off {
                    self.modals.push(Modal::Msg(tr("No video on this page can be moved. Play the video first, then try again.").into()));
                }
            }
            Ev::Import(f) => self.import(&f),
            Ev::ImportFile => self.modals.push(Modal::ImportFile),
            Ev::ExportMarks(f) => {
                let m = match std::fs::write(&f, crate::shell::to_html(&self.marks)) {
                    Ok(_) => trf("{} bookmarks saved to the file.", &[&self.marks.len()]),
                    Err(e) => format!("{}\n\n{e}", tr("The bookmarks could not be saved to the file.")),
                };
                self.modals.push(Modal::Msg(m));
            }
            Ev::Ext(e) => self.ext_event(e),
            Ev::ExtMsg => self.ext_msg(),
            Ev::InstallCrx(id) => self.fetch_ext(id),
            Ev::TrReq(id, raw) => {
                let v = serde_json::from_str::<serde_json::Value>(&raw).unwrap_or_default();
                if v["kind"] == "state" {
                    if let Some(i) = self.index(id) {
                        self.tabs[i].translated = v["on"] == true;
                        self.tabs[i].translating = v["busy"] == true;
                    }
                } else {
                    let (tx, hwnd) = (self.tr_tx.clone(), self.hwnd.0 as isize);
                    std::thread::spawn(move || {
                        if let Some(reply) = crate::translate::handle_req(&raw) {
                            let _ = tx.send((id, reply));
                            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_TRANSLATE, WPARAM(0), LPARAM(0)) };
                        }
                    });
                    paint = false;
                }
            }
            Ev::TrMsg => {
                while let Ok((id, reply)) = self.tr_rx.try_recv() {
                    if let Some(v) = self.index(id).and_then(|i| self.tabs[i].view.as_ref()) {
                        v.post_msg(&reply);
                    }
                }
                paint = false;
            }
            Ev::TrPage => {
                let t = &self.tabs[self.active];
                match &t.view {
                    Some(v) if t.page == Page::Web && t.url.starts_with("http") => v.translate_page(&self.set.tr_lang),
                    _ => self.modals.push(Modal::Msg(tr("Open a web page first to use this.").into())),
                }
            }
            Ev::TrRestore => {
                if let Some(v) = self.cur().view.as_ref() {
                    v.translate_restore();
                }
            }
            Ev::TrQuick => {
                self.set.tr_quick = !self.set.tr_quick;
                self.save_settings();
                self.sync_translate_cfg();
            }
            Ev::TrLang(code) => {
                self.set.tr_lang = code;
                self.save_settings();
                self.sync_translate_cfg();
                self.handle(Ev::TrPage);
            }
            Ev::LoadCrx if !self.private => self.modals.push(Modal::LoadCrx),
            Ev::LoadCrx => {}
            Ev::CrxPicked(path) => self.open_crx(path),
            Ev::UnpackedPicked(path) => self.load_unpacked(path),
            Ev::PackPicked(path) => self.pack_folder(path),
            Ev::Wheel(d) if self.over_side() => self.side_scroll -= d * self.s(74) / 120,
            Ev::Wheel(d) => self.scroll = (self.scroll - d * self.s(90) / 120).clamp(0, self.scroll_max),
            Ev::UrlTyped => {
                self.typed = true;
                let text = self.edit_text();
                // Gõ "ext: tên" ngay trên trang tiện ích: lọc thẻ trực tiếp.
                let ext_q = (self.cur().page == Page::Extensions)
                    .then(|| text.trim().strip_prefix("ext:").or_else(|| text.trim().strip_prefix("Ext:")))
                    .flatten()
                    .map(|q| q.trim().to_string());
                if let Some(q) = ext_q {
                    self.ext_query = q;
                    self.ext_detail = None;
                    self.ext_shortcuts = false;
                    self.scroll = 0;
                    self.prev_typed = text;
                    self.hide_suggest();
                    self.typed = true;
                } else {
                    // Chỉ tự hoàn thành khi đang gõ thêm ở cuối, không khi xóa lùi.
                    let appended = text.len() > self.prev_typed.len() && text.starts_with(&self.prev_typed);
                    self.prev_typed = text.clone();
                    self.build_suggest(&text);
                    if appended && !self.tab_search {
                        if let Some(host) = complete_host(&text, &self.marks, &self.history) {
                            // Đặt domain đầy đủ vào ô, bôi chọn phần đuôi: gõ tiếp là ghi đè, Enter là mở.
                            self.set_edit(&host);
                            self.prev_typed = host.clone();
                            unsafe {
                                SendMessageW(self.edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(text.len())), Some(LPARAM(host.len() as isize)));
                            }
                        }
                    }
                    self.show_suggest();
                    paint = false;
                }
            }
            Ev::UrlEnter => {
                let t = self.edit_text();
                // "ext: tên" mở trang tiện ích và lọc theo tên đó.
                if let Some(q) = t.trim().strip_prefix("ext:").or_else(|| t.trim().strip_prefix("Ext:")) {
                    self.ext_query = q.trim().to_string();
                    self.ext_detail = None;
                    self.ext_shortcuts = false;
                    self.typed = false;
                    self.hide_suggest();
                    self.open_page(Page::Extensions);
                } else if !t.trim().is_empty() && !self.typed_widget(&t) && !self.typed_dns(&t) && !self.typed_proxy(&t) && !self.typed_sync(&t) {
                    if let Some(internal) = internal_url(&t) {
                        self.navigate(&internal);
                    } else {
                        match self.sugg.get(self.sugg_sel.max(0) as usize).cloned() {
                            // Tìm tab: Enter mở đúng dòng đang chọn, kể cả dòng đầu.
                            Some(s) if self.tab_search => self.open_sugg(&s),
                            // Dòng tab nhảy sang tab đó; dòng Google (kind 4) mở tìm kiếm Google của nó.
                            Some(s) if s.kind == 3 || s.kind == 4 || s.kind == 5 => self.open_sugg(&s),
                            Some(s) if s.kind != 0 && self.sugg_sel > 0 => self.open_sugg(&s),
                            _ => {
                                let u = store::resolve_in(&t, self.set.engine, &self.set.custom_engines);
                                self.navigate(&u);
                            }
                        }
                    }
                }
            }
            Ev::GoogleSugg(seq, query, results) => {
                // Tắt gợi ý trực tuyến giữa chừng thì bỏ hẳn, không cache, không hiện.
                if self.set.online_suggest {
                    self.sugg_cache = Some((query.clone(), results.clone()));
                    let current = seq == self.sugg_seq.load(std::sync::atomic::Ordering::Relaxed);
                    if current && !self.tab_search && self.sugg_query.trim() == query && !self.sugg.is_empty() {
                        let sel = self.sugg_sel;
                        self.sugg = merge_google(std::mem::take(&mut self.sugg), &query, &results);
                        self.sugg_sel = sel.clamp(0, self.sugg.len() as i32 - 1);
                        self.show_suggest();
                    }
                }
                paint = false;
            }
            Ev::UrlEsc => {
                if self.sugg.is_empty() {
                    self.typed = false;
                    self.shown_url.1 = "\0".into();
                    self.sync();
                    if self.cur().page != Page::Home {
                        self.focus_content();
                    }
                }
                self.hide_suggest();
            }
            Ev::UrlArrow(d) => {
                if !self.sugg.is_empty() {
                    let n = self.sugg.len() as i32;
                    self.sugg_sel = (self.sugg_sel.max(0) + d).rem_euclid(n);
                    let fill = self.sugg[self.sugg_sel as usize].fill.clone();
                    self.set_edit(&fill);
                    self.prev_typed = fill.clone();
                    unsafe {
                        SendMessageW(self.edit, 0x00B1, Some(WPARAM(fill.len())), Some(LPARAM(fill.len() as isize)));
                        let _ = InvalidateRect(Some(self.popup), None, false);
                    }
                }
                paint = false;
            }
            Ev::UrlBlur => self.hide_suggest(),
            Ev::SuggestClick(y) => {
                let i = (y / self.s(40)).max(0) as usize;
                if let Some(s) = self.sugg.get(i).cloned() {
                    self.open_sugg(&s);
                }
            }
            Ev::DlNew(id, op) => {
                self.dl_new(id, op);
                // Liên kết tải xuống không phải trang: địa chỉ trở về trang đang hiện.
                if let Some(i) = self.index(id) {
                    let src = self.tabs[i].view.as_ref().map(|v| v.source()).unwrap_or_default();
                    if src.starts_with("http") || src.starts_with("file") {
                        self.tabs[i].url = src;
                    } else {
                        self.tabs[i].page = Page::Downloads;
                    }
                }
            }
            Ev::SideTick => {
                let _ = unsafe { KillTimer(Some(self.hwnd), 5) };
                paint = self.side_open != self.side_hot;
                self.side_open = self.side_hot;
            }
            Ev::WebBack(x, y) => {
                // Trong khi tab còn lịch sử, máy web là bên lùi lại. Nếu hết, khớp với nút Quay lại.
                let a = self.content;
                let t = &self.tabs[self.active];
                let inside = x >= a.left && x < a.right && y >= a.top && y < a.bottom;
                if inside && t.page == Page::Web && !t.back && !t.creating {
                    self.command(Cmd::Back);
                }
            }
            Ev::DlTick => {
                self.dl_poll();
                paint = !self.minimized;
            }
            Ev::LoginDone => self.login_done(),
            Ev::SyncDone => self.sync_done(),
            Ev::Dom(id) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].translated = false;
                    self.tabs[i].translating = false;
                    if let Some(v) = &self.tabs[i].view {
                        v.paper(0xffffff);
                    }
                    self.apply_zoom(i);
                }
                paint = false;
            }
            Ev::Peek => {
                let mut p = POINT::default();
                let mut r = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut p);
                    let _ = ScreenToClient(self.hwnd, &mut p);
                    let _ = GetClientRect(self.hwnd, &mut r);
                }
                let typing = unsafe { GetFocus() } == self.edit;
                let inside = p.x >= 0 && p.x < r.right;
                let want = inside && p.y >= 0 && (p.y <= 1 || self.peek && p.y < self.chrome_h() + self.s(24))
                    || self.peek && (typing || self.pop.is_some());
                paint = want != self.peek;
                self.peek = want;
            }
            Ev::Key(k) => match VIRTUAL_KEY(k) {
                VK_RETURN | VK_RIGHT => self.intro_go(0),
                VK_LEFT => self.intro_go(1),
                VK_ESCAPE if self.ext_panel.is_some() => self.close_panel(),
                _ => paint = false,
            },
            Ev::Anim => self.step(),
            Ev::Theme => {
                paint = self.set.mode == 0 && crate::system_dark() != self.dark;
                if paint {
                    self.apply_mode();
                }
            }
            Ev::Douse => {
                let mut n = 0;
                for t in self.tabs.iter_mut().filter(|t| t.can_sleep()) {
                    if let Some(v) = &mut t.view {
                        v.suspend();
                        n += 1;
                    }
                }
                self.doused = Some((self.mem_total(), if n == 0 { Some(0) } else { None }, Instant::now()));
            }
            Ev::Section(i) => {
                self.section = i;
                self.open_page(Page::Settings);
            }
            Ev::Refuel(id) => {
                let end = self.fuse();
                if let Some(i) = self.index(id) {
                    self.tabs[i].burn = Some(end);
                }
            }
            Ev::PickImage => self.modals.push(Modal::PickImage),
            Ev::ForceQuit => self.finish_quit(),
            Ev::DestroyNow => self.modals.push(Modal::Destroy),
            Ev::ShieldSite(action) => self.shield_site(action),
            Ev::SitePerm(action) => self.site_perm(action),
            Ev::SiteCookies(n) => self.site_cookies(n),
            Ev::FiltersUpdated(ok) => {
                let was_busy = self.filters_busy;
                self.filters_busy = false;
                if ok {
                    engine::load_filters(&self.dir);
                    self.set.filters_updated = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    self.save_settings();
                    for t in &self.tabs {
                        if let Some(v) = &t.view {
                            v.refresh_shield_scripts();
                        }
                    }
                } else if self.quitting_clear {
                    self.quitting_clear = false;
                    self.modals.push(Modal::Destroy);
                }
                let _ = was_busy;
            }
            Ev::PwMsg(id, src, msg) => self.pw_msg(id, src, msg),
            Ev::PwFill(id) => self.pw_fill(&id),
            Ev::PwGen => self.pw_gen_copy(),
            Ev::Shot(kind) => self.shot_start(kind),
            Ev::ShotDone(kind, bytes) => self.shot_done(kind, bytes),
            Ev::ShotMenuOpen => self.modals.push(Modal::ShotMenu),
            Ev::UngroupAll(g) => self.ungroup_all(g),
            Ev::CloseGroup(g) => self.close_group(g),
            Ev::CsvPicked(export, path) => self.csv_picked(export, path),
            Ev::SearchTyped => self.search_typed(),
            Ev::ToastTick => self.toast_tick(),
            Ev::PwTick => self.pw_tick(),
            Ev::PopMove(x, y) => {
                self.pop_move(x, y);
                paint = false;
            }
            Ev::PopClick(x, y) => self.pop_click(x, y),
            Ev::PopKey(k) => {
                self.pop_key(k);
                paint = false;
            }
            Ev::PopBlur => {
                // Bỏ qua tin cũ nếu menu khác đã mở lại.
                // Câu hỏi không biến mất chỉ vì người dùng chuyển sang ứng dụng khác.
                let fg = unsafe { GetForegroundWindow() };
                let mut pid = 0;
                unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
                let away = pid != std::process::id();
                // Bong bóng mật khẩu không đóng khi trang lấy lại focus.
                if fg != self.menu && !self.pop_is_bubble() && !(away && self.asking()) {
                    self.close_pop();
                }
                paint = false;
            }
        }
        self.sync();
        self.drive();
        if paint {
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        }
    }

    /// Bật hoặc tắt timer hoạt hình theo nhu cầu.
    fn drive(&mut self) {
        self.side_timers();
        let ms = match self.moving() {
            false => 0,
            true if self.easing() => 10,
            true => 33, // chỉ vòng tròn tải: 30 hình mỗi giây là đủ
        };
        if ms != self.anim_ms {
            self.anim_ms = ms;
            unsafe {
                if ms == 0 {
                    let _ = KillTimer(Some(self.hwnd), 2);
                } else {
                    SetTimer(Some(self.hwnd), 2, ms, None);
                }
            }
        }
    }

    /// Timer chỉ sống khi cần: tải xuống (3) và hé nhìn toàn màn hình (4).
    fn side_timers(&mut self) {
        let want = (self.dl_running(), self.user_full);
        for (id, ms, on, was) in [(3, 250, want.0, self.timers.0), (4, 120, want.1, self.timers.1)] {
            unsafe {
                if on && !was {
                    SetTimer(Some(self.hwnd), id, ms, None);
                } else if was && !on {
                    let _ = KillTimer(Some(self.hwnd), id);
                }
            }
        }
        self.timers = want;
    }

    fn fuse(&self) -> Instant {
        Instant::now() + Duration::from_secs(self.set.burn_min * 60)
    }

    fn view_ready(&mut self, id: u64, r: windows::core::Result<ICoreWebView2Controller>) {
        let i = self.index(id);
        let ctl = match r {
            Ok(c) if id == engine::POP_ID => return self.ext_view(c),
            Ok(c) if id == engine::PANEL_ID => return self.panel_view(c),
            Ok(c) => c,
            Err(e) => {
                if let Some(i) = i {
                    self.view_failed(i, &e);
                }
                return;
            }
        };
        let (Some(i), Some(env)) = (i, &self.env) else {
            let _ = unsafe { ctl.Close() }; // tab đã đóng trong khi máy vẫn đang được chuẩn bị
            return;
        };
        match View::new(ctl, env, id) {
            Ok(mut v) => {
                crate::inspect::watch(v.process());
                v.bounds(self.content);
                v.show(false);
                let t = &mut self.tabs[i];
                v.mute(t.muted);
                let normal = t.burn.is_none();
                let url = t.url.clone();
                t.creating = false;
                t.shown = false;
                t.view = Some(v);
                // Tiện ích được chuẩn bị trước khi trang đầu tiên được nạp.
                if normal && !std::mem::replace(&mut self.ext_synced, true) {
                    self.sync_exts();
                }
                self.run_pending_ext();
                self.arm_scripts();
                self.apply_zoom(i);
                let t = &mut self.tabs[i];
                if let Some(v) = &t.view {
                    v.go(&url);
                }
                if i == self.active && t.page == Page::Web && unsafe { GetFocus() } != self.edit {
                    self.focus_content();
                }
            }
            Err(e) => self.view_failed(i, &e),
        }
    }

    /// Cử chỉ chuột (giữ chuột phải kéo): L quay lại, R tiến, U đầu trang,
    /// D cuối trang, UD tải lại, DU tab mới, DR đóng tab, UL mở lại tab.
    fn gesture(&mut self, id: u64, seq: &str) {
        if !self.set.mouse_gestures || self.tabs.get(self.active).is_none_or(|t| t.id != id) {
            return;
        }
        match seq {
            "L" => self.command(Cmd::Back),
            "R" => self.command(Cmd::Forward),
            "U" => self.exec_active("scrollTo({top:0,behavior:'smooth'})"),
            "D" => self.exec_active("scrollTo({top:document.body.scrollHeight,behavior:'smooth'})"),
            "UD" => self.command(Cmd::Reload),
            "DU" => self.command(Cmd::NewTab),
            "DR" => self.command(Cmd::CloseTab),
            "UL" => self.command(Cmd::Reopen),
            _ => {}
        }
    }

    fn exec_active(&mut self, js: &str) {
        if let Some(v) = &self.tabs[self.active].view {
            v.exec(js);
        }
    }

    /// Kéo thả siêu tốc: liên kết/ảnh mở tab mới, chữ đã chọn tìm kiếm tab mới.
    fn super_drag(&mut self, id: u64, msg: &str) {
        if !self.set.super_drag || self.tabs.get(self.active).is_none_or(|t| t.id != id) {
            return;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else { return };
        let d = &v["__aura_drag"];
        match d["kind"].as_str() {
            Some("link") | Some("image") => {
                if let Some(url) = d["url"].as_str().filter(|u| u.starts_with("http")) {
                    let url = url.to_string();
                    self.open_new(&url);
                }
            }
            Some("text") => {
                if let Some(text) = d["text"].as_str().filter(|t| !t.trim().is_empty()) {
                    let url = store::resolve_in(text, self.set.engine, &self.set.custom_engines);
                    self.open_new(&url);
                }
            }
            _ => {}
        }
    }

    /// Tải video/âm thanh trực tiếp trên trang (menu chuột phải). Chỉ tệp
    /// đơn trực tiếp; luồng chia đoạn/DRM không hỗ trợ và không lách.
    fn media_download(&mut self) {
        if self.tabs[self.active].page != Page::Web {
            self.toast("Mở trang web có video hoặc âm thanh rồi thử lại.".into());
            return;
        }
        self.exec_active(include_str!("../assets/js/media-download.js"));
    }

    fn media_list(&mut self, id: u64, msg: &str) {
        if self.tabs.get(self.active).is_none_or(|t| t.id != id) {
            return;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else { return };
        let items = v["__aura_media"].as_array().cloned().unwrap_or_default();
        let Some(first) = items.first().and_then(|i| i["url"].as_str()) else {
            self.toast("Trang này không có tệp video/âm thanh trực tiếp để tải.".into());
            return;
        };
        let url = first.to_string();
        let name = url.split(['?', '#']).next().unwrap_or("")
            .rsplit('/').next().unwrap_or("media").to_string();
        let name = if name.contains('.') { name } else { format!("{name}.mp4") };
        // Tải qua fetch trong trang (giữ cookie của trang), lưu blob xuống
        // thư mục tải xuống. Trang chặn CORS thì mở tệp ở tab mới để lưu tay.
        let js = format!(
            "fetch({url:?},{{credentials:'include'}}).then(r=>{{if(!r.ok)throw 0;return r.blob()}}).then(b=>{{const a=document.createElement('a');a.href=URL.createObjectURL(b);a.download={name:?};a.click();setTimeout(()=>URL.revokeObjectURL(a.href),4000)}}).catch(()=>{{chrome.webview.postMessage(JSON.stringify({{__aura_media_open:{url:?}}}))}})"
        );
        self.exec_active(&js);
        self.toast(format!("Đang tải {name}…"));
    }

    fn command(&mut self, c: Cmd) {
        if c == Cmd::Reload && self.cur().err.is_some() {
            let u = self.cur().url.clone();
            self.navigate(&u);
            return;
        }
        if self.intro.is_some() && !matches!(c, Cmd::Quit | Cmd::Fullscreen | Cmd::Unfull) {
            return;
        }
        let n = self.tabs.len();
        match c {
            Cmd::NewTab => {
                let i = self.add_tab("aura://home", "");
                self.activate(i);
            }
            Cmd::Burn => {
                let i = self.add_tab("aura://home", "");
                self.tabs[i].burn = Some(self.fuse());
                self.activate(i);
            }
            Cmd::CloseTab => self.close(self.active, false),
            Cmd::Reopen => {
                if let Some((u, _)) = self.closed.pop() {
                    self.open_new(&u);
                }
            }
            Cmd::NextTab => self.activate((self.active + 1) % n),
            Cmd::PrevTab => self.activate((self.active + n - 1) % n),
            Cmd::TabN(8) => self.activate(n - 1),
            Cmd::TabN(i) => {
                if i < n {
                    self.activate(i);
                }
            }
            Cmd::FocusUrl => {
                if self.user_full {
                    self.user_full = false;
                    self.sync();
                }
                self.focus_url();
            }
            Cmd::Reload => {
                let t = self.cur();
                match (t.page, &t.view) {
                    (Page::Web, Some(v)) if t.loading => v.stop(),
                    (Page::Web, Some(v)) => v.reload(),
                    _ => self.entered_page(),
                }
            }
            Cmd::Back => {
                let t = self.cur();
                if t.page == Page::Web {
                    match &t.view {
                        Some(v) if t.back => v.back(),
                        _ => {
                            t.page = Page::Home;
                            self.focus_content();
                        }
                    }
                } else if t.page != Page::Home {
                    t.page = Page::Home;
                    self.focus_content();
                }
            }
            Cmd::Forward => {
                let t = self.cur();
                if t.page != Page::Web && !t.url.is_empty() {
                    t.page = Page::Web;
                    self.entered_page();
                    self.focus_content();
                } else if let Some(v) = &t.view {
                    v.forward();
                }
            }
            Cmd::Translate => {
                let on = self.tabs[self.active].translated;
                self.handle(if on { Ev::TrRestore } else { Ev::TrPage });
            }
            Cmd::Home => {
                self.cur().page = Page::Home;
                self.typed = false;
                self.focus_content();
            }
            Cmd::Star => {
                let t = &self.tabs[self.active];
                if t.page == Page::Web && !self.private {
                    let b = Bookmark { url: t.url.clone(), title: t.label().into(), ..Default::default() };
                    match self.marks.iter().position(|m| m.url == b.url) {
                        Some(i) => {
                            self.marks.remove(i);
                        }
                        None => {
                            if let Some(bytes) = self.fav_bytes.get(host_of(&b.url)) {
                                let _ = std::fs::write(store::icon_file(&self.dir, host_of(&b.url)), bytes);
                            }
                            self.marks.push(b);
                        }
                    }
                    self.save_marks();
                    self.load_icons();
                }
            }
            Cmd::CopyClean => {
                let t = &self.tabs[self.active];
                if t.page == Page::Web && !t.url.is_empty() {
                    let clean = clean_link(&t.url);
                    if crate::shell::copy_text(&clean) {
                        self.modals.push(Modal::Msg(trf("Clean link copied: {}", &[&clean])));
                    }
                }
            }
            Cmd::Apps => self.open_page(Page::Apps),
            Cmd::Privacy => self.open_page(Page::Privacy),
            Cmd::MediaDownload => self.media_download(),

            Cmd::InstallApp => self.install_app(),
            Cmd::ClearDataDlg => self.modals.push(Modal::ClearDialog),
            Cmd::Passwords => self.open_page(Page::Passwords),
            Cmd::Reading => self.open_page(Page::Reading),
            Cmd::SaveReading => self.save_reading_current(),
            Cmd::ShotRegion => self.shot_start(2),
            Cmd::GroupTab => self.group_tab_cmd(),
            Cmd::History => self.open_page(Page::History),
            Cmd::Bookmarks => self.open_page(Page::Bookmarks),
            Cmd::Settings => self.open_page(Page::Settings),
            Cmd::Memory => self.open_page(Page::Memory),
            Cmd::Downloads => self.open_page(Page::Downloads),
            Cmd::Extensions => self.open_page(Page::Extensions),
            Cmd::SideTabs => {
                self.set.side_tabs = !self.set.side_tabs;
                self.save_settings();
            }
            Cmd::TabSearch => {
                if self.user_full {
                    self.user_full = false;
                    self.sync();
                }
                self.typed = true;
                self.tab_search = true;
                self.set_edit("");
                self.prev_typed.clear();
                self.build_suggest("");
                self.focus_url();
                self.show_suggest();
            }
            Cmd::CloseDuplicates => self.close_duplicates(),
            Cmd::ExtCmd(i) => self.ext_command(i),
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomReset => {
                let step = match c {
                    Cmd::ZoomIn => 0.1,
                    Cmd::ZoomOut => -0.1,
                    _ => 0.0,
                };
                let t = &self.tabs[self.active];
                let done = match (t.page, &t.view) {
                    (Page::Web, Some(v)) => {
                        v.zoom(step);
                        true
                    }
                    _ => false,
                };
                if done {
                    self.remember_zoom();
                } else {
                    self.modals.push(Modal::Msg(tr("Open a web page first to use this.").into()));
                }
            }
            Cmd::Pip | Cmd::Reader | Cmd::Print => {
                let dark = self.dark;
                let t = self.cur();
                match (t.page, &t.view) {
                    (Page::Web, Some(v)) => match c {
                        Cmd::Pip => v.pip(t.id),
                        Cmd::Reader => v.reader(dark),
                        _ => v.print(),
                    },
                    _ => self.modals.push(Modal::Msg(tr("Open a web page first to use this.").into())),
                }
            }
            Cmd::Private => self.modals.push(Modal::Private),
            Cmd::ToggleBar => {
                self.set.bookmark_bar = !self.set.bookmark_bar;
                self.save_settings();
            }
            Cmd::Fullscreen => {
                if self.page_full {
                    return;
                }
                self.set_full(!self.user_full);
            }
            Cmd::Unfull => self.set_full(false),
            Cmd::Quit => self.quit(),
        }
    }

    /// Vào hoặc ra khỏi chế độ toàn màn hình. Tiêu điểm được chuyển khỏi ô địa chỉ vốn cũng bị ẩn,
    /// để F11 và Esc vẫn đọc được.
    fn set_full(&mut self, on: bool) {
        self.user_full = on;
        self.peek = false;
        self.sync();
        match (&self.tabs[self.active].view, self.tabs[self.active].page) {
            (Some(v), Page::Web) => v.focus(),
            _ => {
                let _ = unsafe { SetFocus(Some(self.hwnd)) };
            }
        }
    }

    /// Cho ngủ ngay mọi tab được phép ngủ (dùng khi cửa sổ bị thu nhỏ).
    /// Quy tắc giống `can_sleep`: tab đã ghim, có âm thanh, PiP, đang tải xuống, hoặc đang nạp vẫn chạy tiếp.
    fn sleep_all_now(&mut self) {
        for t in self.tabs.iter_mut().filter(|t| t.can_sleep()) {
            if let Some(v) = &mut t.view {
                v.suspend();
            }
        }
    }

    /// Tiết kiệm bộ nhớ: cho ngủ các tab không được xem và không có âm thanh.
    fn tick(&mut self) -> bool {
        self.save_all();
        self.maybe_sync();
        self.pw_tick();
        let mut changed = self.burn_out();
        if !self.minimized {
            let before = self.mem_total();
            self.mem = engine::memory_report(self.env.as_ref());
            changed |= before != self.mem_total();
        }
        // Dung nham chỉ thay đổi khi dịch chuyển rõ rệt, để hình nền không bị vẽ qua vẽ lại.
        let level = self.heat() * 4.0;
        if (level - self.lava as f32).abs() > 0.65 {
            self.lava = level.round() as i32;
        }
        let total = self.mem_total();
        if let Some((before, saved, at)) = &mut self.doused {
            if saved.is_none() && at.elapsed() > Duration::from_millis(2500) {
                *saved = Some(before.saturating_sub(total));
                changed = true;
            } else if at.elapsed() > Duration::from_secs(12) {
                self.doused = None;
                changed = true;
            }
        }
        let over = self.set.mem_limit > 0 && total > self.set.mem_limit;
        let sleep_secs = if over { self.set.sleep_secs.min(5) } else { self.set.sleep_secs };
        let (sleep, drop_after) = (Duration::from_secs(sleep_secs), Duration::from_secs(self.set.discard_min * 60));
        let quiet = crate::shell::idle_ms() >= 700;
        for t in self.tabs.iter_mut().filter(|t| t.tidy > 0 && !t.loading) {
            // Chờ người dùng yên một lúc, vì việc dọn dẹp tạm dừng script của trang trong chốc lát.
            if t.tidy > 1 || !quiet {
                t.tidy = (t.tidy - 1).max(1);
                continue;
            }
            t.tidy = 0;
            if let Some(v) = t.view.as_ref().filter(|v| !v.suspended) {
                v.tidy();
                t.tidied = Some(Instant::now());
            }
        }
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if t.shown || t.pinned || t.audio || t.pip || t.downloads > 0 || t.loading {
                t.seen = Instant::now();
                continue;
            }
            let idle = t.seen.elapsed();
            let Some(v) = &mut t.view else { continue };
            if !v.suspended && idle >= sleep {
                v.suspend();
                changed = true;
            }
            if self.set.discard_min > 0 && idle >= drop_after && i != self.active {
                t.view = None;
                t.back = false;
                t.fwd = false;
                changed = true;
            }
        }
        if self.intro.is_none() && self.tabs[self.active].page != Page::Home || self.minimized {
            self.wall = None; // bitmap hình nền chỉ được giữ trong khi trang chủ đang được dùng
        }
        if self.intro.is_none() && self.tabs[self.active].page != Page::Settings || self.minimized {
            self.thumbs.clear();
            self.own_thumb = None;
        }
        let m = unsafe { GetLocalTime() }.wMinute;
        if m != std::mem::replace(&mut self.minute, m) && self.tabs[self.active].page == Page::Home {
            changed = true;
        }
        changed
    }

    /// Đóng tab Than hồng đã hết thời gian. Tab đang tải xuống chờ lượt tải của nó xong.
    fn burn_out(&mut self) -> bool {
        while let Some(i) = self.tabs.iter().position(|t| t.downloads == 0 && t.burn.is_some_and(|b| b <= Instant::now())) {
            if self.tabs.len() == 1 {
                self.add_tab("aura://home", "");
            }
            self.close(i, true);
        }
        self.tabs.iter().any(|t| t.burn.is_some()) && !self.minimized
    }

    /// Con trỏ đang ở trên thanh tab bên.
    fn over_side(&self) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        p.x >= 0 && p.x < self.content.left && p.y >= self.content.top
    }

    /// Lấy dấu trang từ một tệp, và lịch sử của nó nếu tệp đó thuộc hồ sơ trình duyệt khác.
    fn import(&mut self, file: &std::path::Path) {
        let (file, tmp) = (file.to_path_buf(), self.dir.join("impor-sementara"));
        self.ext_job(move || {
            let marks = std::fs::read(&file).ok().and_then(|b| crate::shell::read(&b));
            let own = file.file_name().is_some_and(|n| n == "Bookmarks");
            let visits = if own { crate::shell::history(&file.with_file_name("History"), &tmp) } else { vec![] };
            Some(crate::crx::Msg::Imported(marks, visits))
        });
    }

    pub(super) fn imported(&mut self, marks: Option<Vec<Bookmark>>, visits: Vec<Visit>) {
        if marks.is_none() && visits.is_empty() {
            self.modals.push(Modal::Msg(tr("Those bookmarks could not be read.").into()));
            return;
        }
        let mut have: std::collections::HashSet<String> = self.marks.iter().map(|m| m.url.clone()).collect();
        let before = self.marks.len();
        self.marks.extend(marks.into_iter().flatten().filter(|b| have.insert(b.url.clone())));
        self.save_marks();
        self.load_icons();
        let marks = self.marks.len() - before;
        let mut msg = trf("{} bookmarks added. Ones you already had were skipped.", &[&marks]);
        if !visits.is_empty() && !self.private {
            let n = self.history.len();
            self.history = sync::merge_history(visits, &self.history);
            self.history_dirty = true;
            msg = trf("{} bookmarks and {} history entries added. Existing ones were not duplicated.", &[&marks, &self.history.len().saturating_sub(n)]);
        }
        self.modals.push(Modal::Msg(msg));
    }

    fn use_image(&mut self, src: PathBuf) {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_ascii_lowercase();
        if Image::from_file(&src).is_none() {
            self.modals.push(Modal::Msg(tr("That image could not be read. Use a JPG, PNG, or BMP file.").into()));
            return;
        }
        // Sao chép để hình nền vẫn còn dù ảnh gốc bị di chuyển.
        let name = format!("wallpaper-{}.{ext}", now());
        match std::fs::copy(&src, self.dir.join(&name)) {
            Ok(_) => {
                let old = self.set.wallpaper.strip_prefix("file:").map(|n| self.dir.join(n));
                self.set.wallpaper = format!("file:{name}");
                self.wall = None;
                self.save_settings();
                if let (Some(old), false) = (old, self.private) {
                    let _ = std::fs::remove_file(old);
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(self.dir.join(&name));
                self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("The wallpaper could not be saved."))));
            }
        }
    }

    // ---- bố cục ----

    /// Đồng bộ cửa sổ con (ô địa chỉ, trang web) với state.
    fn sync(&mut self) {
        self.apply_fullscreen();
        FULL.set(self.user_full);
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let top = self.chrome_h();
        let side = self.side_w(r.right);
        // Thanh tab bên mở rộng đẩy trang sang, không thu hẹp trang: nội dung không bị sắp xếp lại.
        let wide = self.set.side_slim && self.side_open && side > 0;
        let left = if wide { self.s(224) } else { side };
        // Panel bên của tiện ích chỉ chiếm không gian khi mở (có thể đóng),
        // không chiếm vĩnh viễn vùng duyệt web.
        let panel = self.panel_w(r.right);
        let content = rect(left, top, (r.right - side - panel).max(0), (r.bottom - top).max(0));
        let resized = content != self.content && !self.minimized;
        if resized {
            self.content = content;
        }
        let (active, min, intro) = (self.active, self.minimized, self.intro.is_some());
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let on = i == active && t.page == Page::Web && !min && !intro && t.err.is_none();
            let Some(v) = &mut t.view else { continue };
            if on && (resized || !t.shown) {
                v.bounds(self.content);
            }
            if on != t.shown {
                v.show(on);
                t.shown = on;
                t.seen = Instant::now();
            }
        }
        self.place_panel(r, top);
        let o = self.omni_rect(r.right);
        let h = self.s(19);
        // Dự trữ chỗ cho nút Shields + huy hiệu số chặn trong ô địa chỉ,
        // không thì ô EDIT che mất viên thuốc và cả cú bấm vào nó.
        let shield_w = if self.tabs[active].page == Page::Web {
            let n = engine::blocked_for(self.tabs[active].id);
            self.s(72) + if n > 0 { self.s(8) * n.to_string().len() as i32 } else { 0 }
        } else {
            0
        };
        let install_w = if self.install_shown() { self.s(30) } else { 0 };
        let reserve = self.s(if self.tabs[active].page == Page::Web && !self.private { 102 } else { 72 })
            + shield_w
            + install_w
            + if self.pw_key_shown() { self.s(30) } else { 0 };
        let (x, w) = (o.left + self.s(32), o.right - o.left - reserve - self.offer_w);
        let _ = h;
        unsafe {
            // EDIT cao bằng cả khung địa chỉ + EM_SETRECT thụt trên theo chiều
            // cao chữ thật: chữ URL nằm cân giữa khung ở mọi DPI/cỡ chữ.
            // (EDIT cũ cao 19 căn giữa số học nhưng chữ bám đỉnh nên lệch lên.)
            let oh = o.bottom - o.top;
            let _ = SetWindowPos(self.edit, None, x, o.top, w.max(0), oh, SWP_NOZORDER | SWP_NOACTIVATE);
            let dc = GetDC(Some(self.edit));
            let old = SelectObject(dc, self.fonts.ui.0.into());
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(Some(self.edit), dc);
            // +2 quang học: ascent của Be Vietnam Pro làm chữ trông cao hơn tâm hình học.
            let inset = ((oh - tm.tmHeight) / 2 + self.s(2)).clamp(0, (oh - self.s(12)).max(0));
            let fr = RECT { left: 0, top: inset, right: w.max(0), bottom: oh - inset };
            SendMessageW(self.edit, 0x00B3 /* EM_SETRECT */, None, Some(LPARAM(&fr as *const _ as isize)));
            let want = !self.bar_hidden() && self.app_mode.is_none();
            if IsWindowVisible(self.edit).as_bool() != want && !min {
                let _ = ShowWindow(self.edit, if want { SW_SHOWNA } else { SW_HIDE });
            }
        }
        // Ô tìm kiếm trang Mật khẩu/Đọc sau: hiện đúng khung vẽ, ẩn ở trang khác.
        if !self.search_edit.is_invalid() {
            let show = matches!(self.tabs[active].page, Page::Passwords | Page::Reading)
                && !self.bar_hidden()
                && !min;
            let sb = self.search_box(self.content);
            let visible = show && sb.bottom > self.content.top && sb.top < self.content.bottom;
            unsafe {
                if visible {
                    let _ = SetWindowPos(
                        self.search_edit,
                        None,
                        sb.left + self.s(40),
                        sb.top + self.s(9),
                        (sb.right - sb.left - self.s(54)).max(0),
                        self.s(20),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if IsWindowVisible(self.search_edit).as_bool() != visible {
                    let _ = ShowWindow(self.search_edit, if visible { SW_SHOWNA } else { SW_HIDE });
                }
            }
        }
        let t = &self.tabs[active];
        let now = (t.id, t.address().to_string());
        if now != self.shown_url && !(self.typed && now.0 == self.shown_url.0) {
            self.set_edit(&now.1);
            self.shown_url = now;
        }
        let title = match &self.app_mode { Some(name) => name.clone(), None => format!("{} - Aura{}", self.tabs[active].label(), if self.private { " (Privat)" } else { "" }) };
        unsafe {
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(self.hwnd, &mut buf) as usize;
            let new: Vec<u16> = title.encode_utf16().take(500).collect();
            if buf[..n] != new[..] {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from_wide(&new));
            }
        }
    }

    fn apply_fullscreen(&mut self) {
        unsafe {
            if self.full() && self.windowed.is_none() {
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
                self.windowed = Some((style, wp));
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let m = mi.rcMonitor;
                let _ = SetWindowPos(self.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            } else if !self.full() {
                if let Some((style, wp)) = self.windowed.take() {
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                    let _ = SetWindowPlacement(self.hwnd, &wp);
                    let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
                }
            }
        }
    }

    fn edit_text(&self) -> String {
        unsafe {
            let n = GetWindowTextLengthW(self.edit).max(0) as usize;
            let mut b = vec![0u16; n + 1];
            let n = GetWindowTextW(self.edit, &mut b) as usize;
            String::from_utf16_lossy(&b[..n])
        }
    }

    fn set_edit(&self, s: &str) {
        SETTING_TEXT.set(true);
        let _ = unsafe { SetWindowTextW(self.edit, &HSTRING::from(s)) };
        SETTING_TEXT.set(false);
    }

    /// Lệnh nhanh cho widget trang chủ: `note: nội dung`, `task: việc cần làm`,
    /// `taskdone:` xóa việc đầu tiên, `noteclear:` xóa ghi chú.
    fn typed_widget(&mut self, t: &str) -> bool {
        let t = t.trim();
        let lower = t.to_ascii_lowercase();
        let mut changed = true;
        if let Some(v) = lower.strip_prefix("note:") {
            self.set.note_text = t[t.len() - v.len()..].trim().to_string();
        } else if let Some(v) = lower.strip_prefix("task:") {
            let item = t[t.len() - v.len()..].trim();
            if !item.is_empty() {
                if !self.set.tasks_text.is_empty() { self.set.tasks_text.push('\n'); }
                self.set.tasks_text.push_str(item);
            }
        } else if lower == "taskdone:" || lower == "taskdone" {
            let mut lines: Vec<&str> = self.set.tasks_text.lines().collect();
            if !lines.is_empty() { lines.remove(0); }
            self.set.tasks_text = lines.join("\n");
        } else if lower == "noteclear:" || lower == "noteclear" {
            self.set.note_text.clear();
        } else {
            changed = false;
        }
        if changed {
            self.save_settings();
            self.hide_suggest();
            self.typed = false;
            self.navigate("aura://home");
        }
        changed
    }

    /// Dựng danh sách gợi ý: dòng đầu là hành động khớp nội dung gõ (phím tắt / mở thẳng / tìm kiếm),
    /// rồi tab đang mở, bookmark và lịch sử khớp không dấu (tối đa 3 dòng khi có gợi ý Google).
    /// Gợi ý Google trực tuyến về sau qua `Ev::GoogleSugg` và được ghép thêm, tối đa 9 dòng.
    fn build_suggest(&mut self, text: &str) {
        self.sugg_query = text.to_string();
        // Mọi lần dựng mới đều vô hiệu hoá kết quả Google đang bay của truy vấn cũ.
        let seq = self.sugg_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let q = text.trim();
        if self.tab_search {
            self.sugg = self.tab_search_rows(q);
            self.sugg_sel = if self.sugg.is_empty() { -1 } else { 0 };
            return;
        }
        // Từ khóa omnibox tiện ích: gợi ý do tiện ích cung cấp.
        if let Some((id, kw, text)) = self.omni_match(q) {
            let started = self.omni_ext.as_ref().is_none_or(|(i, _, _)| *i != id);
            let changed = self.omni_ext.as_ref().is_none_or(|(_, _, t)| *t != text);
            self.omni_ext = Some((id.clone(), kw.clone(), text.clone()));
            if started {
                self.dispatch_bridge(&id, serde_json::json!({ "t": "omni-started" }));
            }
            let name = self.omni_name(&id);
            self.sugg = vec![Sugg {
                url: text.clone(),
                title: if text.is_empty() { trf("Type to search in {}", &[&name]) } else { text.clone() },
                sub: name,
                fill: format!("{kw} {text}"),
                kind: 5,
            }];
            self.sugg_sel = 0;
            if started || changed {
                self.dispatch_bridge(&id, serde_json::json!({ "t": "omni-input", "text": text }));
            }
            return;
        }
        if self.omni_ext.is_some() {
            if let Some((id, _, _)) = self.omni_ext.take() {
                self.dispatch_bridge(&id, serde_json::json!({ "t": "omni-cancelled" }));
            }
        }
        let lower = q.to_ascii_lowercase();
        if q.is_empty() || lower.starts_with("proxy:") || lower.starts_with("dns:") || lower.starts_with("ext:") {
            self.sugg.clear();
            self.sugg_sel = -1;
            return;
        }
        let (first, match_q, search_like) = if let Some(internal) = internal_url(q) {
            let title = Page::from_url(&internal).info().map_or(internal.clone(), |p| tr(p.2).to_string());
            (Sugg { url: internal, title, sub: "Aura".into(), fill: text.into(), kind: 0 }, q.to_string(), false)
        } else if let Some((name, query, url)) = parse_shortcut(q) {
            let title = if query.is_empty() {
                trf("Open {}", &[&name])
            } else {
                trf("Search {} for: {}", &[&name, &query])
            };
            (Sugg { url, title, sub: name.into(), fill: text.into(), kind: 0 }, query, false)
        } else if let Some(host) = complete_host(q, &self.marks, &self.history) {
            let url = store::resolve_in(&host, self.set.engine, &self.set.custom_engines);
            (Sugg { url, title: host.clone(), sub: tr("Open site").into(), fill: host, kind: 0 }, q.to_string(), sugg_online_ok(q))
        } else {
            let url = store::resolve_in(q, self.set.engine, &self.set.custom_engines);
            let direct = !q.contains(char::is_whitespace)
                && (url.starts_with("https://") || url.starts_with("http://"))
                && (q.contains('.') || lower.starts_with("localhost"));
            if direct {
                (Sugg { url, title: q.into(), sub: tr("Open site").into(), fill: text.into(), kind: 0 }, q.to_string(), false)
            } else {
                // Dòng đầu tìm bằng máy tìm đã chọn (mặc định Google): "Tìm trên Google: …".
                let engine = ENGINES.get(self.set.engine).unwrap_or(&ENGINES[0]).0;
                (Sugg { url, title: trf("Search {} for: {}", &[&engine, &q]), sub: engine.into(), fill: text.into(), kind: 0 }, q.to_string(), sugg_online_ok(q))
            }
        };
        // Không gửi nội dung gõ lên Google ở cửa sổ riêng tư hay tab Than hồng, và không bao giờ khi đã tắt.
        let eligible = search_like && self.set.online_suggest && !self.private && self.tabs[self.active].burn.is_none();
        let tabs: Vec<(String, String)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != self.active && t.page == Page::Web)
            .map(|(_, t)| (t.url.clone(), t.label().to_string()))
            .collect();
        let local_cap = if eligible { 3 } else { 7 };
        let mut out = vec![first];
        for s in suggest(&match_q, &self.marks, &self.history, &tabs, if eligible { 6 } else { 7 }) {
            if s.url != out[0].url && out.len() < 1 + local_cap {
                out.push(s);
            }
        }
        if eligible {
            let cached = match &self.sugg_cache {
                Some((cq, results)) if cq == q => Some(results.clone()),
                _ => None,
            };
            match cached {
                Some(results) => out = merge_google(out, q, &results),
                None => self.fetch_google_sugg(seq, q),
            }
        }
        self.sugg = out;
        self.sugg_sel = 0;
    }

    /// Hỏi Google gợi ý trong thread riêng, chờ ~120ms (debounce): nếu người dùng đã gõ tiếp
    /// thì số thứ tự đã đổi và thread tự bỏ, không gửi truy vấn trung gian lên mạng.
    /// Lỗi/mất mạng thì im lặng, danh sách chỉ còn gợi ý cục bộ.
    fn fetch_google_sugg(&self, seq: u64, q: &str) {
        let (tx, shared, query, hwnd) = (self.sugg_tx.clone(), self.sugg_seq.clone(), q.to_string(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            if shared.load(std::sync::atomic::Ordering::Relaxed) != seq {
                return;
            }
            let url = google_suggest_url(&query);
            if let Ok(raw) = crate::google::http_max("GET", &url, "Accept: application/json", &[], 65_536) {
                let results = parse_google_suggest(&raw);
                if tx.send((seq, query, results)).is_ok() {
                    // QUEUE là thread-local nên không post Ev thẳng được; đánh thức UI thread
                    // bằng WM_DRAIN, drain() sẽ nhặt kết quả từ kênh và xử lý như Ev::GoogleSugg.
                    let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_DRAIN, WPARAM(0), LPARAM(0)) };
                }
            }
        });
    }

    /// Danh sách cho Ctrl+Shift+A: tab đang mở (tab hiện tại lên đầu), gõ để lọc tab
    /// rồi tới bookmark/lịch sử. Không gọi mạng trong chế độ này.
    fn tab_search_rows(&self, q: &str) -> Vec<Sugg> {
        let tokens: Vec<String> = fold(q).split_whitespace().map(str::to_string).collect();
        let order = std::iter::once(self.active).chain((0..self.tabs.len()).filter(|i| *i != self.active));
        let mut out: Vec<Sugg> = Vec::new();
        let tab_cap = if tokens.is_empty() { 9 } else { 6 };
        for i in order {
            if out.len() >= tab_cap {
                break;
            }
            let t = &self.tabs[i];
            let url = t.page.info().map_or(t.url.clone(), |p| p.1.to_string());
            if url.is_empty() || url == "about:blank" {
                continue;
            }
            let title = t.label().to_string();
            if !tokens.is_empty() {
                let hay = format!("{} {}", fold(&title), fold(&url));
                if !tokens.iter().all(|tok| hay.contains(tok.as_str())) {
                    continue;
                }
            }
            out.push(Sugg { sub: url.clone(), fill: url.clone(), url, title, kind: 3 });
        }
        if !tokens.is_empty() {
            for s in suggest(q, &self.marks, &self.history, &[], 9) {
                if out.len() >= 9 {
                    break;
                }
                if !out.iter().any(|r| r.url == s.url) {
                    out.push(s);
                }
            }
        }
        out
    }

    /// Đóng các tab trùng URL, giữ tab đang xem (hoặc tab đầu tiên của mỗi URL).
    /// Tab ghim, tab Than hồng và tab đang tải file không bị đóng.
    fn close_duplicates(&mut self) {
        let active_id = self.tabs[self.active].id;
        let key = |t: &Tab| -> Option<String> {
            if t.burn.is_some() || t.pinned {
                return None;
            }
            let u = t.page.info().map_or(t.url.as_str(), |p| p.1);
            (!u.is_empty() && u != "about:blank").then(|| u.to_string())
        };
        let mut keeper: HashMap<String, u64> = HashMap::new();
        for t in &self.tabs {
            if let Some(k) = key(t) {
                if t.id == active_id {
                    keeper.insert(k, t.id);
                } else {
                    keeper.entry(k).or_insert(t.id);
                }
            }
        }
        let doomed: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| t.downloads == 0 && key(t).is_some_and(|k| keeper.get(&k) != Some(&t.id)))
            .map(|t| t.id)
            .collect();
        if doomed.is_empty() {
            return;
        }
        for id in doomed {
            if self.tabs.len() <= 1 {
                break;
            }
            if let Some(i) = self.index(id) {
                let t = self.tabs.remove(i);
                if t.page == Page::Web && t.burn.is_none() {
                    self.closed.push((t.url.clone(), t.title.clone()));
                    if self.closed.len() > 25 {
                        self.closed.remove(0);
                    }
                }
            }
        }
        self.active = self.index(active_id).unwrap_or_else(|| self.active.min(self.tabs.len() - 1));
        self.activate(self.active);
        self.save_all();
    }

    /// Áp mức zoom đã nhớ cho host của tab `i` (100% nếu chưa nhớ).
    /// `View::zoom` nhận bước nhảy nên lấy hiệu số so với mức hiện tại; gọi lại nhiều lần không sao.
    fn apply_zoom(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.page != Page::Web {
            return;
        }
        let Some(host) = zoom_host(&t.url) else { return };
        let want = self.set.zoom_by_host.get(&host).copied().unwrap_or(self.set.page_zoom).clamp(0.3, 4.0);
        if let Some(v) = &self.tabs[i].view {
            let delta = want - v.zoom_now();
            if delta.abs() > 0.001 {
                v.zoom(delta);
            }
        }
    }

    /// Ghi nhớ mức zoom hiện tại của tab đang xem theo host; về 100% thì xoá ghi nhớ.
    fn remember_zoom(&mut self) {
        let t = &self.tabs[self.active];
        let (url, factor) = match &t.view {
            Some(v) => (t.url.clone(), v.zoom_now()),
            None => return,
        };
        if let Some(host) = zoom_host(&url) {
            if (factor - self.set.page_zoom).abs() < 0.001 {
                self.set.zoom_by_host.remove(&host);
            } else {
                self.set.zoom_by_host.insert(host, factor.clamp(0.3, 4.0));
            }
            self.save_settings();
        }
    }

    fn open_sugg(&mut self, s: &Sugg) {
        if s.kind == 5 {
            if let Some((id, _, _)) = self.omni_ext.take() {
                self.hide_suggest();
                self.dispatch_bridge(&id, serde_json::json!({ "t": "omni-entered", "text": s.url, "disposition": "currentTab" }));
            }
            return;
        }
        if s.kind == 3 {
            if let Some(i) = self.tabs.iter().position(|t| t.url == s.url || t.page.info().is_some_and(|p| p.1 == s.url)) {
                self.hide_suggest();
                self.activate(i);
                return;
            }
        }
        self.navigate(&s.url);
    }

    fn show_suggest(&mut self) {
        if self.sugg.is_empty() {
            self.hide_suggest();
            return;
        }
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
            let o = self.omni_rect(r.right);
            let mut p = POINT { x: o.left, y: o.bottom + self.s(2) };
            let _ = ClientToScreen(self.hwnd, &mut p);
            let h = self.s(40) * self.sugg.len() as i32;
            let _ = SetWindowPos(self.popup, Some(HWND_TOP), p.x, p.y, o.right - o.left, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(self.popup), None, false);
        }
    }

    fn hide_suggest(&mut self) {
        self.tab_search = false;
        self.sugg.clear();
        self.sugg_sel = -1;
        let _ = unsafe { ShowWindow(self.popup, SW_HIDE) };
    }

    // ---- chuột ----

    fn find(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| hit(r, x, y)).map(|h| h.1)
    }

    fn mouse_down(&mut self, x: i32, y: i32, button: u8) {
        let h = self.find(x, y);
        match (button, h) {
            (0, Some(Hit::Tab(id))) => {
                if let Some(i) = self.index(id) {
                    if i != self.active {
                        self.activate(i);
                    }
                }
            }
            (0, Some(Hit::Omni)) => self.focus_url(),
            (0, _) => {
                if self.cur().page != Page::Web {
                    let _ = unsafe { SetFocus(Some(self.hwnd)) };
                }
            }
            (1, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            (1, Some(Hit::Mark(i))) => {
                let u = self.marks[i].url.clone();
                self.open_new(&u);
            }
            (2, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => {
                let m = self.index(id).is_some_and(|i| self.tabs[i].muted);
                self.modals.push(Modal::TabMenu(id, m));
            }
            (2, Some(Hit::Group(g))) => self.modals.push(Modal::GroupChipMenu(g)),
            (2, Some(Hit::Mark(i))) => self.modals.push(Modal::MarkMenu(i)),
            (2, Some(Hit::Folder(i))) => self.modals.push(Modal::FolderMenu(i)),
            (2, Some(Hit::Row(i) | Hit::RowDel(i))) if self.cur().page == Page::Bookmarks => match self.mark_rows().get(i) {
                Some(Entry::Mark(i)) => self.modals.push(Modal::MarkMenu(*i)),
                Some(Entry::Folder(i, _)) => self.modals.push(Modal::FolderMenu(*i)),
                _ => {}
            },
            (2, Some(Hit::Row(i) | Hit::RowDel(i))) => self.modals.push(Modal::RowMenu(i)),
            (2, Some(Hit::Ext(i, ext::OPEN))) => self.modals.push(Modal::ExtOne(i)),
            (2, _) if self.bar_on() && y >= self.s(74) - self.lift() && y < self.s(74) - self.lift() + self.s(32) => {
                self.modals.push(Modal::BarMenu(String::new()));
            }
            (2, _) if self.cur().page == Page::Bookmarks && y >= self.content.top => {
                let dir = self.open_dir().to_string();
                self.modals.push(Modal::BarMenu(dir));
            }
            _ => {}
        }
        if button == 0 {
            self.pressed = h;
        }
    }

    fn mouse_up(&mut self, x: i32, y: i32) {
        if std::mem::take(&mut self.tab_dragged) {
            // Kéo tab xong: xếp lại nhóm theo vị trí thả và lưu phiên.
            self.reorder();
            self.save_all();
        }
        let p = self.pressed.take();
        let h = self.find(x, y);
        if p != h {
            return;
        }
        let Some(h) = h else { return };
        match h {
            Hit::Tab(_) | Hit::Omni => {}
            Hit::TabClose(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            Hit::TabAudio(id) => self.handle(Ev::Mute(id)),
            Hit::NewTab => self.command(Cmd::NewTab),
            Hit::Back => self.command(Cmd::Back),
            Hit::Forward => self.command(Cmd::Forward),
            Hit::Reload => self.command(Cmd::Reload),
            Hit::Home => self.command(Cmd::Home),
            Hit::Star => self.command(Cmd::Star),
            Hit::Translate => self.modals.push(Modal::TranslateMenu),
            Hit::Menu => self.modals.push(Modal::MainMenu),
            Hit::Wall => self.modals.push(Modal::WallMenu),
            Hit::ClearHistory => self.modals.push(Modal::ConfirmClearHistory),
            Hit::AddMark => self.open_add_mark(),
            Hit::Group(g) => self.handle(Ev::Collapse(g)),
            Hit::PwKey => self.modals.push(Modal::PwMenu),
            Hit::InstallApp => self.install_app(),
            Hit::AppRow(i) => self.handle(Ev::AppOpen(i)),
            Hit::AppAct(i, 0) => self.handle(Ev::AppOpen(i)),
            Hit::AppAct(i, _) => self.handle(Ev::AppRemove(i)),
            Hit::PwBtn(code) => self.pw_btn(code),
            Hit::PwRow(i) => self.pw_act(i, 0),
            Hit::PwAct(i, a) => self.pw_act(i, a),
            Hit::ReadBtn(code) => self.read_btn(code),
            Hit::ReadRow(i) => self.read_act_hit(i, 0),
            Hit::ReadAct(i, a) => self.read_act_hit(i, a),
            Hit::Close => self.command(Cmd::Quit),
            Hit::Max if self.user_full => self.set_full(false),
            Hit::Max | Hit::Min => unsafe {
                let how = match h {
                    Hit::Min => SW_MINIMIZE,
                    _ if IsZoomed(self.hwnd).as_bool() => SW_RESTORE,
                    _ => SW_MAXIMIZE,
                };
                let _ = ShowWindow(self.hwnd, how);
            },
            Hit::Meter => self.modals.push(Modal::Meter),
            Hit::Burn => self.command(Cmd::Burn),
            Hit::Shield => self.handle(Ev::Section(3)),
            Hit::ShieldPanel => self.modals.push(Modal::ShieldPanel),
            Hit::SiteInfo => self.modals.push(Modal::SiteInfo),
            Hit::Nav(i) => {
                self.section = i;
                self.scroll = 0;
            }
            Hit::Set(key, v) => self.set_option(key, v),
            Hit::Downloads => self.open_page(Page::Downloads),
            Hit::Upgrade => self.upgrade(),
            Hit::NoNews => self.news = None,
            Hit::PickDns => self.handle(Ev::Section(7)),
            Hit::Dl(i, what) => self.dl_act(i, what),
            Hit::Ext(i, what) => self.ext_act(i, what),
            Hit::PanelClose => self.close_panel(),
            Hit::Intro(how) => self.intro_go(how),
            Hit::Login => self.login(),
            Hit::Logout => {
                self.login = None;
                self.logout();
            }
            Hit::Mark(i) => {
                if let Some(b) = self.marks.get(i) {
                    let u = b.url.clone();
                    self.navigate(&u);
                }
            }
            Hit::Folder(i) => self.modals.push(Modal::FolderList(i)),
            Hit::MoreMarks(n) => self.modals.push(Modal::MoreMarks(n)),
            Hit::Row(i) => self.row_click(i),
            Hit::RowDel(i) => match self.cur().page {
                Page::History => {
                    let n = self.history.len();
                    if i < n {
                        self.history.remove(n - 1 - i);
                        self.history_dirty = true;
                    }
                }
                Page::Bookmarks => match self.mark_rows().get(i) {
                    Some(Entry::Mark(i)) => self.handle(Ev::DelBookmark(*i)),
                    Some(Entry::Folder(i, _)) => self.handle(Ev::FolderAsk(self.marks[*i].folder.clone())),
                    _ => {}
                },
                _ => {}
            },
        }
    }

    fn mouse_move(&mut self, x: i32, y: i32, left: bool) -> bool {
        if let (true, Some(Hit::Tab(id))) = (left, self.pressed) {
            // Kéo tab: đích theo tab/chip nhóm dưới con trỏ; thả vào vùng
            // nhóm thì tab gia nhập nhóm đó, kéo ra ngoài thì rời nhóm.
            let (to, adopt) = match self.find(x, y) {
                Some(Hit::Tab(other)) if other != id => (self.index(other), None),
                Some(Hit::Group(g)) => (
                    self.tabs.iter().position(|t| t.group == g),
                    Some(g),
                ),
                _ => {
                    let at = if self.set.side_tabs { (y - self.content.top - self.s(46) + self.side_scroll).max(0) / self.s(37) } else { (x - self.s(10)) / self.tab_w.max(1) };
                    (Some(at.clamp(0, self.tabs.len() as i32 - 1) as usize), None)
                }
            };
            if let Some(to) = to {
                if let Some(from) = self.index(id) {
                    let mut changed = false;
                    if from != to {
                        let t = self.tabs.remove(from);
                        self.tabs.insert(to, t);
                        self.active = to;
                        changed = true;
                    }
                    if !self.tabs[to].pinned {
                        let want = adopt.unwrap_or_else(|| {
                            // Nhóm của tab kề bên tại điểm thả.
                            let next = self.tabs.get(to + 1).map_or(0, |t| t.group);
                            let prev = if to > 0 { self.tabs[to - 1].group } else { 0 };
                            if next != 0 && next == prev { next } else if adopt.is_some() { adopt.unwrap() } else if from < to { next } else { prev }
                        });
                        if self.tabs[to].group != want {
                            self.tabs[to].group = want;
                            changed = true;
                        }
                    }
                    if changed {
                        self.tab_dragged = true;
                        return true;
                    }
                }
            }
        }
        self.side_hover(x >= 0 && x < self.content.left && y >= self.content.top);
        let h = self.find(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    // ---- trang danh sách ----

    /// Thư mục đang mở, hoặc trống nếu nội dung của nó đã hết.
    pub(super) fn open_dir(&self) -> &str {
        if self.marks.iter().any(|m| m.folder == self.mark_dir) { &self.mark_dir } else { "" }
    }

    pub(super) fn mark_rows(&self) -> Vec<Entry> {
        entries(&self.marks, self.open_dir())
    }

    fn row_count(&self) -> usize {
        match self.tabs[self.active].page {
            Page::History => self.history.len(),
            Page::Bookmarks => self.mark_rows().len(),
            Page::Memory => self.mem.len(),
            _ => 0,
        }
    }

    /// Tiêu đề, mô tả, chữ bên phải, có thể xóa.
    fn row(&self, i: usize) -> (String, String, String, bool) {
        match self.tabs[self.active].page {
            Page::History => {
                let v = &self.history[self.history.len() - 1 - i];
                (v.title.clone(), v.url.clone(), when(v.time), true)
            }
            Page::Bookmarks => match self.mark_rows()[i] {
                Entry::Up => (tr("All bookmarks").into(), String::new(), String::new(), false),
                Entry::Folder(i, n) => (self.marks[i].folder.clone(), String::new(), trf("{} bookmarks", &[&n]), true),
                Entry::Mark(i) => (self.marks[i].title.clone(), self.marks[i].url.clone(), String::new(), true),
            },
            _ => (tr(&self.mem[i].0).to_string(), String::new(), format!("{:.1} MB", self.mem[i].1 as f64 / 1048576.0), false),
        }
    }

    fn row_click(&mut self, i: usize) {
        match self.cur().page {
            Page::History => {
                if i < self.history.len() {
                    let u = self.history[self.history.len() - 1 - i].url.clone();
                    self.open_new(&u);
                }
            }
            Page::Bookmarks => {
                match self.mark_rows().get(i) {
                    Some(Entry::Mark(i)) => {
                        let u = self.marks[*i].url.clone();
                        self.open_new(&u);
                    }
                    Some(Entry::Folder(i, _)) => self.handle(Ev::MarkDir(self.marks[*i].folder.clone())),
                    Some(Entry::Up) => self.handle(Ev::MarkDir(String::new())),
                    None => {}
                }
            }
            Page::Memory => self.entered_page(),
            _ => {}
        }
    }
}

/// Host để nhớ zoom: chỉ http/https, chữ thường.
fn zoom_host(url: &str) -> Option<String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    let host = host_of(url).to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// URL tìm kiếm Google cho một gợi ý (luôn Google, kể cả khi máy tìm đã chọn là máy khác).
fn google_search_url(q: &str) -> String {
    let mut out = ENGINES[0].1.to_string();
    for b in q.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Nội dung gõ có giống truy vấn tìm kiếm không, để mới hỏi Google gợi ý:
/// không phím tắt @/!, không proxy:/dns:, không URL nội bộ, không địa chỉ miền/email gõ thẳng.
fn sugg_online_ok(q: &str) -> bool {
    let q = q.trim();
    let lower = q.to_ascii_lowercase();
    !q.is_empty()
        && q.chars().count() <= 200
        && !q.starts_with('@')
        && !q.starts_with('!')
        && !lower.starts_with("proxy:")
        && !lower.starts_with("dns:")
        && internal_url(q).is_none()
        && !q.contains("://")
        && (q.contains(char::is_whitespace) || (!q.contains('.') && !q.contains('@') && !lower.starts_with("localhost")))
}

/// Ghép gợi ý Google (kind 4) sau các dòng cục bộ: bỏ trùng với truy vấn, dòng đầu,
/// tiêu đề/địa chỉ cục bộ và trùng nhau; tổng tối đa 9 dòng.
fn merge_google(base: Vec<Sugg>, query: &str, results: &[(String, String)]) -> Vec<Sugg> {
    let mut out: Vec<Sugg> = base.into_iter().filter(|s| s.kind != 4).collect();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    seen.insert(fold(query.trim()));
    for s in &out {
        seen.insert(fold(&s.title));
        seen.insert(fold(&s.fill));
    }
    for (title, desc) in results {
        if out.len() >= 9 {
            break;
        }
        if !seen.insert(fold(title)) {
            continue;
        }
        let url = google_search_url(title);
        if out.iter().any(|s| s.url == url) {
            continue;
        }
        out.push(Sugg {
            url,
            title: title.clone(),
            sub: if desc.is_empty() { "Google".into() } else { desc.clone() },
            fill: title.clone(),
            kind: 4,
        });
    }
    out
}

/// Ngày theo ngôn ngữ đã chọn. `short` dùng mẫu gọn.
fn date(t: &SYSTEMTIME, short: bool) -> String {
    use windows::Win32::Globalization::{GetDateFormatEx, DATE_LONGDATE, ENUM_DATE_FORMATS_FLAGS};
    let mut b = [0u16; 128];
    let loc = HSTRING::from(lang::code());
    let n = unsafe {
        if short {
            GetDateFormatEx(&loc, ENUM_DATE_FORMATS_FLAGS(0), Some(t), w!("d MMM"), Some(&mut b), None)
        } else {
            GetDateFormatEx(&loc, DATE_LONGDATE, Some(t), None, Some(&mut b), None)
        }
    };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// Chữ của một điều khiển cửa sổ.
fn win_text(h: HWND) -> String {
    let mut buf = [0u16; 2048];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn when(unix: u64) -> String {
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut loc) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc);
    }
    format!("{} {:02}:{:02}", date(&loc, true), loc.wHour, loc.wMinute)
}

/// Chỉ những thứ cần hộp thoại Windows hoặc đóng cửa sổ; phần còn lại tự vẽ trong `ui`.
fn run_modal(m: Modal) {
    match m {
        Modal::PickImage => {
            if let Some(p) = crate::pick_image(MAIN.get()) {
                dispatch(Ev::PickedImage(p));
            }
        }
        Modal::ImportFile => {
            if let Some(p) = crate::pick_marks(MAIN.get()) {
                dispatch(Ev::Import(p));
            }
        }
        Modal::ExportMarks => {
            if let Some(p) = crate::save_marks_as(MAIN.get()) {
                dispatch(Ev::ExportMarks(p));
            }
        }
        Modal::ImportCsv => {
            if let Some(p) = crate::pick_csv(MAIN.get()) {
                dispatch(Ev::CsvPicked(false, p));
            }
        }
        Modal::ExportCsv => {
            if let Some(p) = crate::save_csv_as(MAIN.get()) {
                dispatch(Ev::CsvPicked(true, p));
            }
        }
        Modal::LoadCrx => {
            if let Some(p) = crate::pick_crx(MAIN.get()) {
                dispatch(Ev::CrxPicked(p));
            }
        }
        Modal::LoadUnpacked => {
            if let Some(p) = crate::pick_folder(MAIN.get(), tr("Choose extension folder")) {
                dispatch(Ev::UnpackedPicked(p));
            }
        }
        Modal::PackFolder => {
            if let Some(p) = crate::pick_folder(MAIN.get(), tr("Choose a folder to pack")) {
                dispatch(Ev::PackPicked(p));
            }
        }
        Modal::Msg(t) => unsafe {
            MessageBoxW(Some(MAIN.get()), &HSTRING::from(t), w!("Aura"), MB_OK | MB_ICONINFORMATION);
        },
        Modal::Private => {
            let r = std::env::current_exe().and_then(|e| {
                // Cửa sổ riêng tư dùng cài đặt của hồ sơ đã mở nó.
                let profile = APP.with(|a| a.borrow().as_ref().map(|a| a.current_profile())).unwrap_or_default();
                std::process::Command::new(e).arg("--private").arg(format!("--profile={profile}")).spawn()
            });
            if let Err(e) = r {
                run_modal(Modal::Msg(format!("{}\n\n{e}", tr("The private window could not be opened."))));
            }
        }
        Modal::PickThemeFile => {
            if let Some(p) = crate::pick_theme(MAIN.get()) {
                dispatch(Ev::ThemeImport(p));
            }
        }
        Modal::PickDownloadDir => {
            if let Some(p) = crate::pick_folder(MAIN.get(), lang::tr("Choose download folder")) {
                dispatch(Ev::DownloadDirPicked(p));
            }
        }
        Modal::Destroy => {
            let _ = unsafe { DestroyWindow(MAIN.get()) };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pintasan() {
        assert_eq!(map_key(VK_T.0, true, false, false), Some(Cmd::NewTab));
        assert_eq!(map_key(VK_T.0, true, true, false), Some(Cmd::Reopen));
        assert_eq!(map_key(VK_E.0, true, true, false), Some(Cmd::Burn));
        assert_eq!(map_key(VK_P.0, false, false, true), Some(Cmd::Pip));
        assert_eq!(map_key(VK_T.0, false, false, true), Some(Cmd::Translate));
        assert_eq!(map_key(0x39, true, false, false), Some(Cmd::TabN(8)));
        assert_eq!(map_key(VK_A.0, true, true, false), Some(Cmd::TabSearch));
        assert_eq!(map_key(VK_S.0, true, true, false), Some(Cmd::ShotRegion));
        assert_eq!(map_key(VK_L.0, true, true, false), Some(Cmd::SaveReading));
        assert_eq!(map_key(VK_G.0, true, true, false), Some(Cmd::GroupTab));
        assert_eq!(map_key(VK_D.0, true, true, false), Some(Cmd::CloseDuplicates));
        assert_eq!(map_key(VK_T.0, false, false, false), None);
        // AltGr (Ctrl+Alt) dùng để gõ, không phải phím tắt.
        assert_eq!(map_key(VK_D.0, true, false, true), None);
    }

    #[test]
    fn internal_page() {
        assert!(Page::from_url("madify://HISTORY/") == Page::History);
        assert!(Page::from_url("madify://pengaturan") == Page::Settings);
        assert!(Page::from_url("madify://ngawur") == Page::Home);
        assert!(Page::from_url("aura://settings") == Page::Settings);
        assert!(Page::from_url("AURA://HISTORY/") == Page::History);
        assert_eq!(internal_url("aura://downloads").as_deref(), Some("aura://downloads"));
        assert!(Page::from_url("aura://passwords") == Page::Passwords);
        assert!(Page::from_url("aura://mat-khau") == Page::Passwords);
        assert!(Page::from_url("aura://reading") == Page::Reading);
        assert!(Page::from_url("aura://doc-sau") == Page::Reading);
        assert_eq!(internal_url("https://example.com"), None);
        assert_eq!(cr(0x112233).0, 0x332211);
    }

    #[test]
    fn goi_y_google() {
        assert!(sugg_online_ok("nắng ấm"));
        assert!(sugg_online_ok("facebook"));
        assert!(!sugg_online_ok("@youtube nhạc"));
        assert!(!sugg_online_ok("!yt nhạc"));
        assert!(!sugg_online_ok("proxy:http://x"));
        assert!(!sugg_online_ok("dns:https://x"));
        assert!(!sugg_online_ok("facebook.com"));
        assert!(!sugg_online_ok("aura://settings"));
        assert!(!sugg_online_ok(""));
        assert_eq!(google_search_url("nắng ấm"), "https://www.google.com/search?q=n%E1%BA%AFng+%E1%BA%A5m");
        let base = vec![
            Sugg { url: google_search_url("nang"), title: "Tìm trên Google: nang".into(), sub: "Google".into(), fill: "nang".into(), kind: 0 },
            Sugg { url: "https://nang.example/".into(), title: "Nắng Studio".into(), sub: "https://nang.example/".into(), fill: "https://nang.example/".into(), kind: 1 },
        ];
        let results: Vec<(String, String)> = [
            ("nang", ""),               // trùng truy vấn/dòng đầu
            ("Nắng Studio", ""),        // trùng tiêu đề cục bộ (không dấu)
            ("nắng ấm xa dần", "Bài hát"),
            ("nắng ấm xa dần", ""),     // trùng nhau
            ("nang studio", ""),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let out = merge_google(base, "nang", &results);
        // "nang studio" cũng trùng tiêu đề cục bộ khi bỏ dấu, nên chỉ còn 1 dòng Google.
        assert_eq!(out.len(), 3);
        assert_eq!(out[2].kind, 4);
        assert_eq!(out[2].sub, "Bài hát");
        assert_eq!(out[2].fill, "nắng ấm xa dần");
        assert!(out[2].url.starts_with("https://www.google.com/search?q="));
        // Trần 9 dòng.
        let many: Vec<(String, String)> = (0..20).map(|i| (format!("goi y {i}"), String::new())).collect();
        assert_eq!(merge_google(vec![], "x", &many).len(), 9);
        assert_eq!(zoom_host("https://WWW.Example.com/a").as_deref(), Some("www.example.com"));
        assert_eq!(zoom_host("aura://home"), None);
    }

    #[test]
    fn mau_nen_tuy_chinh() {
        assert_eq!(parse_hex_color("#E9E4D8"), Some(0xe9e4d8));
        assert_eq!(parse_hex_color("171512"), Some(0x171512));
        assert_eq!(parse_hex_color("#abc"), Some(0xaabbcc));
        assert_eq!(parse_hex_color("#000000"), Some(0));
        assert_eq!(parse_hex_color("xanh"), None);
        assert_eq!(parse_hex_color("#12345"), None);
        // Nền sáng: chữ tối; nền tối/đen: chữ kem; thanh dùng đúng màu chọn.
        let light = colors_bg(0xdfe8dd);
        assert_eq!(light.bar, 0xdfe8dd);
        assert_eq!(light.text, 0x2a2114);
        let dark = colors_bg(0x10201c);
        assert_eq!(dark.bar, 0x10201c);
        assert_eq!(dark.text, 0xf7f3ea);
        assert_eq!(colors_bg(0).text, 0xf7f3ea);
        assert_eq!(colors_bg(0xffffff).text, 0x2a2114);
    }
}
