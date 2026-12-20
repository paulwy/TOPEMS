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
            if ("$($t.State)" -eq 'Disabled') {
                Ok "计划任务 $($t.TaskName) 仍是 -u root，但已 Disabled（不可触发）"
                continue
            }
            $rootTasks += $t.TaskName
            Add-Problem "计划任务用 -u root 开 WSL 会话：$($t.TaskName) :: $cmd"
        }
    }
}
if ($rootTasks.Count -eq 0) { Ok '计划任务里没有 -u root 的 wsl.exe 调用' }

# 2) 宿主侧脚本正文里也不能有 -u root（脚本漂移常见形态）
$files = Get-ChildItem -Path (Join-Path $ScriptRoot 'wsl-*') -Include *.ps1,*.cmd -ErrorAction SilentlyContinue | Where-Object { -not $_.PSIsContainer }
foreach ($f in $files) {
    if ($f.Name -eq 'wsl-fleet-audit.ps1') { continue }   # 本脚本的说明文字会提到 -u root
    # 只判「真会被执行的行」：注释里的反面教材（"不要用 -u root"）不算问题
    $raw = (Get-Content $f.FullName -Raw -ErrorAction SilentlyContinue)
    if ($raw) { $raw = $raw -replace '(?s)<#.*?#>', '' }          # 块注释 <# ... #>（说明文字常在这里）
    $lines = ($raw -split "`r?`n") |
        Where-Object { $_ -notmatch '^\s*(#|rem\b|::)' }
    $hit = $lines | Where-Object { $_ -match 'wsl(\.exe)?.*-u\s+root' }
    if ($hit) { Add-Problem ("宿主脚本里仍写死 -u root：{0} :: {1}" -f $f.FullName, ($hit -join ' / ')) }
}
if ($files.Count -gt 0) { Ok ("扫描宿主脚本 {0} 份" -f $files.Count) } else { Add-Problem "在 $ScriptRoot 下找不到 wsl-*.ps1 / wsl-*.cmd（宿主侧脚本未部署？）" }

# 3) 保活会话必须在跑：它才是让 distro 活着的那个会话
$ka = Get-ScheduledTask -TaskName $KeepAliveTask -ErrorAction SilentlyContinue
if (-not $ka) {
    Add-Problem "缺保活任务 $KeepAliveTask（没有它，任何一次会话退出都会带走 distro）"
} else {
    $kaAction = ($ka.Actions | ForEach-Object { "$($_.Execute) $($_.Arguments)" }) -join ' '
    # 保活脚本默认 distro 是 Ubuntu；宿主若是 Ubuntu-26.04 这类名字，不传就会 wsl.exe 直接失败，
    # 任务秒退成 Ready、last=-1，看着「有任务」实际一次没起来（ws03/ws07 12-14 注册即踩）。
    $kaDistro = $null
    if ($kaAction -match 'RUNNER_WSL_DISTRO=([^\s&"]+)') { $kaDistro = $Matches[1] }
    elseif ($kaAction -match 'wsl(\.exe)?\s+-d\s+([^\s&"]+)') { $kaDistro = $Matches[2] }
    if (-not $kaDistro) {
        Add-Problem "保活任务没指定 distro（脚本默认 Ubuntu）：实际 distro 是 $Distro 时会秒退成 Ready"
    } elseif ($kaDistro -ne $Distro) {
        Add-Problem "保活任务 distro=$kaDistro 与实际 $Distro 不一致（会秒退）"
    }
    if ("$($ka.Principal.UserId)" -match '(?i)SYSTEM|S-1-5-18') {
        Add-Problem "保活任务以 SYSTEM 运行：SYSTEM 账户用不了 WSL，任务会秒退（改用登录用户）"
    }
    # LastTaskResult：267009 (0x41301)=任务正在运行；0=正常退出；其余（-1/0xFFFFFFFF/非 0）=上次没起来。
    # 只判 State 会把「Ready + -1」这种任务在、一次没起来的形态打成 Ok，必须连同结果一起判。
    $kaInfo = Get-ScheduledTaskInfo -TaskName $KeepAliveTask -ErrorAction SilentlyContinue
    $lastResult = if ($kaInfo) { [int64]$kaInfo.LastTaskResult } else { $null }
    $taskRunning = 267009
    if ("$($ka.State)" -ne 'Running' -and "$($ka.State)" -ne 'Ready') {
        Add-Problem "保活任务 $KeepAliveTask 状态异常：$($ka.State)"
    } elseif ($null -ne $lastResult -and $lastResult -ne 0 -and $lastResult -ne $taskRunning) {
        Add-Problem "保活任务 $KeepAliveTask 上次执行结果 LastTaskResult=$lastResult（任务在但没起来；运行中应为 267009，退出码 0 为正常退出）"
    } elseif ("$($ka.State)" -eq 'Ready' -and $lastResult -eq 0) {
        Add-Problem "保活任务 $KeepAliveTask 已退出（Ready，LastTaskResult=0）：长驻保活不应退出，distro 会被带走"
    } elseif ("$($ka.State)" -eq 'Ready' -and -not $kaDistro) {
        # 已经在上面的 distro 检查里报过，这里不重复
    } else {
        Ok "保活任务 $KeepAliveTask = $($ka.State)（LastTaskResult=$lastResult, distro=$kaDistro, user=$($ka.Principal.UserId)）"
    }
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

# 6) Windows 侧不能有 Runner.Listener：Windows 监听的语义跑不了 Linux 作业
#    实证（job 152334057493，2026-12-15）：`runs-on: [self-hosted, Linux, X64, topems-ci, lane-2]`
#    的 OpenAPI Contract Gate 落到名为 topems-win-02 的 Windows 监听器上，
#    第一步就跑不动，吊满 40 分钟 timeout 后被取消，呈现成「门禁随机红、换分支不消失」。
#    作业只应在 WSL 内跑，Windows 侧留任何监听器都是隐患。
$winListeners = @()
$winListeners += Get-Process -Name 'Runner.Listener' -ErrorAction SilentlyContinue
$winSvc = Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*actions.runner*' -or $_.DisplayName -like '*GitHub Actions*' }
if ($winListeners.Count -gt 0) {
    Add-Problem ("Windows 侧仍有 Runner.Listener 进程：{0}（会以 Windows 语义接走 Linux 作业）" -f (($winListeners | ForEach-Object { $_.Id }) -join ','))
}
if ($winSvc) {
    Add-Problem ("Windows 侧仍有 Actions runner 服务：{0}" -f (($winSvc | ForEach-Object { $_.Name }) -join ','))
}
if ($winListeners.Count -eq 0 -and -not $winSvc) { Ok 'Windows 侧没有 Runner.Listener 进程/服务' }

Write-Output ''
if ($problems.Count -eq 0) { Write-Output 'AUDIT OK'; exit 0 }
Write-Output ("AUDIT FAIL：{0} 项" -f $problems.Count)
exit 1
