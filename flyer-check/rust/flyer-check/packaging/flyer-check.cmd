@echo off
setlocal

set "CLIENT_ROOT=%~dp0"
set "FLYER_EXE=%CLIENT_ROOT%app\flyer-check\flyer-check.exe"
set "OPENDATALOADER_CLIENT_HOME=%CLIENT_ROOT%"

rem Kho List phai co dinh theo may, khong theo thu muc go lenh: neu khong, moi
rem thu muc lam viec sinh mot kho rieng va lich su ky truoc bi chia nho.
rem Kho nam ngoai thu muc cai dat nen go cai dat khong xoa du lieu ky truoc.
if not defined FLYER_CHECK_STORE (
  set "FLYER_CHECK_STORE=%LOCALAPPDATA%\FlyerCheck\store"
)
if not exist "%FLYER_CHECK_STORE%" mkdir "%FLYER_CHECK_STORE%" 2>nul

if not exist "%FLYER_EXE%" (
  echo [ERROR] Flyer Check executable was not found: "%FLYER_EXE%" 1>&2
  exit /b 2
)

"%FLYER_EXE%" %*
exit /b %ERRORLEVEL%
