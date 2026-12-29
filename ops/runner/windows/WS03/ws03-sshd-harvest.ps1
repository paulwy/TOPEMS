param(
    [string]$LogName   = 'OpenSSH/Operational',
    [string]$AuditPath = 'C:\ProgramData\topems\log\ws03-sshd-audit.log',
    [string]$StatePath = 'C:\ProgramData\topems\state\ws03-sshd-etw-cursor.state',
    [int]$MaxEvents    = 20000
)
$ErrorActionPreference = 'Stop'

New-Item -ItemType Directory -Force -Path (Split-Path -Parent $AuditPath),(Split-Path -Parent $StatePath) | Out-Null

# Self-integrity: record which build actually ran, so an out-of-band replacement of this
# script shows up in the audit log itself (the audit chain must not be silently switched).
$selfSha = ''
try {
    $selfPath = $PSCommandPath
    if (-not $selfPath) { $selfPath = $MyInvocation.MyCommand.Path }
    if ($selfPath -and (Test-Path -LiteralPath $selfPath)) {
        $selfSha = (Get-FileHash -LiteralPath $selfPath -Algorithm SHA256).Hash.ToLower()
    }
} catch { $selfSha = '' }

if ($selfSha) {
    $selfState = Join-Path (Split-Path -Parent $StatePath) 'ws03-sshd-etw-selfsha.state'
    $prev = ''
    if (Test-Path $selfState) { $prev = (Get-Content $selfState -Raw -ErrorAction SilentlyContinue) }
    if ($prev) { $prev = $prev.Trim() }
    if ($prev -ne $selfSha) {
        $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
        if ($prev) {
            $line = '{0} | [harvest] self sha {1} -> {2} (harvest script replaced)' -f $stamp, $prev.Substring(0, [Math]::Min(16, $prev.Length)), $selfSha.Substring(0, 16)
        } else {
            $line = '{0} | [harvest] self sha {1} (baseline)' -f $stamp, $selfSha.Substring(0, 16)
        }
        Add-Content -Path $AuditPath -Value $line -Encoding UTF8
        Set-Content -Path $selfState -Value $selfSha -Encoding ASCII
    }
}

$cursor = 0
if (Test-Path $StatePath) {
    $v = (Get-Content $StatePath -Raw -ErrorAction SilentlyContinue)
    if ($null -ne $v) { $v = $v.Trim(); if ($v -match '^\d+$') { $cursor = [int64]$v } }
}

$events = @()
try { $events = @(Get-WinEvent -LogName $LogName -MaxEvents $MaxEvents -ErrorAction Stop) } catch { exit 0 }
if ($events.Count -eq 0) { exit 0 }

$maxId = ($events | Measure-Object -Property RecordId -Maximum).Maximum
if ($cursor -gt $maxId) {
    $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
    Add-Content -Path $AuditPath -Value ('{0} | [harvest] channel cursor {1} > max {2}, treated as cleared/rotated' -f $stamp, $cursor, $maxId) -Encoding UTF8
    $cursor = 0
}

$new = @($events | Where-Object { $_.RecordId -gt $cursor } | Sort-Object RecordId)
if ($new.Count -eq 0) { exit 0 }

$minId = ($new | Measure-Object -Property RecordId -Minimum).Minimum
if ($minId -gt ($cursor + 1)) {
    $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
    Add-Content -Path $AuditPath -Value ('{0} | [harvest] GAP record {1}..{2} not collected (window cap {3})' -f $stamp, ($cursor + 1), ($minId - 1), $MaxEvents) -Encoding UTF8
}

$lines = foreach ($e in $new) {
    $t = $e.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss')
    $m = $e.Message
    if ($null -eq $m) { $m = '' }
    $m = ($m -replace "`r`n", ' ' -replace "`n", ' ' -replace "`r", ' ')
    $m = ($m -replace '\s{2,}', ' ').Trim()
    '{0} | {1}' -f $t, $m
}
Add-Content -Path $AuditPath -Value $lines -Encoding UTF8

$last = ($new | Measure-Object -Property RecordId -Maximum).Maximum
Set-Content -Path $StatePath -Value $last -Encoding ASCII

if ((Test-Path $AuditPath) -and ((Get-Item $AuditPath).Length -gt 20MB)) { Move-Item $AuditPath ($AuditPath + '.1') -Force }
