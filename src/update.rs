//! Tự cập nhật từ GitHub Releases.
//!
//! Chỉ gửi một yêu cầu HTTPS tới api.github.com để đọc bản phát hành mới nhất, rồi (khi người
//! dùng đồng ý) tải file VietRemote.exe đính kèm, kiểm tra SHA-256 và thay file đang chạy.
//! Không gửi bất kỳ dữ liệu nào của người dùng. Mọi việc chạy trên luồng phụ.

use crate::win::{PostMessageW, HWND};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// "owner/repo" lấy từ trường repository trong Cargo.toml
pub fn repo() -> &'static str {
    let r = env!("CARGO_PKG_REPOSITORY");
    let r = r.trim_end_matches('/').trim_end_matches(".git");
    r.strip_prefix("https://github.com/").unwrap_or(r)
}

/// Trang tải bản mới nhất (mở bằng trình duyệt)
pub fn releases_page() -> String {
    format!("https://github.com/{}/releases/latest", repo())
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: Option<String>,
}

pub enum Msg {
    Checked { manual: bool, result: Result<Option<Release>, String> },
    Installed(Result<PathBuf, String>),
}

/// Kiểm tra bản mới trên luồng phụ; xong thì PostMessage(notify, msg)
pub fn spawn_check(tx: Sender<Msg>, notify: HWND, msg: u32, manual: bool) {
    std::thread::spawn(move || {
        let result = latest().map(|r| if is_newer(&r.version, CURRENT) { Some(r) } else { None });
        if tx.send(Msg::Checked { manual, result }).is_ok() {
            unsafe { PostMessageW(notify, msg, 0, 0) };
        }
    });
}

/// Tải và thay file exe trên luồng phụ
pub fn spawn_install(rel: Release, tx: Sender<Msg>, notify: HWND, msg: u32) {
    std::thread::spawn(move || {
        let result = install(&rel);
        if tx.send(Msg::Installed(result)).is_ok() {
            unsafe { PostMessageW(notify, msg, 0, 0) };
        }
    });
}

fn latest() -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let body = http_get(&url, "application/vnd.github+json", 2 << 20)?;
    let text = String::from_utf8_lossy(&body);
    let json = Json::parse(&text).ok_or("GitHub trả về dữ liệu không đọc được")?;
    parse_release(&json)
}

fn parse_release(json: &Json) -> Result<Release, String> {
    let tag = json.get("tag_name").and_then(Json::as_str).ok_or("chưa có bản phát hành nào")?;
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let assets = json.get("assets").and_then(Json::as_arr).unwrap_or(&[]);
    let name_of = |a: &Json| a.get("name").and_then(Json::as_str).unwrap_or("").to_lowercase();
    let asset = assets
        .iter()
        .find(|a| name_of(a) == "vietremote.exe")
        .or_else(|| assets.iter().find(|a| name_of(a).ends_with(".exe")))
        .ok_or_else(|| format!("bản {version} chưa có file VietRemote.exe"))?;
    let url = asset.get("browser_download_url").and_then(Json::as_str).ok_or("thiếu đường dẫn tải")?.to_string();
    let sha256 = asset
        .get("digest")
        .and_then(Json::as_str)
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|h| h.to_ascii_lowercase());
    Ok(Release { version, url, sha256 })
}

/// a mới hơn b? (so từng số: 2.10.0 > 2.9.3; bỏ qua phần sau dấu '-')
pub fn is_newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let s = s.split(['-', '+']).next().unwrap_or("");
        s.split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let (mut a, mut b) = (parse(a), parse(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

// ---------------------------------------------------------------------
// Thay file exe
// ---------------------------------------------------------------------

pub fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}

fn new_path(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}

/// Thử lại vài lần (phần mềm diệt virus thường khoá file mới vài giây để quét)
fn retry<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut last = None;
    for _ in 0..20 {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err(last.unwrap())
}

fn install(rel: &Release) -> Result<PathBuf, String> {
    let bytes = http_get(&rel.url, "application/octet-stream", 64 << 20)?;
    if bytes.len() < 64 * 1024 || !bytes.starts_with(b"MZ") {
        return Err("file tải về không phải file chạy hợp lệ".into());
    }
    if let Some(want) = &rel.sha256 {
        if &hex(&sha256(&bytes)) != want {
            return Err("file tải về bị lỗi (sai mã SHA-256), chưa thay gì cả".into());
        }
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (new, old) = (new_path(&exe), old_path(&exe));
    std::fs::write(&new, &bytes).map_err(|e| {
        format!("không ghi được vào {} ({e}). Hãy chạy VietRemote bằng quyền Admin hoặc tải tay.", dir_of(&exe))
    })?;
    let _ = std::fs::remove_file(&old);
    // Windows cho đổi tên file exe đang chạy (nhưng không cho xoá/ghi đè)
    if let Err(e) = retry(|| std::fs::rename(&exe, &old)) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("không đổi tên được file đang chạy ({e})"));
    }
    if let Err(e) = retry(|| std::fs::rename(&new, &exe)) {
        let _ = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(&new);
        return Err(format!("không thay được file ({e})"));
    }
    Ok(exe)
}

fn dir_of(p: &Path) -> String {
    p.parent().map(|d| d.display().to_string()).unwrap_or_default()
}

/// Sau khi cập nhật: xoá bản cũ còn sót (bản cũ có thể vẫn đang thoát nên thử trong nền)
pub fn cleanup_in_background() {
    let Ok(exe) = std::env::current_exe() else { return };
    let (old, new) = (old_path(&exe), new_path(&exe));
    let _ = std::fs::remove_file(&new);
    if old.exists() {
        std::thread::spawn(move || {
            let _ = retry(|| std::fs::remove_file(&old));
        });
    }
}

// ---------------------------------------------------------------------
// HTTPS bằng WinHTTP (có sẵn trong Windows, tự kiểm tra chứng chỉ, tự theo chuyển hướng)
// ---------------------------------------------------------------------

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpSetTimeouts(h: *mut c_void, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpConnect(s: *mut c_void, server: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(
        c: *mut c_void,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        r: *mut c_void,
        headers: *const u16,
        headers_len: u32,
        optional: *const c_void,
        optional_len: u32,
        total: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(r: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        r: *mut c_void,
        level: u32,
        name: *const u16,
        buf: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(r: *mut c_void, buf: *mut c_void, len: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
}

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn net_error(step: &str) -> String {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let why = match code {
        12002 => "hết thời gian chờ".to_string(),
        12007 => "không tìm thấy máy chủ (mất mạng?)".to_string(),
        12029 | 12030 => "không kết nối được".to_string(),
        12175 | 12045 | 12044 => "lỗi chứng chỉ bảo mật".to_string(),
        c => format!("lỗi mạng {c}"),
    };
    format!("{why} ({step})")
}

fn http_get(url: &str, accept: &str, max: usize) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("chỉ hỗ trợ https")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    unsafe {
        let agent = w(&format!("VietRemote/{CURRENT}"));
        let mut session = H(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        if session.0.is_null() {
            session = H(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0));
        }
        if session.0.is_null() {
            return Err(net_error("mở"));
        }
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 60_000);
        let conn = H(WinHttpConnect(session.0, w(host).as_ptr(), 443, 0));
        if conn.0.is_null() {
            return Err(net_error("kết nối"));
        }
        let req = H(WinHttpOpenRequest(
            conn.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(net_error("tạo yêu cầu"));
        }
        let headers: Vec<u16> = format!("Accept: {accept}\r\n").encode_utf16().collect();
        if WinHttpSendRequest(req.0, headers.as_ptr(), headers.len() as u32, null(), 0, 0, 0) == 0 {
            return Err(net_error("gửi"));
        }
        if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err(net_error("nhận"));
        }
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut u32 as *mut c_void,
            &mut len,
            null_mut(),
        );
        match status {
            200 => {}
            404 => return Err("không tìm thấy bản phát hành trên GitHub".into()),
            403 | 429 => return Err("GitHub tạm giới hạn số lần hỏi, thử lại sau".into()),
            s => return Err(format!("GitHub trả lỗi {s}")),
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(net_error("tải"));
            }
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > max {
                return Err("dữ liệu tải về quá lớn".into());
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------
// SHA-256
// ---------------------------------------------------------------------

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---------------------------------------------------------------------
// JSON tối giản (chỉ để đọc phản hồi của GitHub)
// ---------------------------------------------------------------------

#[derive(Debug)]
#[allow(dead_code)] // Bool/Num chỉ cần đọc qua, chưa dùng giá trị
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { s: s.as_bytes(), i: 0 };
        let v = p.value(0)?;
        p.ws();
        (p.i == p.s.len()).then_some(v)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }

    fn eat(&mut self, lit: &str) -> bool {
        if self.s[self.i..].starts_with(lit.as_bytes()) {
            self.i += lit.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > 64 {
            return None;
        }
        self.ws();
        match *self.s.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut m = Vec::new();
                self.ws();
                if self.eat("}") {
                    return Some(Json::Obj(m));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.ws();
                    if !self.eat(":") {
                        return None;
                    }
                    m.push((k, self.value(depth + 1)?));
                    self.ws();
                    if self.eat("}") {
                        return Some(Json::Obj(m));
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.eat("]") {
                    return Some(Json::Arr(a));
                }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    if self.eat("]") {
                        return Some(Json::Arr(a));
                    }
                    if !self.eat(",") {
                        return None;
                    }
                }
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.eat("true").then_some(Json::Bool(true)),
            b'f' => self.eat("false").then_some(Json::Bool(false)),
            b'n' => self.eat("null").then_some(Json::Null),
            _ => {
                let start = self.i;
                while self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat("\"") {
            return None;
        }
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.eat("\\u") {
                                let lo = self.hex4()?;
                                u = 0x10000 + ((u - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            char::from_u32(u).unwrap_or('\u{FFFD}')
                        }
                        _ => return None,
                    };
                    let mut b = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
                }
                _ => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha256(long)), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        let million = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&million)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn versions() {
        assert!(is_newer("2.2.0", "2.1.0"));
        assert!(is_newer("v2.10.0", "2.9.9"));
        assert!(is_newer("3", "2.9.9"));
        assert!(!is_newer("2.1.0", "2.1.0"));
        assert!(!is_newer("2.1", "2.1.0"));
        assert!(!is_newer("2.0.9", "2.1.0"));
        assert!(!is_newer("2.1.0-beta", "2.1.0"));
    }

    #[test]
    fn repo_name() {
        assert!(repo().contains('/') && !repo().contains("github.com"), "{}", repo());
    }

    #[test]
    fn release_json() {
        let text = r#"{"tag_name":"v2.2.0","name":"VietRemote 2.2.0 é😀","draft":false,
            "assets":[{"name":"VietRemote.ico","browser_download_url":"https://x/ico"},
            {"name":"VietRemote.exe","size":815104,"digest":"sha256:ABCDEF",
             "browser_download_url":"https://github.com/o/r/releases/download/v2.2.0/VietRemote.exe"}],
            "body":"Sửa lỗi\r\n- a \"b\"","n":-1.5e3,"z":null,"t":true}"#;
        let json = Json::parse(text).expect("parse");
        assert_eq!(json.get("name").and_then(Json::as_str), Some("VietRemote 2.2.0 é😀"));
        assert_eq!(json.get("body").and_then(Json::as_str), Some("Sửa lỗi\r\n- a \"b\""));
        let r = parse_release(&json).unwrap();
        assert_eq!(r.version, "2.2.0");
        assert!(r.url.ends_with("/VietRemote.exe"));
        assert_eq!(r.sha256.as_deref(), Some("abcdef"));

        let none = Json::parse(r#"{"tag_name":"v1","assets":[]}"#).unwrap();
        assert!(parse_release(&none).is_err());
        assert!(Json::parse("{\"a\":1,}").is_none());
        assert!(Json::parse(&"[".repeat(1000)).is_none());
    }

    /// Chạy tay (cần mạng): cargo test -- --ignored github_api
    #[test]
    #[ignore]
    fn github_api() {
        let body = http_get("https://api.github.com/repos/rust-lang/rust/releases/latest", "application/json", 4 << 20)
            .expect("http");
        let json = Json::parse(&String::from_utf8_lossy(&body)).expect("json");
        let tag = json.get("tag_name").and_then(Json::as_str).unwrap();
        println!("rust-lang/rust latest = {tag}");
        assert!(!tag.is_empty());
    }
}
