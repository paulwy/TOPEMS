<#
  WSL2 宿主探活（WS10 类）：
    1) 保活任务在跑；没在跑就拉起来；
    2) distro 能应答一次最小命令。

  关键约束：探活的 wsl.exe 必须用 runner 用户（默认 tykj）。
  用 -u root 开会话，会话关闭时 WSL 会回收该用户下的进程，runner 随即被 SIGTERM，
  日志表现为 8 个单元在同一秒 Shutting down runner listener（详见 docs/ci/runner-hardening.md §七）。
#>
param(
    [string]$Distro       = 'Ubuntu',
    [string]$RunnerUser   = 'tykj',
    [string]$KeepAliveTask = 'TOPEMS-WSL-KeepAlive',
    [string]$LogPath      = (Join-Path $env:USERPROFILE 'wsl-watchdog.log')
)

$ErrorActionPreference = 'Continue'
$ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'

$task  = Get-ScheduledTask -TaskName $KeepAliveTask -ErrorAction SilentlyContinue
$state = if ($task) { "$($task.State)" } else { 'MISSING' }
$fixed = $false
if ($state -ne 'Running') {
    try { Start-ScheduledTask -TaskName $KeepAliveTask -ErrorAction Stop; $fixed = $true } catch {}
}

$wsl = Join-Path $env:ProgramFiles 'WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'wsl.exe' }
try {
    $r = & $wsl -d $Distro -u $RunnerUser -e /bin/echo alive 2>$null
    if ("$r" -notmatch 'alive') { $fixed = $true }
} catch {
    $fixed = $true
}

Add-Content -Path $LogPath -Value "$ts keepalive=$state fixed=$fixed"
$lines = Get-Content $LogPath -ErrorAction SilentlyContinue
if ($lines.Count -gt 800) { $lines | Select-Object -Last 400 | Set-Content $LogPath }