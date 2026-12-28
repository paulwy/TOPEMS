# runner-idle-maintain.ps1
# Idle-gated WSL vhdx compact / distro move for TOPEMS self-hosted runners.
# Default = DRY RUN (read-only). Add -Apply to actually fstrim/shutdown/compact|move/start.
# Busy detection: Runner.Worker process count inside the distro.
param(
  [Parameter(Mandatory=$true)][string]$Distro,
  [Parameter(Mandatory=$true)][ValidateSet('compact','move')][string]$Action,
  [string]$Vhdx,
  [string]$MoveTarget,
  [int]$MinFreeGb = 80,
  [switch]$Apply,
  [switch]$Force,
  [string]$LogDir = 'C:\ProgramData\topems\log'
)

$ErrorActionPreference = 'Stop'
$env:WSL_UTF8 = '1'
if (-not (Test-Path $LogDir)) { New-Item -ItemType Directory -Path $LogDir -Force | Out-Null }
$LogFile = Join-Path $LogDir ("runner-{0}-{1}.log" -f $Action, (Get-Date -Format 'yyyyMMdd-HHmmss'))
function Log($msg) {
  $line = "[{0}] {1}" -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $msg
  Write-Host $line
  Add-Content -Path $LogFile -Value $line -Encoding UTF8
}

function Get-WorkerCount {
  $raw = & wsl -d $Distro -u root -e bash -c "pgrep -c -f Runner.Worker || true" 2>$null
  $n = 0
  foreach ($l in $raw) { if ("$l" -match '^\s*(\d+)\s*$') { $n = [int]$Matches[1] } }
  return $n
}

function Wait-VhdxUnlocked($path, $timeoutSec = 90) {
  $deadline = (Get-Date).AddSeconds($timeoutSec)
  while ((Get-Date) -lt $deadline) {
    try {
      $fs = [System.IO.File]::Open($path, 'Open', 'ReadWrite', 'None')
      $fs.Close()
      return $true
    } catch { Start-Sleep -Seconds 5 }
  }
  return $false
}

function Start-AndVerify($distro) {
  Log "starting WSL distro $distro ..."
  & wsl -d $distro -u root -e bash -c "true" 2>$null | Out-Null
  $ok = $false
  for ($i=0; $i -lt 18; $i++) {
    Start-Sleep -Seconds 10
    $listeners = 0
    $raw = & wsl -d $distro -u root -e bash -c "pgrep -c -f Runner.Listener || true" 2>$null
    foreach ($l in $raw) { if ("$l" -match '^\s*(\d+)\s*$') { $listeners = [int]$Matches[1] } }
    Log "  wait runner: listeners=$listeners (t+$((($i+1)*10))s)"
    if ($listeners -gt 0) { $ok = $true; break }
  }
  Log "=== runner services (final) ==="
  & wsl -d $distro -u root -e bash -c "systemctl list-units 'actions.runner*' --no-legend --all 2>/dev/null" 2>$null | ForEach-Object { Log "  $_" }
  if ($ok) { Log "RESULT: runners back online (listener detected)" }
  else { Log "RESULT: WARNING no Runner.Listener after 180s; check systemctl status and GitHub runner page" }
  return $ok
}

Log "===== $Action start (distro=$Distro apply=$Apply force=$Force) ====="

# 1) busy gate
$workers = Get-WorkerCount
Log "current Runner.Worker count = $workers"
if ($workers -gt 0 -and -not $Force) {
  Log "BUSY: $workers job(s) running; aborting without changes. Re-run in idle window or use -Force."
  exit 0
}
if ($workers -gt 0 -and $Force) { Log "FORCE set: ignoring $workers busy worker(s)." }

# 2) action-specific preconditions
if ($Action -eq 'compact') {
  if (-not $Vhdx) { throw "compact requires -Vhdx" }
  if (-not (Test-Path $Vhdx)) { throw "vhdx not found: $Vhdx" }
  $drive = ($Vhdx -split ':')[0]
  $di = [System.IO.DriveInfo]::GetDrives() | Where-Object { $_.Name -like "$drive*" }
  $free = if ($di) { $di.AvailableFreeSpace/1GB } else { 0 }
  $size = (Get-Item $Vhdx).Length/1GB
  Log ("vhdx={0} size={1:N1}GB on {2} free={3:N1}GB threshold={4}GB" -f $Vhdx,$size,$drive,$free,$MinFreeGb)
  if ($free -ge $MinFreeGb) {
    Log "host free ${free:N1}GB >= threshold ${MinFreeGb}GB; compact not needed now. Exit."
    exit 0
  }
}
if ($Action -eq 'move') {
  if (-not $MoveTarget) { throw "move requires -MoveTarget" }
  $targetVhdx = Join-Path $MoveTarget 'ext4.vhdx'
  if (Test-Path $targetVhdx) { Log "target already has ext4.vhdx ($targetVhdx); move may have completed. Exit."; exit 0 }
  $tdrive = ($MoveTarget -split ':')[0]
  $tdi = [System.IO.DriveInfo]::GetDrives() | Where-Object { $_.Name -like "$tdrive*" }
  $tfree = if ($tdi) { $tdi.AvailableFreeSpace/1GB } else { 0 }
  Log ("move target={0} ({1} free={2:N1}GB)" -f $MoveTarget, $tdrive, $tfree)
}

# 3) dry run plan
if (-not $Apply) {
  $plan = if ($Action -eq 'compact') { "diskpart compact $Vhdx" } else { "wsl --manage $Distro --move $MoveTarget" }
  Log "[DRY-RUN] would: fstrim -av -> wsl --shutdown -> $plan -> start & verify"
  Log "[DRY-RUN] no changes made. Re-run with -Apply in an idle window."
  exit 0
}

# 4) final idle re-check right before shutdown
if (-not $Force) {
  $w2 = Get-WorkerCount
  if ($w2 -gt 0) { Log "ABORT: worker appeared ($w2) before shutdown; no changes."; exit 0 }
}

# 5) fstrim (best effort)
Log "fstrim -av ..."
& wsl -d $Distro -u root -e bash -c "fstrim -av" 2>&1 | ForEach-Object { Log "  fstrim: $_" }

# 6) shutdown
Log "wsl --shutdown ..."
& wsl --shutdown
Start-Sleep -Seconds 10

if ($Action -eq 'compact') {
  if (-not (Wait-VhdxUnlocked $Vhdx 90)) { Log "ERROR: vhdx still locked after shutdown; abort compact."; exit 1 }
  $dp = Join-Path $env:TEMP ("compact-{0}.txt" -f ([guid]::NewGuid().ToString('N')))
  @"
select vdisk file="$Vhdx"
attach vdisk readonly
compact vdisk
detach vdisk
exit
"@ | Set-Content -Path $dp -Encoding ASCII
  Log "diskpart compact running (may take tens of minutes) ..."
  $out = & diskpart /s $dp 2>&1
  $out | ForEach-Object { Log "  diskpart: $_" }
  Remove-Item $dp -Force -ErrorAction SilentlyContinue
  if ($LASTEXITCODE -ne 0) { Log "ERROR: diskpart exit $LASTEXITCODE"; exit 1 }
  $after = (Get-Item $Vhdx).Length/1GB
  Log ("compact done: vhdx now {0:N1}GB" -f $after)
}
else {
  Log "wsl --manage --move ..."
  $out = & wsl --manage $Distro --move $MoveTarget 2>&1
  $out | ForEach-Object { Log "  move: $_" }
  if ($LASTEXITCODE -ne 0) { Log "ERROR: move exit $LASTEXITCODE"; exit 1 }
  if (Test-Path (Join-Path $MoveTarget 'ext4.vhdx')) { Log "move verified: $MoveTarget\ext4.vhdx exists" }
  else { Log "WARNING: expected vhdx not found at target; inspect wsl -l -v" }
}

# 7) start & verify
Start-AndVerify $Distro | Out-Null
Log "===== $Action finished ====="
