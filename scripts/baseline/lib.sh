#!/usr/bin/env bash
# 基线复跑公共函数：被 scripts/baseline/run-*.sh source。
# 只做三件事：定根目录、定输出目录、统一跑一条检查并落日志。
set -u

BASELINE_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BASELINE_OUT="${TOPEMS_BASELINE_OUT:-$HOME/.cache/topems-baseline}"
BASELINE_SUMMARY=""
BASELINE_FAILS=0

# baseline_init <批次名>：汇总文件默认叫 <批次名>.txt，可用 TOPEMS_BASELINE_TAG 覆盖
baseline_init() {
  local tag="$1"
  BASELINE_SUMMARY="$BASELINE_OUT/${TOPEMS_BASELINE_TAG:-$tag}.txt"
  mkdir -p "$BASELINE_OUT"
  : > "$BASELINE_SUMMARY"
  {
    printf 'tag=%s\n' "$tag"
    printf 'repo=%s\n' "$BASELINE_ROOT"
    printf 'head=%s\n' "$(git -C "$BASELINE_ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)"
    printf 'started=%s\n' "$(date -Iseconds)"
  } >> "$BASELINE_SUMMARY"
}

# baseline_run <名字> <命令...>
baseline_run() {
  local name="$1"
  shift
  if [ -n "${TOPEMS_BASELINE_ONLY:-}" ] && [ "${name#*"$TOPEMS_BASELINE_ONLY"}" = "$name" ]; then
    return 0
  fi
  printf '\n=== %s ===\n' "$name" >> "$BASELINE_SUMMARY"
  ( cd "$BASELINE_ROOT" && timeout "${TOPEMS_BASELINE_TIMEOUT:-300}" "$@" ) \
    > "$BASELINE_OUT/$name.log" 2>&1
  local rc=$?
  if [ "$rc" -eq 124 ]; then
    printf 'rc=124 (timeout)\n' >> "$BASELINE_SUMMARY"
    BASELINE_FAILS=$((BASELINE_FAILS + 1))
  elif [ "$rc" -ne 0 ]; then
    printf 'rc=%s\n' "$rc" >> "$BASELINE_SUMMARY"
    BASELINE_FAILS=$((BASELINE_FAILS + 1))
  else
    printf 'rc=0\n' >> "$BASELINE_SUMMARY"
  fi
  tail -n 3 "$BASELINE_OUT/$name.log" | sed 's/^/  | /' >> "$BASELINE_SUMMARY"
}

# baseline_skip <名字> <原因>
baseline_skip() {
  printf '\n=== %s ===\nskip: %s\n' "$1" "$2" >> "$BASELINE_SUMMARY"
  printf '[baseline] SKIP %s：%s\n' "$1" "$2"
}

baseline_finish() {
  printf '\ndone=%s\nfails=%s\n' "$(date -Iseconds)" "$BASELINE_FAILS" >> "$BASELINE_SUMMARY"
  printf '[baseline] 汇总：%s（失败 %s 项）\n' "$BASELINE_SUMMARY" "$BASELINE_FAILS"
  return "$BASELINE_FAILS"
}
