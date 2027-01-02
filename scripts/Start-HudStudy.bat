@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Start-HudStudy.ps1" %*
if errorlevel 1 pause
