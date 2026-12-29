#!/usr/bin/env bash
# manifest-distribute.sh — 把 systemd 基线清单分发到八台宿主（含发行版自动识别）
#
# 为什么需要它：清单改一次就要铺八台，过去靠 ad-hoc 的 distmanifest.ps1 / dist2604.ps1，
# 前者写死 `-d Ubuntu`，发到 Mac 平台是 Ubuntu-26.04 的 WS03/WS07 会 WSL_E_DISTRO_NOT_FOUND：
# 文件只落在 C:\ProgramData 而没进 /etc/topems，scp 却是成功的，极易被当成"已分发"。
# 本脚本逐台探测"哪个发行版里有 /etc/topems"，按探测结果 -d，不再按台写死。
#
# 用法：
#   manifest-distribute.sh                        # 分发 /etc/topems/systemd-manifest.tsv 到八台
#   manifest-distribute.sh --src <file>           # 用指定清单文件作为源
#   manifest-distribute.sh --hosts WS03,WS07       # 只发指定台
#   manifest-distribute.sh --dry-run              # 只打印目标 sha 与主机，不落盘
# 退出码：0 八台 sha 全部一致 / 1 有台不一致 / 2 用法或环境错误
set -uo pipefail

SRC=/etc/topems/systemd-manifest.tsv
ONLY=""
DRY=0
POOL=${TOPEMS_SSH_KEY:-/home/tykj/.ssh/id_ws_pool}
SSHO="-o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=15"
HOSTS_ALL="WS04 WS01 WS03 WS06 WS07 WS08 WS09 WS10"

die() { echo "ERR $*" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --src) SRC="${2:-}"; shift 2;;
    --src=*) SRC="${1#*=}"; shift;;
    --hosts) ONLY="${2:-}"; shift 2;;
    --hosts=*) ONLY="${1#*=}"; shift;;
    --dry-run) DRY=1; shift;;
    -h|--help) sed -n '2,16p' "$0"; exit 0;;
    *) die "未知参数 $1";;
  esac
done

[ -r "$SRC" ] || die "清单不可读：$SRC"
WANT="$(sha256sum "$SRC" | cut -c1-64)"
PW=""
if [ -r /etc/topems/ssh-pw ]; then PW="$(tr -d '\r\n' < /etc/topems/ssh-pw)"; PW="${PW#*:}"; fi

# 远端脚本：纯 ASCII（远端 Windows PowerShell 5.1 不走 UTF-8）
PS1="$(mktemp /tmp/manifest-dist.XXXXXX.ps1)"
trap 'rm -f "$PS1"' EXIT
cat > "$PS1" <<'PS'
param([string]$Src = 'C:\Windows\Temp\systemd-manifest.tsv')
$ErrorActionPreference = 'Continue'
$wsl = 'C:\Program Files\WSL\wsl.exe'
if (-not (Test-Path $wsl)) { $wsl = 'C:\Windows\System32\wsl.exe' }
if (-not (Test-Path -LiteralPath $Src)) { Write-Output 'RC=2 MISSING_SRC'; exit 2 }
$distros = @()
try {
  $distros = (& $wsl -l -q) | ForEach-Object { ($_ -replace "`0", '').Trim() } | Where-Object { $_ }
} catch { }
# 固定候选 + `wsl -l -q` 解析结果去重：部分宿主 -l -q 回 UTF-16 会被解析成空，
# 只靠解析结果会漏，候选表兜住（TOPEMS 现状只有 Ubuntu / Ubuntu-26.04 两种）。
$cands = @('Ubuntu', 'Ubuntu-26.04', 'Ubuntu-24.04', 'Ubuntu-22.04')
foreach ($d in $distros) { if ($cands -notcontains $d) { $cands += $d } }
$pick = ''
foreach ($d in $cands) {
  & $wsl -d $d -u root -e test -d /etc/topems > $null 2>&1
  if ($LASTEXITCODE -eq 0) { $pick = $d; break }
}
$dargs = @()
if ($pick) { $dargs = @('-d', $pick) }
if (-not $pick) {
  & $wsl -e test -d /etc/topems > $null 2>&1
  if ($LASTEXITCODE -ne 0) { Write-Output 'RC=4 NO_RUNNER_DISTRO'; exit 4 }
}
$winDst = 'C:\ProgramData\topems\systemd-manifest.tsv'
try {
  Copy-Item -LiteralPath $Src -Destination $winDst -Force -ErrorAction Stop
} catch {
  Write-Output ('RC=3 COPY_WIN_FAIL ' + $_.Exception.Message); exit 3
}
& $wsl @dargs -u root -e cp /mnt/c/ProgramData/topems/systemd-manifest.tsv /etc/topems/systemd-manifest.tsv > $null 2>&1
$rc = $LASTEXITCODE
$out = (& $wsl @dargs -u root -e sha256sum /etc/topems/systemd-manifest.tsv 2>&1 | Out-String)
$sha = (($out.Trim() -split '\s+') | Select-Object -First 1)
$who = $(if ($pick) { $pick } else { 'default' })
Write-Output ('DISTRO=' + $who + ' RC=' + $rc + ' SHA=' + $sha)
PS

push_one() {   # $1=host $2=kind $3=ip
  local h="$1" kind="$2" ip="$3"
  local tgt="admin@$ip" out sha
  if [ "$kind" = key ]; then
    scp $SSHO -o BatchMode=yes -o IdentitiesOnly=yes -i "$POOL" "$SRC" "$tgt:C:/Windows/Temp/systemd-manifest.tsv" >/dev/null 2>&1 || { echo "$h SCP-FAIL"; return 1; }
    scp $SSHO -o BatchMode=yes -o IdentitiesOnly=yes -i "$POOL" "$PS1" "$tgt:C:/Windows/Temp/manifest-dist.ps1" >/dev/null 2>&1 || { echo "$h SCP-PS-FAIL"; return 1; }
    out=$(ssh $SSHO -o BatchMode=yes -o IdentitiesOnly=yes -i "$POOL" "$tgt" 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\manifest-dist.ps1' 2>&1)
  else
    [ -n "$PW" ] || { echo "$h NO-PW"; return 1; }
    sshpass -p "$PW" scp $SSHO -o PreferredAuthentications=password "$SRC" "$tgt:C:/Windows/Temp/systemd-manifest.tsv" >/dev/null 2>&1 || { echo "$h SCP-FAIL"; return 1; }
    sshpass -p "$PW" scp $SSHO -o PreferredAuthentications=password "$PS1" "$tgt:C:/Windows/Temp/manifest-dist.ps1" >/dev/null 2>&1 || { echo "$h SCP-PS-FAIL"; return 1; }
    out=$(sshpass -p "$PW" ssh $SSHO -o PreferredAuthentications=password "$tgt" 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\manifest-dist.ps1' 2>&1)
  fi
  sha=$(printf '%s' "$out" | tr -d '\r\000' | grep -aoE 'SHA=[0-9a-f]{64}' | head -1 | cut -d= -f2)
  echo "$h $(printf '%s' "$out" | tr -d '\r\000' | grep -aoE 'DISTRO=[^ ]+|RC=[0-9]+' | tr '\n' ' ') sha=${sha:0:12}"
  [ "$sha" = "$WANT" ]
}

echo "== 源清单 $SRC sha=${WANT:0:12}（要发：${ONLY:-all}）"
if [ "$DRY" -eq 1 ]; then
  echo "dry-run：未落盘"
  exit 0
fi

ok=0; bad=0
for h in $HOSTS_ALL; do
  [ -n "$ONLY" ] && case ",$ONLY," in *",$h,"*) ;; *) continue;; esac
  case "$h" in
    WS04)
      # 本机清单落在 /etc/topems（root 所有）：tykj 身份跑时走 sudo -n，root 身份直接写
      if [ "$SRC" != /etc/topems/systemd-manifest.tsv ]; then
        if [ "$(id -u)" -eq 0 ]; then
          cp -f "$SRC" /etc/topems/systemd-manifest.tsv || echo "WS04 CP-FAIL"
        else
          sudo -n cp -f "$SRC" /etc/topems/systemd-manifest.tsv && sudo -n chmod 644 /etc/topems/systemd-manifest.tsv || echo "WS04 CP-FAIL"
        fi
      fi
      s=$(sha256sum /etc/topems/systemd-manifest.tsv | cut -c1-64)
      echo "WS04 local sha=${s:0:12}"
      if [ "$s" = "$WANT" ]; then ok=$((ok+1)); else bad=$((bad+1)); fi ;;
    WS01) push_one WS01 pw 192.168.100.101 && ok=$((ok+1)) || bad=$((bad+1));;
    WS03) push_one WS03 key 192.168.100.103 && ok=$((ok+1)) || bad=$((bad+1));;
    WS06) push_one WS06 pw 192.168.100.110 && ok=$((ok+1)) || bad=$((bad+1));;
    WS07) push_one WS07 key 192.168.100.107 && ok=$((ok+1)) || bad=$((bad+1));;
    WS08) push_one WS08 pw 192.168.100.108 && ok=$((ok+1)) || bad=$((bad+1));;
    WS09) push_one WS09 pw 192.168.100.105 && ok=$((ok+1)) || bad=$((bad+1));;
    WS10) push_one WS10 key 192.168.100.106 && ok=$((ok+1)) || bad=$((bad+1));;
  esac
done

echo "--- summary: ok=$ok bad=$bad"
[ "$bad" -eq 0 ] && exit 0 || exit 1
