<#
  WSL 宿主保活：把 Windows 侧常驻客户端注册成「会话 0 + S4U + 每分钟自愈」的计划任务。

  为什么需要它：WSL2 发行版没有任何 Windows 侧客户端时，/init 会请求 systemd 软关机
  （日志 "The system will power off now!"），整台宿主同 distro 里的所有 runner 单元在同一秒
  被 SIGTERM —— 表现成「14 条 lane 周期性集体掉线」。发行版内 mask poweroff.target、
  用 systemd 单元经 interop 反向拉 wsl.exe 都不成立（实测，见 docs/ci/runner-hardening.md §七）。

  设计要点：
    - 主体用 S4U（TASK_LOGON=2）：不存密码、进程落 SessionId=0、不依赖任何交互登录；
    - BootTrigger(8) + LogonTrigger(9) 各带 Repetition.Interval=PT1M：锚点退出后 ≤60s 重建；
    - MultipleInstances=IgnoreNew：锚点在跑时重复触发被跳过；
    - 动作固定走 C:\Temp\wsl-keepalive.cmd（仓库内 ops/runner/wsl-keepalive.cmd 的部署副本），
      发行版名用环境变量 RUNNER_WSL_DISTRO 传入（逐台不同：Ubuntu / Ubuntu-26.04）。

  用法（在宿主上执行，需要提权会话；非提权令牌会得到 0x80070005）：
    powershell -NoProfile -ExecutionPolicy Bypass -File wsl-keepalive-s4u.ps1 -Distro Ubuntu-26.04
    powershell ... -Distro Ubuntu -TaskName TOPEMS-WSL-KeepAlive-S4U -RunLevel 0
#>
param(
    [Parameter(Mandatory = $true)][string]$Distro,
    [string]$TaskName   = 'TOPEMS-WSL-KeepAlive-S4U',
    [string]$User       = "$env:USERDOMAIN\$env:USERNAME",
    [string]$Wrapper    = 'C:\Temp\wsl-keepalive.cmd',
    [int]$RunLevel      = 1,          # 1=Highest（默认）；过滤令牌宿主只能降到 0，且通常仍会被拒
    [int]$RepetitionMin = 1
)

$ErrorActionPreference = 'Continue'
Write-Output ("host={0} distro={1} task={2} runlevel={3}" -f $env:COMPUTERNAME, $Distro, $TaskName, $RunLevel)

if (-not (Test-Path $Wrapper)) {
    Write-Output "FAIL 缺少 $Wrapper：先把 ops/runner/wsl-keepalive.cmd 部署到该路径"
    exit 2
}
if ($Distro -notmatch '^[A-Za-z0-9._-]+$') {
    Write-Output "FAIL 发行版名不合法：$Distro"
    exit 2
}

$svc = New-Object -ComObject Schedule.Service
$svc.Connect()
$root = $svc.GetFolder('\')

$exists = $true
try { $null = $root.GetTask($TaskName) } catch { $exists = $false }
if ($exists) {
    $old = $root.GetTask($TaskName)
    $bak = Join-Path 'C:\Windows\Temp' ("keepalive-" + $TaskName + "-pre.xml")
    Set-Content -Path $bak -Value $old.Xml -Encoding UTF8
    Write-Output ("backup={0} state={1} logon={2}" -f $bak, $old.State, $old.Definition.Principal.LogonType)
    $def = $old.Definition
    & schtasks /end /tn $TaskName 2>&1 | Out-Null
    Start-Sleep -Seconds 2
    $def = $root.GetTask($TaskName).Definition
} else {
    $def = $svc.NewTask(0)
}

$def.RegistrationInfo.Author = 'topems'
$def.RegistrationInfo.Description = 'Session-0 S4U WSL client; keeps /init from soft-powering off the distro without any interactive logon.'
$s = $def.Settings
$s.MultipleInstances      = 2      # IgnoreNew
$s.DisallowStartIfOnBatteries = $false
$s.StopIfGoingOnBatteries = $false
$s.StartWhenAvailable     = $true
$s.ExecutionTimeLimit     = 'PT0S'
$s.RunOnlyIfIdle          = $false
$s.Enabled                = $true

$p = $def.Principal
$p.UserId    = $User
$p.LogonType = 2                  # S4U
$p.RunLevel  = $RunLevel

while ($def.Triggers.Count -gt 0) { $def.Triggers.RemoveAt(1) }
foreach ($type in @(8, 9)) {      # 8=BOOT 9=LOGON（1=TIME，注意别搞混）
    $t = $def.Triggers.Create($type)
    $t.Enabled = $true
    $t.Repetition.Interval = ('PT{0}M' -f $RepetitionMin)
    $t.Repetition.Duration = ''
    $t.Repetition.StopAtDurationEnd = $false
}

while ($def.Actions.Count -gt 0) { $def.Actions.RemoveAt(1) }
$a = $def.Actions.Create(0)
$a.Path             = 'cmd.exe'
$a.Arguments        = ('/c set "RUNNER_WSL_DISTRO={0}" && {1}' -f $Distro, $Wrapper)
$a.WorkingDirectory = 'C:\Temp'

try {
    $root.RegisterTaskDefinition($TaskName, $def, 6, $User, $null, 2) | Out-Null   # 6=CREATE_OR_UPDATE
    Write-Output 'REGISTER OK'
} catch {
    Write-Output ("REGISTER FAIL hr=0x{0:X8} {1}" -f $_.Exception.HResult, ($_.Exception.Message -replace "`r`n", ' '))
    Write-Output 'hint: E_ACCESSDENIED 通常是 ssh/会话令牌被过滤（whoami /groups 里 Administrators 显示“仅用于拒绝”），需要交互提权会话'
    exit 3
}

Start-Sleep -Seconds 2
$tk = $root.GetTask($TaskName)
Write-Output ("after: logon={0} triggers={1} rep={2} state={3}" -f `
    $tk.Definition.Principal.LogonType, $tk.Definition.Triggers.Count,
    (($tk.Definition.Triggers | ForEach-Object { $_.Repetition.Interval }) -join ','), $tk.State)

& schtasks /run /tn $TaskName 2>&1 | Out-Null
Start-Sleep -Seconds 15
$w = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'wsl.exe' })
$s0 = @($w | Where-Object { $_.SessionId -eq 0 })
Write-Output ("wslprocs={0} session0={1}" -f $w.Count, $s0.Count)
$vm = @(Get-Process | Where-Object { $_.ProcessName -eq 'vmmem' })
Write-Output ("vmmem={0}" -f $vm.Count)
if ($s0.Count -lt 1) { Write-Output 'WARN 会话 0 没有锚点客户端，keepalive 可能没生效'; exit 1 }
Write-Output 'OK'
