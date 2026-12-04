# Chép mã nguồn từ 2 thư mục live sang repo D:\marker (chỉ ĐỌC thư mục live, không ghi gì vào đó).
# Chạy lại script này mỗi khi muốn cập nhật GitHub, rồi git add / commit / push trong D:\marker.
# Không đưa lên: dữ liệu khách hàng (PDF, List, kết quả), backup, tmp, bản build, thư viện tải về, mật khẩu.

$ErrorActionPreference = 'Stop'
$repo = 'D:\marker'
$common = @('/E', '/NFL', '/NDL', '/NJH', '/NJS', '/NP', '/R:1', '/W:1')
$xdAlways = @('node_modules', 'target', 'target-dev', 'target-staging', 'dist', 'dist-desktop', 'data', '__pycache__', '.venv')

function Copy-Tree($src, $dst, $extraXd = @(), $extraXf = @()) {
    $a = @($src, $dst) + $common + @('/XD') + $xdAlways + $extraXd + @('/XF', '*.log', '*.exe', '*.pdf', '*.bak*') + $extraXf
    & robocopy @a | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy lỗi ($LASTEXITCODE): $src" }
}

function Copy-Files($src, $dst, $files) {
    $a = @($src, $dst) + $files + @('/NFL', '/NDL', '/NJH', '/NJS', '/NP', '/R:1', '/W:1')
    & robocopy @a | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy lỗi ($LASTEXITCODE): $src" }
}

# ---------- 1 + 2. Kiểm tra tờ rơi + Danh sách hàng đăng tờ rơi (D:\flyer-check) ----------
$fc = 'D:\flyer-check'
$fcDst = "$repo\flyer-check"
Copy-Files $fc $fcDst @('*.md', '*.json', '*.cmd', 'LICENSE', 'NOTICE', 'HUONG-DAN-MAY-KHACH.txt', '.gitattributes')
Copy-Tree "$fc\rust\flyer-check" "$fcDst\rust\flyer-check" @('fixtures')
Copy-Tree "$fc\web-ui" "$fcDst\web-ui" @("$fc\web-ui\desktop\build")
Copy-Tree "$fc\scripts" "$fcDst\scripts"
Copy-Tree "$fc\build-scripts" "$fcDst\build-scripts"
Copy-Tree "$fc\skills" "$fcDst\skills"

# ---------- 3. Mandai (D:\mandai-system) ----------
$md = 'D:\mandai-system'
$mdDst = "$repo\mandai-system"
Copy-Files $md $mdDst @('Cargo.toml', 'Cargo.lock', 'PLAN.md', 'README.md', 'build-dev.cmd')
Copy-Tree "$md\.cargo" "$mdDst\.cargo"
Copy-Tree "$md\src" "$mdDst\src"
Copy-Tree "$md\tools" "$mdDst\tools"
Copy-Tree "$md\prompts" "$mdDst\prompts"
Copy-Tree "$md\marker-3d" "$mdDst\marker-3d"

Write-Host "Đã chép xong vào $repo"
