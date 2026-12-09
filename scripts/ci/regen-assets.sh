#!/usr/bin/env bash
# =============================================================================
# 门禁资产一键重生成（regen-assets）
#
# 解决的问题：T95 起每一批「代码先走、资产没跟上」都要人肉补四个文件——
#   database/checksums.txt              校验和
#   database/migration_manifest.yaml    登记台账（含人工证据，只能追加）
#   database/rls_policy_expected.json    RLS 策略快照（迁移链终态）
#   scripts/ci/status-vocabulary-baseline.json  状态词基线
# 并行线各自补一遍时会写出两份条目（同一 version），合并必冲突。
#
# 本脚本把「机械可重生成」的三个资产统一到一个入口，manifest 只做泄漏条目
# 追加（不重写、不动人工证据），让冲突收敛为「先到者写入、后到者判已登记」。
#
# 用法：
#   bash scripts/ci/regen-assets.sh                     # 只读体检（默认）
#   bash scripts/ci/regen-assets.sh --write             # 落盘三个机械资产 + manifest 补登
#   bash scripts/ci/regen-assets.sh --write --with-rls  # 连 RLS 快照一起刷（走 drill，约 6—8 分钟）
#   bash scripts/ci/regen-assets.sh --rls-dsn 'postgresql://topems_drift@127.0.0.1:5432/<db>'
#   bash scripts/ci/regen-assets.sh vocab --write       # 只刷状态词基线
#
# 边界：
#   - 只读写仓库内文件；不碰生产库写入、不改迁移字节。
#   - manifest 追加的条目带「待人工补写」标记，destructive_scan 需人工复核后才能 apply。
#   - RLS 快照语义是「迁移链终态」。prod 若还有未应用迁移，对 prod 生成会让快照回退，
#     所以默认走 drill；--rls-dsn 指向 prod 时脚本会明确警告。
# =============================================================================

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT" || exit 2

MODE="check"
RLS_DSN="${RLS_ASSETS_DSN:-}"
TARGETS=()
STALE=()
FAILED=()

usage() {
  cat <<'USAGE'
用法: bash scripts/ci/regen-assets.sh [--check|--write] [--with-rls] [--rls-dsn <url>] [目标...]

目标: checksums | manifest | vocab | rls   （默认: checksums manifest vocab）

  --check      只读体检，有漂移退 1（默认）
  --write      落盘
  --with-rls   连 RLS 快照一起处理（未给 --rls-dsn 时走 migration drill，约 6—8 分钟）
  --rls-dsn    指定非特权 DSN 直接读策略（秒级；prod 未全量应用时会回退快照，慎用）
USAGE
}

while [ $# -gt 0 ]; do
  case "$1" in
    --check) MODE="check"; shift ;;
    --write) MODE="write"; shift ;;
    --with-rls) TARGETS+=("rls"); shift ;;
    --rls-dsn)
      RLS_DSN="${2:-}"
      TARGETS+=("rls")
      shift 2
      ;;
    -h|--help) usage; exit 0 ;;
    checksums|manifest|vocab|rls) TARGETS+=("$1"); shift ;;
    *)
      echo "[regen] 未知参数: $1" >&2
      usage
      exit 2
      ;;
  esac
done

if [ ${#TARGETS[@]} -eq 0 ]; then
  TARGETS=(checksums manifest vocab)
fi

has_target() {
  local t
  for t in "${TARGETS[@]}"; do
    [ "$t" = "$1" ] && return 0
  done
  return 1
}

require_cmd() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "[regen] FAILED 缺少命令: $1" >&2
    exit 2
  }
}

require_cmd bash
require_cmd python3
has_target vocab && require_cmd node

echo "[regen] 模式=$MODE 目标=${TARGETS[*]}"

# --- manifest ---------------------------------------------------------------
do_manifest() {
  local flag="--check" out rc
  [ "$MODE" = "write" ] && flag="--write"
  out="$(python3 scripts/ci/regen-manifest-append.py "$flag" 2>&1)"
  rc=$?
  printf '%s\n' "$out"
  if [ $rc -eq 0 ]; then
    echo "[regen] manifest: OK"
  elif [ $rc -eq 1 ]; then
    [ "$MODE" = "check" ] && STALE+=("manifest")
    [ "$MODE" = "write" ] && FAILED+=("manifest")
  else
    echo "[regen] manifest: FAILED"
    FAILED+=("manifest")
  fi
}

# --- checksums --------------------------------------------------------------
do_checksums() {
  local log="/tmp/regen-validate.log"
  if [ "$MODE" = "write" ]; then
    if bash scripts/migration/validate.sh >"$log" 2>&1; then
      echo "[regen] checksums: 已重写（validate.sh 通过）"
    else
      echo "[regen] checksums: FAILED 详见 $log"
      tail -20 "$log"
      FAILED+=("checksums")
    fi
    return
  fi
  if bash scripts/migration/gen-manifest.sh --check >"$log" 2>&1; then
    echo "[regen] checksums: OK"
  else
    echo "[regen] checksums: STALE 详见 $log"
    grep -E '统计:|missing_on_disk|file_mismatch|checksum_' "$log" | tail -5
    STALE+=("checksums")
  fi
}

# --- vocab ------------------------------------------------------------------
do_vocab() {
  local log="/tmp/regen-vocab.log"
  if [ "$MODE" = "write" ]; then
    if node scripts/audit-status-vocabulary.mjs --write-report >"$log" 2>&1; then
      grep -E '前端|后端|已写' "$log" | tail -3
      echo "[regen] vocab: 已重写"
    else
      echo "[regen] vocab: FAILED 详见 $log"
      tail -15 "$log"
      FAILED+=("vocab")
    fi
    return
  fi
  # gate：出现基线外的新状态值（需人工确认来源，不能靠重生绕过）
  if ! node scripts/audit-status-vocabulary.mjs --gate >"$log" 2>&1; then
    echo "[regen] vocab: STALE（有未登记状态值，先确认来源）"
    grep -E '未登记|超出基线' "$log" | head -5
    STALE+=("vocab")
    return
  fi
  # check：已确认的基线/候选清单必须与代码重新生成结果一致（count/samples/note）
  if node scripts/audit-status-vocabulary.mjs --check >>"$log" 2>&1; then
    echo "[regen] vocab: OK"
  else
    echo "[regen] vocab: STALE（count/values/note/汇总过期，跑 --write；samples 行号不参与判定）"
    grep -E 'FAIL|不一致|缺失' "$log" | head -5
    STALE+=("vocab")
  fi
}

# --- rls snapshot -----------------------------------------------------------
do_rls() {
  local tmp rc
  # 无口令时统一解析器会回落 socket（peer 认证＝OS 用户，通常是 superuser），
  # 被 assertNonPrivileged 拒绝；本机默认口令文件存在则显式指给它。
  if [ -z "${PGPASSFILE:-}" ] && [ -f "$HOME/.pgpass" ]; then
    export PGPASSFILE="$HOME/.pgpass"
  fi
  if [ -z "$RLS_DSN" ]; then
    if [ "$MODE" = "write" ]; then
      echo "[regen] rls: 未给 --rls-dsn，走 migration drill（约 6—8 分钟）"
      if MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor >/tmp/regen-drill.log 2>&1; then
        echo "[regen] rls: 已由 drill 刷新（日志 /tmp/regen-drill.log）"
      else
        echo "[regen] rls: FAILED 详见 /tmp/regen-drill.log"
        tail -15 /tmp/regen-drill.log
        FAILED+=("rls")
      fi
    else
      echo "[regen] rls: SKIP（需要 --rls-dsn 秒级比对，或 --write 走 drill）"
    fi
    return
  fi

  case "$RLS_DSN" in
    *topems_prod*)
      echo "[regen] rls: 警告 目标含 topems_prod；若 prod 尚有未应用迁移，快照会回退"
      ;;
  esac

  tmp="$(mktemp)"
  node scripts/ci/gen-rls-policy-snapshot.mjs --dsn "$RLS_DSN" >"$tmp" 2>/tmp/regen-rls.err
  rc=$?
  if [ $rc -ne 0 ]; then
    echo "[regen] rls: FAILED 详见 /tmp/regen-rls.err"
    tail -10 /tmp/regen-rls.err
    rm -f "$tmp"
    FAILED+=("rls")
    return
  fi

  if diff -q "$tmp" database/rls_policy_expected.json >/dev/null 2>&1; then
    echo "[regen] rls: OK"
    rm -f "$tmp"
    return
  fi

  echo "[regen] rls: STALE"
  diff -u database/rls_policy_expected.json "$tmp" | head -30
  if [ "$MODE" = "write" ]; then
    mv "$tmp" database/rls_policy_expected.json
    echo "[regen] rls: 已重写 database/rls_policy_expected.json（逐条 review 后与迁移同批提交）"
  else
    rm -f "$tmp"
    STALE+=("rls")
  fi
}

has_target manifest && do_manifest
has_target checksums && do_checksums
has_target vocab && do_vocab
has_target rls && do_rls

echo
if [ ${#FAILED[@]} -gt 0 ]; then
  echo "[regen] FAILED: ${FAILED[*]}"
  exit 2
fi
if [ "$MODE" = "check" ] && [ ${#STALE[@]} -gt 0 ]; then
  echo "[regen] 存在漂移: ${STALE[*]}（处置：bash scripts/ci/regen-assets.sh --write）"
  exit 1
fi
echo "[regen] PASS"
