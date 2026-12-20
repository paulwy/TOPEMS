#!/bin/bash
# =====================================================================
# verify-web-release.sh — 校验线上前端是「由 publish-web.sh 发布的」
# =====================================================================
# 背景：2026-12-11 两次（03:16、16:33）都有人手工 ln -sfn 切了 dist/current，
# 既没有 VERSION，也没有 logs/web-release.log 记录——线上到底跑的哪份代码查无
# 凭据。脚本化发布已经存在（publish-web.sh 会写 VERSION 并落日志），缺的是
# 「怎么发现有人绕过去」。
#
# 判据（缺一即 fail）：
#   1. dist/current 指向 dist 下真实存在的 topems-web-* 目录；
#   2. 该目录有 VERSION，含 sha= 与 name=，且 name 与目录名一致；
#   3. logs/web-release.log 里有 "publish done name=<目录名>" 这条记录；
#   4. web/index.html 非空。
#
# 用法:
#   bash scripts/release/verify-web-release.sh              # 打印 OK 或原因
#   bash scripts/release/verify-web-release.sh --quiet      # 只在失败时输出
#   bash scripts/release/verify-web-release.sh --expect-sha 83140b0b4
#   bash scripts/release/verify-web-release.sh --name <目录名>
#       只校验指定候选目录（VERSION/name/index.html），不查 current 指针与发布
#       日志；供 rollback-web.sh 挑选可回滚版本时复用同一判据。
#
# 退出码: 0 = 合规；1 = 不合规（手工发布 / 记录缺失 / 指针断裂）；2 = 参数错误
# =====================================================================
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${TOPEMS_REPO:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
DIST_ROOT="$REPO/dist"
LOG_FILE="$REPO/logs/web-release.log"
quiet=0
expect_sha=""
name_only=""

while [ $# -gt 0 ]; do
  case "$1" in
    --dist-root) DIST_ROOT="${2:-}"; shift 2 ;;
    --dist-root=*) DIST_ROOT="${1#--dist-root=}"; shift ;;
    --expect-sha) expect_sha="${2:-}"; shift 2 ;;
    --expect-sha=*) expect_sha="${1#--expect-sha=}"; shift ;;
    --name) name_only="${2:-}"; shift 2 ;;
    --name=*) name_only="${1#--name=}"; shift ;;
    --quiet) quiet=1; shift ;;
    -h|--help) sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

# 校验单个候选目录：$1=目录名。通过时回显 OK 行并返回 0，否则打印 FAIL 并返回 1。
# 不查发布日志——日志 provenance 只对「当前线上版本」是硬判据；回滚候选由
# rollback-web.sh 另行确认它来自脚本发布记录。
validate_candidate() {
  local cand="$1" VER sha field
  case "$cand" in
    topems-web-*) ;;
    *) echo "FAIL: 非常规发布目录名: $cand"; return 1 ;;
  esac
  [ -d "$DIST_ROOT/$cand" ] || { echo "FAIL: 目录不存在: $cand"; return 1; }
  VER="$DIST_ROOT/$cand/VERSION"
  [ -f "$VER" ] || { echo "FAIL: $cand 缺 VERSION —— 手工切 current 的典型特征（publish-web.sh 必写）"; return 1; }
  sha="$(sed -n 's/^sha=//p' "$VER" | head -1)"
  field="$(sed -n 's/^name=//p' "$VER" | head -1)"
  [ -n "$field" ] || { echo "FAIL: $cand/VERSION 缺 name="; return 1; }
  [ "$field" = "$cand" ] || { echo "FAIL: VERSION name=$field 与目录名 $cand 不一致"; return 1; }
  [ -n "$sha" ] || { echo "FAIL: $cand/VERSION 缺 sha="; return 1; }
  [ -s "$DIST_ROOT/$cand/web/index.html" ] || { echo "FAIL: $cand/web/index.html 缺失或为空"; return 1; }
  echo "OK name=$cand sha=$sha"
  return 0
}

# --name 模式：只验候选，不碰 current 与日志。
if [ -n "$name_only" ]; then
  OUT="$(validate_candidate "$name_only")" || { echo "$OUT" >&2; exit 1; }
  if [ -n "$expect_sha" ]; then
    sha="$(printf '%s' "$OUT" | sed -n 's/.*sha=\([^ ]*\).*/\1/p')"
    [ "$sha" = "$expect_sha" ] || { echo "FAIL: 候选 sha=$sha 与期望 $expect_sha 不符" >&2; exit 1; }
  fi
  [ "$quiet" -eq 1 ] || echo "$OUT"
  exit 0
fi

CUR="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
CUR="${CUR%/}"
[ -n "$CUR" ] || { echo "FAIL: dist/current 未指向任何目录（$DIST_ROOT/current 不存在或不是软链）"; exit 1; }

OUT="$(validate_candidate "$CUR")" || { echo "$OUT" >&2; exit 1; }
sha="$(printf '%s' "$OUT" | sed -n 's/.*sha=\([^ ]*\).*/\1/p')"

[ -f "$LOG_FILE" ] || { echo "FAIL: 缺 logs/web-release.log，无法证明走过脚本发布" >&2; exit 1; }
grep -Eq "(publish|rollback) done name=$CUR" "$LOG_FILE" \
  || { echo "FAIL: logs/web-release.log 里没有 $CUR 的发布/回滚记录（疑似手工发布）" >&2; exit 1; }

if [ -n "$expect_sha" ] && [ "$sha" != "$expect_sha" ]; then
  echo "FAIL: 线上 sha=$sha 与期望 $expect_sha" >&2
  exit 1
fi

[ "$quiet" -eq 1 ] || echo "OK name=$CUR sha=$sha src=script"
exit 0
