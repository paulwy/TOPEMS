# host-drain.ps1
# Pre-reboot drain helper: keeps a manual host reboot from killing in-flight CI jobs.
#
# Why: on 2026-12-29 WS03 was rebooted twice (09:52:58 and 10:35:22, both initiated as
# WS03\admin; the second one went through RuntimeBroker.exe with reason 0x0 "planned",
# i.e. somebody clicked restart on the desktop). The reboot itself is survivable - all
# lanes come back via systemd within ~3 minutes - but any job running at that moment is
# recorded as failed/cancelled and GitHub does not resume it. The only cure is to wait
# for the jobs to drain before pulling the plug.
#
# Usage (as Administrator on the host):
#   powershell -File C:\ProgramData\topems\bin\host-drain.ps1                  # status only, changes nothing
#   powershell -File C:\ProgramData\topems\bin\host-drain.ps1 -Execute         # wait for idle, then stop lanes; safe to reboot
#   powershell -File C:\ProgramData\topems\bin\host-drain.ps1 -Resume          # abort the reboot, bring lanes back
#   powershell -File C:\ProgramData\topems\bin\host-drain.ps1 -Execute -Force  # do not wait (this will kill running jobs)
#
# Safety:
#   1) read-only by default; unit stop happens only with -Execute;
#   2) only stops after the Runner.Worker count has been 0 for 3 consecutive probes,
#      so a job that was just picked up is not cut;
#   3) writes C:\ProgramData\topems\state\host-drain before stopping (timestamped);
#      -Resume removes it and starts the lanes again;
#   4) every step is appended to C:\ProgramData\topems\log\host-drain.log.
# NOTE: keep this file ASCII-only - it runs under Windows PowerShell 5.1, whose default
#       codepage mangles UTF-8 without BOM (repo convention for payload .ps1 is no BOM).
param(
  [string]$Distro = '',
  [int]$WaitMinutes = 20,
  [int]$IntervalSec = 15,
  [switch]$Execute,
  [switch]$Force,
  [switch]$Resume
)

$ErrorActionPreference = 'Continue'
$env:WSL_UTF8 = '1'
$Root  = 'C:\ProgramData\topems'
$Log   = Join-Path $Root 'log\host-drain.log'
$State = Join-Path $Root 'state\host-drain'

function L($m) {
  $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $m
  Write-Host $line
  Add-Content -LiteralPath $Log -Value $line -Encoding UTF8 -ErrorAction SilentlyContinue
}

function Wsl([string]$cmd) {
  $out = & wsl.exe -d $Distro -u root bash -lc $cmd 2>&1
  return (($out | Out-String).Trim())
}

function WorkerCount {
  try {
    $v = Wsl 'pgrep -c -f Runner.Worker 2>/dev/null || echo 0'
    return [int]($v -replace '[^0-9]', '')
  } catch { return -1 }
}

function LaneUnits {
  $raw = Wsl "systemctl list-units --type=service --all --no-legend 'actions.runner.*' | awk '{print `$1}'"
  return @($raw -split "`n" | Where-Object { $_ -and $_.Trim() } | ForEach-Object { $_.Trim() })
}

# auto-detect the distro that actually carries runner units
if (-not $Distro) {
  $cands = @()
  try { $cands = (& wsl.exe -l -q 2>&1) | Where-Object { $_ -and $_.Trim() } | ForEach-Object { $_.Trim() } } catch { }
  foreach ($c in $cands) {
    $n = (& wsl.exe -d $c -u root bash -lc "systemctl list-units --type=service --all --no-legend 'actions.runner.*' 2>/dev/null | wc -l" 2>&1 | Out-String).Trim()
    if ($n -and [int]$n -gt 0) { $Distro = $c; break }
  }
  if (-not $Distro) { $Distro = 'Ubuntu' }
}
L "distro=$Distro execute=$($Execute.IsPresent) force=$($Force.IsPresent) resume=$($Resume.IsPresent) wait=${WaitMinutes}min"

if ($Resume) {
  if (Test-Path -LiteralPath $State) { Remove-Item -LiteralPath $State -Force -ErrorAction SilentlyContinue }
  $list = LaneUnits
  L "resume: starting $($list.Count) lane units"
  foreach ($x in $list) { Wsl "systemctl start '$x' >/dev/null 2>&1" | Out-Null }
  Start-Sleep -Seconds 5
  L "resume done, workers=$(WorkerCount)"
  exit 0
}

# 1) wait for idle
$idleStreak = 0
$deadline = (Get-Date).AddMinutes($WaitMinutes)
while ((Get-Date) -lt $deadline) {
  $n = WorkerCount
  if ($n -eq 0) { $idleStreak++ } else { $idleStreak = 0 }
  L "workers=$n idle_streak=$idleStreak"
  if ($idleStreak -ge 3) { break }
  if (-not $Execute -and -not $Force) { break }   # status-only mode: one probe is enough
  Start-Sleep -Seconds $IntervalSec
}

if ($idleStreak -lt 3 -and -not $Force) {
  L "jobs still running (workers=$(WorkerCount)); nothing changed. Wait for jobs to finish, or use -Force (kills running jobs)"
  exit 2
}

if (-not $Execute) {
  L "status-only: host is drainable, no unit was stopped (add -Execute to act)"
  exit 0
}

# 2) stop lanes
$list = LaneUnits
if ($list.Count -eq 0) { L "no actions.runner units found, abort"; exit 1 }
New-Item -ItemType Directory -Force -Path (Split-Path $State) | Out-Null
Set-Content -LiteralPath $State -Value ("drained at {0} by host-drain.ps1" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')) -Encoding UTF8
L "stopping $($list.Count) lane units"
foreach ($x in $list) { Wsl "systemctl stop '$x' >/dev/null 2>&1" | Out-Null }
Start-Sleep -Seconds 3
$after = WorkerCount
$act = Wsl "systemctl list-units --type=service --state=active --no-legend 'actions.runner.*' | wc -l"
L "drained: units=$($list.Count) active_after=$act workers_after=$after"
L "host is safe to reboot now; run with -Resume to cancel the reboot and accept jobs again"
exit 0
