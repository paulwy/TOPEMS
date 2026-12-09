#!/usr/bin/env bash
# =============================================================
# tag 发布前置：校验 tag annotation 里的生产账本 attestation（离线，不连生产）。
#
# 背景：release.sh tag 在 RELEASE_LEDGER_MODE=strict（默认）下核对通过后，会把账本快照
# 写进 tag annotation 的定界块。本脚本把这个块取出来再比对一次仓库字节——CI 因此不需要
# 任何生产通道（生产库在内网，云端 runner 连不上；119KB 快照也塞不进 48KB 的 secret）。
#
# 用法：
#   scripts/ci/tag-ledger-attestation.sh --tag v1.2.3          # 校验该 tag
#   scripts/ci/tag-ledger-attestation.sh                       # 从 GITHUB_REF / 当前 HEAD 推断
#   scripts/ci/tag-ledger-attestation.sh --selftest            # 不碰 tag，跑合成用例
#
# 退出码：0 = 快照新鲜且与仓库字节一致；1 = 缺块/过期/帐本漂移（拒绝该 tag）；2 = 快照本身坏
# =============================================================
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BEGIN_MARK="---ledger-snapshot-begin---"
END_MARK="---ledger-snapshot-end---"
MAX_AGE_HOURS="${MAX_AGE_HOURS:-24}"

err() { echo "[tag-ledger] $*" >&2; }
fail() { err "$*"; exit 1; }

# 从 annotation 文本里抽定界块到 stdout
extract_block() {
  awk -v b="$BEGIN_MARK" -v e="$END_MARK" '
    $0 == b { inblock = 1; next }
    $0 == e { inblock = 0 }
    inblock { print }
  ' "$1"
}

# ISO8601 → 距今小时数；不可解析时输出 bad
age_hours() {
  python3 - "$1" <<'PY'
import sys, datetime
raw = sys.argv[1].strip()
try:
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    d = datetime.datetime.fromisoformat(raw)
    if d.tzinfo is None:
        d = d.replace(tzinfo=datetime.timezone.utc)
except Exception:
    print("bad"); raise SystemExit(0)
now = datetime.datetime.now(datetime.timezone.utc)
print(int((now - d).total_seconds() // 3600))
PY
}

# 核心判据：给定 annotation 文本，返回 0/1/2
judge_annotation() {
  local ann_file="$1" block age
  block="$(mktemp)"
  extract_block "$ann_file" > "$block"
  if [ ! -s "$block" ]; then
    rm -f "$block"
    err "annotation 里没有账本快照定界块（${BEGIN_MARK} … ${END_MARK}）。该 tag 不是用 scripts/release.sh tag 在 strict 模式下打的：重打 tag（release.sh tag 会就地核对并附快照）"
    return 1
  fi
  local ga
  ga="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1])).get("generated_at",""))' "$block" 2>/dev/null || true)"
  if [ -z "$ga" ]; then
    rm -f "$block"
    err "快照缺 generated_at（旧版快照或手工拼块），无法判断新鲜度，拒绝"
    return 2
  fi
  age="$(age_hours "$ga")"
  if [ "$age" = "bad" ]; then
    rm -f "$block"
    err "generated_at 不可解析：${ga}，快照结构不可信"
    return 2
  fi
  if [ "$age" -gt "$MAX_AGE_HOURS" ]; then
    rm -f "$block"
    err "账本快照已过期 ${age}h（上限 ${MAX_AGE_HOURS}h）：发布前必须现场核对，不接受陈旧快照"
    return 1
  fi
  err "快照来自 ${age}h 前（上限 ${MAX_AGE_HOURS}h），开始比对仓库字节"
  python3 "$ROOT/scripts/ci/check-prod-ledger-drift.py" --ledger-json "$block"
  local rc=$?
  rm -f "$block"
  return "$rc"
}

selftest() {
  local tmp fails=0
  tmp="$(mktemp -d)"
  local fresh stale noage badjson
  fresh="$(python3 - <<'PY'
import json, datetime
print(json.dumps({"generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(), "rows": [{"version": "20260101000000", "checksum": "a" * 96, "success": True}]}))
PY
)"
  stale="$(python3 - <<'PY'
import json, datetime
print(json.dumps({"generated_at": (datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(hours=72)).isoformat(), "rows": []}))
PY
)"
  noage='{"rows": [{"version": "20260101000000", "checksum": "a"*96, "success": true}]}'
  badjson='{ not json'

  printf 'Release v0.0.1\n\n%s\n%s\n%s\n' "$BEGIN_MARK" "$fresh" "$END_MARK" > "$tmp/fresh.txt"
  printf 'Release v0.0.1\n\n%s\n%s\n%s\n' "$BEGIN_MARK" "$stale" "$END_MARK" > "$tmp/stale.txt"
  printf 'Release v0.0.1\n\n%s\n%s\n%s\n' "$BEGIN_MARK" "$noage" "$END_MARK" > "$tmp/noage.txt"
  printf 'Release v0.0.1\n\n没附快照\n' > "$tmp/noblock.txt"
  printf 'Release v0.0.1\n\n%s\n%s\n%s\n' "$BEGIN_MARK" "$badjson" "$END_MARK" > "$tmp/badjson.txt"

  # 提取本身
  local got
  got="$(extract_block "$tmp/fresh.txt" | head -c 20)"
  [ -n "$got" ] || { err "selftest: extract_block 取不到块"; fails=1; }

  # 缺块 → 1
  judge_annotation "$tmp/noblock.txt" >/dev/null 2>&1
  [ "$?" = "1" ] || { err "selftest: 缺块应 rc=1"; fails=1; }
  # 过期 → 1
  judge_annotation "$tmp/stale.txt" >/dev/null 2>&1
  [ "$?" = "1" ] || { err "selftest: 过期快照应 rc=1"; fails=1; }
  # 无 generated_at → 2
  judge_annotation "$tmp/noage.txt" >/dev/null 2>&1
  [ "$?" = "2" ] || { err "selftest: 缺 generated_at 应 rc=2"; fails=1; }
  # 坏 JSON → 2
  judge_annotation "$tmp/badjson.txt" >/dev/null 2>&1
  [ "$?" = "2" ] || { err "selftest: 坏 JSON 应 rc=2"; fails=1; }

  rm -rf "$tmp"
  if [ "$fails" = "0" ]; then
    echo "[tag-ledger] ✓ selftest 通过（提取 / 缺块 rc=1 / 过期 rc=1 / 缺时间戳 rc=2 / 坏 JSON rc=2）"
    return 0
  fi
  err "selftest 失败"
  return 1
}

main() {
  local tag="" ann_file=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --tag) tag="${2:-}"; shift 2 ;;
      --tag=*) tag="${1#*=}"; shift ;;
      --annotation-file) ann_file="${2:-}"; shift 2 ;;
      --max-age-hours) MAX_AGE_HOURS="${2:-24}"; shift 2 ;;
      --selftest) selftest; exit $? ;;
      -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
      *) fail "未知参数：$1" ;;
    esac
  done

  if [ -n "$ann_file" ]; then
    [ -s "$ann_file" ] || fail "annotation 文件不存在或为空：${ann_file}"
    judge_annotation "$ann_file"
    exit $?
  fi

  if [ -z "$tag" ] && [ -n "${GITHUB_REF_NAME:-}" ]; then
    tag="$GITHUB_REF_NAME"
  fi
  if [ -z "$tag" ]; then
    tag="$(git -C "$ROOT" describe --tags --exact-match 2>/dev/null || true)"
  fi
  [ -n "$tag" ] || fail "无法确定 tag：请用 --tag <name>（CI 里由 GITHUB_REF_NAME 提供）"

  git -C "$ROOT" rev-parse "refs/tags/${tag}" >/dev/null 2>&1 || fail "tag 不存在：${tag}"
  local tmp
  tmp="$(mktemp)"
  git -C "$ROOT" for-each-ref --format='%(contents)' "refs/tags/${tag}" > "$tmp"
  judge_annotation "$tmp"
  local rc=$?
  rm -f "$tmp"
  exit "$rc"
}

main "$@"
