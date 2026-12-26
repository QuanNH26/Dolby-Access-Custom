@echo off
rem Double-click once: makes the key that signs Vellotone updates and gives it to GitHub. See make-update-key.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0make-update-key.ps1"
pause
