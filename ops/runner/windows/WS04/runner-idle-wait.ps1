# runner-idle-wait.ps1
# Run ON the Windows host (RDP/console, elevated PowerShell). Detects a stable
# idle window (zero Runner.Worker for StableChecks rounds) and records a flag.
#
# SAFETY: by default this is DETECT-ONLY. It never shuts WSL down, never runs
# diskpart, and never moves the VHDX. The actual compact/move is a disruptive,
# machine-local action that must be started by a human on the console:
#   C:\ProgramData\topems\bin\runner-idle-maintain.ps1 -Distro <d> -Action compact|move ... -Apply
#
# -AutoApply is intentionally NOT used by the scheduled task. It exists only so
# a human can opt into the old fully-automatic behavior from an interactive
# elevated session (not remotely, not via the startup task).
param(
  [Parameter(Mandatory=$true)][ValidateSet('compact','move')][string]$Action,
  [Parameter(Mandatory=$true)][string]$Distro,
  [string]$Vhdx,
  [string]$MoveTarget,
  [int]$MinFreeGb = 80,
  [int]$StableChecks = 3,      # consecutive zero-worker checks (~60s) before flag
  [int]$IntervalSec = 20,
  [double]$MaxWaitHours = 8,
  [string]$Maintain = 'C:\ProgramData\topems\bin\runner-idle-maintain.ps1',
  [string]$Log,
  [switch]$AutoApply
)
$ErrorActionPreference = 'Continue'
$env:WSL_UTF8 = '1'
if (-not $Log) { $Log = "C:\ProgramData\topems\log\runner-idle-wait-$Action.log" }

# Single-instance guard (global across RDP sessions and the scheduled task).
$mutexName = "Global\TOPEMS-RunnerIdleWait-$Action-$Distro"
$createdNew = $false
$script:mutex = New-Object System.Threading.Mutex($true, $mutexName, [ref]$createdNew)
if (-not $createdNew) {
  Write-Host "another waiter instance is already running ($mutexName); exit."
  exit 0
}

function L($m) {
  $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $m
  Write-Host $line
  Add-Content -Path $Log -Value $line -Encoding UTF8
}

L "waiter start action=$Action distro=$Distro maxWait=${MaxWaitHours}h stable=$StableChecks interval=${IntervalSec}s autoApply=$AutoApply"
if ($Action -eq 'compact' -and -not $Vhdx) { L 'FATAL: compact requires -Vhdx'; exit 3 }
if ($Action -eq 'move' -and -not $MoveTarget) { L 'FATAL: move requires -MoveTarget'; exit 3 }
if ($AutoApply -and -not (Test-Path $Maintain)) { L "FATAL: maintain script not found: $Maintain"; exit 3 }

function Get-WorkerCount {
  # S4U/non-interactive scheduled-task sessions: Start-Job and PS stream
  # redirection are unreliable. Use cmd /c with ALL redirection at the cmd layer
  # (stdin NUL, stdout temp file, stderr NUL), WaitForExit with a hard timeout,
  # and kill the process tree on timeout. Returns -1 on timeout/parse failure;
  # the caller skips the round (never treats unknown as idle).
  param([string]$Distro,[int]$TimeoutSec = 45)
  $outFile = [System.IO.Path]::GetTempFileName()
  $cmd = 'wsl -d {0} -u root -e bash -c "pgrep -c -f Runner.Worker || true" <NUL >"{1}" 2>NUL' -f $Distro,$outFile
  $p = $null
  try {
    $p = Start-Process -FilePath "$env:SystemRoot\System32\cmd.exe" `
      -ArgumentList @('/c',$cmd) -WindowStyle Hidden -PassThru
    if (-not $p.WaitForExit($TimeoutSec * 1000)) {
      try { $p.Kill($true) } catch { try { $p.Kill() } catch {} }
      return -1
    }
    $raw = [System.IO.File]::ReadAllText($outFile)
    foreach ($l in ($raw -split "`r?`n")) {
      if ($l -match '^\s*(\d+)\s*$') { return [int]$Matches[1] }
    }
    return -1
  } catch {
    return -1
  } finally {
    if ($p -and -not $p.HasExited) { try { $p.Kill($true) } catch {} }
    Remove-Item $outFile -Force -ErrorAction SilentlyContinue
  }
}

$deadline = (Get-Date).AddHours($MaxWaitHours)
$zero = 0
while ((Get-Date) -lt $deadline) {
  $n = Get-WorkerCount -Distro $Distro
  if ($n -lt 0) {
    L "worker probe timeout/unknown; skip round"
    Start-Sleep -Seconds $IntervalSec
    continue
  }

  if ($n -eq 0) {
    $zero++
    L "idle check $zero/$StableChecks (workers=0)"
    if ($zero -ge $StableChecks) {
      if ($AutoApply -and -not (Test-Path 'C:\ProgramData\topems\state\allow-auto-apply')) {
        # 2026-12-24 gate: -AutoApply 只有在存�?C:\ProgramData\topems\state\allow-auto-apply 标记文件时才生效�?        # 口径：compact/move 属不可逆变更，默认 detect-only；人工在控制台建标记 + 执行后删除标记�?        L "AutoApply=1 但缺�?C:\ProgramData\topems\state\allow-auto-apply 标记，按 detect-only 处理（不执行 maintain�?
        $AutoApply = $false
      }
      if ($AutoApply) {
        # Human-only opt-in path. The startup task never passes -AutoApply.
        L "stable idle reached; AutoApply=1 invoking maintain -Apply"
        $margs = @('-ExecutionPolicy','Bypass','-File',$Maintain,'-Distro',$Distro,'-Action',$Action,'-Apply')
        if ($Action -eq 'compact') { $margs += @('-Vhdx',$Vhdx,'-MinFreeGb',$MinFreeGb) }
        else { $margs += @('-MoveTarget',$MoveTarget) }
        & powershell @margs
        $code = $LASTEXITCODE
        L "maintain finished exit=$code"
        exit $code
      }

      # Detect-only: record a ready flag and exit cleanly. No shutdown/diskpart/move.
      $flag = "C:\ProgramData\topems\state\IDLE-READY-$Action-$Distro.flag"
      $humanCmd = if ($Action -eq 'compact') {
        "powershell -ExecutionPolicy Bypass -File C:\ProgramData\topems\bin\runner-idle-maintain.ps1 -Distro $Distro -Action compact -Vhdx `"$Vhdx`" -MinFreeGb $MinFreeGb -Apply"
      } else {
        "powershell -ExecutionPolicy Bypass -File C:\ProgramData\topems\bin\runner-idle-maintain.ps1 -Distro $Distro -Action move -MoveTarget `"$MoveTarget`" -Apply"
      }
      $msg = "IDLE WINDOW at $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss'): workers=0 stable for ~$([math]::Round($StableChecks*$IntervalSec/60)) min.`r`nHuman console action (elevated):`r`n$humanCmd`r`n"
      Set-Content -Path $flag -Value $msg -Encoding UTF8
      L "IDLE WINDOW DETECTED; detect-only (no shutdown/diskpart/move). Flag=$flag"
      L "human command: $humanCmd"
      exit 0
    }
  } else {
    if ($zero -gt 0) { L "busy again (workers=$n); reset idle timer" }
    $zero = 0
    L "workers=$n"
  }
  Start-Sleep -Seconds $IntervalSec
}

L "timeout after ${MaxWaitHours}h; no maintenance performed"
exit 0
