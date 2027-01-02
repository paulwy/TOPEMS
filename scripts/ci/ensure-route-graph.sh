#!/usr/bin/env bash
# =============================================================================
# ensure-route-graph.sh — 给 pre-commit 的 route-graph 用「与现源码同源」的二进制
# =============================================================================
# 问题：钩子原来只判 `[ -x target/release/route-graph ]` 就直接拿来抽 CSV，从不看它编自
# 哪一版源码。而 route-graph 的抽取口径是会演进的（例如 #2581 让
# `require_any_permission(&[..])` 先剥引用再判，否则嵌套在
# `from_fn_with_state(..)` 里的权限门抽不出来，perm 列为空）。
#
# 拿陈旧二进制抽 CSV 的后果是两个方向都错：
#   ① 假红：2027-01-02 实测 Gate AG 把 `GET /api/core/tenant/my`、
#      `POST /api/core/tenant/switch` 判成 annotated_no_gate（本机 release 二进制
#      还是 2026-12-28 的产物，早于 #2581）；同一个 CSV 在未改动的 main 树上复跑，
#      结论完全相同 —— 排查方向被带偏到「main 上有既有红」。
#   ② 假绿：口径收紧后（新增识别某类权限门/挂载形态）旧二进制看不到新写法，
#      本该报「注解与真实门不一致」的路由会静默通过，门禁变成摆设。
#
# 策略：
#   1. 候选优先 release、其次 debug；都没有 → 不输出路径，由调用方打印 SKIP。
#   2. 用**源码内容指纹**判陈旧，而不是比 mtime：worktree 每次 checkout 都会把
#      mtime 刷成当下，拿 mtime 判会让「刚切完分支」一律重建（十几分钟）。指纹落
#      `<bin>.src.sha256`，重建后写入；指纹不一致（或缺失）→ 按现源码重建 release。
#      重建失败则退回旧二进制并在 stderr 明确告警（不阻断：建不出来是环境问题）。
#   3. 只刷「本次要用的那一个」二进制，其余不动。
#
# 用法：
#   BIN=$(bash scripts/ci/ensure-route-graph.sh)   # 第一行 stdout 是路径；诊断走 stderr
#   ROUTE_GRAPH_NO_BUILD=1 bash scripts/ci/ensure-route-graph.sh   # 只选不建（CI 里已另建）
#   bash scripts/ci/ensure-route-graph.sh --selftest               # 反证陈旧判定
# =============================================================================
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MANIFEST="tools/route-graph/Cargo.toml"
TARGET_DIR="${ROUTE_GRAPH_TARGET_DIR:-target}"
SOURCES_DIR="tools/route-graph/src"

log() { printf '%s\n' "$*" >&2; }

# 候选二进制：release 优先（CI 与钩子都用它），其次 debug。
pick_bin() {
  local rel="$TARGET_DIR/release/route-graph" dbg="$TARGET_DIR/debug/route-graph"
  if [ -x "$rel" ]; then printf '%s' "$rel"; return 0; fi
  if [ -x "$dbg" ]; then printf '%s' "$dbg"; return 0; fi
  return 1
}

# 源码内容指纹：文件清单排序后逐份内容哈希再汇总，覆盖 src/**、Cargo.toml、Cargo.lock。
# 只认内容，不认 mtime —— checkout / rebase / rebase 机器人重写都不会制造假陈旧。
source_fingerprint() {
  local files
  files=$( { find "$SOURCES_DIR" -name '*.rs' -type f 2>/dev/null; \
             [ -f "$MANIFEST" ] && printf '%s\n' "$MANIFEST"; \
             [ -f tools/route-graph/Cargo.lock ] && printf '%s\n' tools/route-graph/Cargo.lock; } | LC_ALL=C sort)
  [ -z "$files" ] && { printf 'none'; return; }
  # shellcheck disable=SC2086
  printf '%s\n' $files | tr '\n' '\0' | xargs -0 shasum -a 256 2>/dev/null | shasum -a 256 | cut -d' ' -f1
}

stamp_for() { printf '%s.src.sha256' "$1"; }

rebuild() {
  log "[route-graph] 二进制早于现源码，按当前源码重建 release（约 5-12 分钟）…"
  # --locked 只在本工具自带 Cargo.lock 且与清单一致时可用；不可用就回退。
  if RUSTC_WRAPPER="${ROUTE_GRAPH_RUSTC_WRAPPER-${RUSTC_WRAPPER:-}}" \
       cargo build --quiet --release --manifest-path "$MANIFEST" --target-dir "$TARGET_DIR" 2>/dev/null; then
    return 0
  fi
  log "[route-graph] --locked/release 构建失败，回退非 quiet 重试一次（错误见上）"
  RUSTC_WRAPPER="${ROUTE_GRAPH_RUSTC_WRAPPER-${RUSTC_WRAPPER:-}}" \
    cargo build --release --manifest-path "$MANIFEST" --target-dir "$TARGET_DIR" >&2
}

selftest() {
  local tmp rc=0
  tmp="$(mktemp -d)"
  mkdir -p "$tmp/tools/route-graph/src" "$tmp/target/release"
  printf '[package]\nname="route-graph"\n' >"$tmp/tools/route-graph/Cargo.toml"
  printf 'fn main(){}\n' >"$tmp/tools/route-graph/src/main.rs"
  printf '#!/bin/sh\n' >"$tmp/target/release/route-graph"
  chmod +x "$tmp/target/release/route-graph"

  # ⓪ 先按脚本自身口径登记一次指纹（与钩子/CI 完全同源，selftest 不自算哈希）。
  ROUTE_GRAPH_NO_BUILD=1 bash "$REPO_ROOT/scripts/ci/ensure-route-graph.sh" \
    --repo-root "$tmp" --write-stamp >/dev/null 2>&1 || { log "selftest ⓪ 登记指纹失败"; rc=1; }

  # ① 指纹与源码一致 → 不触发重建（只选），且输出绝对路径。
  local out
  out=$(ROUTE_GRAPH_NO_BUILD=1 bash "$REPO_ROOT/scripts/ci/ensure-route-graph.sh" \
        --repo-root "$tmp" 2>/dev/null) || rc=1
  [ "$out" = "$tmp/target/release/route-graph" ] || { log "selftest ① 期望选中 release 二进制，实得 '$out'"; rc=1; }

  # ② 源码内容变化（指纹变）→ 必须判为陈旧（--check-stale 只报不建，返回 1）；
  #    mtime 变化但内容不变 → 必须判为新鲜（否则切分支就白重建十几分钟）。
  printf 'fn main(){ /* changed */ }\n' >"$tmp/tools/route-graph/src/main.rs"
  if ROUTE_GRAPH_NO_BUILD=1 bash "$REPO_ROOT/scripts/ci/ensure-route-graph.sh" \
       --repo-root "$tmp" --check-stale >/dev/null 2>&1; then
    log "selftest ② 源码内容变化时未判陈旧"; rc=1
  fi
  printf 'fn main(){}\n' >"$tmp/tools/route-graph/src/main.rs"
  if ! ROUTE_GRAPH_NO_BUILD=1 bash "$REPO_ROOT/scripts/ci/ensure-route-graph.sh" \
       --repo-root "$tmp" --check-stale >/dev/null 2>&1; then
    log "selftest ②b 内容未变（仅 mtime 变）时误判为陈旧"; rc=1
  fi

  # ③ 无二进制 → 不输出路径（调用方 SKIP），退出码 0。
  rm -f "$tmp/target/release/route-graph"
  out=$(ROUTE_GRAPH_NO_BUILD=1 bash "$REPO_ROOT/scripts/ci/ensure-route-graph.sh" \
        --repo-root "$tmp" 2>/dev/null) || true
  [ -z "$out" ] || { log "selftest ③ 无二进制时应输出空，实得 '$out'"; rc=1; }

  rm -rf "$tmp"
  [ "$rc" -eq 0 ] && log "[route-graph] selftest OK（指纹 4 例）"
  return "$rc"
}

# 允许用 --repo-root 指到别处（selftest 用），默认本仓。
CHECK_STALE_ONLY=0
CHECK_WRITE_STAMP=0
REQUIRE_BIN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --selftest) selftest; exit $? ;;
    --check-stale) CHECK_STALE_ONLY=1; shift ;;
    # 把当前源码指纹写进所选二进制的 stamp（CI 里二进制是刚构建的，用它登记基线）。
    --write-stamp) CHECK_WRITE_STAMP=1; shift ;;
    # CI 用：没有二进制也必须产出（当场重建），不能静默返回空。
    --require) REQUIRE_BIN=1; shift ;;
    --repo-root) REPO_ROOT="$2"; shift 2 ;;
    *) log "未知参数：$1"; exit 2 ;;
  esac
done

cd "$REPO_ROOT"

BIN="$(pick_bin || true)"
if [ -z "$BIN" ]; then
  if [ "$REQUIRE_BIN" -eq 1 ]; then
    log "[route-graph] 无可用二进制，按现源码构建 release（--require）…"
    rebuild || { log "[route-graph] 构建失败"; exit 1; }
    BIN="$TARGET_DIR/release/route-graph"
    [ -x "$BIN" ] || { log "[route-graph] 构建后仍无 $BIN"; exit 1; }
    printf '%s' "$(source_fingerprint)" > "$(stamp_for "$BIN")"
  else
    # 没有二进制：不输出路径。调用方决定 SKIP 还是失败。
    exit 0
  fi
fi

STAMP="$(stamp_for "$BIN")"
NOW_FP="$(source_fingerprint)"

if [ "$CHECK_WRITE_STAMP" -eq 1 ]; then
  printf '%s' "$NOW_FP" > "$STAMP"
  log "[route-graph] 已登记源码指纹：$STAMP"
  printf '%s' "$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
  exit 0
fi
RECORDED_FP="$( [ -f "$STAMP" ] && tr -d '\n' < "$STAMP" || printf '' )"
STALE=0
[ "$NOW_FP" = "$RECORDED_FP" ] || STALE=1

if [ "$CHECK_STALE_ONLY" -eq 1 ]; then
  [ "$STALE" -eq 1 ] && exit 1
  exit 0
fi

if [ "${ROUTE_GRAPH_NO_BUILD:-0}" != "1" ] && [ "$STALE" -eq 1 ]; then
  if [ -n "$RECORDED_FP" ]; then
    log "[route-graph] $BIN 的源码指纹已变（stamp=${RECORDED_FP:0:12}…，now=${NOW_FP:0:12}…）"
  else
    log "[route-graph] $BIN 无源码指纹（首次引入该检查），按现源码重建一次"
  fi
  log "             用不同源二进制抽 CSV 会把 perm/path 列抽错（假红或假绿）。"
  if rebuild && [ -x "$TARGET_DIR/release/route-graph" ]; then
    BIN="$TARGET_DIR/release/route-graph"
    printf '%s' "$(source_fingerprint)" > "$(stamp_for "$BIN")"
    log "[route-graph] 重建完成：${BIN}（$(date '+%Y-%m-%d %H:%M')）"
  else
    log "[route-graph] ⚠ 重建失败，退回陈旧二进制 $BIN —— 本次门禁结果不可作为判定依据"
  fi
fi

# 输出绝对路径：调用方可能已 cd 到别处（钩子从仓库根跑，但 selftest 会用临时仓）。
printf '%s' "$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
