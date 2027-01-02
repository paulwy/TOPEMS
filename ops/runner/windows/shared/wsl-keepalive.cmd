@echo off
rem TOPEMS WSL2 keepalive anchor launcher (canonical single copy for all hosts, 2026-12-28)
rem Idempotent: if an anchor session for the same distro already exists, exit 0 (no new session).
rem Distro resolution order (2027-01-02, single source of truth = host-ip.tsv, local row col 3):
rem   1) C:\ProgramData\topems\host-ip.tsv row matching %COMPUTERNAME%
rem   2) %RUNNER_WSL_DISTRO% (legacy task-action override, fallback only)
rem   3) Ubuntu
setlocal
set "FROM_FILE="
rem Data rows are pre-filtered with findstr. host-ip.tsv is UTF-8 with Chinese comments and
rem LF-only endings; cmd "for /f" under a CJK code page (936) consumes the LF that follows a
rem comment byte pair, gluing the first data row (WS04) onto the comment block so it silently
rem never matches. findstr walks raw bytes and is immune, so filter to "^WS[0-9]" first.
if exist "%ProgramData%\topems\host-ip.tsv" for /f "usebackq tokens=1,3" %%a in (`findstr /b /r "^WS[0-9]" "%ProgramData%\topems\host-ip.tsv"`) do if /i "%%a"=="%COMPUTERNAME%" set "FROM_FILE=%%b"
if not "%FROM_FILE%"=="" set "RUNNER_WSL_DISTRO=%FROM_FILE%"
if "%RUNNER_WSL_DISTRO%"=="" set "RUNNER_WSL_DISTRO=Ubuntu"
if "%RUNNER_WSL_USER%"=="" set "RUNNER_WSL_USER=tykj"
rem Leave a one-line breadcrumb of the resolution (overwritten each run; failure must not block startup)
set "STATE=%ProgramData%\topems\state"
if not exist "%STATE%" md "%STATE%" 2>nul
>"%STATE%\wsl-keepalive-distro.txt" echo distro=%RUNNER_WSL_DISTRO% src=%FROM_FILE%
set "WSL="
if exist "%ProgramFiles%\WSL\wsl.exe" set "WSL=%ProgramFiles%\WSL\wsl.exe"
if "%WSL%"=="" (
  echo [wsl-keepalive] cannot find Store wsl.exe 1>&2
  exit /b 1
)
powershell -NoProfile -Command "$d='%RUNNER_WSL_DISTRO%'; $p=@(Get-CimInstance Win32_Process -Filter \"Name='wsl.exe'\" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -match 'tail -f /dev/null' -and $_.CommandLine -match $d }); if ($p.Count -ge 1) { exit 0 } else { exit 7 }"
if "%errorlevel%"=="0" goto :eof
echo [wsl-keepalive] anchor missing, starting: distro=%RUNNER_WSL_DISTRO% user=%RUNNER_WSL_USER%
"%WSL%" -d %RUNNER_WSL_DISTRO% -u %RUNNER_WSL_USER% -- bash -c "exec tail -f /dev/null"
