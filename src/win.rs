//! Khai báo tối thiểu các hàm Win32 cần dùng (không dùng crate ngoài).
#![allow(non_snake_case, non_camel_case_types, dead_code, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type BOOL = i32;
pub type HANDLE = isize;
pub type HWND = isize;
pub type HKEY = isize;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type HOOKPROC = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;
pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

// ---- Hằng số ----
pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;
pub const LLKHF_EXTENDED: u32 = 0x01;
pub const LLKHF_INJECTED: u32 = 0x10;
pub const LLKHF_UP: u32 = 0x80;
pub const INPUT_KEYBOARD: u32 = 1;
pub const KEYEVENTF_EXTENDEDKEY: u32 = 0x1;
pub const KEYEVENTF_KEYUP: u32 = 0x2;
pub const KEYEVENTF_UNICODE: u32 = 0x4;
pub const VK_BACK: u32 = 0x08;
pub const VK_CAPITAL: i32 = 0x14;
pub const VK_PACKET: u32 = 0xE7;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_APP: u32 = 0x8000;

pub const MF_STRING: u32 = 0x0;
pub const MF_GRAYED: u32 = 0x1;
pub const MF_CHECKED: u32 = 0x8;
pub const MF_POPUP: u32 = 0x10;
pub const MF_SEPARATOR: u32 = 0x800;
pub const MF_BYCOMMAND: u32 = 0x0;
pub const SM_CXSMICON: i32 = 49;
pub const DIB_RGB_COLORS: u32 = 0;
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
pub const TPM_RIGHTBUTTON: u32 = 0x2;
pub const TPM_BOTTOMALIGN: u32 = 0x20;
pub const TPM_RETURNCMD: u32 = 0x100;
pub const MB_ICONINFORMATION: u32 = 0x40;

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIF_MESSAGE: u32 = 0x1;
pub const NIF_ICON: u32 = 0x2;
pub const NIF_TIP: u32 = 0x4;
pub const NIF_INFO: u32 = 0x10;
pub const NIIF_INFO: u32 = 0x1;

pub const DT_CENTER: u32 = 0x1;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_SINGLELINE: u32 = 0x20;
pub const TRANSPARENT: i32 = 1;

pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const TH32CS_SNAPPROCESS: u32 = 0x2;
pub const INVALID_HANDLE_VALUE: HANDLE = -1;
pub const CSIDL_DESKTOPDIRECTORY: i32 = 0x10;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as i32 as isize;
pub const KEY_READ: u32 = 0x20019;
pub const KEY_WRITE: u32 = 0x20006;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;

// ---- Cấu trúc ----
#[repr(C)]
#[derive(Clone, Copy)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MOUSEINPUT {
    pub dx: i32,
    pub dy: i32,
    pub mouseData: u32,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KEYBDINPUT {
    pub wVk: u16,
    pub wScan: u16,
    pub dwFlags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union INPUT_0 {
    pub mi: MOUSEINPUT,
    pub ki: KEYBDINPUT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct INPUT {
    pub r#type: u32,
    pub u: INPUT_0,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HANDLE,
    pub hIcon: HANDLE,
    pub hCursor: HANDLE,
    pub hbrBackground: HANDLE,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HANDLE,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: GUID,
    pub hBalloonIcon: HANDLE,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 1],
}

#[repr(C)]
pub struct ICONINFO {
    pub fIcon: BOOL,
    pub xHotspot: u32,
    pub yHotspot: u32,
    pub hbmMask: HANDLE,
    pub hbmColor: HANDLE,
}

#[repr(C)]
#[derive(Default)]
pub struct SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}

#[repr(C)]
pub struct PROCESSENTRY32W {
    pub dwSize: u32,
    pub cntUsage: u32,
    pub th32ProcessID: u32,
    pub th32DefaultHeapID: usize,
    pub th32ModuleID: u32,
    pub cntThreads: u32,
    pub th32ParentProcessID: u32,
    pub pcPriClassBase: i32,
    pub dwFlags: u32,
    pub szExeFile: [u16; 260],
}

// ---- Hàm ----
#[link(name = "user32")]
extern "system" {
    pub fn SetWindowsHookExW(idHook: i32, lpfn: HOOKPROC, hmod: HANDLE, threadId: u32) -> HANDLE;
    pub fn UnhookWindowsHookEx(hhk: HANDLE) -> BOOL;
    pub fn CallNextHookEx(hhk: HANDLE, code: i32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn GetKeyState(vk: i32) -> i16;
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn InternalGetWindowText(hwnd: HWND, text: *mut u16, max: i32) -> i32;
    pub fn GetClassNameW(hwnd: HWND, name: *mut u16, max: i32) -> i32;
    pub fn GetKeyboardLayout(threadId: u32) -> isize;
    pub fn GetKeyboardLayoutList(n: i32, list: *mut isize) -> i32;
    pub fn PostMessageW(hwnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> BOOL;
    pub fn SendInput(n: u32, inputs: *const INPUT, size: i32) -> u32;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> BOOL;
    pub fn TranslateMessage(msg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn RegisterClassW(wc: *const WNDCLASSW) -> u16;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn CreateWindowExW(
        exStyle: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HANDLE,
        instance: HANDLE,
        param: *const c_void,
    ) -> HWND;
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn PostQuitMessage(code: i32);
    pub fn SetTimer(hwnd: HWND, id: usize, ms: u32, f: *const c_void) -> usize;
    pub fn CreatePopupMenu() -> HANDLE;
    pub fn AppendMenuW(menu: HANDLE, flags: u32, id: usize, text: *const u16) -> BOOL;
    pub fn TrackPopupMenu(menu: HANDLE, flags: u32, x: i32, y: i32, r: i32, hwnd: HWND, rect: *const c_void) -> BOOL;
    pub fn DestroyMenu(menu: HANDLE) -> BOOL;
    pub fn CheckMenuRadioItem(menu: HANDLE, first: u32, last: u32, check: u32, flags: u32) -> BOOL;
    pub fn SetMenuDefaultItem(menu: HANDLE, item: u32, by_pos: u32) -> BOOL;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn SetProcessDPIAware() -> BOOL;
    pub fn GetCursorPos(pt: *mut POINT) -> BOOL;
    pub fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, t: u32) -> i32;
    pub fn CreateIconIndirect(ii: *const ICONINFO) -> HANDLE;
    pub fn DestroyIcon(icon: HANDLE) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HANDLE;
    pub fn ReleaseDC(hwnd: HWND, dc: HANDLE) -> i32;
    pub fn FillRect(dc: HANDLE, rc: *const RECT, brush: HANDLE) -> i32;
    pub fn DrawTextW(dc: HANDLE, text: *const u16, n: i32, rc: *mut RECT, format: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: HANDLE) -> HANDLE;
    pub fn CreateCompatibleBitmap(dc: HANDLE, w: i32, h: i32) -> HANDLE;
    pub fn CreateBitmap(w: i32, h: i32, planes: u32, bits: u32, data: *const c_void) -> HANDLE;
    pub fn SelectObject(dc: HANDLE, obj: HANDLE) -> HANDLE;
    pub fn DeleteObject(obj: HANDLE) -> BOOL;
    pub fn DeleteDC(dc: HANDLE) -> BOOL;
    pub fn CreateSolidBrush(color: u32) -> HANDLE;
    pub fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        outPrecision: u32,
        clipPrecision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HANDLE;
    pub fn SetBkMode(dc: HANDLE, mode: i32) -> i32;
    pub fn SetTextColor(dc: HANDLE, color: u32) -> u32;
    pub fn CreateDIBSection(
        dc: HANDLE,
        bmi: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> HANDLE;
    pub fn GdiFlush() -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HANDLE;
    pub fn CreateMutexW(attrs: *const c_void, owner: BOOL, name: *const u16) -> HANDLE;
    pub fn GetLastError() -> u32;
    pub fn GetTickCount64() -> u64;
    pub fn GetCurrentProcessId() -> u32;
    pub fn OpenProcess(access: u32, inherit: BOOL, pid: u32) -> HANDLE;
    pub fn QueryFullProcessImageNameW(h: HANDLE, flags: u32, name: *mut u16, size: *mut u32) -> BOOL;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    pub fn Process32FirstW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> BOOL;
    pub fn Process32NextW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> BOOL;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn LoadLibraryW(name: *const u16) -> HANDLE;
    pub fn GetProcAddress(module: HANDLE, name: *const u8) -> Option<unsafe extern "system" fn() -> isize>;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(msg: u32, data: *const NOTIFYICONDATAW) -> BOOL;
    pub fn SHGetFolderPathW(hwnd: HWND, csidl: i32, token: HANDLE, flags: u32, path: *mut u16) -> i32;
    pub fn IsUserAnAdmin() -> BOOL;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(
        key: HKEY,
        subkey: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam: u32,
        sec: *const c_void,
        result: *mut HKEY,
        disposition: *mut u32,
    ) -> i32;
    pub fn RegOpenKeyExW(key: HKEY, subkey: *const u16, options: u32, sam: u32, result: *mut HKEY) -> i32;
    pub fn RegQueryValueExW(
        key: HKEY,
        name: *const u16,
        reserved: *const u32,
        ty: *mut u32,
        data: *mut u8,
        len: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(key: HKEY, name: *const u16, reserved: u32, ty: u32, data: *const u8, len: u32) -> i32;
    pub fn RegDeleteValueW(key: HKEY, name: *const u16) -> i32;
    pub fn RegCloseKey(key: HKEY) -> i32;
}

// ---- Tiện ích ----

/// Chuỗi UTF-16 kết thúc bằng 0
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Chép chuỗi vào mảng UTF-16 cố định (cắt bớt, luôn có 0 ở cuối)
pub fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    let mut i = 0;
    for u in s.encode_utf16() {
        if i + 1 >= N {
            break;
        }
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn local_time() -> SYSTEMTIME {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    st
}

// ---- Registry (HKCU) ----

pub struct RegKey(HKEY);

impl RegKey {
    pub fn open(path: &str) -> Option<RegKey> {
        let mut h: HKEY = 0;
        let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_READ, &mut h) };
        (r == 0).then_some(RegKey(h))
    }

    pub fn create(path: &str) -> Option<RegKey> {
        let mut h: HKEY = 0;
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            )
        };
        (r == 0).then_some(RegKey(h))
    }

    fn raw(&self, name: &str) -> Option<(u32, Vec<u8>)> {
        let n = wide(name);
        let (mut ty, mut len) = (0u32, 0u32);
        unsafe {
            if RegQueryValueExW(self.0, n.as_ptr(), std::ptr::null(), &mut ty, std::ptr::null_mut(), &mut len) != 0 {
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            if RegQueryValueExW(self.0, n.as_ptr(), std::ptr::null(), &mut ty, buf.as_mut_ptr(), &mut len) != 0 {
                return None;
            }
            buf.truncate(len as usize);
            Some((ty, buf))
        }
    }

    pub fn exists(&self, name: &str) -> bool {
        self.raw(name).is_some()
    }

    pub fn get_dword(&self, name: &str) -> Option<u32> {
        match self.raw(name) {
            Some((REG_DWORD, b)) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            _ => None,
        }
    }

    pub fn get_multi(&self, name: &str) -> Option<Vec<String>> {
        let (ty, b) = self.raw(name)?;
        if ty != REG_MULTI_SZ {
            return None;
        }
        let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(u.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect())
    }

    fn set_raw(&self, name: &str, ty: u32, data: &[u8]) {
        unsafe { RegSetValueExW(self.0, wide(name).as_ptr(), 0, ty, data.as_ptr(), data.len() as u32) };
    }

    pub fn set_dword(&self, name: &str, v: u32) {
        self.set_raw(name, REG_DWORD, &v.to_le_bytes());
    }

    pub fn set_sz(&self, name: &str, v: &str) {
        let b: Vec<u8> = wide(v).iter().flat_map(|u| u.to_le_bytes()).collect();
        self.set_raw(name, REG_SZ, &b);
    }

    pub fn set_multi(&self, name: &str, items: &[String]) {
        let mut u: Vec<u16> = Vec::new();
        for s in items {
            u.extend(s.encode_utf16());
            u.push(0);
        }
        u.push(0);
        let b: Vec<u8> = u.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.set_raw(name, REG_MULTI_SZ, &b);
    }

    pub fn delete(&self, name: &str) {
        unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) };
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
