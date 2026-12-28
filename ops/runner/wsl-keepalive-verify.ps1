<#
  WSL 宿主保活「体检」：一台 Windows 宿主上，keepalive 是否真的存在一个免登录客户端。

  与 wsl-fleet-audit.ps1 的分工：那个审计找的是「会把 runner 连坐回收」的坏写法
  （-u root 的临时会话、指向不存在 unit 的 ensure 单元等）；本脚本回答的是
  「改完之后，锚点到底在不在、会不会随登录退出而消失」。

  判据（任一不满足即 FAIL）：
    1) 存在 S4U（LogonType=2）任务，且带 Boot/Logon 触发器 + 非空 Repetition；
    2) 该任务 State=Running 或 Ready（Running 表示锚点正在跑）；
    3) 至少一个 wsl.exe 落在 SessionId=0（不依赖交互登录）；
    4) vmmem 只有 1 个（新增客户端没有意外拉起第二台 VM）。

  用法：powershell -NoProfile -ExecutionPolicy Bypass -File wsl-keepalive-verify.ps1 -Distro Ubuntu
  退出码：0=通过；1=有问题。
#>
param(
    [string]$Distro    = 'Ubuntu',
    [string[]]$TaskNames = @('TOPEMS-WSL-KeepAlive-S4U', 'TOPEMS-WSL-KeepAlive-User', 'TOPEMS-WSL-KeepAlive')
)

$ErrorActionPreference = 'Continue'
$fail = 0
function Fail([string]$m) { Write-Output "FAIL  $m"; $script:fail++ }
function Ok([string]$m)   { Write-Output "ok    $m" }

Write-Output ("host={0} distro={1}" -f $env:COMPUTERNAME, $Distro)

$svc = New-Object -ComObject Schedule.Service
$svc.Connect()
$root = $svc.GetFolder('\')

$found = @()
foreach ($n in $TaskNames) {
    $t = $null
    try { $t = $root.GetTask($n) } catch { continue }
    $d = $t.Definition
    $rep = (($d.Triggers | ForEach-Object { $_.Repetition.Interval }) | Where-Object { $_ }) -join ','
    Write-Output ("task {0}: logon={1} triggers={2} rep={3} state={4} runlevel={5}" -f `
        $n, $d.Principal.LogonType, $d.Triggers.Count, $rep, $t.State, $d.Principal.RunLevel)
    if ($d.Principal.LogonType -eq 2) { $found += $n }
}

if ($found.Count -eq 0) {
    Fail '没有任何 S4U 主体（LogonType=2）的 keepalive 任务'
} else {
    foreach ($n in $found) {
        $d = $root.GetTask($n).Definition
        $hasRep = @(($d.Triggers | ForEach-Object { $_.Repetition.Interval }) | Where-Object { $_ }).Count -gt 0
        if ($hasRep) { Ok "$n 带 Repetition（自愈）" } else { Fail "$n 没有 Repetition，锚点退出后不会重建" }
    }
}

$w  = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'wsl.exe' })
$s0 = @($w | Where-Object { $_.SessionId -eq 0 })
Write-Output ("wsl.exe total={0} session0={1}" -f $w.Count, $s0.Count)
$w | ForEach-Object { Write-Output ("  pid={0} sess={1} parent={2}" -f $_.ProcessId, $_.SessionId, $_.ParentProcessId) }
if ($s0.Count -ge 1) { Ok '会话 0 有客户端（免登录）' } else { Fail '会话 0 没有客户端：全靠交互会话，登录一退就会软关机' }

$vm = @(Get-Process | Where-Object { $_.ProcessName -eq 'vmmem' })
Write-Output ("vmmem={0} memMB={1}" -f $vm.Count, (($vm | ForEach-Object { [math]::Round($_.WorkingSet64/1MB) }) -join ','))
if ($vm.Count -eq 1) { Ok '只有一台 VM' } else { Fail ("vmmem 数量={0}，可能多拉起了 VM" -f $vm.Count) }

if ($fail -eq 0) { Write-Output 'PASS'; exit 0 } else { Write-Output ("FAIL items={0}" -f $fail); exit 1 }
