param(
    [string]$LogPath = 'C:\ProgramData\topems\log\wsl-watchdog.log'
)
# v2 (2026-12-28): 自检测发行版与当前启用的保活任务；先 Enable 再 Start；锚点裁剪到 1
$ErrorActionPreference = 'Continue'
$ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
function L($m) { Add-Content -Path $LogPath -Value ("$ts $m") -Encoding UTF8 }

# --- 发行版：从注册表 Lxss 取（默认发行版优先） ---
$distro = $null
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Lxss'
foreach ($c in (Get-ChildItem $k -ErrorAction SilentlyContinue)) {
    $p = Get-ItemProperty $c.PSPath
    if ($p.VhdFileName) { $distro = $p.DistributionName; break }
    if (-not $distro) { $distro = $p.DistributionName }
}
if (-not $distro) { $distro = 'Ubuntu' }

# --- 保活任务：优先 S4U，否则取唯一启用者 ---
$cands = @(Get-ScheduledTask | Where-Object { $_.TaskName -like 'TOPEMS-WSL-KeepAlive*' -and $_.TaskName -notlike '*Watchdog*' })
$ka = $cands | Where-Object { $_.TaskName -like '*-S4U' -and $_.Settings.Enabled } | Select-Object -First 1
if (-not $ka) { $ka = $cands | Where-Object { $_.Settings.Enabled } | Select-Object -First 1 }
if (-not $ka) { $ka = $cands | Select-Object -First 1 }

$state = if ($ka) { "$($ka.State)" } else { 'MISSING' }
$name  = if ($ka) { $ka.TaskName } else { '' }
$fixed = $false
$anchorsPre = @(Get-CimInstance Win32_Process -Filter "Name='wsl.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.CommandLine -match 'tail -f /dev/null' }).Count
if ($ka -and $state -ne 'Running' -and $anchorsPre -lt 1) {
    try {
        if ($ka.Settings.Enabled -eq $false) { Enable-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue | Out-Null }
        Start-ScheduledTask -TaskName $name -ErrorAction Stop
        $fixed = $true
    } catch {}
}

$wsl = Join-Path $env:ProgramFiles 'WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'wsl.exe' }

# 压制多余启用的保活任务（只留 $name）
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

# --- 锚点恰好 1 个 ---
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
    Where-Object { $_.CommandLine -match 'tail -f /dev/null' }).Count
$wh = @(Get-Process wslhost -ErrorAction SilentlyContinue).Count
L ("keepalive=$state task=$name distro=$distro fixed=$fixed anchors_before=$($anchors.Count) pruned=$pruned anchors_after=$after wslhost=$wh disabled_extra=$($disabled.Count)")
$lines = Get-Content $LogPath -ErrorAction SilentlyContinue
if ($lines.Count -gt 800) { $lines | Select-Object -Last 400 | Set-Content $LogPath }
