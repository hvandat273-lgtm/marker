@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

rem Giao dien web kiem tra to roi: chay Claude Code CLI tren may nay, mo http://localhost:3939
rem Dung Node portable trong env\node neu co, khong thi dung Node da cai tren may.
set "NODE=%~dp0env\node\node.exe"
if not exist "%NODE%" set "NODE=node"
"%NODE%" --version >nul 2>&1
if errorlevel 1 (
  echo [LOI] Khong tim thay Node.js. Hay chep lai thu muc env\node hoac cai Node.js 20 tro len.
  pause
  exit /b 1
)
if not exist "web-ui\client\dist\index.html" (
  echo [LOI] Thieu giao dien da build: web-ui\client\dist. Hay chep lai day du thu muc web-ui.
  pause
  exit /b 1
)

title Flyer Check Web UI - dong cua so nay de tat
"%NODE%" "web-ui\server\src\cli.mjs" --open
if errorlevel 1 pause
