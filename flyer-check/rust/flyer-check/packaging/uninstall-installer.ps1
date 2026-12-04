param(
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"
$installDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$fullInstallDir = [System.IO.Path]::GetFullPath($installDir).TrimEnd('\')
$root = [System.IO.Path]::GetPathRoot($fullInstallDir).TrimEnd('\')

if ($fullInstallDir -eq $root -or $fullInstallDir.Length -lt 10) {
    throw "Unsafe uninstall directory: $fullInstallDir"
}
if (-not (Test-Path -LiteralPath (Join-Path $fullInstallDir "app\flyer-check\flyer-check.exe"))) {
    throw "Flyer Check installation was not found at: $fullInstallDir"
}

if (-not $Quiet -and $env:FLYER_CHECK_UNINSTALL_QUIET -ne "1") {
    Add-Type -AssemblyName System.Windows.Forms
    $answer = [System.Windows.Forms.MessageBox]::Show(
        "Ban co muon go OpenDataLoader + Flyer Check?",
        "Go cai dat",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Question
    )
    if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) {
        exit 0
    }
}

$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\OpenDataLoader Flyer Check"
if (Test-Path -LiteralPath $startMenu) {
    Remove-Item -LiteralPath $startMenu -Recurse -Force
}
$desktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "Flyer Check.lnk"
if (Test-Path -LiteralPath $desktopShortcut) {
    Remove-Item -LiteralPath $desktopShortcut -Force
}
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenDataLoaderFlyerCheck"
if (Test-Path -LiteralPath $uninstallKey) {
    Remove-Item -LiteralPath $uninstallKey -Recurse -Force
}

$cleanup = Join-Path $env:TEMP ("flyer-check-remove-{0}.cmd" -f [guid]::NewGuid().ToString("N"))
$cleanupContent = @"
@echo off
setlocal
for /L %%I in (1,1,20) do (
  rmdir /s /q "$fullInstallDir" 2>nul
  if not exist "$fullInstallDir" goto done
  timeout /t 1 /nobreak >nul
)
:done
del /f /q "%~f0" >nul 2>&1
"@
Set-Content -LiteralPath $cleanup -Value $cleanupContent -Encoding Ascii
Start-Process -FilePath $env:ComSpec -ArgumentList "/d", "/c", "`"$cleanup`"" -WindowStyle Hidden

exit 0
