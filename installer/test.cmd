@echo off
rem Starts the final tests of RASwitcher. TESTS.md tells what they do.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0test.ps1" %*
pause
