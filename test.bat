@echo off
setlocal
cd /d "%~dp0" || exit /b 1
python -I scripts\test.py
exit /b %errorlevel%
