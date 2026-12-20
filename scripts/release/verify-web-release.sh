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
#   bash scripts/release/verify-web-release.sh            # 打印 OK 或原因
#   bash scripts/release/verify-web-release.sh --quiet    # 只在失败时输出
#   bash scripts/release/verify-web-release.sh --expect-sha 83140b0b4
#
# 退出码: 0 = 合规；1 = 不合规（手工发布 / 记录缺失 / 指针断裂）
# =====================================================================
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${TOPEMS_REPO:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
DIST_ROOT="$REPO/dist"
LOG_FILE="$REPO/logs/web-release.log"
quiet=0
expect_sha=""

while [ $# -gt 0 ]; do
  case "$1" in
    --dist-root) DIST_ROOT="${2:-}"; shift 2 ;;
    --dist-root=*) DIST_ROOT="${1#--dist-root=}"; shift ;;
    --expect-sha) expect_sha="${2:-}"; shift 2 ;;
    --expect-sha=*) expect_sha="${1#--expect-sha=}"; shift ;;
    --quiet) quiet=1; shift ;;
    -h|--help) sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

fail() {
  echo "FAIL: $*"
  exit 1
}

CUR="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
CUR="${CUR%/}"
[ -n "$CUR" ] || fail "dist/current 未指向任何目录（$DIST_ROOT/current 不存在或不是软链）"
case "$CUR" in
  topems-web-*) ;;
  *) fail "dist/current 指向非常规发布目录: $CUR" ;;
esac
[ -d "$DIST_ROOT/$CUR" ] || fail "dist/current 指向的目录不存在: $CUR"

VER="$DIST_ROOT/$CUR/VERSION"
[ -f "$VER" ] || fail "$CUR 缺 VERSION —— 手工切 current 的典型特征（publish-web.sh 必写）"

sha="$(sed -n 's/^sha=//p' "$VER" | head -1)"
name="$(sed -n 's/^name=//p' "$VER" | head -1)"
[ -n "$name" ] || fail "$CUR/VERSION 缺 name="
[ "$name" = "$CUR" ] || fail "VERSION name=$name 与目录名 $CUR 不一致"
[ -n "$sha" ] || fail "$CUR/VERSION 缺 sha="

[ -f "$LOG_FILE" ] || fail "缺 logs/web-release.log，无法证明走过脚本发布"
grep -qF "publish done name=$CUR" "$LOG_FILE" \
  || fail "logs/web-release.log 里没有 $CUR 的发布记录（疑似手工发布）"

[ -s "$DIST_ROOT/$CUR/web/index.html" ] || fail "$CUR/web/index.html 缺失或为空"

if [ -n "$expect_sha" ] && [ "$sha" != "$expect_sha" ]; then
  fail "线上 sha=$sha 与期望 $expect_sha 不符"
fi

[ "$quiet" -eq 1 ] || echo "OK name=$CUR sha=$sha src=script"
exit 0