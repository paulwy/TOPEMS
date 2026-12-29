@echo off
rem TOPEMS WSL2 keepalive anchor launcher (canonical single copy for all hosts, 2026-12-28)
rem Idempotent: if an anchor session for the same distro already exists, exit 0 (no new session).
setlocal
if "%RUNNER_WSL_DISTRO%"=="" set "RUNNER_WSL_DISTRO=Ubuntu"
if "%RUNNER_WSL_USER%"=="" set "RUNNER_WSL_USER=tykj"
set "WSL="
if exist "%ProgramFiles%\WSL\wsl.exe" set "WSL=%ProgramFiles%\WSL\wsl.exe"
if "%WSL%"=="" (
  echo [wsl-keepalive] cannot find Store wsl.exe 1>&2
  exit /b 1
)
powershell -NoProfile -Command "$d='%RUNNER_WSL_DISTRO%'; $p=@(Get-CimInstance Win32_Process -Filter \"Name='wsl.exe'\" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -match 'tail -f /dev/null' -and $_.CommandLine -match $d }); if ($p.Count -ge 1) { exit 0 } else { exit 7 }"
if "%errorlevel%"=="0" goto :eof
"%WSL%" -d %RUNNER_WSL_DISTRO% -u %RUNNER_WSL_USER% -- bash -c "exec tail -f /dev/null"