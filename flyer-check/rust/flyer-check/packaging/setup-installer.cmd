@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup-installer.ps1"
if errorlevel 1 (
  echo.
  echo [ERROR] Installation failed. See the messages above.
  exit /b 1
)
exit /b 0
