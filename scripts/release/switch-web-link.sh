#!/bin/bash
# =====================================================================
# switch-web-link.sh — dist/current 软链的唯一写入口
# =====================================================================
# 背景：2026-12-11 / 12-19 多次出现手工 `ln -sfn … dist/current`，既无 VERSION
# 也无发布日志，线上跑的哪份代码查无凭据。current 指针的改写统一收口到本脚本：
#   - publish-web.sh（新发布）与 rollback-web.sh（自愈/应急回滚）是仅有的两个调用方；
#   - 两者都必须先持发布锁（release-lock.sh acquire），本脚本不再自行持锁；
#   - 默认先过 verify-web-release.sh --name 验真（VERSION/name/index.html），
#     验真不过拒绝切换；--force 仅用于发布失败回滚上一份旧目录的应急路径。
#
# 用法:
#   bash switch-web-link.sh <topems-web-目录名> [--reason <text>] [--force] [--dry-run]
#
# 退出码: 0 已切换；1 验真失败/指针未就位；2 参数错误；3 锁被占用（由调用方判定）
# =====================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${TOPEMS_REPO:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
DIST_ROOT="${TOPEMS_DIST_ROOT:-$REPO/dist}"
LOG="$REPO/logs/web-release.log"
VERIFY="$SCRIPT_DIR/verify-web-release.sh"

NAME=""
REASON="switch"
FORCE=0
DRY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --reason) REASON="${2:-}"; shift 2 ;;
    --reason=*) REASON="${1#--reason=}"; shift ;;
    --force) FORCE=1; shift ;;
    --dry-run) DRY=1; shift ;;
    -h|--help) sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *)
      if [ -z "$NAME" ]; then NAME="$1"; shift
      else echo "未知参数: $1" >&2; exit 2; fi ;;
  esac
done

[ -n "$NAME" ] || { echo "用法: $0 <topems-web-目录名> [--reason <text>] [--force] [--dry-run]" >&2; exit 2; }
case "$NAME" in
  topems-web-*) ;;
  *) echo "拒绝切换：目标不是 topems-web-* 发布目录: $NAME" >&2; exit 2 ;;
esac

log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG"; }

if [ "$FORCE" -eq 0 ]; then
  if [ ! -x "$VERIFY" ]; then
    echo "缺少验真脚本: ${VERIFY}（应急可加 --force 跳过）" >&2; exit 1
  fi
  VOUT="$(bash "$VERIFY" --dist-root "$DIST_ROOT" --name "$NAME" 2>&1)" || {
    echo "拒绝切换：候选未通过验真 —— ${VOUT#FAIL: }" >&2; exit 1
  }
fi

PREV="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
if [ "$DRY" -eq 1 ]; then
  log "[dry-run] current ${PREV:-无} -> $NAME (reason=$REASON force=$FORCE)"
  exit 0
fi

# 原子切换：先写 .current.new 再 mv -fh 替换，避免半写状态被 nginx 读到。
ln -sfn "$NAME" "$DIST_ROOT/.current.new"
mv -fh "$DIST_ROOT/.current.new" "$DIST_ROOT/current"
CUR="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
[ "$CUR" = "$NAME" ] || { echo "current 未指向 ${NAME}（现在 ${CUR:-空}）" >&2; exit 1; }

log "switch current -> $CUR (prev=${PREV:-无}, reason=$REASON, force=$FORCE)"
echo "OK current -> $CUR"
