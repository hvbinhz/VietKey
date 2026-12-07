//! Đọc địa chỉ trang (thanh địa chỉ) của cửa sổ trình duyệt Chromium (Chrome, Edge, Cốc Cốc...)
//! bằng UI Automation, để nhận ra tab Chrome Remote Desktop dù tiêu đề tab chỉ là tên máy.
//!
//! Chạy trên một luồng riêng: lời gọi UI Automation sang tiến trình khác có thể mất vài chục ms,
//! không được làm trong hook bàn phím hay luồng chính (sẽ làm trễ phím toàn hệ thống).

#![allow(clippy::upper_case_acronyms)]

use crate::win::{PostMessageW, GUID, HWND};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Receiver, Sender};

type HRESULT = i32;

#[repr(C)]
struct VARIANT {
    vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    val: [u64; 2],
}

const VT_BSTR: u16 = 8;
const CLSCTX_INPROC_SERVER: u32 = 1;
const COINIT_MULTITHREADED: u32 = 0;
const TREE_SCOPE_DESCENDANTS: i32 = 4;
const UIA_CLASS_NAME_PROPERTY_ID: i32 = 30012;
const UIA_VALUE_VALUE_PROPERTY_ID: i32 = 30045;

const CLSID_CUIAUTOMATION: GUID =
    GUID { data1: 0xFF48DBA4, data2: 0x60EF, data3: 0x4201, data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E] };
const IID_IUIAUTOMATION: GUID =
    GUID { data1: 0x30CBE57D, data2: 0xD9D0, data3: 0x452A, data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE] };

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> HRESULT;
    fn CoCreateInstance(
        clsid: *const GUID,
        outer: *mut c_void,
        ctx: u32,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT;
}

#[link(name = "oleaut32")]
extern "system" {
    fn SysAllocString(s: *const u16) -> *mut u16;
    fn SysFreeString(s: *mut u16);
    fn SysStringLen(s: *const u16) -> u32;
    fn VariantClear(v: *mut VARIANT) -> HRESULT;
}

/// Lấy hàm thứ `idx` trong bảng hàm ảo của đối tượng COM
unsafe fn vfn(obj: *mut c_void, idx: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(idx)
}

unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(vfn(obj, 2));
        f(obj);
    }
}

struct Uia {
    automation: *mut c_void,
    omnibox_condition: *mut c_void,
}

impl Uia {
    unsafe fn new() -> Option<Uia> {
        CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
        let mut automation = null_mut();
        if CoCreateInstance(&CLSID_CUIAUTOMATION, null_mut(), CLSCTX_INPROC_SERVER, &IID_IUIAUTOMATION, &mut automation)
            < 0
            || automation.is_null()
        {
            return None;
        }
        // Điều kiện: ClassName == "OmniboxViewViews" (thanh địa chỉ của Chromium)
        let name: Vec<u16> = "OmniboxViewViews".encode_utf16().chain(std::iter::once(0)).collect();
        let bstr = SysAllocString(name.as_ptr());
        let value = VARIANT { vt: VT_BSTR, r1: 0, r2: 0, r3: 0, val: [bstr as u64, 0] };
        let mut cond = null_mut();
        // IUIAutomation::CreatePropertyCondition (VARIANT truyền theo con trỏ trên x64)
        let f: unsafe extern "system" fn(*mut c_void, i32, *const VARIANT, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vfn(automation, 23));
        let hr = f(automation, UIA_CLASS_NAME_PROPERTY_ID, &value, &mut cond);
        SysFreeString(bstr);
        if hr < 0 || cond.is_null() {
            release(automation);
            return None;
        }
        Some(Uia { automation, omnibox_condition: cond })
    }

    /// Địa chỉ đang hiện trên thanh địa chỉ của cửa sổ trình duyệt (rỗng nếu không đọc được)
    unsafe fn url_of(&self, hwnd: HWND) -> String {
        let mut root = null_mut();
        // IUIAutomation::ElementFromHandle
        let f: unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vfn(self.automation, 6));
        if f(self.automation, hwnd, &mut root) < 0 || root.is_null() {
            return String::new();
        }
        let mut omnibox = null_mut();
        // IUIAutomationElement::FindFirst
        let f: unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vfn(root, 5));
        let hr = f(root, TREE_SCOPE_DESCENDANTS, self.omnibox_condition, &mut omnibox);
        release(root);
        if hr < 0 || omnibox.is_null() {
            return String::new();
        }
        let mut v = VARIANT { vt: 0, r1: 0, r2: 0, r3: 0, val: [0, 0] };
        // IUIAutomationElement::GetCurrentPropertyValue
        let f: unsafe extern "system" fn(*mut c_void, i32, *mut VARIANT) -> HRESULT =
            std::mem::transmute(vfn(omnibox, 10));
        let hr = f(omnibox, UIA_VALUE_VALUE_PROPERTY_ID, &mut v);
        release(omnibox);
        let mut url = String::new();
        if hr >= 0 && v.vt == VT_BSTR && v.val[0] != 0 {
            let p = v.val[0] as *const u16;
            url = String::from_utf16_lossy(std::slice::from_raw_parts(p, SysStringLen(p) as usize));
        }
        VariantClear(&mut v);
        url
    }
}

/// Địa chỉ là một phiên Chrome Remote Desktop đang kết nối
pub fn is_remote_session_url(url: &str) -> bool {
    let u = url.trim().to_lowercase();
    let u = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).unwrap_or(&u);
    // phải đúng là trang remotedesktop.google.com (không phải trang khác chỉ nhắc tới nó trong tham số)
    let Some(path) = u.strip_prefix("remotedesktop.google.com/") else { return false };
    let path = path.split(['?', '#']).next().unwrap_or("");
    path.split('/').any(|seg| seg == "session")
}

/// Yêu cầu: (cửa sổ, tiêu đề lúc hỏi). Kết quả: (cửa sổ, tiêu đề, địa chỉ).
pub type UrlResult = (HWND, String, String);

/// Khởi động luồng đọc địa chỉ. Mỗi kết quả xong sẽ PostMessage(notify, msg) để luồng chính lấy.
pub fn start_worker(notify: HWND, msg: u32) -> (Sender<(HWND, String)>, Receiver<UrlResult>) {
    let (req_tx, req_rx) = channel::<(HWND, String)>();
    let (res_tx, res_rx) = channel::<UrlResult>();
    std::thread::spawn(move || unsafe {
        let Some(uia) = Uia::new() else { return };
        while let Ok(mut req) = req_rx.recv() {
            // chỉ cần yêu cầu mới nhất
            while let Ok(newer) = req_rx.try_recv() {
                req = newer;
            }
            let url = uia.url_of(req.0);
            if res_tx.send((req.0, req.1, url)).is_err() {
                break;
            }
            PostMessageW(notify, msg, 0, 0);
        }
    });
    (req_tx, res_rx)
}

#[cfg(test)]
mod tests {
    #[test]
    fn session_url() {
        assert!(super::is_remote_session_url("remotedesktop.google.com/access/session/0a1b2c"));
        assert!(super::is_remote_session_url("https://remotedesktop.google.com/support/session"));
        assert!(!super::is_remote_session_url("remotedesktop.google.com/access"));
        assert!(!super::is_remote_session_url("google.com/search?q=session"));
        assert!(!super::is_remote_session_url(
            "accounts.google.com/v3/signin?continue=https://remotedesktop.google.com/access/session/x"
        ));
        assert!(!super::is_remote_session_url("remotedesktop.google.com/access?from=/session"));
    }

    /// Chạy tay: VR_HWND=<cửa sổ Chrome> cargo test -- --ignored read_real_browser
    #[test]
    #[ignore]
    fn read_real_browser() {
        let h: isize = std::env::var("VR_HWND").unwrap().parse().unwrap();
        let uia = unsafe { super::Uia::new() }.expect("UIA");
        let t = std::time::Instant::now();
        let url = unsafe { uia.url_of(h) };
        println!("URL_HOST={} ({} ms)", url.split('/').next().unwrap_or(""), t.elapsed().as_millis());
        assert!(!url.is_empty());
    }
}
