#!/usr/bin/env bash
# deploy-mirror-sync.sh — 把 gh-mirror-sync.sh 铺到 runner 集群（8 台 WSL 宿主）
#
# 用法（在控制机 WSL 内跑，需要能 ssh 到各台 admin）：
#   bash ops/runner/deploy-mirror-sync.sh              # 全部 8 台
#   bash ops/runner/deploy-mirror-sync.sh ws03 ws09    # 只推指定主机
#
# 做法：scp 两个文件（新版脚本 + 远端安装器）到 C:/Windows/Temp/，
#       再让 WSL 执行安装器文件。**不要**把安装逻辑写成 `wsl.exe -e bash -lc '...'`
#       内联脚本——Windows 命令行层会把引号吃掉，报 unexpected EOF。
#
# 钥匙：默认共用 $HOME/.ssh/id_ed25519_topems（TOPEMS_SSH_KEY 可覆盖）。
#   按主机拆分钥匙的灰度开关是 TOPEMS_SSH_KEY_DIR=<目录>：该目录下存在
#   id_ws_<host>（host 取 ALL_HOSTS 里的名字，如 id_ws_ws03）就按台用它，否则回退共用钥匙。
set -uo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
KEY="${TOPEMS_SSH_KEY:-$HOME/.ssh/id_ed25519_topems}"
KEY_DIR="${TOPEMS_SSH_KEY_DIR:-}"
# 按主机选钥匙：TOPEMS_SSH_KEY_DIR 下存在 id_ws_<host> 就用它，否则回退共用钥匙。
# 注意 ALL_HOSTS 里的名字本身就是小写（ws01…ws10），直接拼即可。
key_for_host() {
  local k
  if [ -n "$KEY_DIR" ]; then
    k="$KEY_DIR/id_ws_$1"
    [ -r "$k" ] && { printf '%s' "$k"; return 0; }
  fi
  printf '%s' "$KEY"
}
# accept-new：首次连接自动收指纹，之后的指纹变更会被拒绝（原来的 no 等于彻底放弃 MITM 防线）
SSH="ssh -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new"
SCP="scp -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new"
SRC="$HERE/gh-mirror-sync.sh"
INST="$HERE/install-mirror-sync.sh"

# 主机名:IP:WSL 发行版
ALL_HOSTS=(
  "ws01:192.168.130.10:Ubuntu"   # 已知 SKIP，见 KNOWN_SKIP_HOSTS
  "ws03:192.168.130.8:Ubuntu-26.04"
  "ws04:192.168.130.6:Ubuntu"
  "ws06:192.168.130.5:Ubuntu"
  "ws07:192.168.130.9:Ubuntu-26.04"
  "ws08:192.168.130.11:Ubuntu"
  "ws09:192.168.130.3:Ubuntu"
  "ws10:192.168.130.16:Ubuntu"   # 2026-12-31 由 .4 漂到 .16，仅作表缺失时的兜底
)

# 130 段地址的唯一事实源（与 runner-fleet-check.py / runner_hw_report.py 同一口径）：
# /etc/topems/host-ip.tsv。130 段由 DHCP 分配、会漂：2026-12-31 实测 WS10 已由 .4 漂到 .16，
# 写死地址会让本脚本对 ws10 的 scp/ssh 全打到失效地址（表现为「SSH 不通」），而 ws10 的
# 授权面与钥匙一直是好的。表在就按表覆盖上面的常量，表缺失/读不到时退回常量，
# 保证在还没分发该表的机器上仍能跑。
HOST_IP_TSV="${TOPEMS_HOST_IP_TSV:-/etc/topems/host-ip.tsv}"
if [ -r "$HOST_IP_TSV" ]; then
  _override=0
  for _i in "${!ALL_HOSTS[@]}"; do
    IFS=: read -r _hn _hip _hd <<<"${ALL_HOSTS[$_i]}"
    _want=$(printf '%s' "$_hn" | tr '[:lower:]' '[:upper:]')
    _tip=$(awk -F'\t' -v want="$_want" '
      $0 ~ /^[[:space:]]*#/ { next }
      { h=$1; gsub(/[[:space:]]/, "", h); ip=$2; gsub(/[[:space:]]/, "", ip) }
      h == want && ip != "" { print ip; exit }' "$HOST_IP_TSV")
    if [ -n "$_tip" ] && [ "$_tip" != "$_hip" ]; then
      echo "IP 表覆盖 ${_hn}: ${_hip} -> ${_tip}"
      ALL_HOSTS[$_i]="${_hn}:${_tip}:${_hd}"
      _override=$((_override+1))
    fi
  done
  [ "$_override" -eq 0 ] && echo "IP 表: $HOST_IP_TSV（与内置常量一致）"
else
  echo "IP 表: $HOST_IP_TSV 不可读，使用内置常量"
fi

# 已知无法经 SSH 部署的宿主：保留在 ALL_HOSTS 里（便于解封后自动生效），但按 SKIP 处理、
# 不计入失败。
#
# ws01（Win10 19044）：`wsl.exe` 在该机的 ssh 会话里直接返回「拒绝访问。」——
# 三种形式（`-d Ubuntu`、`-u root`、`--exec`）与 `wsl.exe -l -q` 全是同一句；
# 注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss` 里 Ubuntu 发行版确实存在，
# 属「WSL 需要交互登录会话」的环境限制，不是路径或发行版名写错。
# 2026-12-22 实测：8 台部署时只有 ws01 红，其余 7 台 md5 全部一致。
KNOWN_SKIP_HOSTS=(
  "ws01:wsl.exe 经 SSH 返回「拒绝访问」，需交互登录会话"
)

[ -f "$SRC" ] || { echo "源文件不存在: $SRC"; exit 1; }
[ -f "$INST" ] || { echo "安装器不存在: $INST"; exit 1; }
EXPECT_MD5=$(md5sum "$SRC" | awk '{print $1}')
echo "源: $SRC"
echo "md5: $EXPECT_MD5"

FAILED=0
for entry in "${ALL_HOSTS[@]}"; do
  IFS=: read -r name ip distro <<<"$entry"
  if [ $# -gt 0 ]; then
    match=0
    for w in "$@"; do [ "$w" = "$name" ] && match=1; done
    [ "$match" = 1 ] || continue
  fi

  skip_reason=""
  for e in "${KNOWN_SKIP_HOSTS[@]:-}"; do
    [ "${e%%:*}" = "$name" ] && skip_reason="${e#*:}"
  done

  echo "########## $name ($ip, $distro)"
  if [ -n "$skip_reason" ]; then
    echo "  ⏭ SKIP 已知限制：$skip_reason"
    continue
  fi
  HKEY="$(key_for_host "$name")"
  $SCP -i "$HKEY" "$SRC"  "admin@$ip:C:/Windows/Temp/gh-mirror-sync.new.sh" >/dev/null 2>&1 || { echo "  scp 失败"; FAILED=$((FAILED+1)); continue; }
  $SCP -i "$HKEY" "$INST" "admin@$ip:C:/Windows/Temp/install-mirror-sync.sh" >/dev/null 2>&1 || { echo "  scp(installer) 失败"; FAILED=$((FAILED+1)); continue; }

  out=$($SSH -i "$HKEY" "admin@$ip" "wsl.exe -d $distro -e bash /mnt/c/Windows/Temp/install-mirror-sync.sh" 2>&1 \
        | tr -d '\r\0' | grep -avE 'WARNING|post-quantum|decrypt later|openssh.com')

  echo "$out" | sed 's/^/  /'
  if grep -q "$EXPECT_MD5" <<<"$out"; then
    echo "  ✅ md5 一致"
  else
    echo "  ❌ 失败"
    FAILED=$((FAILED+1))
  fi
done

echo
if [ "$FAILED" -eq 0 ]; then echo "✅ 全部完成"; else echo "❌ $FAILED 台失败"; exit 1; fi
