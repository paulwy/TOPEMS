param(
    [string]$LogPath = ''
)
# v2.2 (2026-12-28): v2.1 的改进（日志目录回退、按 VhdFileName 选发行版、按父进程认领锚点）
# + 锚点门：已有锚点就不再去 Start keepalive 任务（否则每 10 分钟一次「拉起→又裁掉」的抖动）。
# 判据不变：锚点进程恰 1，不以外层任务 Running 为准。
$ErrorActionPreference = 'Continue'
if (-not $LogPath) {
    if (Test-Path 'C:\ProgramData\topems\log') { $LogPath = 'C:\ProgramData\topems\log\wsl-watchdog.log' }
    else { $LogPath = 'C:\ProgramData\topems\wsl-watchdog.log' }
}
$ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
function L($m) { Add-Content -Path $LogPath -Value ("$ts $m") -Encoding UTF8 }

function Get-Anchors {
    @(Get-CimInstance Win32_Process -Filter "Name='wsl.exe'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -match 'tail -f /dev/null' } | Sort-Object CreationDate)
}

$distro = $null
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss'
foreach ($c in (Get-ChildItem $k -ErrorAction SilentlyContinue)) {
    $p = Get-ItemProperty $c.PSPath
    if ($p.DistributionName -and $p.VhdFileName) { $distro = $p.DistributionName; break }
    if (-not $distro -and $p.DistributionName) { $distro = $p.DistributionName }
}
if (-not $distro) { $distro = 'Ubuntu' }

$wsl = Join-Path $env:ProgramFiles 'WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'wsl.exe' }

$cands = @(Get-ScheduledTask | Where-Object { $_.TaskName -like 'TOPEMS-WSL-KeepAlive*' -and $_.TaskName -notlike '*Watchdog*' })
$ka = $cands | Where-Object { $_.TaskName -like '*-S4U' -and $_.Settings.Enabled } | Select-Object -First 1
if (-not $ka) { $ka = $cands | Where-Object { $_.Settings.Enabled } | Select-Object -First 1 }
if (-not $ka) { $ka = $cands | Select-Object -First 1 }

$state = if ($ka) { "$($ka.State)" } else { 'MISSING' }
$name = if ($ka) { $ka.TaskName } else { '' }
$before = @(Get-Anchors)
$fixed = $false
$skipped = ''

if ($ka -and $state -ne 'Running') {
    if ($before.Count -ge 1) {
        $skipped = 'anchor-alive'
    } else {
        try {
            if ($ka.Settings.Enabled -eq $false) { Enable-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue | Out-Null }
            Start-ScheduledTask -TaskName $name -ErrorAction Stop
            $fixed = $true
        } catch {}
    }
}

$extra = @($cands | Where-Object { $_.TaskName -ne $name -and $_.Settings.Enabled })
$disabled = @()
foreach ($e in $extra) {
    schtasks.exe /Change /TN $e.TaskName /DISABLE 2>$null | Out-Null
    $disabled += $e.TaskName
}

try {
    $r = & $wsl -d $distro -u tykj -e /bin/echo alive 2>$null
    if ("$r" -notmatch 'alive') { $fixed = $true }
} catch { $fixed = $true }

$anchors = @(Get-Anchors)
$pruned = 0
$keptBy = 'oldest'
if ($anchors.Count -gt 1) {
    $keep = $null
    foreach ($a in $anchors) {
        $par = Get-CimInstance Win32_Process -Filter "ProcessId=$($a.ParentProcessId)" -ErrorAction SilentlyContinue
        if ($par -and $par.CommandLine -and $par.CommandLine -match 'wsl-keepalive') { $keep = $a; $keptBy = 'task'; break }
    }
    if (-not $keep) { $keep = $anchors[0]; $keptBy = 'oldest' }
    foreach ($a in $anchors) {
        if ($a.ProcessId -eq $keep.ProcessId) { continue }
        try { Stop-Process -Id $a.ProcessId -Force -ErrorAction Stop; $pruned++ } catch {}
    }
}
$after = @(Get-Anchors).Count
$wh = @(Get-Process wslhost -ErrorAction SilentlyContinue).Count
L ("keepalive=$state task=$name distro=$distro fixed=$fixed skipped=$skipped anchors_before=$($before.Count) pruned=$pruned anchors_after=$after wslhost=$wh disabled_extra=$($disabled.Count) kept=$keptBy")
$lines = Get-Content $LogPath -ErrorAction SilentlyContinue
if ($lines.Count -gt 800) { $lines | Select-Object -Last 400 | Set-Content $LogPath }
