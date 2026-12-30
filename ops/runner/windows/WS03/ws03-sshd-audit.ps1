param(
    [string]$Pattern = 'Accepted|Failed|Invalid|Permission denied|Connection closed',
    [switch]$Full
)
$ErrorActionPreference = 'Stop'
$src  = 'C:\ProgramData\ssh\logs\sshd.log'
$snap = 'C:\ProgramData\topems\log\ws03-sshd-snapshot.log'

if (-not (Test-Path $src)) { 'NO_LOGFILE'; exit 1 }

$cls = [WMIClass]'root\cimv2:Win32_ShadowCopy'
$res = $cls.Create('C:\', 'ClientAccessible')
if ($res.ReturnValue -ne 0) { "SNAPSHOT_FAIL|" + $res.ReturnValue; exit 2 }

$sc = Get-WmiObject -Class Win32_ShadowCopy | Sort-Object InstallDate -Descending | Select-Object -First 1
$p  = $sc.DeviceObject + '\ProgramData\ssh\logs\sshd.log'
try {
    $txt = Get-Content -LiteralPath $p -Raw
    Set-Content -Path $snap -Value $txt -Encoding UTF8
    "SNAPSHOT|size=" + $txt.Length + " file=" + $snap
    $lines = $txt -split "`r`n" | Where-Object { $_ -ne '' }
    if ($Full) {
        $lines | ForEach-Object { "L|$_" }
    } else {
        $lines | Where-Object { $_ -match $Pattern } | ForEach-Object { "L|$_" }
    }
} finally {
    $sc.Delete()
}
