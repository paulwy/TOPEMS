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
set -uo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
KEY="${TOPEMS_SSH_KEY:-$HOME/.ssh/id_ed25519_topems}"
# accept-new：首次连接自动收指纹，之后的指纹变更会被拒绝（原来的 no 等于彻底放弃 MITM 防线）
SSH="ssh -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new -i $KEY"
SCP="scp -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new -i $KEY"
SRC="$HERE/gh-mirror-sync.sh"
INST="$HERE/install-mirror-sync.sh"

# 主机名:IP:WSL 发行版
ALL_HOSTS=(
  "ws01:192.168.130.10:Ubuntu"
  "ws03:192.168.130.8:Ubuntu-26.04"
  "ws04:192.168.130.6:Ubuntu"
  "ws06:192.168.130.5:Ubuntu"
  "ws07:192.168.130.9:Ubuntu-26.04"
  "ws08:192.168.130.11:Ubuntu"
  "ws09:192.168.130.3:Ubuntu"
  "ws10:192.168.130.4:Ubuntu"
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

  echo "########## $name ($ip, $distro)"
  $SCP "$SRC"  "admin@$ip:C:/Windows/Temp/gh-mirror-sync.new.sh" >/dev/null 2>&1 || { echo "  scp 失败"; FAILED=$((FAILED+1)); continue; }
  $SCP "$INST" "admin@$ip:C:/Windows/Temp/install-mirror-sync.sh" >/dev/null 2>&1 || { echo "  scp(installer) 失败"; FAILED=$((FAILED+1)); continue; }

  out=$($SSH "admin@$ip" "wsl.exe -d $distro -e bash /mnt/c/Windows/Temp/install-mirror-sync.sh" 2>&1 \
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
