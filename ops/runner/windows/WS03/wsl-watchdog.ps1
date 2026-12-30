param(
    [string]$Distro        = 'Ubuntu',
    [string]$RunnerUser    = 'tykj',
    [string]$KeepAliveTask = 'TOPEMS-WSL-KeepAlive',
    [string]$LogPath       = 'C:\ProgramData\topems\log\wsl-watchdog.log'
)
# 2026-12-25 收口版：单一锚点不变量�?) 保活任务在跑�?) distro 能应答；
# 3) 锚点会话（tail -f /dev/null / sleep 999999）必须恰�?1 个，多则保留最新、其余清理�?# 背景：外�?ssh/cmd 会重复直连拉起锚点，历史累积 61 个会话与 wslhost 中继泄漏�?if (Get-ScheduledTask -TaskName 'TOPEMS-WSL-KeepAlive-S4U' -ErrorAction SilentlyContinue) { $KeepAliveTask = 'TOPEMS-WSL-KeepAlive-S4U' }
$ErrorActionPreference = 'Continue'
$ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
function L($m) { Add-Content -Path $LogPath -Value ("$ts $m") -Encoding UTF8 }

$task  = Get-ScheduledTask -TaskName $KeepAliveTask -ErrorAction SilentlyContinue
$state = if ($task) { "$($task.State)" } else { 'MISSING' }
$fixed = $false
if ($state -ne 'Running') {
    try { if ($task.Settings.Enabled -eq $false) { Enable-ScheduledTask -TaskName $KeepAliveTask -ErrorAction SilentlyContinue | Out-Null }; Start-ScheduledTask -TaskName $KeepAliveTask -ErrorAction Stop; $fixed = $true } catch {}
}
$wsl = Join-Path $env:ProgramFiles 'WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'wsl.exe' }
try {
    $r = & $wsl -d $Distro -u $RunnerUser -e /bin/echo alive 2>$null
    if ("$r" -notmatch 'alive') { $fixed = $true }
} catch { $fixed = $true }

# --- 锚点不变量：恰好 1 �?---
$anchors = @(Get-CimInstance Win32_Process -Filter "Name='wsl.exe'" -ErrorAction SilentlyContinue |
  Where-Object { $_.CommandLine -match 'tail -f /dev/null' -or $_.CommandLine -match 'sleep 999999' } |
  Sort-Object CreationDate)
$pruned = 0
if ($anchors.Count -gt 1) {
    $keep = $anchors[-1]
    foreach ($a in $anchors[0..($anchors.Count - 2)]) {
        if ($a.ProcessId -eq $keep.ProcessId) { continue }
        try { Stop-Process -Id $a.ProcessId -Force -ErrorAction Stop; $pruned++ } catch {}
    }
}
$after = @(Get-CimInstance Win32_Process -Filter "Name='wsl.exe'" -ErrorAction SilentlyContinue |
  Where-Object { $_.CommandLine -match 'tail -f /dev/null' -or $_.CommandLine -match 'sleep 999999' }).Count
$wh = @(Get-Process wslhost -ErrorAction SilentlyContinue).Count
L ("keepalive=$state fixed=$fixed anchors_before=$($anchors.Count) pruned=$pruned anchors_after=$after wslhost=$wh")

$lines = Get-Content $LogPath -ErrorAction SilentlyContinue
if ($lines.Count -gt 800) { $lines | Select-Object -Last 400 | Set-Content $LogPath }
