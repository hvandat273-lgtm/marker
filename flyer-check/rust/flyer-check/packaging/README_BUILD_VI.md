# Đóng gói cho client Windows x64

## Môi trường build

- Windows 10/11 x64.
- Rust (`cargo`, toolchain `stable-x86_64-pc-windows-msvc`).
- IExpress có sẵn trong Windows tại `%SystemRoot%\System32\iexpress.exe`.
- 7-Zip là tùy chọn để nén nhanh hơn; script tự rơi về `Compress-Archive` nếu không có.
- Gói portable nền phải có Java, JAR và license tại `dist\opendataloader-client`.

Script build `flyer-check.exe` bằng `cargo build --release` (liên kết tĩnh CRT qua
`RUSTFLAGS=-C target-feature=+crt-static`, nên client không cần VC++ Redistributable)
rồi chép exe vào bộ client.
Không còn Python, PyInstaller hay PyMuPDF: PDF chỉ được đọc qua OpenDataLoader.

## Build một file EXE

Từ thư mục gốc repository:

```powershell
.\rust\flyer-check\packaging\build-windows-installer.ps1
```

Kết quả:

- `dist\FlyerCheck-Setup-<version>-Windows-x64.exe`: file duy nhất gửi client.
- file `.sha256` cùng tên: checksum để xác minh khi bàn giao.
- `dist\opendataloader-client-windows-x64.zip`: bản portable dự phòng, được làm mới
  cùng nội dung với installer.

Nếu executable portable vừa được build và chỉ muốn đóng lại installer:

```powershell
.\rust\flyer-check\packaging\build-windows-installer.ps1 -SkipPortableBuild
```

## Hành vi trên máy client

- Cài vào `%LOCALAPPDATA%\Programs\OpenDataLoader Flyer Check`.
- Không cần quyền Administrator và không sửa `PATH` toàn hệ thống.
- Tạo shortcut Desktop/Start Menu và mục gỡ cài đặt trong Settings > Apps.
- Chạy self-test Java, OpenDataLoader và Flyer Check; tự rollback nếu kiểm tra lỗi.
- Hoạt động offline vì flyer-check.exe, Java 21 và JAR đều nằm trong payload.

## Kiểm thử bộ cài không ảnh hưởng máy build

Có thể đặt các biến dưới đây trước khi chạy installer để cài vào thư mục test và
không tạo shortcut/mở README:

```powershell
$env:FLYER_CHECK_INSTALL_DIR = "D:\temp\flyer-check-install-test"
$env:FLYER_CHECK_SKIP_SHORTCUTS = "1"
$env:FLYER_CHECK_SKIP_LAUNCH = "1"
& .\dist\FlyerCheck-Setup-0.3.0-Windows-x64.exe
```

Sau test, chạy `Uninstall.cmd` với `FLYER_CHECK_UNINSTALL_QUIET=1` hoặc xóa đúng
thư mục test đã chỉ định.

## Ký số

Artifact tạo cục bộ chưa được ký code-signing. Windows SmartScreen có thể cảnh báo
“Unknown publisher”. Bản gửi khách hàng chính thức nên được ký bằng chứng thư
Authenticode của đơn vị phát hành, sau đó tạo lại checksum SHA-256.
