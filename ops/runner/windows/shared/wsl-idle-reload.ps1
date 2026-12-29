# wsl-idle-reload.ps1
# Waits for a stable idle window (zero Runner.Worker for StableChecks rounds), then:
#   1) stops all actions.runner* units inside the distro (graceful, host is idle)
#   2) wsl --terminate <distro>            (applies the new .wslconfig memory/swap)
#   3) re-launches the canonical keepalive (scheduled task or systemd unit)
#   4) waits, verifies (kernel / mem_total / keepalive sessions / unit recovery / probe)
# Only one instance may run. Touch C:\ProgramData\topems\state\wsl-window-pause to abort before it acts.
param(
  [string]$Distro = 'Ubuntu',
  [string]$KeepTask = '',
  [int]$StableChecks = 3,
  [int]$IntervalSec = 20,
  [double]$MaxWaitHours = 10,
  [string]$Log = 'C:\ProgramData\topems\log\wsl-window-reload.log'
)
$ErrorActionPreference = 'Continue'
$env:WSL_UTF8 = '1'

$created = $false
$mutex = New-Object System.Threading.Mutex($true, 'Global\TOPEMS-WslWindowReload', [ref]$created)
if (-not $created) { Write-Host 'another waiter instance is running; exit'; exit 0 }

function L($m) {
  $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $m
  Write-Host $line
  Add-Content -Path $Log -Value $line -Encoding UTF8
}

function RunGuest([string]$cmdline, [int]$TimeoutSec = 60) {
  $out = [System.IO.Path]::GetTempFileName()
  $c = '{0} <NUL >"{1}" 2>NUL' -f $cmdline, $out
  $p = $null
  try {
    $p = Start-Process -FilePath "$env:SystemRoot\System32\cmd.exe" -ArgumentList @('/c', $c) -WindowStyle Hidden -PassThru
    if (-not $p.WaitForExit($TimeoutSec * 1000)) { try { $p.Kill($true) } catch {} ; return 'TIMEOUT' }
    return [System.IO.File]::ReadAllText($out)
  } catch { return 'ERR' } finally {
    if ($p -and -not $p.HasExited) { try { $p.Kill($true) } catch {} }
    Remove-Item $out -Force -ErrorAction SilentlyContinue
  }
}

function WorkerCount {
  $raw = RunGuest ("wsl -d {0} -u root -e bash -c ""pgrep -c -f Runner.Worker || true"" " -f $Distro)
  foreach ($l in ($raw -split "`r?`n")) { if ($l -match '^\s*(\d+)\s*$') { return [int]$Matches[1] } }
  return -1
}

L "waiter start distro=$Distro keepTask=$KeepTask maxWait=${MaxWaitHours}h stable=$StableChecks"
if (Test-Path 'C:\ProgramData\topems\state\wsl-window-pause') { L 'pause flag present; exit'; exit 0 }

$deadline = (Get-Date).AddHours($MaxWaitHours)
$zero = 0
$fired = $false
while ((Get-Date) -lt $deadline) {
  if (Test-Path 'C:\ProgramData\topems\state\wsl-window-pause') { L 'pause flag appeared; exit'; exit 0 }
  $n = WorkerCount
  if ($n -lt 0) { L 'probe timeout/unknown; skip round'; Start-Sleep $IntervalSec; continue }
  if ($n -eq 0) {
    $zero++
    L "idle $zero/$StableChecks"
    if ($zero -ge $StableChecks) { $fired = $true; break }
  } else { if ($zero -gt 0) { L "busy again workers=$n; reset" }; $zero = 0; L "workers=$n" }
  Start-Sleep $IntervalSec
}
if (-not $fired) { L "timeout after ${MaxWaitHours}h; no restart performed"; exit 0 }

L 'WINDOW: stopping runner units'
$stop = RunGuest ("wsl -d {0} -u root -e /bin/bash /root/wsl-window-stop.sh" -f $Distro) 120
L ('stop out: ' + ($stop -replace "`r?`n", ' | '))

L 'WINDOW: terminate distro'
$null = RunGuest ("wsl --terminate {0}" -f $Distro)
Start-Sleep 8

if ($KeepTask) {
  L "WINDOW: start keepalive task $KeepTask"
  $null = RunGuest ("schtasks /run /tn ""{0}""" -f $KeepTask) 60
} else {
  L 'WINDOW: start systemd keepalive unit'
  $null = RunGuest ("wsl -d {0} -u root -e /bin/systemctl start wsl-keepalive.service" -f $Distro) 90
}
Start-Sleep 30

$ver = RunGuest ("wsl -d {0} -u root -e /bin/bash /root/wsl-window-verify.sh" -f $Distro) 120
L ('verify: ' + ($ver -replace "`r?`n", ' | '))
L 'DONE'
exit 0
