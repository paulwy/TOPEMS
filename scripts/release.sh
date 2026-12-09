#!/usr/bin/env bash
# =============================================================
# TOPEMS 版本发布脚本（P2-3：CHANGELOG 接入发布流程）
#
# 将 CHANGELOG 生成（scripts/ci/generate-changelog.py）纳入发布动作，
# 确保每次打 tag 前 CHANGELOG.md 已更新、草案已生成。
#
# 用法：
#   ./scripts/release.sh draft            # 生成草案到 docs/changelog/draft.md
#   ./scripts/release.sh tag <VERSION>    # 校验 CHANGELOG 已含 <VERSION> 后打 tag
#   ./scripts/release.sh check            # 只校验（不写文件、不打 tag）
#   ./scripts/release.sh ledger           # 只跑生产账本 checksum 漂移前置（不写文件、不打 tag）
#
# 说明：
#   - tag 支持 semver（v1.2.3）与构建序号（V473）两种命名
#   - draft 只生成草案，不修改 CHANGELOG.md（Keep a Changelog 叙事保留人工维护）
#   - tag 前强制校验 CHANGELOG.md 已含对应版本章节，防漏
#   - 打 tag 前默认强制核对生产账本（RELEASE_LEDGER_MODE=strict）：
#     没有读取通道、账本漂移、核对不可信、库读不到，一律阻断。
#     确需在无生产通道的机器上打 tag，必须显式 RELEASE_LEDGER_MODE=off 并在发布记录里写理由。
#   - 核对通过后会把账本快照写进 tag annotation（---ledger-snapshot-begin/end--- 定界块），
#     供 CI 的 prod-ledger-gate 离线复验：CI 不需要任何生产通道，只验「你打 tag 时看到的账本」。
# =============================================================
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GEN="$ROOT/scripts/ci/generate-changelog.py"
CHANGELOG="$ROOT/CHANGELOG.md"
DRAFT="$ROOT/docs/changelog/draft.md"
# 打 tag 时随 tag annotation 一起发布的账本 attestation（ops/ledger 已在 .gitignore 内，不污染工作树）
LEDGER_SNAPSHOT="$ROOT/ops/ledger/prod-ledger-attestation.json"

die() { echo "❌ $*" >&2; exit 1; }

# 本机是否已有可直接用的只读 psql 通道（生产库就在本机时用这条，不需要 env 通道）。
# 只做一次 pg_isready 探活，不做任何查询；探不到就当没有，仍然阻断。
local_ledger_ready() {
  local db="${TOPEMS_PROD_DB:-topems_prod}" pg="${PG_ISREADY:-}"
  if [ -z "$pg" ]; then
    pg="$(command -v pg_isready 2>/dev/null || true)"
    [ -n "$pg" ] || pg="/opt/homebrew/bin/pg_isready"
  fi
  [ -x "$pg" ] || return 1
  "$pg" -h /tmp -U xingzhai -d "$db" -q
}

# 最近 tag（git describe 按可达性取最近一个）
last_tag() { git -C "$ROOT" describe --tags --abbrev=0 2>/dev/null || echo ""; }

check_changelog_present() {
  [ -f "$CHANGELOG" ] || die "CHANGELOG.md 不存在: $CHANGELOG"
  grep -q "^## \[未发布\]" "$CHANGELOG" || die "CHANGELOG.md 缺少 [未发布] 章节"
  echo "✅ CHANGELOG.md 存在且含 [未发布] 章节"
}

# 生产账本 checksum ↔ 仓库字节 漂移前置（#1059 的「发布前 job」那一半）。
# 通道二选一：TOPEMS_PROD_LEDGER_JSON（离线快照）/ TOPEMS_PROD_SSH_HOST（只读 ssh）。
# 模式 RELEASE_LEDGER_MODE：
#   strict（默认）缺通道、库读不到都直接阻断 —— 发布前置是硬约束，不再是「有就查、没有就过」；
#   soft         缺通道/库读不到只提示放行（2026-12-09 之前的历史行为）；
#   off          整段跳过（仅限显式声明，用于无生产通道的机器，须在发布记录写理由）。
# 兼容：RELEASE_REQUIRE_LEDGER=1 等价 strict（旧变量保留，不改变语义）。
# 退出码口径见 scripts/ci/check-prod-ledger-drift.py 头部：0=一致、1=漂移、2=核对不可信、3=读不到。
prod_ledger_preflight() {
  local json="${TOPEMS_PROD_LEDGER_JSON:-}" host="${TOPEMS_PROD_SSH_HOST:-}"
  local mode="${RELEASE_LEDGER_MODE:-strict}"
  if [ "${RELEASE_REQUIRE_LEDGER:-0}" = "1" ]; then
    mode=strict
  fi
  case "$mode" in
    strict|soft|off) ;;
    *) die "RELEASE_LEDGER_MODE 只接受 strict|soft|off（当前：${mode}）" ;;
  esac
  if [ "$mode" = "off" ]; then
    echo "ℹ️  RELEASE_LEDGER_MODE=off：显式跳过生产账本漂移前置（请在发布记录写明理由）"
    return 0
  fi

  local -a args=()
  local channel=""
  if [ -n "$json" ]; then
    args=(--ledger-json "$json"); channel="快照"
  elif [ -n "$host" ]; then
    args=(--ssh-host "$host"); channel="ssh:${host}"
  elif [ "${TOPEMS_PROD_LOCAL:-0}" = "1" ] || local_ledger_ready; then
    args=(); channel="本机只读 psql（-h /tmp -U xingzhai）"
    echo "ℹ️  账本通道：${channel}"
  else
    if [ "$mode" = "strict" ]; then
      die "严格模式（RELEASE_LEDGER_MODE=strict，默认）：打 tag 必须先核对生产账本，但三条通道都没有——TOPEMS_PROD_SSH_HOST / TOPEMS_PROD_LEDGER_JSON 未配，本机也没有可用的只读 psql（pg_isready -h /tmp -U xingzhai 失败）。请在能读生产账本的机器上打 tag，或导出快照；确需跳过请显式 RELEASE_LEDGER_MODE=off"
    fi
    echo "⚠️  三条账本通道都不可用，跳过生产账本漂移前置（soft 模式）"
    return 0
  fi

  local rc=0
  mkdir -p "$(dirname "$LEDGER_SNAPSHOT")"
  # --emit-ledger 在比对之后才落盘：只有核对通过（rc=0）的快照才有意义，供 tag annotation 使用。
  python3 "$ROOT/scripts/ci/check-prod-ledger-drift.py" ${args[@]+"${args[@]}"} --emit-ledger "$LEDGER_SNAPSHOT" || rc=$?
  case "$rc" in
    0) echo "✅ 生产账本 checksum 与仓库字节一致"
       LEDGER_ATTEST_READY=1 ;;
    1) die "生产账本 checksum 漂移：先按 I3 登记（scripts/ci/migration-checksum-drift-allow.json）或回退字节，再打 tag" ;;
    3) if [ "$mode" = "strict" ]; then
         die "严格模式（RELEASE_LEDGER_MODE=strict，默认）：生产账本读不到（DB-UNREACHABLE），拒绝打 tag"
       fi
       echo "⚠️  生产账本读不到（DB-UNREACHABLE）——不作为漂移处理（soft 模式放行）" ;;
    *) die "账本核对本身失败（退出码 ${rc}），拒绝放行" ;;
  esac
}

do_draft() {
  check_changelog_present
  local tag
  tag="$(last_tag || true)"
  echo "→ 基于最近 tag: ${tag:-无} 生成草案…"
  python3 "$GEN" --write
  echo "✅ 草案已写入 ${DRAFT}（人工复核后合并到 CHANGELOG.md）"
}

do_tag() {
  local version="${1:-}"
  [ -n "$version" ] || die "缺少版本号，用法: ./scripts/release.sh tag <VERSION>"
  check_changelog_present
  # 校验 CHANGELOG 已含对应版本章节（支持 1.2.3 / v1.2.3 / V473）
  local norm="${version#v}"
  if ! grep -qE "^## \[[Vv]?${norm#V}\]" "$CHANGELOG"; then
    echo "⚠️  CHANGELOG.md 未发现版本章节 [${version}]"
    echo "   → 请先: python3 $GEN --write，核对后将 [未发布] 转为版本章节并提交"
    die "CHANGELOG 未包含版本 ${version}，拒绝打 tag"
  fi
  LEDGER_ATTEST_READY=0
  prod_ledger_preflight
  if [ "${LEDGER_ATTEST_READY:-0}" = "1" ] && [ -s "$LEDGER_SNAPSHOT" ]; then
    local msgfile
    msgfile="$(mktemp)"
    {
      echo "Release $version"
      echo
      echo "---ledger-snapshot-begin---"
      cat "$LEDGER_SNAPSHOT"
      echo
      echo "---ledger-snapshot-end---"
    } > "$msgfile"
    git -C "$ROOT" tag -a "$version" -F "$msgfile"
    rm -f "$msgfile"
    echo "✅ 已打 tag: ${version}（CHANGELOG 已含对应章节，账本快照已附进 tag annotation）"
  else
    git -C "$ROOT" tag -a "$version" -m "Release $version"
    echo "⚠️  已打 tag: ${version}，但未附账本快照：CI 的 prod-ledger-gate 会拒绝该 tag（只在 RELEASE_LEDGER_MODE=soft/off 时出现）" >&2
  fi
  echo "→ 推送: git push origin $version 触发发布 CI"
}

do_check() {
  check_changelog_present
  local tag
  tag="$(last_tag)"
  echo "→ 最近 tag: ${tag:-（无）}"
  python3 "$GEN" > /dev/null || die "草案生成失败"
  echo "✅ 校验通过：CHANGELOG 结构完整，草案可生成"
}

case "${1:-}" in
  draft)  do_draft ;;
  tag)    do_tag "${2:-}" ;;
  check)  do_check ;;
  ledger) prod_ledger_preflight ;;
  *) echo "用法: $0 {draft|tag <VERSION>|check|ledger}"; exit 1 ;;
esac
