#!/bin/bash
# =====================================================================
# qnap-probe.sh — QNAP(hbtykj) 备份可用性探针
# =====================================================================
# 用途：拿到专用备份账户后，一条命令判定"能不能当 restic 仓"
# 读取：.secrets/qnap.env（QNAP_HOST/QNAP_USER/QNAP_PASS/QNAP_SHARE）
# 判定：可达 → 认证 → 挂载 → 可写 → 剩余容量是否够 1TB
# 用法：./qnap-probe.sh
# =====================================================================
set -uo pipefail
BASE="/Users/xingzhai/TOPEMS"
ENVF="$BASE/.secrets/qnap.env"
MNT="/tmp/qnap-probe"
PASS_N=0; FAIL_N=0
ok(){ echo "[OK]   $*"; PASS_N=$((PASS_N+1)); }
bad(){ echo "[FAIL] $*"; FAIL_N=$((FAIL_N+1)); }

[ -f "$ENVF" ] || { echo "缺少 ${ENVF}（参照 qnap.env.example 填写后重试）"; exit 2; }
# shellcheck disable=SC1090
. "$ENVF"
: "${QNAP_HOST:?.secrets/qnap.env 缺 QNAP_HOST}"
: "${QNAP_USER:?.secrets/qnap.env 缺 QNAP_USER}"
: "${QNAP_PASS:?.secrets/qnap.env 缺 QNAP_PASS}"
QNAP_SHARE="${QNAP_SHARE:-TOPEMS-BACKUP}"

# 1) 网络可达
if ping -c 2 -t 3 "$QNAP_HOST" >/dev/null 2>&1; then ok "ping $QNAP_HOST 通"; else bad "ping $QNAP_HOST 不通"; fi
nc -z -G 3 "$QNAP_HOST" 445 >/dev/null 2>&1 && ok "445/SMB 开放" || bad "445/SMB 不通"

# 2) 认证 + 共享枚举
if smbutil view -N "//$QNAP_USER:$QNAP_PASS@$QNAP_HOST" >/tmp/qnap-shares.txt 2>/tmp/qnap-view.err; then
  ok "SMB 认证通过"
  echo "     可用共享：$(awk 'NR>2 && $1!="" {printf "%s ", $1}' /tmp/qnap-shares.txt | head -c 300)"
else
  bad "SMB 认证失败：$(head -2 /tmp/qnap-view.err | tr '\n' ' ')"
  echo; echo "结论：账户不可用，先在 QTS 建专用备份账户（非 admin，仅授权单一共享目录读写）"; exit 1
fi

# 3) 挂载 + 写入测试
ENC_U=$(python3 -c 'import urllib.parse,sys;print(urllib.parse.quote(sys.argv[1],safe=""))' "$QNAP_USER")
ENC_P=$(python3 -c 'import urllib.parse,sys;print(urllib.parse.quote(sys.argv[1],safe=""))' "$QNAP_PASS")
mkdir -p "$MNT"
if mount_smbfs "//$ENC_U:$ENC_P@$QNAP_HOST/$QNAP_SHARE" "$MNT" 2>/tmp/qnap-mount.err; then
  ok "挂载 //$QNAP_HOST/$QNAP_SHARE 成功"
  CAP=$(df -g "$MNT" | awk 'NR==2 {print $2}')
  AVAIL_G=$(df -g "$MNT" | awk 'NR==2 {print $4}')
  echo "     容量 ${CAP}G / 可用 ${AVAIL_G}G"
  if [ "${AVAIL_G:-0}" -ge 1024 ]; then ok "剩余 ≥1TB，可做主仓"; else bad "剩余仅 ${AVAIL_G}G（<1TB），只宜做第三副本"; fi
  if dd if=/dev/zero of="$MNT/.probe" bs=1m count=4 >/dev/null 2>&1; then
    ok "写测试通过（4MB）"; rm -f "$MNT/.probe"
  else
    bad "写测试失败（权限或配额）"
  fi
  umount "$MNT" 2>/dev/null || diskutil unmount "$MNT" >/dev/null 2>&1
else
  bad "挂载失败：$(head -2 /tmp/qnap-mount.err | tr '\n' ' ')（共享名是否为 ${QNAP_SHARE}？）"
fi
rmdir "$MNT" 2>/dev/null

echo
echo "结果：通过 ${PASS_N} 项，失败 ${FAIL_N} 项"
[ "$FAIL_N" -eq 0 ] && echo "下一步：在 restic-backup.sh 增加第三仓 RESTIC_QNAP_REPOSITORY 并 init" || true
exit $(( FAIL_N > 0 ))
