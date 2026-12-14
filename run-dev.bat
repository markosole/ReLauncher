@echo off
setlocal
cd /d "%~dp0" || exit /b 1
set "CARGO_TARGET_DIR=%CD%\target"
cargo build --locked || exit /b 1
start "" "%CD%\target\debug\ReLauncher.exe" %*
exit /b %errorlevel%
