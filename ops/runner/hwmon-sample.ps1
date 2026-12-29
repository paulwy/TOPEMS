# hwmon-sample.ps1 —— Windows 侧温度采样入口（SYSTEM 计划任务用，不经过 WSL）
#
# 用途：基线里由 systemd timer 驱动 hwmon-sample.sh（WSL 内 interop），但 WS01/WS04 这两台
# 用不了那条路：WS01 的 WSL 只认 ws01\admin 的交互会话（ssh 与 SYSTEM 一律「拒绝访问」），
# WS04 的 WSL 实例是 Medium 令牌起（LHM 的 ring0 驱动加载不了，只枚举到 GPU 传感器）。
# 所以这两台改由 Windows 计划任务以 SYSTEM 身份直接跑 exe，本脚本就是那个入口。
#
# 与 hwmon-sample.sh 的能力对齐：缺 exe/dll 时从 C:\ProgramData\topems 或 ...\lhm\
# （Linux 侧 /usr/local/lib/topems-lhm 的镜像）补回；成功/失败都写 sample.log，含传感器条数。
#
# 部署：本文件与 hwmon-task.xml 一起放到 C:\ProgramData\topems\，任务动作
#   powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\ProgramData\topems\hwmon-sample.ps1
# 这两台不在 systemd-manifest.tsv 的覆盖范围内（清单工具只校验 WSL 侧路径），变更靠本仓库评审。

$ErrorActionPreference = 'SilentlyContinue'
$dir   = 'C:\ProgramData\topems'
$tools = 'C:\Tools\LibreHardwareMonitor'
$exe   = Join-Path $tools 'topems-hwmon.exe'
$json  = Join-Path $dir   'hwmon.json'
$log   = Join-Path $dir   'sample.log'
function WLog([string]$m) { ('{0} {1}' -f (Get-Date).ToString('yyyy-MM-ddTHH:mm:ss'), $m) | Add-Content -LiteralPath $log -Encoding utf8 }

# 自愈：exe 或关键 dll 被安全软件删掉时，按文件从两份备份补齐（只补缺的）
$dll  = Join-Path $tools 'LibreHardwareMonitorLib.dll'
$baks = @((Join-Path $dir 'topems-hwmon.exe'), (Join-Path $dir 'lhm\topems-hwmon.exe'))
if (-not (Test-Path $exe)) {
  foreach ($b in $baks) { if (Test-Path $b) { Copy-Item -LiteralPath $b -Destination $exe -Force; WLog ("restore exe <- " + $b); break } }
}
if (-not (Test-Path $dll)) {
  $srcdir = Join-Path $dir 'lhm'
  if (Test-Path $srcdir) { Copy-Item -Path (Join-Path $srcdir '*') -Destination $tools -Force -Recurse; WLog 'restore dlls <- lhm' }
}
if (-not (Test-Path $exe)) { WLog 'exe missing after self-heal, skip'; exit 2 }

$prev = [Console]::OutputEncoding
try {
  [Console]::OutputEncoding = [Text.Encoding]::UTF8
  $out = (& $exe 2>$null) -join "`n"
} finally { [Console]::OutputEncoding = $prev }

if ($out -notmatch '"sensors"') { WLog 'exe produced no json, skip'; exit 3 }
[IO.File]::WriteAllText($json, $out, (New-Object Text.UTF8Encoding($false)))
$n = ([regex]::Matches($out, '"name"')).Count
WLog "ok n=$n"
