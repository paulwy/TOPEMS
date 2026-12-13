@echo off
rem WSL2 宿主（WS10 类）的常驻保活会话。
rem 要点：必须用 runner 用户（默认 tykj），且长驻不超时。
rem 用 -u root 或带超时的临时会话，会话关闭时 WSL 会回收该用户下的全部进程，
rem runner 服务随之被 SIGTERM —— 表现成「每 15 分钟集体掉线」。
rem 详见 docs/ci/runner-hardening.md §七。
setlocal
if "%RUNNER_WSL_DISTRO%"=="" set "RUNNER_WSL_DISTRO=Ubuntu"
if "%RUNNER_WSL_USER%"=="" set "RUNNER_WSL_USER=tykj"
set "WSL="
if exist "%ProgramFiles%\WSL\wsl.exe" set "WSL=%ProgramFiles%\WSL\wsl.exe"
if "%WSL%"=="" (
  echo [wsl-keepalive] 找不到 Store 版 wsl.exe，退出 1>&2
  exit /b 1
)
"%WSL%" -d %RUNNER_WSL_DISTRO% -u %RUNNER_WSL_USER% -- bash -c "exec tail -f /dev/null"