# VietRemote (Rust)

Bộ gõ tiếng Việt (Telex/VNI) dùng được khi điều khiển từ xa bằng TeamViewer, UltraViewer,
Chrome Remote Desktop, AnyDesk, RustDesk, RDP...

Một file `VietRemote.exe` chạy độc lập, không cần .NET, không dùng thư viện ngoài
(tự khai báo Win32 API trong `src/win.rs`).

**Tải về:** [bản mới nhất](../../releases/latest) (file `VietRemote.exe`). Cách dùng xem
[HUONG-DAN.txt](HUONG-DAN.txt). Cài đặt lưu trong `HKCU\Software\VietRemote`, bảng gõ tắt ở
`%APPDATA%\VietRemote\gotat.txt`.

Tiện ích: viết hoa chữ cái đầu câu, tự khôi phục từ không phải tiếng Việt, gõ tắt,
nhớ Việt/Anh theo từng ứng dụng, tự cập nhật từ GitHub Releases.

## Cấu trúc

| File | Nội dung |
|---|---|
| `src/engine.rs` | Ghép dấu Telex/VNI, quy tắc đặt dấu, gõ tắt, khôi phục từ, test |
| `src/main.rs` | Hook bàn phím/chuột, nhận diện cửa sổ remote, viết hoa đầu câu, khay hệ thống, menu, log |
| `src/uia.rs` | Đọc địa chỉ trang của Chrome/Edge (UI Automation) để nhận tab Chrome Remote Desktop |
| `src/update.rs` | Kiểm tra và tải bản mới từ GitHub Releases (WinHTTP, SHA-256, JSON tối giản) |
| `src/win.rs` | Khai báo Win32 API, tiện ích registry |
| `build.rs` | Vẽ icon và tạo thông tin phiên bản, nhúng vào exe lúc build |

## Build

```bash
cargo test --release
```

```bash
cargo build --release
```

File chạy: `target\release\vietremote.exe` (đổi tên thành `VietRemote.exe` tuỳ ý).

## Phát hành bản mới

1. Sửa `version` trong `Cargo.toml` (vd `2.3.0`), commit và push lên `main`.
2. Tạo tag cùng số phiên bản rồi push tag:

   ```bash
   git tag v2.3.0
   git push origin v2.3.0
   ```

GitHub Actions (`.github/workflows/release.yml`) sẽ chạy test, build và tạo bản phát hành kèm
`VietRemote.exe`. VietRemote trên các máy tự thấy bản mới trong vòng một ngày, hoặc ngay khi bấm
"Cập nhật -> Kiểm tra bản mới ngay". Bản cập nhật lấy từ repo ghi trong trường `repository` của
`Cargo.toml`, nên repo phải để public.

## Tham số dòng lệnh

`VietRemote.exe --log [giây] [đường dẫn]` bật log chẩn đoán ngay khi mở.
