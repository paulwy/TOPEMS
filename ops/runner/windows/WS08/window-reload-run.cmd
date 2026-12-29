@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\ProgramData\topems\bin\wsl-idle-reload.ps1 -Distro Ubuntu -KeepTask "TOPEMS-WSL-KeepAlive-User" -MaxWaitHours 10
