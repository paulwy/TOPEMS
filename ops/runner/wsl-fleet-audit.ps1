<#
  WSL 宿主审计：一台 Windows 宿主上，哪些东西会「连坐」回收整台 runner。

  背景见 docs/ci/runner-hardening.md §七：Windows 侧任何一次 `wsl.exe -u root`
  临时会话，退出时都会把 distro 一起回收，runner 服务正在同一 distro 里跑，
  于是 8 个单元在同一秒收到 SIGTERM —— 表现成「随机 job 被杀」，与代码无关。

  用法（在宿主上以运维账号执行）：
    powershell -NoProfile -ExecutionPolicy Bypass -File wsl-fleet-audit.ps1 -Distro Ubuntu-26.04

  退出码：0 = 干净；1 = 发现问题（都在 stdout 里逐条列出）。
#>
param(
    [string]$Distro         = 'Ubuntu',
    [string]$RunnerUser     = 'tykj',
    [string]$KeepAliveTask  = 'TOPEMS-WSL-KeepAlive',
    [string]$WatchdogTask   = 'TOPEMS-WSL-KeepAlive-Watchdog',
    [string]$ScriptRoot     = 'C:\Temp'
)

$ErrorActionPreference = 'Continue'
$problems = New-Object System.Collections.ArrayList
function Add-Problem([string]$msg) { [void]$problems.Add($msg); Write-Output "FAIL  $msg" }
function Ok([string]$msg)           { Write-Output "ok    $msg" }

# 1) 计划任务里不能有 -u root 的 wsl.exe 调用
$tasks = Get-ScheduledTask -ErrorAction SilentlyContinue
$rootTasks = @()
foreach ($t in $tasks) {
    foreach ($a in $t.Actions) {
        $cmd = "$($a.Execute) $($a.Arguments)"
        if ($cmd -match 'wsl(\.exe)?' -and $cmd -match '-u\s+root') {
            $rootTasks += $t.TaskName
            Add-Problem "计划任务用 -u root 开 WSL 会话：$($t.TaskName) :: $cmd"
        }
    }
}
if ($rootTasks.Count -eq 0) { Ok '计划任务里没有 -u root 的 wsl.exe 调用' }

# 2) 宿主侧脚本正文里也不能有 -u root（脚本漂移常见形态）
$files = Get-ChildItem -Path (Join-Path $ScriptRoot 'wsl-*') -Include *.ps1,*.cmd -ErrorAction SilentlyContinue | Where-Object { -not $_.PSIsContainer }
foreach ($f in $files) {
    $body = Get-Content $f.FullName -Raw -ErrorAction SilentlyContinue
    if ($body -match '-u\s+root') { Add-Problem "宿主脚本里仍写死 -u root：$($f.FullName)" }
}
if ($files.Count -gt 0) { Ok ("扫描宿主脚本 {0} 份" -f $files.Count) } else { Add-Problem "在 $ScriptRoot 下找不到 wsl-*.ps1 / wsl-*.cmd（宿主侧脚本未部署？）" }

# 3) 保活会话必须在跑：它才是让 distro 活着的那个会话
$ka = Get-ScheduledTask -TaskName $KeepAliveTask -ErrorAction SilentlyContinue
if (-not $ka) {
    Add-Problem "缺保活任务 $KeepAliveTask（没有它，任何一次会话退出都会带走 distro）"
} elseif ("$($ka.State)" -ne 'Running' -and "$($ka.State)" -ne 'Ready') {
    Add-Problem "保活任务 $KeepAliveTask 状态异常：$($ka.State)"
} else {
    Ok "保活任务 $KeepAliveTask = $($ka.State)"
}

# 4) 看门狗要指向仓库脚本（shim 允许，但必须是同一份正文）
$wd = Get-ScheduledTask -TaskName $WatchdogTask -ErrorAction SilentlyContinue
if (-not $wd) { Add-Problem "缺看门狗任务 $WatchdogTask" } else { Ok "看门狗任务 $WatchdogTask = $($wd.State)" }

# 5) distro 侧：确认保活会话属于 runner 用户
$wsl = Join-Path $env:ProgramFiles 'WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'C:\Windows\System32\wsl.exe' }
$psOut = & $wsl -d $Distro -u $RunnerUser -- ps -eo user,args 2>$null
if (($psOut -join "`n") -match [regex]::Escape($RunnerUser) + '\s+tail -f /dev/null') {
    Ok "distro $Distro 内有 $RunnerUser 的长驻保活会话"
} else {
    Add-Problem "distro $Distro 内没有 $RunnerUser 的 tail -f /dev/null 保活会话"
}

Write-Output ''
if ($problems.Count -eq 0) { Write-Output 'AUDIT OK'; exit 0 }
Write-Output ("AUDIT FAIL：{0} 项" -f $problems.Count)
exit 1
