//! VietRemote - bộ gõ tiếng Việt dùng được khi điều khiển từ xa
//! (Chrome Remote Desktop, UltraViewer, TeamViewer, AnyDesk, RustDesk, RDP...).
//!
//! Chạy cùng một file exe trên CẢ HAI máy:
//!  * Máy bị điều khiển: ghép dấu từ phím do phần mềm remote gửi tới, kể cả phím "giả lập"
//!    (injected) mà EVKey/Unikey bỏ qua. Nhận cả 3 kiểu: mã phím (VK), scan code và chữ Unicode.
//!    Nếu máy khách đã tự gửi chữ có dấu thì tự nhường, không ghép chồng.
//!  * Máy điều khiển: khi cửa sổ remote đang được chọn, nuốt mọi phím rồi gửi lại phím thô
//!    (đã đánh dấu) để bộ gõ trên máy này không chen vào; máy bên kia tự ghép dấu.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod engine;
mod uia;
mod update;
mod win;

use engine::{common_prefix, is_vowel, Engine, Method};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{null, null_mut};
use win::*;

/// "VRMT": đánh dấu phím do chính app gửi
const TAG: usize = 0x5652_4D54;

const WM_TRAY: u32 = WM_APP + 1;
/// luồng đọc địa chỉ trang đã có kết quả
const WM_URL: u32 = WM_APP + 2;
/// luồng kiểm tra/tải bản mới đã xong
const WM_UPDATE: u32 = WM_APP + 3;
/// người dùng bấm vào thông báo ở khay
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const TIMER_ID: usize = 1;
/// kiểm tra bản mới mỗi ngày, lần đầu sau khi mở 1 phút
const UPDATE_EVERY_SECS: u64 = 24 * 3600;
const UPDATE_FIRST_DELAY_MS: u64 = 60_000;
const YIELD_MS: u64 = 60_000;

const ID_HEADER: usize = 1;
const ID_ENABLED: usize = 2;
const ID_TELEX: usize = 3;
const ID_VNI: usize = 4;
const ID_TONE_OLD: usize = 5;
const ID_TONE_NEW: usize = 6;
const ID_FORWARD: usize = 7;
const ID_MARK: usize = 8;
const ID_LOG: usize = 9;
const ID_STARTUP: usize = 10;
const ID_EXIT: usize = 11;
const ID_AUTOCAP: usize = 12;
const ID_RESTORE: usize = 13;
const ID_MACRO: usize = 14;
const ID_EDIT_MACRO: usize = 15;
const ID_PER_APP: usize = 16;
const ID_FIX_SUGGEST: usize = 17;
const ID_INSTALL_UPDATE: usize = 18;
const ID_CHECK_UPDATE: usize = 19;
const ID_AUTO_UPDATE: usize = 20;
const ID_OPEN_RELEASES: usize = 21;

const MACRO_FILE_DEFAULT: &str = "\
# Bảng gõ tắt của VietRemote
# Mỗi dòng một mục:  chữ tắt = nội dung
# Gõ chữ tắt rồi nhấn dấu cách, Enter hoặc dấu câu để thay.
# Viết hoa chữ tắt thì nội dung viết hoa theo: Ko -> Không, KO -> KHÔNG
# Lưu file là VietRemote tự cập nhật, không cần mở lại. Dòng bắt đầu bằng # bị bỏ qua.

ko = không
dc = được
bn = bao nhiêu
mn = mọi người
ntn = như thế nào
tks = cảm ơn
vn = Việt Nam
hn = Hà Nội
hcm = Hồ Chí Minh
";

const REG_PATH: &str = r"Software\VietRemote";
const RUN_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

const DEFAULT_VIEWER_PROCS: &[&str] = &[
    "teamviewer", "ultraviewer", "anydesk", "rustdesk", "mstsc", "msrdc", "vncviewer", "tvnviewer", "parsecd",
    "strwinclt", "screenconnect.windowsclient", "supremo", "aa_v3", "nxplayer",
];
const DEFAULT_VIEWER_TITLES: &[&str] = &["remote desktop", "điều khiển từ xa"];
const BROWSERS: &[&str] = &["chrome", "msedge", "brave", "opera", "firefox", "browser", "vivaldi", "coccoc"];
const OTHER_IMES: &[&str] = &["evkey", "unikey", "openkey", "vietkey", "labankey", "gotiengviet"];
const SHELL_CLASSES: &[&str] =
    &["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Off,
    Viet,
    Yield,
    Forward,
}

enum Action {
    Pass,
    Swallow,
    /// Gửi inputs; swallow = nuốt phím gốc; up_key = phím cần nuốt luôn lúc nhả
    Send { inputs: Vec<INPUT>, swallow: bool, up_key: Option<u32> },
}

enum MarkAction {
    None,
    Add { title: bool, key: String },
    Remove { title: bool, key: String },
}

struct App {
    hwnd: HWND,
    kb_hook: HANDLE,
    ms_hook: HANDLE,
    icon: HANDLE,
    taskbar_created: u32,
    my_pid: u32,

    engine: Engine,
    enabled: bool,
    forward_in_viewer: bool,
    combo_armed: bool,
    swallowed_ups: HashSet<u32>,

    // tiện ích
    auto_cap: bool,
    restore: bool,
    macro_on: bool,
    per_app: bool,
    fix_suggest: bool,
    /// tên tiến trình (chữ thường) -> bật tiếng Việt?
    app_modes: HashMap<String, bool>,
    /// chữ cái tiếp theo sẽ được viết hoa (đầu câu)
    cap_next: bool,
    /// vừa gõ . ! ? (chờ dấu cách)
    after_punct: bool,
    macros: HashMap<String, String>,
    macro_mtime: Option<std::time::SystemTime>,
    last_macro_check: u64,

    // phím bổ trợ tại thời điểm của sự kiện đang xử lý
    shift_l: bool,
    shift_r: bool,
    ctrl_l: bool,
    ctrl_r: bool,
    alt_l: bool,
    alt_r: bool,
    win_l: bool,
    win_r: bool,
    caps: bool,
    caps_held: bool,

    // nhường bộ gõ máy khách
    yield_active: bool,
    yield_until: u64,
    yield_notice: bool,
    other_ime_notice: bool,
    last_yield_balloon: Option<u64>,
    last_other_balloon: Option<u64>,

    // cửa sổ đang được chọn
    fg_hwnd: HWND,
    fg_proc: String,
    fg_title: String,
    fg_is_viewer: bool,
    need_rehook: bool,
    last_rehook: u64,
    ext_proc: String,
    ext_title: String,
    user_procs: Vec<String>,
    user_titles: Vec<String>,
    proc_cache: HashMap<u32, String>,
    mark_action: MarkAction,

    // log chẩn đoán
    log: Option<Vec<String>>,
    log_until: u64,
    log_seconds: u64,
    log_path: Option<String>,

    shown_mode: Option<Mode>,
    tray_tip: String,
    mark_text: String,

    // đọc địa chỉ trang trình duyệt (luồng phụ)
    url_tx: Option<std::sync::mpsc::Sender<(HWND, String)>>,
    url_rx: Option<std::sync::mpsc::Receiver<uia::UrlResult>>,
    /// cửa sổ -> (tiêu đề lúc kiểm tra, là phiên Chrome Remote Desktop?)
    url_checked: HashMap<HWND, (String, bool)>,
    ext_hwnd: HWND,

    // tự cập nhật
    auto_update: bool,
    update_tx: std::sync::mpsc::Sender<update::Msg>,
    update_rx: std::sync::mpsc::Receiver<update::Msg>,
    update_busy: bool,
    update_available: Option<update::Release>,
    /// thời điểm (now_ms) sẽ tự kiểm tra lần tới
    next_update_check: u64,
    /// thông báo đang hiện là thông báo có bản mới (bấm vào để cập nhật)
    balloon_is_update: std::cell::Cell<bool>,
    /// phiên bản đã báo (không báo lại trong cùng một lần chạy)
    notified_version: String,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Chạy f với App nếu đang không bị mượn (an toàn khi hook bị gọi lồng nhau).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Được bản cũ mở lại sau khi tự cập nhật: chờ bản cũ thoát hẳn (tối đa 15 giây)
    let after_update = args.iter().any(|a| a == "--after-update");
    let name = wide("VietRemote_SingleInstance");
    unsafe {
        for _ in 0..60 {
            let m = CreateMutexW(null(), 1, name.as_ptr());
            if !after_update || GetLastError() != ERROR_ALREADY_EXISTS {
                break;
            }
            CloseHandle(m);
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            MessageBoxW(
                0,
                wide("VietRemote đang chạy rồi (xem icon ở khay hệ thống).").as_ptr(),
                wide("VietRemote").as_ptr(),
                MB_ICONINFORMATION,
            );
            return;
        }
    }

    set_dpi_awareness();
    let hwnd = create_window();
    let mut app = App::new(hwnd);
    let (url_tx, url_rx) = uia::start_worker(hwnd, WM_URL);
    app.url_tx = Some(url_tx);
    app.url_rx = Some(url_rx);
    app.load_settings();
    app.reload_macros(true);
    app.sync_modifiers();
    update::cleanup_in_background();

    if let Some(i) = args.iter().position(|a| a == "--log") {
        if let Some(s) = args.get(i + 1).and_then(|s| s.parse().ok()) {
            app.log_seconds = s;
        }
        app.log_path = args.get(i + 2).cloned();
    }
    let start_log = args.iter().any(|a| a == "--log");

    APP.with(|a| *a.borrow_mut() = Some(app));

    unsafe {
        let hmod = GetModuleHandleW(null());
        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, kb_proc, hmod, 0);
        let ms = SetWindowsHookExW(WH_MOUSE_LL, ms_proc, hmod, 0);
        if kb == 0 {
            MessageBoxW(
                0,
                wide(&format!("Không cài được keyboard hook (lỗi {}).", GetLastError())).as_ptr(),
                wide("VietRemote").as_ptr(),
                0,
            );
        }
        SetTimer(hwnd, TIMER_ID, 250, null());
        with_app(|a| {
            a.kb_hook = kb;
            a.ms_hook = ms;
            a.update_ui(true);
            a.tray(NIM_ADD);
            if start_log {
                a.start_log();
            }
            let others = running_other_imes();
            if after_update {
                a.balloon(
                    &format!("Đã cập nhật lên bản {}", update::CURRENT),
                    "VietRemote đã tự khởi động lại với bản mới. Cài đặt và bảng gõ tắt giữ nguyên.",
                );
            } else if !others.is_empty() {
                a.balloon(
                    &format!("Đang có bộ gõ khác: {others}"),
                    "Trên máy BỊ điều khiển nên thoát nó. Trên máy điều khiển có thể giữ, VietRemote sẽ chặn nó ở cửa sổ remote.",
                );
            }
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    with_app(|a| a.shutdown());
}

fn create_window() -> HWND {
    let class = wide("VietRemoteWindow");
    unsafe {
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            0,
            class.as_ptr(),
            wide("VietRemote").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            GetModuleHandleW(null()),
            null(),
        )
    }
}

// =====================================================================
// Hook
// =====================================================================

unsafe extern "system" fn kb_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = *(lp as *const KBDLLHOOKSTRUCT);
        let swallow = catch_unwind(AssertUnwindSafe(|| {
            let own = k.dwExtraInfo == TAG;
            with_app(|a| a.log_key(&k, own));
            if own {
                return false;
            }
            // Không giữ App trong lúc SendInput: Windows gọi lại hook (lồng nhau) cho phím mình gửi.
            match with_app(|a| a.handle_key(&k)).unwrap_or(Action::Pass) {
                Action::Pass => false,
                Action::Swallow => true,
                Action::Send { inputs, swallow, up_key } => {
                    if send(&inputs) {
                        if let Some(u) = up_key {
                            with_app(|a| a.swallowed_ups.insert(u));
                        }
                        swallow
                    } else {
                        // không gửi được (vd cửa sổ quyền Admin): để phím gốc đi qua
                        with_app(|a| a.engine.reset());
                        false
                    }
                }
            }
        }));
        if matches!(swallow, Ok(true)) {
            return 1;
        }
    }
    CallNextHookEx(0, code, wp, lp)
}

unsafe extern "system" fn ms_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wp as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        with_app(|a| {
            a.engine.reset();
            a.combo_armed = false;
            a.cap_next = false;
            a.after_punct = false;
        });
    }
    CallNextHookEx(0, code, wp, lp)
}

fn send(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    let n = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    n as usize == inputs.len()
}

fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        u: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
    }
}

fn reinject_input(k: &KBDLLHOOKSTRUCT) -> INPUT {
    let up = if k.flags & LLKHF_UP != 0 { KEYEVENTF_KEYUP } else { 0 };
    if k.vkCode == VK_PACKET {
        key_input(0, k.scanCode as u16, KEYEVENTF_UNICODE | up)
    } else {
        let ext = if k.flags & LLKHF_EXTENDED != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 };
        key_input(k.vkCode as u16, k.scanCode as u16, ext | up)
    }
}

/// Ký tự vô hình dùng để xoá phần gợi ý đang bôi đen (thanh địa chỉ, Excel, hộp Run...)
const SUGGEST_BREAKER: u16 = 0x202F;

/// Xoá `backspaces` ký tự rồi gõ `text`.
/// fix_suggest: nếu ô nhập đang tự điền gợi ý (phần bôi đen sau con trỏ), Backspace chỉ xoá phần
/// gợi ý đó chứ không xoá chữ. Gõ trước một ký tự vô hình để thay phần bôi đen, rồi xoá thêm 1 lần.
fn text_inputs(backspaces: usize, text: &[char], fix_suggest: bool) -> Vec<INPUT> {
    let mut v = Vec::new();
    let mut backspaces = backspaces;
    if fix_suggest && backspaces > 0 {
        v.push(key_input(0, SUGGEST_BREAKER, KEYEVENTF_UNICODE));
        v.push(key_input(0, SUGGEST_BREAKER, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        backspaces += 1;
    }
    for _ in 0..backspaces {
        v.push(key_input(VK_BACK as u16, 0x0E, 0));
        v.push(key_input(VK_BACK as u16, 0x0E, KEYEVENTF_KEYUP));
    }
    let mut buf = [0u16; 2];
    for c in text {
        for &u in c.encode_utf16(&mut buf).iter() {
            v.push(key_input(0, u, KEYEVENTF_UNICODE));
            v.push(key_input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
    v
}

fn is_down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

fn is_modifier_or_lock(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C | 0x14 | 0x90 | 0x91)
}

fn is_viet_letter(c: char) -> bool {
    is_vowel(c) || c == 'đ' || c == 'Đ'
}

// =====================================================================
// Cửa sổ ẩn: khay hệ thống, timer, menu
// =====================================================================

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = catch_unwind(AssertUnwindSafe(|| match msg {
        WM_TIMER => {
            with_app(|a| a.on_timer());
            Some(0)
        }
        WM_URL => {
            with_app(|a| a.on_url_results());
            Some(0)
        }
        WM_UPDATE => {
            with_app(|a| a.on_update_results());
            Some(0)
        }
        WM_TRAY => {
            match lp as u32 {
                WM_LBUTTONUP => {
                    with_app(|a| a.set_enabled(!a.enabled));
                }
                NIN_BALLOONUSERCLICK => {
                    with_app(|a| {
                        if a.balloon_is_update.get() {
                            a.install_update();
                        }
                    });
                }
                WM_RBUTTONUP => show_menu(hwnd),
                _ => {}
            }
            Some(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            Some(0)
        }
        _ => {
            // Explorer khởi động lại: thêm lại icon
            if with_app(|a| a.taskbar_created != 0 && msg == a.taskbar_created) == Some(true) {
                with_app(|a| {
                    a.tray(NIM_ADD);
                    a.update_ui(true);
                });
                Some(0)
            } else {
                None
            }
        }
    }));
    match r {
        Ok(Some(v)) => v,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn show_menu(hwnd: HWND) {
    // Không giữ App trong lúc menu mở: hook bàn phím vẫn chạy trong vòng lặp của menu.
    apply_menu_theme(hwnd);
    let Some(menu) = with_app(|a| a.build_menu()) else { return };
    let cmd = unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as usize
    };
    if cmd == ID_EXIT {
        unsafe { DestroyWindow(hwnd) };
        return;
    }
    with_app(|a| a.on_command(cmd));
}

impl App {
    fn new(hwnd: HWND) -> App {
        let (update_tx, update_rx) = std::sync::mpsc::channel();
        App {
            hwnd,
            kb_hook: 0,
            ms_hook: 0,
            icon: 0,
            taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
            my_pid: unsafe { GetCurrentProcessId() },
            engine: Engine::new(),
            enabled: true,
            forward_in_viewer: true,
            combo_armed: false,
            swallowed_ups: HashSet::new(),
            auto_cap: true,
            restore: true,
            macro_on: true,
            per_app: false,
            fix_suggest: true,
            app_modes: HashMap::new(),
            cap_next: false,
            after_punct: false,
            macros: HashMap::new(),
            macro_mtime: None,
            last_macro_check: 0,
            shift_l: false,
            shift_r: false,
            ctrl_l: false,
            ctrl_r: false,
            alt_l: false,
            alt_r: false,
            win_l: false,
            win_r: false,
            caps: false,
            caps_held: false,
            yield_active: false,
            yield_until: 0,
            yield_notice: false,
            other_ime_notice: false,
            last_yield_balloon: None,
            last_other_balloon: None,
            fg_hwnd: 0,
            fg_proc: String::new(),
            fg_title: String::new(),
            fg_is_viewer: false,
            need_rehook: false,
            last_rehook: 0,
            ext_proc: String::new(),
            ext_title: String::new(),
            user_procs: Vec::new(),
            user_titles: Vec::new(),
            proc_cache: HashMap::new(),
            mark_action: MarkAction::None,
            log: None,
            log_until: 0,
            log_seconds: 60,
            log_path: None,
            shown_mode: None,
            tray_tip: "VietRemote".into(),
            mark_text: String::new(),
            url_tx: None,
            url_rx: None,
            url_checked: HashMap::new(),
            ext_hwnd: 0,
            auto_update: true,
            update_tx,
            update_rx,
            update_busy: false,
            update_available: None,
            next_update_check: now_ms() + UPDATE_FIRST_DELAY_MS,
            balloon_is_update: std::cell::Cell::new(false),
            notified_version: String::new(),
        }
    }

    // ---------------- Bàn phím ----------------

    fn shift(&self) -> bool {
        self.shift_l || self.shift_r
    }
    fn ctrl(&self) -> bool {
        self.ctrl_l || self.ctrl_r
    }
    fn alt(&self) -> bool {
        self.alt_l || self.alt_r
    }
    fn win(&self) -> bool {
        self.win_l || self.win_r
    }

    fn sync_modifiers(&mut self) {
        self.shift_l = is_down(0xA0);
        self.shift_r = is_down(0xA1);
        self.ctrl_l = is_down(0xA2);
        self.ctrl_r = is_down(0xA3);
        self.alt_l = is_down(0xA4);
        self.alt_r = is_down(0xA5);
        self.win_l = is_down(0x5B);
        self.win_r = is_down(0x5C);
        self.caps = unsafe { GetKeyState(VK_CAPITAL) } & 1 != 0;
    }

    fn track_key(&mut self, vk: u32, up: bool) {
        let d = !up;
        match vk {
            0x10 | 0xA0 => self.shift_l = d,
            0xA1 => self.shift_r = d,
            0x11 | 0xA2 => self.ctrl_l = d,
            0xA3 => self.ctrl_r = d,
            0x12 | 0xA4 => self.alt_l = d,
            0xA5 => self.alt_r = d,
            0x5B => self.win_l = d,
            0x5C => self.win_r = d,
            0x14 => {
                if d && !self.caps_held {
                    self.caps = !self.caps;
                }
                self.caps_held = d;
            }
            _ => {}
        }
    }

    fn handle_key(&mut self, k: &KBDLLHOOKSTRUCT) -> Action {
        let vk = k.vkCode;
        let up = k.flags & LLKHF_UP != 0;
        let injected = k.flags & LLKHF_INJECTED != 0;
        let now = now_ms();

        self.sync_modifiers();
        self.track_key(vk, up);

        // Ctrl+Shift (nhấn rồi thả, không kèm phím khác) = bật/tắt tiếng Việt
        let is_ctrl = matches!(vk, 0x11 | 0xA2 | 0xA3);
        let is_shift = matches!(vk, 0x10 | 0xA0 | 0xA1);
        if up {
            if (is_ctrl || is_shift) && self.combo_armed {
                self.combo_armed = false;
                self.set_enabled(!self.enabled);
            }
        } else if is_ctrl || is_shift {
            if (is_ctrl && self.shift()) || (is_shift && self.ctrl()) {
                self.combo_armed = true;
            }
        } else {
            self.combo_armed = false;
        }

        self.update_foreground();

        // --- Máy điều khiển: cửa sổ remote đang được chọn -> chuyển tiếp phím thô ---
        if self.fg_is_viewer && self.forward_in_viewer {
            if injected && (vk == VK_PACKET || vk == VK_BACK) {
                self.other_ime_notice = true;
            }
            return Action::Send { inputs: vec![reinject_input(k)], swallow: true, up_key: None };
        }

        // Một số phần mềm remote gửi chữ dưới dạng Unicode (VK_PACKET) thay vì phím thật.
        let packet = vk == VK_PACKET;
        let pch = if packet { char::from_u32(k.scanCode).unwrap_or('\0') } else { '\0' };
        let ascii_packet = packet && pch.is_ascii();

        // --- Máy bị điều khiển: máy khách đã tự gửi chữ có dấu -> nhường ---
        if packet && !ascii_packet && self.enabled && is_viet_letter(pch) {
            if !self.yield_active {
                self.yield_notice = true;
            }
            self.yield_active = true;
            self.yield_until = now + YIELD_MS;
            self.engine.reset();
        }
        if self.yield_active && now > self.yield_until {
            self.yield_active = false;
        }

        let up_key = if packet { 0x10000 | k.scanCode } else { vk };
        if up {
            return if self.swallowed_ups.remove(&up_key) { Action::Swallow } else { Action::Pass };
        }
        if !self.enabled || self.yield_active || is_modifier_or_lock(vk) {
            return Action::Pass;
        }
        if self.ctrl() || self.alt() || self.win() {
            self.engine.reset();
            self.cap_next = false;
            self.after_punct = false;
            return Action::Pass;
        }

        let vni = self.engine.method == Method::Vni;
        let ch = if ascii_packet {
            (pch.is_ascii_alphabetic() || (vni && pch.is_ascii_digit())).then_some(pch)
        } else if (0x41..=0x5A).contains(&vk) {
            char::from_u32(if self.shift() ^ self.caps { vk } else { vk + 32 })
        } else if vni && !self.shift() && (0x30..=0x39).contains(&vk) {
            char::from_u32(vk)
        } else if vni && (0x60..=0x69).contains(&vk) {
            char::from_u32('0' as u32 + vk - 0x60)
        } else {
            None
        };

        let Some(typed) = ch else {
            let sep = if ascii_packet { Some(pch) } else { separator_char(vk, self.shift()) };
            return self.end_word(k, sep);
        };

        // Viết hoa chữ cái đầu câu
        let ch = if self.auto_cap && self.cap_next && self.engine.word().is_empty() && typed.is_ascii_lowercase() {
            typed.to_ascii_uppercase()
        } else {
            typed
        };
        self.cap_next = false;
        self.after_punct = false;

        let before = self.engine.word().to_vec();
        let after = self.engine.process(ch);
        if ch == typed && after.len() == before.len() + 1 && after.starts_with(&before) && after[before.len()] == ch {
            return Action::Pass; // không biến đổi: để phím gốc đi qua
        }
        let p = common_prefix(&before, &after);
        let inputs = text_inputs(before.len() - p, &after[p..], self.fix_suggest);
        if inputs.is_empty() {
            self.swallowed_ups.insert(up_key);
            return Action::Swallow;
        }
        Action::Send { inputs, swallow: true, up_key: Some(up_key) }
    }

    /// Phím không phải chữ: kết thúc từ (gõ tắt, khôi phục từ), cập nhật trạng thái đầu câu.
    fn end_word(&mut self, k: &KBDLLHOOKSTRUCT, sep: Option<char>) -> Action {
        if k.vkCode == VK_BACK {
            self.engine.backspace();
            self.cap_next = false;
            self.after_punct = false;
            return Action::Pass;
        }

        let boundary = matches!(sep, Some(' ' | '\n' | '\t' | '.' | ',' | ';' | ':' | '!' | '?' | ')' | '"'));
        let replacement = if boundary {
            let macros = (self.macro_on && !self.macros.is_empty()).then_some(&self.macros);
            self.engine.word_end(macros, self.restore)
        } else {
            None
        };
        let before = self.engine.word().to_vec();
        self.engine.reset();

        match sep {
            Some('.' | '!' | '?') => {
                self.after_punct = true;
                self.cap_next = false;
            }
            Some(' ' | '\t') => {
                if self.after_punct {
                    self.cap_next = true;
                }
                self.after_punct = false;
            }
            Some('\n') => {
                self.cap_next = true;
                self.after_punct = false;
            }
            _ => {
                self.cap_next = false;
                self.after_punct = false;
            }
        }

        let Some(rep) = replacement else { return Action::Pass };
        // Thay từ rồi gửi lại chính phím vừa nhấn, cùng một lần SendInput để giữ đúng thứ tự
        let p = common_prefix(&before, &rep);
        let mut inputs = text_inputs(before.len() - p, &rep[p..], self.fix_suggest);
        inputs.push(reinject_input(k));
        Action::Send { inputs, swallow: true, up_key: None }
    }

    // ---------------- Nhận diện cửa sổ remote ----------------

    fn update_foreground(&mut self) {
        let h = unsafe { GetForegroundWindow() };
        let title = window_title(h);
        if h == self.fg_hwnd && title == self.fg_title {
            return;
        }
        let new_window = h != self.fg_hwnd;
        if new_window {
            self.fg_hwnd = h;
            self.fg_proc = self.process_name_of(h);
            // Chỉ đổi cửa sổ mới xoá từ đang gõ; đổi tiêu đề (vd Notepad thêm dấu *) thì không
            self.engine.reset();
            self.cap_next = false;
            self.after_punct = false;
        }
        self.fg_title = title;

        // Trình duyệt: hỏi luồng phụ địa chỉ trang (nhận ra tab Chrome Remote Desktop chỉ có tên máy)
        if is_browser(&self.fg_proc)
            && self.url_checked.get(&h).is_none_or(|(t, _)| *t != self.fg_title)
        {
            if let Some(tx) = &self.url_tx {
                let _ = tx.send((h, self.fg_title.clone()));
            }
        }
        self.refresh_viewer();

        // explorer (desktop, File Explorer) không bao giờ là cửa sổ remote
        if !self.is_shell_or_self(h) && !self.fg_proc.is_empty() && !self.fg_proc.eq_ignore_ascii_case("explorer") {
            self.ext_hwnd = h;
            self.ext_proc = self.fg_proc.clone();
            self.ext_title = self.fg_title.clone();
            // Nhớ Việt/Anh theo ứng dụng
            if new_window && self.per_app && !self.fg_is_viewer {
                if let Some(&on) = self.app_modes.get(&self.fg_proc.to_lowercase()) {
                    if on != self.enabled {
                        self.enabled = on;
                        self.yield_active = false;
                        self.update_ui(true);
                    }
                }
            }
        }
    }

    /// Tính lại cửa sổ đang chọn có phải cửa sổ remote không
    fn refresh_viewer(&mut self) {
        let was = self.fg_is_viewer;
        self.fg_is_viewer = self.is_viewer(self.fg_hwnd, &self.fg_proc, &self.fg_title);
        if self.fg_is_viewer && !was {
            self.need_rehook = true;
            self.engine.reset();
            avoid_vietnamese_layout(self.fg_hwnd);
        }
        if self.fg_is_viewer != was {
            self.update_ui(false);
        }
    }

    /// Kết quả đọc địa chỉ trang từ luồng phụ
    fn on_url_results(&mut self) {
        let Some(rx) = &self.url_rx else { return };
        let results: Vec<uia::UrlResult> = rx.try_iter().collect();
        for (h, title, url) in results {
            if self.url_checked.len() > 200 {
                self.url_checked.clear();
            }
            self.url_checked.insert(h, (title, uia::is_remote_session_url(&url)));
        }
        self.refresh_viewer();
    }

    fn is_viewer(&self, hwnd: HWND, proc: &str, title: &str) -> bool {
        let p = proc.to_lowercase();
        if p.is_empty() {
            return false;
        }
        if self.user_procs.contains(&p) || builtin_viewer_proc(&p) {
            return true;
        }
        if !is_browser(&p) {
            return false;
        }
        // tab đang mở phiên Chrome Remote Desktop (đã kiểm tra địa chỉ với đúng tiêu đề này)
        if hwnd != 0 && self.url_checked.get(&hwnd).is_some_and(|(t, crd)| *crd && t == title) {
            return true;
        }
        let t = title.to_lowercase();
        DEFAULT_VIEWER_TITLES.iter().any(|x| t.contains(x))
            || self.user_titles.iter().any(|x| !x.is_empty() && t.contains(x.as_str()))
    }

    fn process_name_of(&mut self, h: HWND) -> String {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == self.my_pid {
            return "vietremote".into();
        }
        if let Some(n) = self.proc_cache.get(&pid) {
            return n.clone();
        }
        let name = process_name(pid);
        if self.proc_cache.len() > 300 {
            self.proc_cache.clear();
        }
        self.proc_cache.insert(pid, name.clone());
        name
    }

    fn is_shell_or_self(&self, h: HWND) -> bool {
        if h == 0 {
            return true;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == self.my_pid {
            return true;
        }
        let mut buf = [0u16; 128];
        unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
        SHELL_CLASSES.contains(&from_wide(&buf).as_str())
    }

    fn rehook(&mut self) {
        // Hook cài sau được gọi trước: cài lại để đứng trước bộ gõ khác trong chuỗi hook.
        unsafe {
            let nh = SetWindowsHookExW(WH_KEYBOARD_LL, kb_proc, GetModuleHandleW(null()), 0);
            if nh != 0 {
                let old = self.kb_hook;
                self.kb_hook = nh;
                if old != 0 {
                    UnhookWindowsHookEx(old);
                }
            }
        }
        self.need_rehook = false;
        self.last_rehook = now_ms();
    }

    // ---------------- Timer, khay ----------------

    fn on_timer(&mut self) {
        self.update_foreground();
        let now = now_ms();
        if self.fg_is_viewer && self.forward_in_viewer && (self.need_rehook || now - self.last_rehook > 3000) {
            self.rehook();
        }
        if self.yield_active && now > self.yield_until {
            self.yield_active = false;
        }
        let recent = |t: Option<u64>| t.is_some_and(|t| now - t < 5 * 60_000);

        if std::mem::take(&mut self.yield_notice) && !recent(self.last_yield_balloon) {
            self.last_yield_balloon = Some(now);
            let others = running_other_imes();
            let from = if others.is_empty() { "từ máy điều khiển".to_string() } else { others };
            self.balloon(
                "Nhường bộ gõ khác 60 giây",
                &format!("Phát hiện chữ có dấu được gửi sẵn ({from}). VietRemote tạm không ghép dấu để tránh gõ chồng."),
            );
        }
        if std::mem::take(&mut self.other_ime_notice) && !recent(self.last_other_balloon) {
            self.last_other_balloon = Some(now);
            let others = running_other_imes();
            let who = if others.is_empty() { "Một bộ gõ".to_string() } else { others };
            self.balloon(
                "Bộ gõ khác vẫn chen vào cửa sổ remote",
                &format!(
                    "{who} vẫn gửi chữ có dấu vào {}. Hãy chuyển nó sang E (tiếng Anh) hoặc cho nó bỏ qua ứng dụng này.",
                    self.fg_proc
                ),
            );
        }
        if self.log.is_some() && now > self.log_until {
            self.flush_log();
        }
        if self.macro_on && now - self.last_macro_check > 2000 {
            self.last_macro_check = now;
            self.reload_macros(false);
        }
        if self.auto_update && !self.update_busy && now >= self.next_update_check {
            self.next_update_check = now + UPDATE_EVERY_SECS * 1000;
            self.check_update(false);
        }
        self.update_ui(false);
    }

    // ---------------- Tự cập nhật ----------------

    fn check_update(&mut self, manual: bool) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        if let Some(k) = RegKey::create(REG_PATH) {
            k.set_dword("LastUpdateCheck", unix_secs() as u32);
        }
        update::spawn_check(self.update_tx.clone(), self.hwnd, WM_UPDATE, manual);
    }

    fn install_update(&mut self) {
        let Some(rel) = self.update_available.clone() else { return };
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.balloon(&format!("Đang tải bản {}…", rel.version), "VietRemote sẽ tự khởi động lại khi tải xong.");
        update::spawn_install(rel, self.update_tx.clone(), self.hwnd, WM_UPDATE);
    }

    fn on_update_results(&mut self) {
        while let Ok(msg) = self.update_rx.try_recv() {
            self.update_busy = false;
            match msg {
                update::Msg::Checked { manual, result: Ok(Some(rel)) } => {
                    let first = self.notified_version != rel.version;
                    self.notified_version = rel.version.clone();
                    self.update_available = Some(rel.clone());
                    if manual || first {
                        self.balloon(
                            &format!("Có bản mới: VietRemote {}", rel.version),
                            &format!(
                                "Bạn đang dùng bản {}. Bấm vào đây (hoặc chuột phải icon -> Cập nhật) để cập nhật.",
                                update::CURRENT
                            ),
                        );
                        self.balloon_is_update.set(true);
                    }
                }
                update::Msg::Checked { manual, result: Ok(None) } => {
                    self.update_available = None;
                    if manual {
                        self.balloon("Bạn đang dùng bản mới nhất", &format!("VietRemote {}", update::CURRENT));
                    }
                }
                update::Msg::Checked { manual, result: Err(e) } => {
                    if manual {
                        self.balloon("Không kiểm tra được bản mới", &e);
                    }
                }
                update::Msg::Installed(Ok(exe)) => {
                    let started = std::process::Command::new(&exe).arg("--after-update").spawn().is_ok();
                    if started {
                        // thoát để bản mới (đang chờ) chạy thay
                        unsafe { DestroyWindow(self.hwnd) };
                        return;
                    }
                    self.balloon("Đã tải bản mới", "Không tự mở lại được. Hãy thoát và mở lại VietRemote.");
                }
                update::Msg::Installed(Err(e)) => {
                    self.balloon("Cập nhật không thành công", &e);
                }
            }
        }
    }

    fn current_mode(&self) -> Mode {
        if self.fg_is_viewer && self.forward_in_viewer {
            Mode::Forward
        } else if !self.enabled {
            Mode::Off
        } else if self.yield_active {
            Mode::Yield
        } else {
            Mode::Viet
        }
    }

    fn update_ui(&mut self, force: bool) {
        let mode = self.current_mode();
        if !force && self.shown_mode == Some(mode) {
            return;
        }
        self.shown_mode = Some(mode);
        let method = if self.engine.method == Method::Telex { "Telex" } else { "VNI" };
        // màu dạng 0x00BBGGRR
        let (letter, color, tip) = match mode {
            Mode::Forward => ("R", 0x00EB_6325, "chuyển tiếp phím sang máy remote".to_string()),
            Mode::Yield => ("V", 0x000C_89E8, "nhường bộ gõ máy khách".to_string()),
            Mode::Viet => ("V", 0x002F_2FD3, format!("Tiếng Việt ({method})")),
            Mode::Off => ("E", 0x0080_726B, "Tiếng Anh".to_string()),
        };
        let new_icon = make_icon(letter, color);
        let old = std::mem::replace(&mut self.icon, new_icon);
        self.tray_tip = format!("VietRemote: {tip}");
        self.tray(NIM_MODIFY);
        if old != 0 {
            unsafe { DestroyIcon(old) };
        }
    }

    fn tray(&self, op: u32) {
        let mut nid = self.nid();
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.icon;
        copy_wide(&mut nid.szTip, &self.tray_tip);
        unsafe { Shell_NotifyIconW(op, &nid) };
    }

    fn nid(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid
    }

    fn balloon(&self, title: &str, text: &str) {
        let mut nid = self.nid();
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        nid.uTimeoutOrVersion = 6000;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        self.balloon_is_update.set(false);
    }

    fn header_text(&self) -> String {
        let method = if self.engine.method == Method::Telex { "Telex" } else { "VNI" };
        match self.current_mode() {
            Mode::Viet => format!("VietRemote  ·  Tiếng Việt ({method})"),
            Mode::Off => "VietRemote  ·  Tiếng Anh".into(),
            Mode::Yield => "VietRemote  ·  Đang nhường bộ gõ máy khách".into(),
            Mode::Forward => "VietRemote  ·  Đang chuyển tiếp phím".into(),
        }
    }

    fn build_menu(&mut self) -> HANDLE {
        self.prepare_mark();
        let telex = self.engine.method == Method::Telex;
        let new_tone = self.engine.new_tone_style;
        unsafe {
            let add = |menu: HANDLE, id: usize, text: &str, checked: bool, enabled: bool| {
                let mut f = MF_STRING;
                if checked {
                    f |= MF_CHECKED;
                }
                if !enabled {
                    f |= MF_GRAYED;
                }
                AppendMenuW(menu, f, id, wide(text).as_ptr());
            };
            let sep = |menu: HANDLE| {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            };
            let sub = |menu: HANDLE, child: HANDLE, text: &str| {
                AppendMenuW(menu, MF_POPUP, child as usize, wide(text).as_ptr());
            };
            let radio = |menu: HANDLE, first: usize, last: usize, on: usize| {
                CheckMenuRadioItem(menu, first as u32, last as u32, on as u32, MF_BYCOMMAND);
            };

            let m = CreatePopupMenu();
            add(m, ID_HEADER, &self.header_text(), false, true);
            SetMenuDefaultItem(m, ID_HEADER as u32, 0); // chữ đậm
            sep(m);
            if let Some(rel) = &self.update_available {
                let text = if self.update_busy {
                    format!("Đang tải bản {}…", rel.version)
                } else {
                    format!("Cập nhật lên bản {}", rel.version)
                };
                add(m, ID_INSTALL_UPDATE, &text, false, !self.update_busy);
                sep(m);
            }
            add(m, ID_ENABLED, "Bật tiếng Việt\tCtrl+Shift", self.enabled, true);

            let method = CreatePopupMenu();
            add(method, ID_TELEX, "Telex", false, true);
            add(method, ID_VNI, "VNI", false, true);
            radio(method, ID_TELEX, ID_VNI, if telex { ID_TELEX } else { ID_VNI });
            sub(m, method, &format!("Kiểu gõ\t{}", if telex { "Telex" } else { "VNI" }));

            let tone = CreatePopupMenu();
            add(tone, ID_TONE_OLD, "Kiểu cũ\tòa, úy", false, true);
            add(tone, ID_TONE_NEW, "Kiểu mới\toà, uý", false, true);
            radio(tone, ID_TONE_OLD, ID_TONE_NEW, if new_tone { ID_TONE_NEW } else { ID_TONE_OLD });
            sub(m, tone, &format!("Đặt dấu\t{}", if new_tone { "oà" } else { "òa" }));

            sep(m);
            let remote = CreatePopupMenu();
            add(remote, ID_FORWARD, "Chặn bộ gõ máy này, gửi phím thô", self.forward_in_viewer, true);
            sep(remote);
            add(remote, ID_MARK, &self.mark_text, false, !matches!(self.mark_action, MarkAction::None));
            sub(m, remote, "Cửa sổ remote");

            let tools = CreatePopupMenu();
            add(tools, ID_AUTOCAP, "Viết hoa chữ cái đầu câu", self.auto_cap, true);
            add(tools, ID_RESTORE, "Tự khôi phục từ không phải tiếng Việt\twindows", self.restore, true);
            sep(tools);
            add(tools, ID_MACRO, &format!("Gõ tắt\t{} mục", self.macros.len()), self.macro_on, true);
            add(tools, ID_EDIT_MACRO, "Sửa bảng gõ tắt…", false, true);
            sep(tools);
            add(tools, ID_PER_APP, "Nhớ Việt/Anh theo từng ứng dụng", self.per_app, true);
            add(tools, ID_FIX_SUGGEST, "Sửa lỗi gợi ý tự điền (thanh địa chỉ, Excel)", self.fix_suggest, true);
            sub(m, tools, "Tiện ích");

            let upd = CreatePopupMenu();
            let check_text = if self.update_busy { "Đang kiểm tra…" } else { "Kiểm tra bản mới ngay" };
            add(upd, ID_CHECK_UPDATE, check_text, false, !self.update_busy);
            add(upd, ID_AUTO_UPDATE, "Tự kiểm tra bản mới mỗi ngày", self.auto_update, true);
            sep(upd);
            add(upd, ID_OPEN_RELEASES, "Mở trang tải về (GitHub)", false, true);
            sub(m, upd, &format!("Cập nhật\tbản {}", update::CURRENT));

            sep(m);
            add(m, ID_STARTUP, "Khởi động cùng Windows", is_startup(), true);
            let log_text = if self.log.is_some() { "Đang ghi log chẩn đoán…" } else { "Ghi log chẩn đoán (60 giây)" };
            add(m, ID_LOG, log_text, false, self.log.is_none());
            sep(m);
            add(m, ID_EXIT, "Thoát", false, true);
            m
        }
    }

    fn prepare_mark(&mut self) {
        self.mark_action = MarkAction::None;
        if self.ext_proc.is_empty() || self.ext_proc == "vietremote" {
            self.mark_text = "Đánh dấu: chưa có cửa sổ nào".into();
            return;
        }
        let p = self.ext_proc.to_lowercase();
        let title = is_browser(&p);
        let key = if title { self.ext_title.to_lowercase() } else { p.clone() };
        let label =
            if title { format!("{} ({})", shorten(&self.ext_title, 40), self.ext_proc) } else { self.ext_proc.clone() };
        let list = if title { &self.user_titles } else { &self.user_procs };

        if list.contains(&key) {
            self.mark_text = format!("Bỏ đánh dấu: {label}");
            self.mark_action = MarkAction::Remove { title, key };
        } else if self.is_viewer(self.ext_hwnd, &self.ext_proc, &self.ext_title) {
            self.mark_text = format!("Đã nhận: {label}");
        } else {
            self.mark_text = format!("Đánh dấu là remote: {label}");
            if !key.is_empty() {
                self.mark_action = MarkAction::Add { title, key };
            }
        }
    }

    fn on_command(&mut self, cmd: usize) {
        match cmd {
            ID_ENABLED => self.set_enabled(!self.enabled),
            ID_TELEX => self.set_method(Method::Telex),
            ID_VNI => self.set_method(Method::Vni),
            ID_TONE_OLD | ID_TONE_NEW => {
                self.engine.new_tone_style = cmd == ID_TONE_NEW;
                self.save_settings();
            }
            ID_FORWARD => {
                self.forward_in_viewer = !self.forward_in_viewer;
                self.save_settings();
                self.update_ui(true);
            }
            ID_MARK => {
                match std::mem::replace(&mut self.mark_action, MarkAction::None) {
                    MarkAction::Add { title, key } => {
                        let list = if title { &mut self.user_titles } else { &mut self.user_procs };
                        list.push(key);
                    }
                    MarkAction::Remove { title, key } => {
                        let list = if title { &mut self.user_titles } else { &mut self.user_procs };
                        list.retain(|x| *x != key);
                    }
                    MarkAction::None => return,
                }
                self.save_settings();
                self.fg_hwnd = 0; // buộc tính lại
                self.fg_is_viewer = false;
                self.update_foreground();
                self.update_ui(true);
            }
            ID_AUTOCAP => {
                self.auto_cap = !self.auto_cap;
                self.cap_next = false;
                self.save_settings();
            }
            ID_RESTORE => {
                self.restore = !self.restore;
                self.save_settings();
            }
            ID_MACRO => {
                self.macro_on = !self.macro_on;
                if self.macro_on {
                    self.reload_macros(true);
                }
                self.save_settings();
            }
            ID_EDIT_MACRO => {
                if let Some(path) = Self::ensure_macro_file() {
                    self.macro_on = true;
                    self.save_settings();
                    let _ = std::process::Command::new("notepad.exe").arg(&path).spawn();
                }
            }
            ID_FIX_SUGGEST => {
                self.fix_suggest = !self.fix_suggest;
                self.save_settings();
            }
            ID_PER_APP => {
                self.per_app = !self.per_app;
                if self.per_app && !self.ext_proc.is_empty() {
                    self.app_modes.insert(self.ext_proc.to_lowercase(), self.enabled);
                }
                self.save_settings();
            }
            ID_INSTALL_UPDATE => self.install_update(),
            ID_CHECK_UPDATE => self.check_update(true),
            ID_AUTO_UPDATE => {
                self.auto_update = !self.auto_update;
                self.save_settings();
            }
            ID_OPEN_RELEASES => {
                let _ = std::process::Command::new("explorer.exe").arg(update::releases_page()).spawn();
            }
            ID_LOG => self.start_log(),
            ID_STARTUP => set_startup(!is_startup()),
            _ => {}
        }
    }

    /// Người dùng bật/tắt (Ctrl+Shift, bấm icon, menu)
    fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        self.yield_active = false;
        self.engine.reset();
        // Ghi nhớ cho ứng dụng đang dùng (bấm icon khay thì cửa sổ trước đó vẫn là ext_proc)
        if self.per_app && !self.ext_proc.is_empty() && !self.is_viewer(self.ext_hwnd, &self.ext_proc, &self.ext_title) {
            self.app_modes.insert(self.ext_proc.to_lowercase(), on);
        }
        self.save_settings();
        self.update_ui(true);
    }

    // ---------------- Gõ tắt ----------------

    fn macro_path() -> Option<std::path::PathBuf> {
        std::env::var_os("APPDATA").map(|d| std::path::Path::new(&d).join("VietRemote").join("gotat.txt"))
    }

    /// Tạo file gõ tắt mẫu nếu chưa có
    fn ensure_macro_file() -> Option<std::path::PathBuf> {
        let path = Self::macro_path()?;
        if !path.exists() {
            std::fs::create_dir_all(path.parent()?).ok()?;
            let text = format!("\u{FEFF}{}", MACRO_FILE_DEFAULT.replace('\n', "\r\n"));
            std::fs::write(&path, text).ok()?;
        }
        Some(path)
    }

    /// Nạp lại file gõ tắt khi nó thay đổi
    fn reload_macros(&mut self, force: bool) {
        let Some(path) = Self::ensure_macro_file() else { return };
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if !force && mtime == self.macro_mtime {
            return;
        }
        self.macro_mtime = mtime;
        let Ok(bytes) = std::fs::read(&path) else { return };
        self.macros = parse_macros(&decode_text(&bytes));
    }

    fn set_method(&mut self, m: Method) {
        self.engine.method = m;
        self.engine.reset();
        self.save_settings();
        self.update_ui(true);
    }

    // ---------------- Log chẩn đoán ----------------

    fn start_log(&mut self) {
        self.log = Some(Vec::new());
        self.log_until = now_ms() + self.log_seconds * 1000;
        self.balloon(
            &format!("Đang ghi log {} giây", self.log_seconds),
            "Gõ thử \"vieejt nam\" (VNI: \"vie65t nam\") ở chỗ đang lỗi. Log chỉ ghi loại phím, không ghi chữ bạn gõ.",
        );
    }

    fn log_key(&mut self, k: &KBDLLHOOKSTRUCT, own: bool) {
        if self.log.is_none() || now_ms() > self.log_until {
            return;
        }
        let src = if own {
            "OWN"
        } else if k.flags & LLKHF_INJECTED != 0 {
            "INJ"
        } else {
            "HW "
        };
        let st = local_time();
        // Không ghi lại nội dung chữ/số đã gõ: chỉ ghi loại phím, đủ để chẩn đoán lỗi remote
        let key = match k.vkCode {
            VK_PACKET => {
                let c = char::from_u32(k.scanCode).unwrap_or('\0');
                if c.is_ascii() {
                    "UNICODE-ascii".to_string()
                } else if is_viet_letter(c) {
                    "UNICODE-co-dau".to_string()
                } else {
                    "UNICODE-khac".to_string()
                }
            }
            0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 => "CHU".to_string(),
            vk => format!("vk={vk:02X}"),
        };
        let line = format!(
            "{:02}:{:02}:{:02}.{:03} {} {} {:<14} fl={:02X} extra={:X} mode={:?} fg={} \"{}\"",
            st.wHour,
            st.wMinute,
            st.wSecond,
            st.wMilliseconds,
            src,
            if k.flags & LLKHF_UP != 0 { "up" } else { "dn" },
            key,
            k.flags,
            k.dwExtraInfo,
            self.current_mode(),
            self.fg_proc,
            shorten(&self.fg_title, 60)
        );
        if let Some(log) = self.log.as_mut() {
            if log.len() < 50_000 {
                log.push(line);
            }
        }
    }

    fn flush_log(&mut self) {
        let Some(lines) = self.log.take() else { return };
        let st = local_time();
        let mut out = vec![
            format!(
                "VietRemote {} log {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                env!("CARGO_PKG_VERSION"),
                st.wYear,
                st.wMonth,
                st.wDay,
                st.wHour,
                st.wMinute,
                st.wSecond
            ),
            format!(
                "Admin: {} | Bật: {} | Kiểu: {:?} | Chuyển tiếp: {}",
                unsafe { IsUserAnAdmin() } != 0,
                self.enabled,
                self.engine.method,
                self.forward_in_viewer
            ),
            format!("Bộ gõ khác đang chạy: {}", running_other_imes()),
            format!("Cửa sổ remote tự thêm: {}", [&self.user_procs[..], &self.user_titles[..]].concat().join(", ")),
            "HW = phím thật, INJ = phím giả lập (phần mềm remote/bộ gõ khác), OWN = do VietRemote gửi".into(),
            "CHU = phím chữ/số/dấu câu (không ghi là phím nào), UNICODE-co-dau = chữ có dấu gửi sẵn".into(),
            String::new(),
        ];
        out.extend(lines);
        let path = self.log_path.clone().unwrap_or_else(|| desktop_dir() + "\\VietRemote-log.txt");
        let mut text = String::from("\u{FEFF}");
        text.push_str(&out.join("\r\n"));
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.balloon("Đã lưu log", &path);
                if self.log_path.is_none() {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
                }
            }
            Err(e) => self.balloon("Không lưu được log", &e.to_string()),
        }
    }

    // ---------------- Cài đặt ----------------

    fn load_settings(&mut self) {
        let Some(k) = RegKey::open(REG_PATH) else { return };
        self.enabled = k.get_dword("Enabled").unwrap_or(1) != 0;
        self.engine.method = if k.get_dword("Method") == Some(1) { Method::Vni } else { Method::Telex };
        self.engine.new_tone_style = k.get_dword("NewToneStyle").unwrap_or(0) != 0;
        self.forward_in_viewer = k.get_dword("ForwardInViewer").unwrap_or(1) != 0;
        self.user_procs = k.get_multi("ViewerProcs").unwrap_or_default();
        self.user_titles = k.get_multi("ViewerTitles").unwrap_or_default();
        self.auto_cap = k.get_dword("AutoCap").unwrap_or(1) != 0;
        self.restore = k.get_dword("Restore").unwrap_or(1) != 0;
        self.macro_on = k.get_dword("Macro").unwrap_or(1) != 0;
        self.per_app = k.get_dword("PerApp").unwrap_or(0) != 0;
        self.fix_suggest = k.get_dword("FixSuggest").unwrap_or(1) != 0;
        self.auto_update = k.get_dword("AutoUpdate").unwrap_or(1) != 0;
        // lần kiểm tra trước chưa quá 1 ngày: chờ đủ 1 ngày rồi mới kiểm tra lại
        if let Some(last) = k.get_dword("LastUpdateCheck") {
            let since = unix_secs().saturating_sub(last as u64);
            if since < UPDATE_EVERY_SECS {
                self.next_update_check = now_ms() + (UPDATE_EVERY_SECS - since) * 1000;
            }
        }
        self.app_modes = k
            .get_multi("AppModes")
            .unwrap_or_default()
            .iter()
            .filter_map(|s| s.rsplit_once('=').map(|(p, v)| (p.to_string(), v == "1")))
            .collect();
    }

    fn save_settings(&self) {
        let Some(k) = RegKey::create(REG_PATH) else { return };
        k.set_dword("Enabled", self.enabled as u32);
        k.set_dword("Method", (self.engine.method == Method::Vni) as u32);
        k.set_dword("NewToneStyle", self.engine.new_tone_style as u32);
        k.set_dword("ForwardInViewer", self.forward_in_viewer as u32);
        k.set_multi("ViewerProcs", &self.user_procs);
        k.set_multi("ViewerTitles", &self.user_titles);
        k.set_dword("AutoCap", self.auto_cap as u32);
        k.set_dword("Restore", self.restore as u32);
        k.set_dword("Macro", self.macro_on as u32);
        k.set_dword("PerApp", self.per_app as u32);
        k.set_dword("FixSuggest", self.fix_suggest as u32);
        k.set_dword("AutoUpdate", self.auto_update as u32);
        let mut modes: Vec<String> = self.app_modes.iter().map(|(p, &on)| format!("{p}={}", on as u8)).collect();
        modes.sort();
        k.set_multi("AppModes", &modes);
    }

    fn shutdown(&mut self) {
        if self.log.is_some() {
            self.flush_log();
        }
        unsafe {
            if self.kb_hook != 0 {
                UnhookWindowsHookEx(self.kb_hook);
            }
            if self.ms_hook != 0 {
                UnhookWindowsHookEx(self.ms_hook);
            }
            Shell_NotifyIconW(NIM_DELETE, &self.nid());
            if self.icon != 0 {
                DestroyIcon(self.icon);
            }
        }
    }
}

// =====================================================================
// Hàm phụ
// =====================================================================

fn unix_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Ký tự của phím ngăn cách từ (theo bàn phím US)
fn separator_char(vk: u32, shift: bool) -> Option<char> {
    Some(match (vk, shift) {
        (0x20, _) => ' ',
        (0x0D, _) => '\n',
        (0x09, _) => '\t',
        (0xBE, false) | (0x6E, _) => '.',
        (0xBC, false) => ',',
        (0xBA, false) => ';',
        (0xBA, true) => ':',
        (0x31, true) => '!',
        (0xBF, true) => '?',
        (0x30, true) => ')',
        (0xDE, true) => '"',
        _ => return None,
    })
}

/// Đọc file văn bản UTF-8 (có/không BOM) hoặc UTF-16 LE (Notepad "Unicode")
fn decode_text(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned()
}

/// Mỗi dòng "chữ tắt = nội dung"; bỏ dòng trống và dòng bắt đầu bằng #
fn parse_macros(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty() && !k.contains(char::is_whitespace))
        .collect()
}

fn builtin_viewer_proc(p: &str) -> bool {
    DEFAULT_VIEWER_PROCS.iter().any(|x| p.contains(x))
}

fn is_browser(p: &str) -> bool {
    BROWSERS.contains(&p.to_lowercase().as_str())
}

fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).chain(std::iter::once('…')).collect()
    }
}

fn window_title(h: HWND) -> String {
    if h == 0 {
        return String::new();
    }
    let mut buf = [0u16; 256];
    // InternalGetWindowText không gửi message nên không bị treo theo app khác
    unsafe { InternalGetWindowText(h, buf.as_mut_ptr(), buf.len() as i32) };
    from_wide(&buf)
}

fn process_name(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return String::new();
        }
        let mut buf = [0u16; 520];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0;
        CloseHandle(h);
        if !ok {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

fn running_other_imes() -> String {
    let mut found: Vec<String> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return String::new();
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut pe) != 0;
        while ok {
            let exe = from_wide(&pe.szExeFile);
            let name = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(&exe).to_string();
            let lower = name.to_lowercase();
            if OTHER_IMES.iter().any(|x| lower.contains(x)) && !found.contains(&name) {
                found.push(name);
            }
            ok = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
    }
    found.join(", ")
}

/// Bộ gõ tiếng Việt kiểu TSF (Windows Telex...) gắn với layout; đổi cửa sổ remote sang layout khác.
fn avoid_vietnamese_layout(h: HWND) {
    unsafe {
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(h, &mut pid);
        if GetKeyboardLayout(tid) & 0xFFFF != 0x042A {
            return;
        }
        let n = GetKeyboardLayoutList(0, null_mut());
        if n <= 0 {
            return;
        }
        let mut list = vec![0isize; n as usize];
        GetKeyboardLayoutList(n, list.as_mut_ptr());
        if let Some(&hkl) = list.iter().find(|&&x| x & 0xFFFF != 0x042A) {
            PostMessageW(h, WM_INPUTLANGCHANGEREQUEST, 0, hkl);
        }
    }
}

/// Icon ô vuông bo góc (khử răng cưa) kèm chữ trắng, vẽ đúng kích thước icon khay theo DPI.
fn make_icon(letter: &str, color: u32) -> HANDLE {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    unsafe {
        let screen = GetDC(0);
        let mem = CreateCompatibleDC(screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // từ trên xuống
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            bmiColors: [0],
        };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if bmp == 0 || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(0, screen);
            return 0;
        }
        let old_bmp = SelectObject(mem, bmp);

        let rc = RECT { left: 0, top: 0, right: size, bottom: size };
        let brush = CreateSolidBrush(color);
        FillRect(mem, &rc, brush);
        DeleteObject(brush);

        let font_h = -((size as f32 * 0.74).round() as i32);
        let font = CreateFontW(font_h, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 4, 0, wide("Segoe UI").as_ptr());
        let old_font = SelectObject(mem, font);
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, 0x00FF_FFFF);
        let mut trc = rc;
        DrawTextW(mem, wide(letter).as_ptr(), -1, &mut trc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(mem, old_font);
        DeleteObject(font);
        GdiFlush();

        // Kênh alpha: hình chữ nhật bo góc, lấy mẫu 4x4 mỗi điểm ảnh để mép mịn
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        let s = size as f32;
        let r = s * 0.24;
        for y in 0..size {
            for x in 0..size {
                let mut cov = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                        let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                        let dx = fx - fx.clamp(r, s - r);
                        let dy = fy - fy.clamp(r, s - r);
                        if dx * dx + dy * dy <= r * r {
                            cov += 1;
                        }
                    }
                }
                let p = &mut px[(y * size + x) as usize];
                *p = (*p & 0x00FF_FFFF) | ((cov * 255 / 16) << 24);
            }
        }

        SelectObject(mem, old_bmp);
        DeleteDC(mem);
        ReleaseDC(0, screen);

        let mask_bits = vec![0u8; ((size as usize).div_ceil(16) * 2) * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: bmp };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(mask);
        DeleteObject(bmp);
        icon
    }
}

/// Chữ và icon sắc nét trên màn hình phóng to (125%, 150%...).
fn set_dpi_awareness() {
    unsafe {
        let user32 = LoadLibraryW(wide("user32.dll").as_ptr());
        if let Some(f) = GetProcAddress(user32, c"SetProcessDpiAwarenessContext".as_ptr().cast()) {
            let f: unsafe extern "system" fn(isize) -> BOOL = std::mem::transmute(f);
            if f(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 {
                return;
            }
        }
        SetProcessDPIAware();
    }
}

/// Menu khay theo giao diện sáng/tối của taskbar, giống menu khay của chính Windows.
fn apply_menu_theme(hwnd: HWND) {
    let light = RegKey::open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_dword("SystemUsesLightTheme"))
        .unwrap_or(1)
        != 0;
    unsafe {
        let ux = LoadLibraryW(wide("uxtheme.dll").as_ptr());
        if ux == 0 {
            return;
        }
        // Hàm không công khai của uxtheme (gọi theo số thứ tự, có từ Windows 10 1903):
        // 133 AllowDarkModeForWindow, 135 SetPreferredAppMode (2 = tối, 3 = sáng), 136 FlushMenuThemes
        let ord = |n: usize| GetProcAddress(ux, n as *const u8);
        if let Some(f) = ord(133) {
            let f: unsafe extern "system" fn(HWND, BOOL) -> BOOL = std::mem::transmute(f);
            f(hwnd, (!light) as BOOL);
        }
        if let Some(f) = ord(135) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if light { 3 } else { 2 });
        }
        if let Some(f) = ord(136) {
            let f: unsafe extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

fn desktop_dir() -> String {
    let mut buf = [0u16; 260];
    unsafe { SHGetFolderPathW(0, CSIDL_DESKTOPDIRECTORY, 0, 0, buf.as_mut_ptr()) };
    from_wide(&buf)
}

fn is_startup() -> bool {
    RegKey::open(RUN_PATH).is_some_and(|k| k.exists("VietRemote"))
}

fn set_startup(on: bool) {
    let Some(k) = RegKey::create(RUN_PATH) else { return };
    if on {
        if let Ok(exe) = std::env::current_exe() {
            k.set_sz("VietRemote", &format!("\"{}\"", exe.display()));
        }
    } else {
        k.delete("VietRemote");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_file() {
        let m = parse_macros(&decode_text(format!("\u{FEFF}{MACRO_FILE_DEFAULT}\r\n  Abc =  x y \r\nbad line\r\na b = c").as_bytes()));
        assert_eq!(m.get("ko").map(String::as_str), Some("không"));
        assert_eq!(m.get("vn").map(String::as_str), Some("Việt Nam"));
        assert_eq!(m.get("abc").map(String::as_str), Some("x y"));
        assert!(!m.contains_key("a b") && !m.keys().any(|k| k.starts_with('#')));
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("dc = được".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(parse_macros(&decode_text(&utf16)).get("dc").map(String::as_str), Some("được"));
    }
}
