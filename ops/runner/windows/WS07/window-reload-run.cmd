@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\ProgramData\topems\bin\wsl-idle-reload.ps1 -Distro Ubuntu-26.04 -KeepTask "TOPEMS-WSL-KeepAlive" -MaxWaitHours 10
