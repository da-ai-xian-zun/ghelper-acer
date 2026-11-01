@echo off
REM Self-elevate to admin
net session >nul 2>&1
if %errorlevel% neq 0 (
    powershell -NoProfile -Command "Start-Process 'powershell.exe' -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File ""%~dp0explore.ps1""' -Verb RunAs -Wait"
    exit /b
)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0explore.ps1"
