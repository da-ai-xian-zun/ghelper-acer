@echo off
:: Self-elevate to admin
net session >nul 2>&1
if %errorlevel% neq 0 (
    powershell -Command "Start-Process '%~f0' -Verb RunAs"
    exit /b
)

echo =========================================
echo  Acer WMI Comprehensive Fan and Battery Test
echo =========================================
echo.
set "TEST_ROOT=%~dp0"
cd /d "%TEST_ROOT%bin\Release\net8.0"
echo Running tests... This will take about 2 minutes.
wmi_test.exe > "%TEST_ROOT%wmi_test_results.txt" 2>&1
echo.
echo =========================================
echo  Results written to: %TEST_ROOT%wmi_test_results.txt
echo =========================================
pause
