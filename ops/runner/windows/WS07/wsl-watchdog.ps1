param(
    [string]$Distro        = 'Ubuntu',
    [string]$RunnerUser    = 'tykj',
    [string]$KeepAliveTask = 'TOPEMS-WSL-KeepAlive',
    [string]$LogPath       = 'C:\ProgramData\topems\log\wsl-watchdog.log'
)
# 2026-12-25 收口版：单一锚点不变�?+ 一次性受控动作（set_wd2m 标志�?$ErrorActionPreference = 'Continue'
$ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
function L($m) { Add-Content -Path $LogPath -Value ("$ts $m") -Encoding UTF8 }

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
} catch { $fixed = $true }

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
