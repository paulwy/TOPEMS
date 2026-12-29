#!/bin/bash
# 只读：采样各宿主 130 段（1G 铜缆 = GitHub 出网口）丢包/错误/链路状态
# 2026-12-25 新增；不启动/不重启/不清理任何东西
# 2026-12-25 追加：附带回 e1dexpress 近 24h 断链(27)/100M 建链(33)/1G 建链(32) 计数，字段 7/8/9
# 2026-12-29 入库并改通道：WS01/03/06/07/08/09 六台原本「只走口令」（sshpass +
#   PreferredAuthentications=password），每采一轮就是六次口令登录。主机侧 OpenSSH/Operational
#   近 24h 实录口令登录 WS01 279、WS06 262、WS08 260、WS09 263 次，而
#   /home/tykj/.ssh/id_ws_pool 对这六台本来就通。现统一改成「钥匙优先、口令回落」：
#   钥匙那条取不到结果行时才用 sshpass 补一次（授权面被改坏时仍测得出来，与巡检、drift 同口径）。
PS='
$ErrorActionPreference="SilentlyContinue"
$a=(Get-NetIPAddress -AddressFamily IPv4|Where-Object{$_.IPAddress -like "192.168.130.*"}|Select-Object -First 1)
if($a){
  $n=$a.InterfaceAlias
  $s=Get-NetAdapterStatistics|Where-Object{$_.Name -eq $n}
  $ad=Get-NetAdapter|Where-Object{$_.Name -eq $n}
  $up=((Get-Date)-(Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalHours
  $ev=@(Get-WinEvent -FilterHashtable @{LogName="System";ProviderName="e1dexpress";StartTime=(Get-Date).AddHours(-24)} -ErrorAction SilentlyContinue)
  $f27=@($ev|Where-Object{$_.Id -eq 27}).Count
  $f33=@($ev|Where-Object{$_.Id -eq 33}).Count
  $f32=@($ev|Where-Object{$_.Id -eq 32}).Count
  Write-Output ($a.IPAddress+"|"+$ad.Status+"|"+$ad.LinkSpeed+"|"+$s.ReceivedDiscardedPackets+"|"+$s.ReceivedPacketErrors+"|"+[int]$up+"|"+$f27+"|"+$f33+"|"+$f32)
} else { Write-Output "nomap|||-1|-1|-1" }
'
B=$(printf '%s' "$PS" | iconv -f UTF-8 -t UTF-16LE | base64 -w0)
KEY=/home/tykj/.ssh/id_ws_pool
PW_FILE=/etc/topems/ssh-pw
SSH_PW=""
if [ -r "$PW_FILE" ]; then
  SSH_PW=$(tr -d '\r\n' < "$PW_FILE"); SSH_PW="${SSH_PW#*:}"
fi
emit() { # $1=label  $2=raw output
  line=$(printf '%s' "$2" | tr -d '\000\r' | grep -aE "^[0-9]|^nomap" | head -1)
  echo "$1|${line:-unreachable}"
}
probe() { # $1=ip -> 原始输出；钥匙优先，取不到结果行才用口令回落一次
  local ip=$1 out
  out=$(timeout 40 ssh -i "$KEY" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=8 "admin@$ip" \
        "powershell -NoProfile -EncodedCommand $B" 2>/dev/null)
  if printf '%s' "$out" | tr -d '\000\r' | grep -aqE "^[0-9]|^nomap"; then
    printf '%s' "$out"; return 0
  fi
  [ -z "$SSH_PW" ] && { printf '%s' "$out"; return 0; }
  timeout 40 sshpass -p "$SSH_PW" ssh -o StrictHostKeyChecking=no \
    -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=8 \
    "admin@$ip" "powershell -NoProfile -EncodedCommand $B" 2>/dev/null
}
for h in WS01:192.168.100.101 WS03:192.168.100.103 WS06:192.168.100.110 WS07:192.168.100.107 WS08:192.168.100.108 WS09:192.168.100.105; do
  n=${h%%:*}; ip=${h##*:}
  emit $n "$(probe "$ip")"
done
emit WS10 "$(probe 192.168.100.106)"
emit WS04 "$(/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe -NoProfile -EncodedCommand $B 2>/dev/null)"
