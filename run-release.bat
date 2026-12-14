@echo off
setlocal
cd /d "%~dp0" || exit /b 1
python -I scripts\release.py %*
if errorlevel 1 (
  echo Release stopped. Do not distribute any output from this run.
  exit /b 1
)
exit /b 0
