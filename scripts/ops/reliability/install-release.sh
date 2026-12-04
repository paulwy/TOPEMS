#!/bin/bash
# =====================================================================
# install-release.sh — air 产物在本机「免构建」安装（带校验/健康检查/回滚）
# =====================================================================
# 口径：本机只安装 air 出包产物，不编译。产物必须带 sha256。
# 用法：
#   ./install-release.sh --tar <release.tar.gz> --sha256 <hash>   # air 出的包
#   ./install-release.sh --bin <path> --sha256 <hash>             # 直接给二进制
#   ./install-release.sh --rollback                               # 回滚上一版
# 流程：校验哈希 → 备份现役 bin → 原子替换 → kickstart → 60s 健康检查
#       → 失败自动回滚 → 写审计 ops/release-history.jsonl
# =====================================================================
set -euo pipefail

if [ "${ALLOW_LEGACY_INSTALL:-0}" != "1" ]; then
  echo "ERROR: 该安装器已停用（2026-12-04 发布链路收敛，air 不再出包）。" >&2
  echo "  正式链路：scripts/release/build-release.sh → scripts/release/install-release.sh" >&2
  echo "  确需旧链路请显式 ALLOW_LEGACY_INSTALL=1。" >&2
  exit 3
fi
BASE="/Users/xingzhai/TOPEMS"
BIN="$BASE/bin/topems-server"
AUDIT="$BASE/ops/release-history.jsonl"
LABEL="com.topems.server"
UID_=$(id -u)
mkdir -p "$BASE/ops"

log(){ echo "[$(date -Iseconds)] $*"; }

health_ok(){
  #SC2034 用不到循环变量，只做次数控制
  for _ in $(seq 1 30); do
    if curl -fsS --max-time 3 http://127.0.0.1:8099/api/server/health 2>/dev/null | grep -q '"status":"ok"'; then
      return 0
    fi
    sleep 2
  done
  return 1
}

switch_bin(){ # $1=source file
  local ts; ts=$(date +%Y%m%d-%H%M%S)
  cp -p "$BIN" "$BASE/bin/topems-server.bak-$ts"
  install -m 755 "$1" "$BIN"
  launchctl kickstart -k "gui/$UID_/$LABEL"
}

audit(){ printf '{"ts":"%s","action":"%s","sha256":"%s","note":"%s"}\n' \
  "$(date -Iseconds)" "$1" "${2:-}" "${3:-}" >> "$AUDIT"; }

MODE="install"; SRC=""; WANT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --tar) MODE="tar"; SRC="$2"; shift 2 ;;
    --bin) MODE="bin"; SRC="$2"; shift 2 ;;
    --sha256) WANT="$2"; shift 2 ;;
    --rollback) MODE="rollback"; shift ;;
    *) echo "未知参数 $1"; exit 2 ;;
  esac
done

if [ "$MODE" = "rollback" ]; then
  LAST=$(ls -t "$BASE"/bin/topems-server.bak-* 2>/dev/null | head -1)
  [ -n "$LAST" ] || { echo "无可回滚备份"; exit 1; }
  cp -p "$LAST" "$BIN"; launchctl kickstart -k "gui/$UID_/$LABEL"
  health_ok || { echo "回滚后健康检查失败"; exit 1; }
  audit "rollback" "" "from $(basename "$LAST")"
  echo "已回滚到 $(basename "$LAST")"; exit 0
fi

[ -n "$SRC" ] && [ -f "$SRC" ] || { echo "产物不存在：$SRC"; exit 2; }
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT

if [ "$MODE" = "tar" ]; then
  tar -xzf "$SRC" -C "$TMP"
  CAND=$(find "$TMP" -type f -name 'topems-server' | head -1)
  [ -n "$CAND" ] || { echo "包内无 topems-server"; exit 2; }
else
  CAND="$SRC"
fi

GOT=$(shasum -a 256 "$CAND" | cut -d' ' -f1)
[ -n "$WANT" ] || { echo "必须提供 --sha256（air 出包清单）"; exit 2; }
[ "$GOT" = "$WANT" ] || { echo "sha256 不符：期望 $WANT 实际 $GOT"; audit "reject" "$GOT" "sha mismatch"; exit 3; }
echo "sha256 校验通过"

switch_bin "$CAND"
if health_ok; then
  shasum -a 256 "$BIN" | awk '{print $1"  topems-server"}' > "$BASE/bin/topems-server.sha256"
  audit "install" "$GOT" "src=$(basename "$SRC")"
  echo "安装成功并健康通过"
else
  LAST=$(ls -t "$BASE"/bin/topems-server.bak-* | head -1)
  cp -p "$LAST" "$BIN"; launchctl kickstart -k "gui/$UID_/$LABEL"
  audit "rollback-auto" "$GOT" "health failed, restored $(basename "$LAST")"
  echo "健康检查失败，已自动回滚"; exit 4
fi
