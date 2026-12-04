@echo off
rem Build + test ban dev vao target-dev (khong dung den target\release dang chay tren Marker).
cd /d D:\flyer-check
call env\setup-env.cmd >nul 2>nul
cd /d D:\mandai-system
set "CARGO_TARGET_DIR=D:\mandai-system\target-dev"
cargo build --release --offline 2>&1
if errorlevel 1 exit /b 1
cargo test --release --offline 2>&1
