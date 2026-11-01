@echo off
set "TEST_ROOT=%~dp0"
cd /d "%TEST_ROOT%bin\Release\net8.0"
start "" wmi_test.exe
echo Started wmi_test.exe as admin
pause
