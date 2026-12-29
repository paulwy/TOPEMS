$ErrorActionPreference = 'Stop'
$src    = 'C:\ProgramData\ssh\logs\sshd.log'
$state  = 'C:\ProgramData\topems\state\ws03-sshd-audit.state'
$audit  = 'C:\ProgramData\topems\log\ws03-sshd-audit.log'
$snap   = 'C:\ProgramData\topems\log\ws03-sshd-snapshot.log'

New-Item -ItemType Directory -Force -Path 'C:\ProgramData\topems\state','C:\ProgramData\topems\log' | Out-Null
if (-not (Test-Path $src)) { exit 0 }

$cls = [WMIClass]'root\cimv2:Win32_ShadowCopy'
$res = $cls.Create('C:\', 'ClientAccessible')
if ($res.ReturnValue -ne 0) { exit 1 }

$sc = Get-WmiObject -Class Win32_ShadowCopy | Sort-Object InstallDate -Descending | Select-Object -First 1
$p  = $sc.DeviceObject + '\ProgramData\ssh\logs\sshd.log'
try {
    $txt = Get-Content -LiteralPath $p -Raw
    if ($null -eq $txt) { $txt = '' }
    Set-Content -Path $snap -Value $txt -Encoding UTF8

    $last = 0
    if (Test-Path $state) { $v = (Get-Content $state -Raw).Trim(); if ($v -match '^\d+$') { $last = [int]$v } }
    $len = $txt.Length
    if ($len -lt $last) { $last = 0 }

    if ($len -gt $last) {
        $new = $txt.Substring($last)
        $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
        $lines = $new -split "`r`n" | Where-Object { $_.Trim() -ne '' }
        if ($lines.Count -gt 0) {
            $out = foreach ($l in $lines) { "{0} | {1}" -f $stamp, $l }
            Add-Content -Path $audit -Value $out -Encoding UTF8
        }
        Set-Content -Path $state -Value $len -Encoding ASCII
    }

    if ((Test-Path $audit) -and ((Get-Item $audit).Length -gt 20MB)) {
        Move-Item $audit ($audit + '.1') -Force
    }
} finally {
    $sc.Delete()
}
