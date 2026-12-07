//! Tạo icon và thông tin phiên bản cho VietRemote.exe ngay lúc build:
//! vẽ icon bằng code (không cần file ảnh), đóng gói thành file .res rồi đưa cho link.exe.

use std::{env, fs, path::PathBuf};

const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if !env::var("TARGET").unwrap_or_default().contains("windows-msvc") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let images: Vec<Vec<u8>> = SIZES.iter().map(|&s| icon_dib(s)).collect();
    fs::write(out.join("VietRemote.ico"), ico_file(&images)).unwrap();

    let mut res = Vec::new();
    res_entry(&mut res, 0, 0, 0, 0, &[]); // mục rỗng bắt buộc ở đầu file .res
    for (i, img) in images.iter().enumerate() {
        res_entry(&mut res, 3, i as u16 + 1, 0x1010, 0x0409, img); // RT_ICON
    }
    res_entry(&mut res, 14, 1, 0x1030, 0x0409, &group_icon(&images)); // RT_GROUP_ICON
    res_entry(&mut res, 16, 1, 0x0030, 0x0409, &version_info()); // RT_VERSION
    res_entry(&mut res, 24, 1, 0x0030, 0x0409, MANIFEST.as_bytes()); // RT_MANIFEST
    let res_path = out.join("vietremote.res");
    fs::write(&res_path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}

/// Khai báo rõ: chạy với quyền người dùng thường, hỗ trợ Windows 10/11, tự xử lý DPI
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="VietRemote.VietRemote" version="1.0.0.0" processorArchitecture="amd64"/>
  <description>VietRemote - Bo go tieng Viet</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

// ---------------------------------------------------------------------
// Vẽ icon: ô vuông bo góc đỏ (đậm dần xuống dưới) với chữ V trắng
// ---------------------------------------------------------------------

/// Chữ V dạng đa giác, toạ độ trong ô 1x1
const V_SHAPE: [(f32, f32); 7] =
    [(0.20, 0.25), (0.355, 0.25), (0.5, 0.64), (0.645, 0.25), (0.80, 0.25), (0.585, 0.775), (0.415, 0.775)];

fn inside_polygon(x: f32, y: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn inside_round_rect(x: f32, y: f32, r: f32) -> bool {
    let dx = x - x.clamp(r, 1.0 - r);
    let dy = y - y.clamp(r, 1.0 - r);
    dx * dx + dy * dy <= r * r
}

/// Trả về điểm ảnh BGRA (alpha thẳng), hàng từ trên xuống
fn render(size: u32) -> Vec<[u8; 4]> {
    const N: u32 = 4; // lấy mẫu 4x4 mỗi điểm ảnh để mép mịn
    let s = size as f32;
    let mut px = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        let t = y as f32 / s;
        // #E53935 -> #B71C1C
        let bg = [53.0 + (28.0 - 53.0) * t, 57.0 + (28.0 - 57.0) * t, 229.0 + (183.0 - 229.0) * t];
        for x in 0..size {
            let (mut cov_bg, mut cov_v) = (0u32, 0u32);
            for sy in 0..N {
                for sx in 0..N {
                    let fx = (x as f32 + (sx as f32 + 0.5) / N as f32) / s;
                    let fy = (y as f32 + (sy as f32 + 0.5) / N as f32) / s;
                    if inside_round_rect(fx, fy, 0.22) {
                        cov_bg += 1;
                        if inside_polygon(fx, fy, &V_SHAPE) {
                            cov_v += 1;
                        }
                    }
                }
            }
            let a = cov_bg as f32 / (N * N) as f32;
            let w = if cov_bg > 0 { cov_v as f32 / cov_bg as f32 } else { 0.0 };
            let c = |i: usize| (bg[i] + (255.0 - bg[i]) * w).round() as u8;
            px.push([c(0), c(1), c(2), (a * 255.0).round() as u8]);
        }
    }
    px
}

/// Ảnh icon dạng DIB 32-bit (BITMAPINFOHEADER + điểm ảnh từ dưới lên + mặt nạ AND)
fn icon_dib(size: u32) -> Vec<u8> {
    let px = render(size);
    let mask_row = (size.div_ceil(32) * 4) as usize;
    let mut b = Vec::new();
    for v in [40u32, size, size * 2] {
        b.extend(v.to_le_bytes());
    }
    b.extend(1u16.to_le_bytes()); // planes
    b.extend(32u16.to_le_bytes()); // bit count
    b.extend(0u32.to_le_bytes()); // BI_RGB
    b.extend((size * size * 4 + mask_row as u32 * size).to_le_bytes());
    b.extend([0u8; 16]);
    for y in (0..size).rev() {
        for x in 0..size {
            b.extend(px[(y * size + x) as usize]);
        }
    }
    b.extend(vec![0u8; mask_row * size as usize]);
    b
}

fn dim(size: u32) -> u8 {
    if size >= 256 {
        0
    } else {
        size as u8
    }
}

fn ico_file(images: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    for v in [0u16, 1, images.len() as u16] {
        b.extend(v.to_le_bytes());
    }
    let mut offset = 6 + 16 * images.len() as u32;
    for (&s, img) in SIZES.iter().zip(images) {
        b.extend([dim(s), dim(s), 0, 0]);
        b.extend(1u16.to_le_bytes());
        b.extend(32u16.to_le_bytes());
        b.extend((img.len() as u32).to_le_bytes());
        b.extend(offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        b.extend(img);
    }
    b
}

fn group_icon(images: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    for v in [0u16, 1, images.len() as u16] {
        b.extend(v.to_le_bytes());
    }
    for (i, (&s, img)) in SIZES.iter().zip(images).enumerate() {
        b.extend([dim(s), dim(s), 0, 0]);
        b.extend(1u16.to_le_bytes());
        b.extend(32u16.to_le_bytes());
        b.extend((img.len() as u32).to_le_bytes());
        b.extend((i as u16 + 1).to_le_bytes());
    }
    b
}

// ---------------------------------------------------------------------
// File .res
// ---------------------------------------------------------------------

fn pad4(b: &mut Vec<u8>) {
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
}

fn res_entry(out: &mut Vec<u8>, ty: u16, id: u16, flags: u16, lang: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // kích thước header
    for v in [0xFFFFu16, ty, 0xFFFF, id] {
        out.extend(v.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes()); // DataVersion
    out.extend(flags.to_le_bytes());
    out.extend(lang.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // Version
    out.extend(0u32.to_le_bytes()); // Characteristics
    out.extend(data);
    pad4(out);
}

// ---------------------------------------------------------------------
// VERSIONINFO: tên và mô tả hiện trong Task Manager, Properties của file
// ---------------------------------------------------------------------

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect()
}

fn node(key: &str, kind: u16, value: &[u8], value_len: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 6];
    b.extend(utf16z(key));
    pad4(&mut b);
    b.extend(value);
    for c in children {
        pad4(&mut b);
        b.extend(c);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&value_len.to_le_bytes());
    b[4..6].copy_from_slice(&kind.to_le_bytes());
    b
}

fn string(key: &str, value: &str) -> Vec<u8> {
    let v = utf16z(value);
    node(key, 1, &v, (v.len() / 2) as u16, &[])
}

fn version_info() -> Vec<u8> {
    let ver = env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts = ver.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor, patch) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0));

    let mut fixed = Vec::new();
    for v in [
        0xFEEF_04BDu32,          // chữ ký
        0x0001_0000,             // phiên bản cấu trúc
        (major << 16) | minor,   // FileVersionMS
        patch << 16,             // FileVersionLS
        (major << 16) | minor,   // ProductVersionMS
        patch << 16,             // ProductVersionLS
        0x3F,                    // FileFlagsMask
        0,                       // FileFlags
        0x0004_0004,             // VOS_NT_WINDOWS32
        1,                       // VFT_APP
        0,
        0,
        0,
    ] {
        fixed.extend(v.to_le_bytes());
    }

    let strings = node(
        "040904B0",
        1,
        &[],
        0,
        &[
            string("CompanyName", "VietRemote"),
            string("FileDescription", "VietRemote - Bộ gõ tiếng Việt"),
            string("ProductName", "VietRemote - Bộ gõ tiếng Việt (Telex/VNI)"),
            string("LegalCopyright", "© 2026 VietRemote. Phần mềm miễn phí."),
            string(
                "Comments",
                "Bộ gõ tiếng Việt dùng được khi điều khiển từ xa. Không lưu chữ đã gõ; chỉ kết nối GitHub để kiểm tra bản mới.",
            ),
            string("FileVersion", &ver),
            string("ProductVersion", &ver),
            string("InternalName", "VietRemote"),
            string("OriginalFilename", "VietRemote.exe"),
        ],
    );
    let string_info = node("StringFileInfo", 1, &[], 0, &[strings]);
    let mut translation = Vec::new();
    translation.extend(0x0409u16.to_le_bytes());
    translation.extend(1200u16.to_le_bytes());
    let var_info = node("VarFileInfo", 1, &[], 0, &[node("Translation", 0, &translation, 4, &[])]);
    node("VS_VERSION_INFO", 0, &fixed, fixed.len() as u16, &[string_info, var_info])
}
