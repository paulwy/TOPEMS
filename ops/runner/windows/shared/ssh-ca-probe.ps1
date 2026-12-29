# ssh-ca-probe.ps1 -- read-only probe of the TOPEMS SSH CA trust surface.
#
# Deployed as C:\ProgramData\topems\bin\ssh-ca-probe.ps1 (managed by ops/runner/systemd-manifest.tsv).
# Called by /usr/local/bin/ssh-key-baseline.sh over ssh. Prints exactly one line:
#
#   CA|DIR=<0|1>|PATH=<value|->|LN=<n>|MN=<n>|PUB=<0|1>|FP=<SHA256:..|->|SHA=<hex|->
#
#   DIR  sshd_config has a TrustedUserCAKeys directive (1) or not (0)
#   PATH the directive value as written in sshd_config ('-' when absent)
#   LN   line number of the directive (0 when absent)
#   MN   line number of the first Match block (0 when none)
#   PUB  C:\ProgramData\ssh\ca_topems.pub exists (1) or not (0)
#   FP   SHA256 fingerprint of that file ('-' when absent)
#   SHA  sha256 hex of that file ('-' when absent)
#
# Pure ASCII on purpose: the file is scp'd to hosts where the console codepage is GBK.
# Never writes anything, never restarts sshd.
$ErrorActionPreference = 'SilentlyContinue'
$cfg = 'C:\ProgramData\ssh\sshd_config'
$pub = 'C:\ProgramData\ssh\ca_topems.pub'

$dir = 0; $path = '-'; $ln = 0
$lines = @(Select-String -Path $cfg -Pattern '^\s*TrustedUserCAKeys\s')
if ($lines.Count -gt 0) {
  $dir = 1
  $ln = [int]$lines[0].LineNumber
  $path = ($lines[0].Line -replace '^\s*TrustedUserCAKeys\s+', '').Trim()
}

$mn = 0
$match = @(Select-String -Path $cfg -Pattern '^\s*Match\s')
if ($match.Count -gt 0) { $mn = [int]$match[0].LineNumber }

$pub0 = 0; $fp = '-'; $sha = '-'
if (Test-Path -LiteralPath $pub) {
  $pub0 = 1
  $sha = (Get-FileHash -LiteralPath $pub -Algorithm SHA256).Hash.ToLower()
  $kg = 'C:\Windows\System32\OpenSSH\ssh-keygen.exe'
  if (Test-Path -LiteralPath $kg) {
    $o = & $kg -lf $pub 2>$null
    if ($o) {
      $m = [regex]::Match(([string]$o), 'SHA256:[A-Za-z0-9+/=]+')
      if ($m.Success) { $fp = $m.Value }
    }
  }
}

'CA|DIR={0}|PATH={1}|LN={2}|MN={3}|PUB={4}|FP={5}|SHA={6}' -f $dir, $path, $ln, $mn, $pub0, $fp, $sha
exit 0
