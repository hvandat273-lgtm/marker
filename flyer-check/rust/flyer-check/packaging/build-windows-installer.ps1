param(
    [string]$Cargo = "cargo",
    [switch]$SkipPortableBuild,
    [switch]$SkipSmokeTest,
    [switch]$KeepWork,
    # Thư mục giao khách và thư mục bộ cài đều nằm NGOÀI repo.
    [string]$ClientRoot = "D:\FlyerCheck-client",
    [string]$InstallerRoot = "D:\FlyerCheck-client-installer"
)

$ErrorActionPreference = "Stop"
$packageRoot = Split-Path -Parent $PSScriptRoot
$repoRoot = (Resolve-Path (Join-Path $packageRoot "..\..")).Path
$clientRoot = $ClientRoot
$workRoot = Join-Path $repoRoot "tmp\windows-installer"
$stageRoot = Join-Path $workRoot "stage"
$portableZip = Join-Path $workRoot "payload.zip"
New-Item -ItemType Directory -Force -Path $InstallerRoot | Out-Null
$publicPortableZip = Join-Path $InstallerRoot "FlyerCheck-portable-windows-x64.zip"
$iexpress = Join-Path $env:SystemRoot "System32\iexpress.exe"

$cargoToml = Get-Content -LiteralPath (Join-Path $packageRoot "Cargo.toml") -Raw
$versionMatch = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) { throw "Could not read Flyer Check version from Cargo.toml." }
$version = $versionMatch.Groups[1].Value
$installer = Join-Path $InstallerRoot ("FlyerCheck-Setup-{0}-Windows-x64.exe" -f $version)
$checksum = "$installer.sha256"

if (-not $SkipPortableBuild) {
    & (Join-Path $PSScriptRoot "build-portable-client.ps1") -Cargo $Cargo -ClientRoot $clientRoot
    if ($LASTEXITCODE -ne 0) { throw "Portable client build failed." }
}

$requiredClientFiles = @(
    "app\flyer-check\flyer-check.exe",
    "runtime\java\bin\java.exe",
    "lib\opendataloader-pdf-cli.jar",
    "flyer-check.cmd",
    "opendataloader-pdf.cmd",
    "check-environment.cmd",
    "README_VI.txt"
)
foreach ($relative in $requiredClientFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $clientRoot $relative) -PathType Leaf)) {
        throw "Portable client is incomplete: $relative"
    }
}

if (-not $SkipSmokeTest) {
    Write-Host "Running portable environment self-test..."
    & (Join-Path $clientRoot "check-environment.cmd")
    if ($LASTEXITCODE -ne 0) { throw "Portable environment self-test failed." }
}

if (Test-Path -LiteralPath $workRoot) {
    Remove-Item -LiteralPath $workRoot -Recurse -Force
}
New-Item -ItemType Directory -Path $stageRoot -Force | Out-Null

Write-Host "Compressing portable client..."
$sevenZip = Get-Command "7z.exe" -ErrorAction SilentlyContinue
if (-not $sevenZip) {
    $bundledSevenZip = "C:\Program Files\7-Zip\7z.exe"
    if (Test-Path -LiteralPath $bundledSevenZip) {
        $sevenZip = Get-Item -LiteralPath $bundledSevenZip
    }
}
if ($sevenZip) {
    Push-Location $clientRoot
    try {
        & $sevenZip.FullName a -tzip -mx=9 -mmt=on $portableZip ".\*"
        if ($LASTEXITCODE -ne 0) { throw "7-Zip compression failed." }
    }
    finally {
        Pop-Location
    }
}
else {
    Compress-Archive -Path (Join-Path $clientRoot "*") -DestinationPath $portableZip -CompressionLevel Optimal
}

Copy-Item -LiteralPath $portableZip -Destination $publicPortableZip -Force
Copy-Item -LiteralPath $portableZip -Destination (Join-Path $stageRoot "payload.zip") -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "setup-installer.ps1") -Destination $stageRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "setup-installer.cmd") -Destination $stageRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "uninstall-installer.ps1") -Destination $stageRoot -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "uninstall-installer.cmd") -Destination $stageRoot -Force
Set-Content -LiteralPath (Join-Path $stageRoot "version.txt") -Value $version -Encoding Ascii

$sedPath = Join-Path $workRoot "flyer-check-installer.sed"
$sourceWithSlash = $stageRoot.TrimEnd('\') + '\'
$sed = @"
[Version]
Class=IEXPRESS
SEDVersion=3

[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=1
HideExtractAnimation=0
UseLongFileName=1
InsideCompressed=0
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=%InstallPrompt%
DisplayLicense=
FinishMessage=
TargetName=%TargetName%
FriendlyName=%FriendlyName%
AppLaunched=%AppLaunched%
PostInstallCmd=<None>
AdminQuietInstCmd=%AppLaunched%
UserQuietInstCmd=%AppLaunched%
SourceFiles=SourceFiles

[Strings]
InstallPrompt="Cai dat OpenDataLoader + Flyer Check ${version}?"
TargetName="$installer"
FriendlyName="OpenDataLoader + Flyer Check $version"
AppLaunched="setup-installer.cmd"
FILE0="payload.zip"
FILE1="setup-installer.ps1"
FILE2="setup-installer.cmd"
FILE3="uninstall-installer.ps1"
FILE4="uninstall-installer.cmd"
FILE5="version.txt"

[SourceFiles]
SourceFiles0="$sourceWithSlash"

[SourceFiles0]
%FILE0%=
%FILE1%=
%FILE2%=
%FILE3%=
%FILE4%=
%FILE5%=
"@
Set-Content -LiteralPath $sedPath -Value $sed -Encoding Default

if (-not (Test-Path -LiteralPath $iexpress -PathType Leaf)) {
    throw "IExpress is not available on this Windows build machine: $iexpress"
}
if (Test-Path -LiteralPath $installer) {
    Remove-Item -LiteralPath $installer -Force
}

Write-Host "Building single-file Windows installer..."
$iexpressProcess = Start-Process `
    -FilePath $iexpress `
    -ArgumentList "/N", $sedPath `
    -Wait `
    -PassThru
if ($iexpressProcess.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $installer -PathType Leaf)) {
    throw "IExpress installer build failed."
}

$signature = Get-AuthenticodeSignature -LiteralPath $installer
$hash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath $checksum -Value ("{0}  {1}" -f $hash, (Split-Path -Leaf $installer)) -Encoding Ascii

$sizeMiB = [math]::Round((Get-Item -LiteralPath $installer).Length / 1MB, 2)
Write-Host "Installer: $installer ($sizeMiB MiB)"
Write-Host "SHA256:   $hash"
if ($signature.Status -ne "Valid") {
    Write-Warning "The installer is not code-signed. Windows SmartScreen may warn on client machines."
}

if (-not $KeepWork) {
    Remove-Item -LiteralPath $workRoot -Recurse -Force
}
