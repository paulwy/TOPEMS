#!/usr/bin/env bash
# 生产变更登记（部署台账）——任何动到生产的东西都必须留一条记录
#
# 为什么需要：2026-12-07 生产在同一天被覆盖两次（15:20 被切到 loan 版、
# 15:56 又被重新部署成 main 版），期间没有任何可查记录，「生产现在是什么版本、
# 谁在什么时候改的」无从回答。本脚本把每笔变更追加成一行 TSV，作为唯一台账。
#
# 用法:
#   scripts/ops/deploy-record.sh --kind <server|web|migration|config|rollback>
#                               --target "<后端 sha / 前端目录 / 迁移版本 / 配置项>"
#                               --note "<为什么要做，做了什么>"
#                               [--operator <名字>] [--registry <路径>] [--list]
#
# 默认台账: ~/TOPEMS/deploy-registry.tsv（可用 $TOPEMS_DEPLOY_REGISTRY 覆盖）
# 记录格式: ISO 时间 \t 操作者 \t kind \t target \t note
set -uo pipefail

KIND=""
TARGET=""
NOTE=""
OPERATOR="${SUDO_USER:-${USER:-unknown}}"
REGISTRY="${TOPEMS_DEPLOY_REGISTRY:-$HOME/TOPEMS/deploy-registry.tsv}"
LIST_MODE=false
AT=""

usage() {
    sed -n '9,16p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --kind) KIND="$2"; shift 2 ;;
        --target) TARGET="$2"; shift 2 ;;
        --note) NOTE="$2"; shift 2 ;;
        --operator) OPERATOR="$2"; shift 2 ;;
        --registry) REGISTRY="$2"; shift 2 ;;
        --at) AT="$2"; shift 2 ;;
        --list) LIST_MODE=true; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

if [ "$LIST_MODE" = true ]; then
    [ -f "$REGISTRY" ] || { echo "[deploy-record] 台账不存在: $REGISTRY"; exit 1; }
    echo "# 时间	操作者	kind	target	note"
    tail -n "${TOPEMS_DEPLOY_TAIL:-20}" "$REGISTRY"
    exit 0
fi

case "$KIND" in
    server|web|migration|config|rollback) ;;
    *) echo "[deploy-record] kind 必须是 server/web/migration/config/rollback，收到: '$KIND'" >&2; exit 2 ;;
esac

if [ -z "$TARGET" ]; then
    echo "[deploy-record] --target 不能为空（后端写短 sha，前端写目录名，迁移写版本号）" >&2
    exit 2
fi

if [ "${#NOTE}" -lt 2 ]; then
    echo "[deploy-record] --note 太短（至少 2 个字符，写清原因，不要只写「部署完成」）" >&2
    exit 2
fi

if [ -n "$AT" ]; then ts="$AT"; else ts="$(date +"%Y-%m-%dT%H:%M:%S%z")"; fi
mkdir -p "$(dirname "$REGISTRY")"
printf '%s\t%s\t%s\t%s\t%s\n' "$ts" "$OPERATOR" "$KIND" "$TARGET" "$NOTE" >> "$REGISTRY"
echo "[deploy-record] 已登记 $ts $OPERATOR $KIND $TARGET -> $REGISTRY"
