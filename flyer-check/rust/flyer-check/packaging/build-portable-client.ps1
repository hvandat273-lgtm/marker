param(
    [string]$Cargo = "cargo",
    # Thư mục giao khách nằm NGOÀI repo: nén cả thư mục này để gửi đi.
    [string]$ClientRoot = "D:\FlyerCheck-client"
)

# Bộ client Flyer Check: flyer-check.exe (Rust) + Java 21 + JAR OpenDataLoader.
# Không có Python, không có PyMuPDF. PDF chỉ được đọc qua OpenDataLoader.

$ErrorActionPreference = "Stop"
$packageRoot = Split-Path -Parent $PSScriptRoot            # rust\flyer-check
$repoRoot = (Resolve-Path (Join-Path $packageRoot "..\..")).Path
$clientRoot = $ClientRoot
$appRoot = Join-Path $clientRoot "app\flyer-check"

New-Item -ItemType Directory -Force -Path $clientRoot | Out-Null

# Java và JAR thuộc bộ nền portable của OpenDataLoader, dựng trước bước này.
$odlJar = Join-Path $clientRoot "lib\opendataloader-pdf-cli.jar"
$javaExe = Join-Path $clientRoot "runtime\java\bin\java.exe"
foreach ($required in @($odlJar, $javaExe)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "Portable base is missing: $required"
    }
}

Write-Host "Building flyer-check (Rust, release)..."
# Liên kết tĩnh CRT: máy client sạch không có VCRUNTIME140.dll (VC++ Redistributable).
# Đặt qua RUSTFLAGS vì cargo không đọc .cargo/config.toml theo --manifest-path.
$env:RUSTFLAGS = "-C target-feature=+crt-static"
& $Cargo build --release --manifest-path (Join-Path $packageRoot "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "cargo build failed." }
$exe = Join-Path $packageRoot "target\release\flyer-check.exe"
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Build output is missing: $exe" }

# Bản PyInstaller cũ để lại `_internal\` cạnh exe; xoá sạch để bộ giao khách không còn Python.
if (Test-Path -LiteralPath $appRoot) {
    Remove-Item -LiteralPath $appRoot -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $appRoot | Out-Null
Copy-Item -LiteralPath $exe -Destination $appRoot -Force

$examples = Join-Path $packageRoot "examples"
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "flyer-check.cmd") -Destination $clientRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "check-environment.cmd") -Destination $clientRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "README_VI.txt") -Destination $clientRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "opendataloader-pdf.cmd") -Destination $clientRoot -Force
$examplesTarget = Join-Path $clientRoot "examples"
if (Test-Path -LiteralPath $examplesTarget) { Remove-Item -LiteralPath $examplesTarget -Recurse -Force }
Copy-Item -LiteralPath $examples -Destination $examplesTarget -Recurse -Force

# Bảng cửa hàng <-> 版: flyer-check.exe đọc store-editions.json (tìm ở các thư mục cha của exe)
# để lọc cột 非実施店 của mục ① theo bản của tờ rơi; STORE-EDITIONS.md là bản người đọc.
foreach ($name in @("store-editions.json", "STORE-EDITIONS.md")) {
    $source = Join-Path $repoRoot $name
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Store edition table is missing: $source"
    }
    Copy-Item -LiteralPath $source -Destination $clientRoot -Force
}

# Phần AI kiểm chứng của báo cáo do AI trong chat thực hiện theo các prompt này,
# nên chúng phải đi cùng bộ client. Mỗi nghiệp vụ một cặp vi/ja.
$promptRoot = Join-Path $clientRoot "prompts"
if (Test-Path -LiteralPath $promptRoot) {
    Remove-Item -LiteralPath $promptRoot -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $promptRoot | Out-Null
# Bản ja mang tên tiếng Nhật nên không suy ra được từ tên bản vi: cặp vi/ja lấy từ
# prompt-pairs.json (UTF-8). Không ghi tên tiếng Nhật trong file .ps1 này vì
# PowerShell 5.1 đọc .ps1 không BOM theo bảng mã ANSI.
$pairs = Get-Content -LiteralPath (Join-Path $PSScriptRoot "prompt-pairs.json") -Raw -Encoding UTF8 |
    ConvertFrom-Json
$pairNames = @()
foreach ($pair in $pairs.PSObject.Properties) { $pairNames += $pair.Name, $pair.Value }
if (-not $pairNames) {
    throw "prompt-pairs.json lists no prompt."
}
# Cả bản vi lẫn bản ja đều mang tiền tố PROMPT-: file nào chưa khai báo cặp thì dừng,
# để prompt mới không bị bỏ sót khỏi bộ client.
foreach ($prompt in Get-ChildItem -LiteralPath $repoRoot -Filter "PROMPT-*.md" -File) {
    if ($pairNames -notcontains $prompt.Name) {
        throw "Prompt is not listed in prompt-pairs.json: $($prompt.Name)"
    }
}
foreach ($name in $pairNames) {
    $source = Join-Path $repoRoot $name
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Prompt listed in prompt-pairs.json is missing: $source"
    }
    Copy-Item -LiteralPath $source -Destination $promptRoot -Force
}
Write-Host ("Prompts bundled: {0}" -f $pairNames.Count)

# Thư mục client CHÍNH LÀ thư mục làm việc: người dùng giải nén, mở bằng VSCode và chat.
$workspaceSource = Join-Path $PSScriptRoot "workspace"
if (-not (Test-Path -LiteralPath $workspaceSource -PathType Container)) {
    throw "Workspace template is missing from packaging: $workspaceSource"
}
# -Path chứ không phải -LiteralPath: -LiteralPath coi `*` là tên file thật.
Copy-Item -Path (Join-Path $workspaceSource "*") -Destination $clientRoot -Recurse -Force
foreach ($required in @("CLAUDE.md", "AGENTS.md", "HUONG-DAN.txt", "NGHIEP-VU.md")) {
    if (-not (Test-Path -LiteralPath (Join-Path $clientRoot $required) -PathType Leaf)) {
        throw "Workspace template is incomplete: $required"
    }
}
foreach ($folder in @("du-lieu", "ket-qua")) {
    $target = Join-Path $clientRoot $folder
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    $note = if ($folder -eq "du-lieu") {
        "Chep file List (<ky>号YO....pdf) va hai mat to roi (<ky>_A_....pdf, <ky>_B_....pdf) vao day."
    } else {
        "Moi lan chay tao mot thu muc ket qua moi trong day."
    }
    Set-Content -LiteralPath (Join-Path $target "DOC-TRUOC.txt") -Value $note -Encoding UTF8
}
$legacyWorkspace = Join-Path $clientRoot "workspace-mau"
if (Test-Path -LiteralPath $legacyWorkspace) {
    Remove-Item -LiteralPath $legacyWorkspace -Recurse -Force
}

# Giấy phép: thư viện Rust được liên kết tĩnh vào exe, liệt kê từ cargo metadata.
$licenseRoot = Join-Path $clientRoot "licenses"
$legacyPythonLicenses = Join-Path $licenseRoot "python"
if (Test-Path -LiteralPath $legacyPythonLicenses) {
    Remove-Item -LiteralPath $legacyPythonLicenses -Recurse -Force
}
$rustLicenseRoot = Join-Path $licenseRoot "rust"
New-Item -ItemType Directory -Force -Path $rustLicenseRoot | Out-Null
$metadataJson = & $Cargo metadata --format-version 1 --manifest-path (Join-Path $packageRoot "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed." }
$metadata = $metadataJson | ConvertFrom-Json
$summary = @("Rust crates compiled into flyer-check.exe:", "")
foreach ($package in ($metadata.packages | Sort-Object name)) {
    if ($package.name -eq "flyer-check") { continue }
    $license = if ($package.license) { $package.license } else { "see crate sources" }
    $summary += "- $($package.name) $($package.version): $license"
}
Set-Content -LiteralPath (Join-Path $rustLicenseRoot "COMPONENTS.txt") -Value $summary -Encoding UTF8
Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination (Join-Path $licenseRoot "Flyer-Check-Apache-2.0.txt") -Force

Write-Host "Portable Flyer Check (Rust) created at: $clientRoot"
