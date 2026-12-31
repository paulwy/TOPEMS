$log     = 'C:\ProgramData\topems\log\ws01-runner-health.log'
$state   = 'C:\ProgramData\topems\state\ws01-runner-health.state'
$conf    = 'C:\ProgramData\topems\etc\ws01-watchdog.conf'
$ts      = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
$maxFail = 4

$webhook = ''
if (Test-Path $conf) {
    Get-Content $conf | ForEach-Object {
        if ($_ -match '^\s*WEBHOOK\s*=\s*(.+)$') { $webhook = $Matches[1].Trim() }
    }
}
function Alert([string]$msg) {
    Add-Content -Path $log -Value ("{0} ALERT {1}" -f $ts, $msg) -Encoding utf8
    if ($webhook) {
        try {
            $body = @{ msg_type = 'text'; content = @{ text = "[TOPEMS CI][ws01] $msg" } } | ConvertTo-Json -Depth 4 -Compress
            Invoke-RestMethod -Uri $webhook -Method Post -ContentType 'application/json; charset=utf-8' -Body ([System.Text.Encoding]::UTF8.GetBytes($body)) -TimeoutSec 8 | Out-Null
        } catch { Add-Content -Path $log -Value ("{0} webhook failed: {1}" -f $ts, $_.Exception.Message) -Encoding utf8 }
    }
}

$fails = 0
if (Test-Path $state) { try { $fails = [int](Get-Content $state -Raw).Trim() } catch { $fails = 0 } }

if ($env:TOPEMS_HEALTH_FORCE_FAIL -eq '1') {
    $o  = 'FORCED-FAIL (test)'
    $rc = 1
} else {
    try {
        $o  = & "$env:ProgramFiles\WSL\wsl.exe" -d Ubuntu -e bash /mnt/c/ProgramData/topems/bin/ws01-runner-health.sh 2>&1 | Out-String
        $rc = $LASTEXITCODE
    } catch {
        $o  = 'EXC ' + $_.Exception.Message
        $rc = 1
    }
}

# SSH 会话（SessionId 0）里 wsl 一定报拒绝访问，不能据此累加失败；只有交互会话（计划任务）才算数
$sid = (Get-Process -Id $PID).SessionId
$elev = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $elev) {
    Add-Content -Path $log -Value ("{0} non-elevated(sid={1}) rc={2} out={3}" -f $ts, $sid, $rc, (($o -replace '\s+',' ').Trim())) -Encoding utf8
    return
}

$wslDead = $false
if ($o -match 'WslRegisterDistribution|0x8007019e|0x800701bc|0x80070005|The system cannot find|Element not found|Cannot connect') { $wslDead = $true }
if ($rc -ne 0) { $wslDead = $true }

if ($wslDead) { $fails = $fails + 1 } else { $fails = 0 }
Set-Content -Path $state -Value $fails -Encoding utf8

Add-Content -Path $log -Value ("{0} rc={1} fails={2}/{3} out={4}" -f $ts, $rc, $fails, $maxFail, (($o -replace '\s+',' ').Trim())) -Encoding utf8

if ($fails -ge $maxFail) {
    Alert ("WSL unresponsive {0} times in a row, running wsl --shutdown" -f $fails)
    $sd = & "$env:ProgramFiles\WSL\wsl.exe" --shutdown 2>&1 | Out-String
    Add-Content -Path $log -Value ("{0} shutdown: {1}" -f $ts, ($sd -replace '\s+',' ').Trim()) -Encoding utf8
    Start-Sleep -Seconds 8
    try { $o2 = & "$env:ProgramFiles\WSL\wsl.exe" -d Ubuntu -e bash /mnt/c/ProgramData/topems/bin/ws01-runner-health.sh 2>&1 | Out-String; $rc2 = $LASTEXITCODE } catch { $o2 = 'EXC ' + $_.Exception.Message; $rc2 = 1 }
    Add-Content -Path $log -Value ("{0} after-shutdown rc={1} out={2}" -f $ts, $rc2, (($o2 -replace '\s+',' ').Trim())) -Encoding utf8
    if ($rc2 -eq 0) { Set-Content -Path $state -Value 0 -Encoding utf8 } else { Alert "still down after wsl --shutdown, needs manual fix" }
}
