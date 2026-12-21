#!/usr/bin/env bash
# =============================================================================
# 迁移清单（manifest）生成器
#
# 扫描 database/migrations/*.sql（14 位版本号），生成与
# database/migration_manifest.yaml 同构的机械字段投影：
#   version / file / checksum（SHA-256，口径与 database/checksums.txt 一致）
#   + 既有段落的既有状态键：entries.disposition / pending_forward_patches.status
#
# 状态来源（不臆造业务语义）：
#   1) 已在现有 manifest 中登记 → 原样沿用其 disposition / status；
#   2) 未登记且 version <= 现有 manifest 声明的账本锚点
#      （ledger_evidence.current_prod.anchor）→ disposition: applied；
#   3) 未登记且 version > 锚点 → pending_forward_patches.status: to_apply。
#   规则 2/3 只是「相对锚点」的机械推断，不查询数据库；锚点刷新需另行改 manifest。
#
# 确定性：不写时间戳；按版本号数值升序、同版本按文件名排序；
# checksum 取文件字节 SHA-256，与 scripts/migration/validate.sh 的 sha256_file 同口径。
#
# 投影只含机械字段（version/file/checksum + disposition|status），不含
# ledger_evidence / notes / 逐条处置说明等人工内容；因此对现有 manifest 直接
# --write 会拒绝（见下），需人工裁决后再 --force。
#
# 模式：
#   默认        打印「生成投影 vs 现有 manifest」的差异报告（不落盘，退出码 0）
#   --check     CI 用：同上，但有漂移时退出码 1
#   --stdout    打印生成的清单全文
#   --write     落盘到 manifest 路径
#               目标已存在且含人工维护字段（why_deferred / evidence / effect 等）时
#               拒绝覆盖，需显式 --force，避免把逐条处置说明洗成机械清单
#
# 漂移判据（--check）：
#   missing_on_disk       manifest 登记的版本在磁盘上找不到文件
#   file_mismatch         同一版本在 manifest 与磁盘上的文件名不一致
#   checksum_mismatch     已登记文件的 SHA-256 与 database/checksums.txt 不一致
#   checksum_drift_registered  同上，但该版本已登记在
#                         scripts/ci/migration-checksum-drift-allow.json 且未过期
#                         （与 check-migration-immutability.py 的 I3 同口径）→ 只 WARN 不判失败
#   checksum_missing      已登记文件在 database/checksums.txt 中无记录
#   duplicate             同一版本在 manifest 中被登记多次
#   unregistered_pending  磁盘上 version > 锚点、但未在 manifest 任何段落登记
#   （version <= 锚点且未登记视为「隐式已应用」，只计数不判失败——manifest 是
#     异常登记台账，不是全量清单）
#
# 退出码：0 无漂移 / 1 有漂移或拒绝覆盖 / 2 参数错误
# =============================================================================
# shellcheck disable=SC2034
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MIG_DIR="$ROOT/database/migrations"
MANIFEST="$ROOT/database/migration_manifest.yaml"
CHECKSUMS="$ROOT/database/checksums.txt"
# I3 漂移登记表（与 check-migration-immutability.py 共用同一份）
DRIFT_ALLOW="$ROOT/scripts/ci/migration-checksum-drift-allow.json"

MODE="diff"
FORCE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check) MODE="check"; shift ;;
    --write) MODE="write"; shift ;;
    --stdout) MODE="stdout"; shift ;;
    --force) FORCE=1; shift ;;
    --manifest) MANIFEST="$2"; shift 2 ;;
    --migrations-dir) MIG_DIR="$2"; shift 2 ;;
    --checksums) CHECKSUMS="$2"; shift 2 ;;
    --allow-json) DRIFT_ALLOW="$2"; shift 2 ;;
    --selftest) MODE="selftest"; shift ;;
    -h|--help) sed -n '2,44p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

[[ -d "$MIG_DIR" ]] || { echo "迁移目录不存在: $MIG_DIR" >&2; exit 2; }

if [[ -t 1 ]]; then
  RED='\033[0;31m'; YELLOW='\033[1;33m'; GREEN='\033[0;32m'; BLUE='\033[0;34m'; NC='\033[0m'
else
  RED=''; YELLOW=''; GREEN=''; BLUE=''; NC=''
fi
log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_ok()   { echo -e "${GREEN}[OK]${NC}   $*"; }
log_drift(){ echo -e "${RED}[DRIFT]${NC} $*"; }

# 与 validate.sh 的 sha256_file 完全一致：sha256sum 优先，回退 shasum -a 256
sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/topems_manifest.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT
DISK_TSV="$TMP_DIR/disk.tsv"
REG_TSV="$TMP_DIR/reg.tsv"
SUM_TSV="$TMP_DIR/sums.tsv"
ALLOW_TSV="$TMP_DIR/driftallow.tsv"

# --selftest：用临时 fixture 反证漂移判据。这条门禁只读文本、不连库，所以能造小世界；
# 但它的判定对象是「已登记 vs 磁盘 vs checksums 三方」的交集，任何一角写错都会静默通过。
if [[ "$MODE" == "selftest" ]]; then
  st_fail=0
  st_root="$(mktemp -d "${TMPDIR:-/tmp}/topems_manifest_st.XXXXXX")"
  trap 'rm -rf "$TMP_DIR" "$st_root"' EXIT

  st_setup() { # $1=目录 $2=锚点
    local d="$1"
    mkdir -p "$d/mig"
    printf -- '-- a\n' > "$d/mig/20260101000001_a.sql"
    printf -- '-- c\n' > "$d/mig/20260101000003_c.sql"
    cat > "$d/manifest.yaml" <<EOF
schema_version: 1
entries:
  - version: 20260101000001
    file: database/migrations/20260101000001_a.sql
    disposition: applied
ledger_evidence:
  current_prod:
    anchor: "$2"
EOF
    printf '%s  database/migrations/20260101000001_a.sql\n' \
      "$(sha256_file "$d/mig/20260101000001_a.sql")" > "$d/checksums.txt"
    printf '{"entries":{}}\n' > "$d/allow.json"
  }

  st_case() { # $1=名 $2=目录 $3=期望rc $4=期望输出片段
    local rc=0
    bash "$0" --check --manifest "$2/manifest.yaml" --migrations-dir "$2/mig" \
      --checksums "$2/checksums.txt" --allow-json "$2/allow.json" > "$2/out.txt" 2>&1 || rc=$?
    if [[ "$rc" != "$3" ]]; then
      echo "[Gate MANIFEST] SELFTEST FAIL：$1 rc=$rc 期望 $3" >&2
      st_fail=1
    fi
    if ! grep -q -- "$4" "$2/out.txt"; then
      echo "[Gate MANIFEST] SELFTEST FAIL：$1 输出缺少「$4」" >&2
      st_fail=1
    fi
  }

  # 1) 干净：磁盘多出的 000003 <= 锚点 000009，属隐式已应用，只计数不判失败
  st_setup "$st_root/ok" "20260101000009"
  st_case "干净放行" "$st_root/ok" 0 "implicit_applied=1"

  # 2) 登记了但磁盘没有文件
  st_setup "$st_root/miss" "20260101000009"
  rm -f "$st_root/miss/mig/20260101000001_a.sql"
  st_case "磁盘缺文件" "$st_root/miss" 1 "missing_on_disk=1"

  # 3) checksum 值不符（文件被改过）
  st_setup "$st_root/sum" "20260101000009"
  printf '%s  database/migrations/20260101000001_a.sql\n' \
    "0000000000000000000000000000000000000000000000000000000000000000" > "$st_root/sum/checksums.txt"
  st_case "checksum 不符" "$st_root/sum" 1 "checksum_mismatch=1"

  # 3b) checksum 不符但已在 I3 漂移登记表登记且未过期 → 只 WARN，不判红
  st_setup "$st_root/sumallow" "20260101000009"
  printf '%s  database/migrations/20260101000001_a.sql\n' \
    "0000000000000000000000000000000000000000000000000000000000000000" > "$st_root/sumallow/checksums.txt"
  printf '{"entries":{"20260101000001":{"ticket":"#1","reason":"fixture","expires":"2999-12-31"}}}\n' \
    > "$st_root/sumallow/allow.json"
  st_case "checksum 漂移已登记放行" "$st_root/sumallow" 0 "checksum_drift_registered=1"

  # 3c) 反证：登记已过期 → 重新判红（不给永久免死金牌）
  st_setup "$st_root/sumexpire" "20260101000009"
  printf '%s  database/migrations/20260101000001_a.sql\n' \
    "0000000000000000000000000000000000000000000000000000000000000000" > "$st_root/sumexpire/checksums.txt"
  printf '{"entries":{"20260101000001":{"ticket":"#1","reason":"fixture","expires":"2000-01-01"}}}\n' \
    > "$st_root/sumexpire/allow.json"
  st_case "登记过期仍判红" "$st_root/sumexpire" 1 "checksum_mismatch=1"

  # 4) checksums.txt 里没有这条记录
  : > "$st_root/sum/miss_checksums.txt" 2>/dev/null || true
  st_setup "$st_root/summiss" "20260101000009"
  : > "$st_root/summiss/checksums.txt"
  st_case "checksum 缺记录" "$st_root/summiss" 1 "checksum_missing=1"

  # 5) 磁盘上有超过锚点且未登记的版本 —— 必须红，否则新迁移可以悄悄上线
  st_setup "$st_root/pending" "20260101000002"
  st_case "未登记待应用" "$st_root/pending" 1 "unregistered_pending=1"

  # 6) 同一版本登记两次
  st_setup "$st_root/dup" "20260101000009"
  python3 - "$st_root/dup/manifest.yaml" <<'PYEOF'
import sys
p = sys.argv[1]
s = open(p, encoding='utf-8').read()
entry = ("  - version: 20260101000001\n"
         "    file: database/migrations/20260101000001_a.sql\n"
         "    disposition: applied\n")
s = s.replace("ledger_evidence:", entry + "ledger_evidence:")
open(p, 'w', encoding='utf-8').write(s)
PYEOF
  st_case "重复登记" "$st_root/dup" 1 "duplicate="

  # 7) 已退役：登记文件被移入 retired/（有意归档，仍可审计），不计缺失
  st_setup "$st_root/retired" "20260101000009"
  mkdir -p "$st_root/retired/mig/retired"
  mv "$st_root/retired/mig/20260101000001_a.sql" "$st_root/retired/mig/retired/"
  st_case "退役归档放行" "$st_root/retired" 0 "retired_archived=1"

  # 8) disposition: excluded（定向迁移，从不进 prod）且磁盘无文件，不计缺失
  st_setup "$st_root/excluded" "20260101000009"
  rm -f "$st_root/excluded/mig/20260101000001_a.sql"
  python3 - "$st_root/excluded/manifest.yaml" <<'PYEOF'
import sys
p = sys.argv[1]
s = open(p, encoding='utf-8').read().replace("disposition: applied", "disposition: excluded")
open(p, 'w', encoding='utf-8').write(s)
PYEOF
  st_case "定向排除放行" "$st_root/excluded" 0 "excluded_absent=1"

  # 9) 反证：retired/ 里存在文件但版本对不上 —— 豁免只能按版本命中，不得按目录整体放行
  st_setup "$st_root/retired_mis" "20260101000009"
  mkdir -p "$st_root/retired_mis/mig/retired"
  rm -f "$st_root/retired_mis/mig/20260101000001_a.sql"
  printf -- '-- z\n' > "$st_root/retired_mis/mig/retired/20260101000099_z.sql"
  st_case "退役目录不误放行" "$st_root/retired_mis" 1 "missing_on_disk=1"

  # 10) backfilled_legacy_versions 段登记的版本：文件/checksum 在位即应放行，不得误红
  st_setup "$st_root/backfilled" "20260101000009"
  python3 - "$st_root/backfilled/manifest.yaml" <<'PYEOF'
import sys
p = sys.argv[1]
s = open(p, encoding='utf-8').read()
s = s.replace("entries:", "backfilled_legacy_versions:")
s = s.replace("disposition: applied", "status: applied")
open(p, 'w', encoding='utf-8').write(s)
PYEOF
  st_case "补投遗留段放行" "$st_root/backfilled" 0 "file_mismatch=0"
  if ! grep -q "checksum_missing=0" "$st_root/backfilled/out.txt"; then
    echo "[Gate MANIFEST] SELFTEST FAIL：补投遗留段输出缺少「checksum_missing=0」" >&2
    st_fail=1
  fi

  if [[ "$st_fail" -ne 0 ]]; then exit 1; fi
  echo "[Gate MANIFEST] SELFTEST PASS：干净放行 / 缺文件 / checksum 不符或缺记录 / 已登记漂移放行 / 登记过期仍红 / 未登记待应用 / 重复登记 / 退役归档 / 定向排除 / 退役不误放行 / 补投遗留段放行 十二态"
  exit 0
fi


# --- 1) 磁盘扫描：14 位版本号 + .sql（排除备份 / down 文件） -------------------
while IFS= read -r -d '' f; do
  b="$(basename "$f")"
  [[ "$b" =~ ^([0-9]{14})_ ]] || continue
  printf '%s\t%s\t%s\n' "${BASH_REMATCH[1]}" "$b" "$(sha256_file "$f")"
done < <(find "$MIG_DIR" -maxdepth 1 -type f -name '*.sql' \
           ! -name '*.backup' ! -name '*.sql.backup' ! -name '*.down.sql' -print0 \
         | LC_ALL=C sort -z) \
  | LC_ALL=C sort -t$'\t' -k1,1n -k2,2 > "$DISK_TSV"

# --- 1b) retired/ 归档集合（有意移出主目录的历史迁移：文件仍可审计，但不参与部署） --
ARCH_TSV="$TMP_DIR/archived.tsv"
if [[ -d "$MIG_DIR/retired" ]]; then
  find "$MIG_DIR/retired" -maxdepth 1 -type f -name '*.sql' -print0 \
    | LC_ALL=C sort -z \
    | while IFS= read -r -d '' f; do
        b="$(basename "$f" .sql)"
        printf '%s\tretired/%s\n' "${b%%_*}" "$b"
      done > "$ARCH_TSV"
else
  : > "$ARCH_TSV"
fi

# --- 2) 现有 manifest 登记事实（只读解析，不做 YAML 语义推断） ----------------
if [[ -f "$MANIFEST" ]]; then
  awk '
    function flush() { if (v != "") print v "\t" f "\t" sect "\t" st; v = ""; f = ""; st = "" }
    /^entries:[[:space:]]*$/            { flush(); sect = "entries"; next }
    /^pending_forward_patches:[[:space:]]*$/ { flush(); sect = "pending"; next }
    # 历史窗口遗留、经 --apply-deferred 补投进账本的版本：与 entries 同为已应用语义，
    # 段内 file/status 必须被解析，否则会被顶层键规则清空 sect 而误报 file_mismatch/checksum_missing。
    /^backfilled_legacy_versions:[[:space:]]*$/ { flush(); sect = "entries"; next }
    /^[A-Za-z_]/                        { flush(); sect = ""; next }
    /^  - version: /                    { flush(); s = $0; sub(/^  - version: "?/, "", s); sub(/".*$/, "", s); v = s; next }
    /^    file: /                       { if (sect != "") { s = $0; sub(/^    file: "?/, "", s); sub(/".*$/, "", s); f = s } next }
    /^    disposition: /                { if (sect != "") { s = $0; sub(/^    disposition: /, "", s); sub(/[[:space:]]+$/, "", s); st = s } next }
    /^    status: /                     { if (sect != "") { s = $0; sub(/^    status: /, "", s); sub(/[[:space:]]+$/, "", s); st = s } next }
    END { flush() }
  ' "$MANIFEST" | LC_ALL=C sort -t$'\t' -k1,1n -k2,2 > "$REG_TSV"
else
  : > "$REG_TSV"
fi

# 锚点：ledger_evidence.current_prod.anchor
ANCHOR="$(awk '
  /^ledger_evidence:[[:space:]]*$/ { in_ledger = 1; next }
  in_ledger && /^[A-Za-z_]/ { in_ledger = 0 }
  in_ledger && /anchor:[[:space:]]*"[0-9]{14}"/ {
    s = $0; sub(/.*anchor:[[:space:]]*"/, "", s); sub(/".*/, "", s); print s; exit
  }
' "$MANIFEST" 2>/dev/null || true)"
ANCHOR="${ANCHOR:-0}"

# --- 3) checksums.txt（<sha256>  <repo 相对路径>） -----------------------------
: > "$SUM_TSV"
if [[ -f "$CHECKSUMS" ]]; then
  while read -r hash rel; do
    [[ -z "${hash:-}" || "$hash" =~ ^# || -z "${rel:-}" ]] && continue
    printf '%s\t%s\n' "$rel" "$hash" >> "$SUM_TSV"
  done < "$CHECKSUMS"
fi

# --- 3b) I3 漂移登记表：只取未过期条目（与 check-migration-immutability.py 同口径） --
: > "$ALLOW_TSV"
if [[ -f "$DRIFT_ALLOW" ]]; then
  python3 - "$DRIFT_ALLOW" "$(date +%F)" > "$ALLOW_TSV" <<'PYEOF' || true
import json, sys
path, today = sys.argv[1], sys.argv[2]
try:
    d = json.load(open(path, encoding='utf-8'))
except Exception:
    sys.exit(0)
for ver, meta in (d.get('entries') or {}).items():
    exp = (meta or {}).get('expires') or ''
    # expires 缺失或已过期都不算有效登记：缺失等于没有期限承诺，按未登记处理
    if exp and exp >= today:
        print(ver)
PYEOF
fi

# --- 4) 生成投影（确定性：无时间戳，按版本号排序） ----------------------------
emit_manifest() {
  local v f h st
  echo "# 由 scripts/migration/gen-manifest.sh 生成（机械投影）；人工处置说明请写在原 manifest，勿手工编辑本段"
  echo "schema_version: 1"
  echo "entries:"
  # entries 段：只收 version <= 锚点的登记（沿用已登记 disposition，未登记视为 applied）
  while IFS=$'\t' read -r v f h; do
    (( 10#$v > 10#${ANCHOR:-0} )) && continue
    st=""
    if [[ -s "$REG_TSV" ]]; then
      st="$(awk -F'\t' -v ver="$v" '$1 == ver && $3 == "entries" { print $4; exit }' "$REG_TSV")"
    fi
    [[ -z "$st" ]] && st="applied"
    printf '  - version: "%s"\n    file: "%s"\n    checksum: "%s"\n    disposition: %s\n' \
      "$v" "database/migrations/$f" "$h" "$st"
  done < "$DISK_TSV"

  echo ""
  echo "# ===== version > 账本锚点 ${ANCHOR} 的待应用/已应用前向补丁 ====="
  echo "pending_forward_patches:"
  while IFS=$'\t' read -r v f h; do
    (( 10#$v > 10#${ANCHOR:-0} )) || continue
    st=""
    if [[ -s "$REG_TSV" ]]; then
      st="$(awk -F'\t' -v ver="$v" '$1 == ver && $3 == "pending" { print $4; exit }' "$REG_TSV")"
    fi
    [[ -z "$st" ]] && st="to_apply"
    printf '  - version: "%s"\n    file: "%s"\n    checksum: "%s"\n    status: %s\n' \
      "$v" "database/migrations/$f" "$h" "$st"
  done < "$DISK_TSV"
}

if [[ "$MODE" == "stdout" ]]; then
  emit_manifest
  exit 0
fi

if [[ "$MODE" == "write" ]]; then
  if [[ -f "$MANIFEST" ]] && (( FORCE == 0 )); then
    if grep -qE '^    (class|why_deferred|declared_objects|prod_presence|basis|evidence|precondition|effect|destructive_scan|replaces|supersedes|excludes|note):' "$MANIFEST"; then
      echo "拒绝覆盖：$MANIFEST 含人工维护字段（逐条处置说明），机械生成会丢失这些内容。" >&2
      echo "  确需覆盖请显式加 --force；否则用 --check 只做漂移检测。" >&2
      exit 1
    fi
  fi
  emit_manifest > "$MANIFEST"
  log_ok "已写入 $MANIFEST"
  exit 0
fi

# --- 5) 漂移检测（默认 / --check） --------------------------------------------
# 输入顺序固定：reg.tsv, sums.tsv, disk.tsv
awk -F'\t' -v anchor="$ANCHOR" '
  FILENAME == ARGV[1] {
    v = $1
    if (!(v in rfile)) { rorder[++rn] = v }
    rfile[v] = $2; rsec[v] = $3; rst[v] = $4; rcount[v]++
    next
  }
  FILENAME == ARGV[2] {
    if (!($1 in chk)) sorder[++sn] = $1
    chk[$1] = $2; chkcount[$1]++
    next
  }
  FILENAME == ARGV[4] {
    # retired/ 归档集合：version -> retired 相对文件名
    av[$1] = $2
    next
  }
  FILENAME == ARGV[5] {
    # I3 漂移登记表里未过期的版本
    allowv[$1] = 1
    next
  }
  {
    dv[++dn] = $1; dfile[$1] = $2; dhash[$1] = $3
  }
  END {
    missing = 0; mism = 0; sumbad = 0; summiss = 0; dups = 0; sumdup = 0
    archived = 0; excluded = 0
    unp = 0; unapplied = 0; driftreg = 0
    # checksums.txt 同一路径出现多行 = 被外部重复追加；生成器本身为截断重写，不会产生
    for (i = 1; i <= sn; i++) {
      r = sorder[i]
      if (chkcount[r] > 1) { printf "checksum_duplicate\t%s\t%d 行\n", r, chkcount[r]; sumdup++ }
    }
    for (i = 1; i <= rn; i++) {
      v = rorder[i]
      if (rcount[v] > 1) { printf "duplicate\t%s\t%s\n", v, rfile[v]; dups++ }
      # status=superseded：文件应用后撤回、由后续版本承接的溯源登记，本就无磁盘文件，
      # 豁免磁盘文件 / checksum 比对（仍参与 duplicate 防重登记）。
      if (rst[v] == "superseded") continue
      if (!(v in dfile)) {
        # 退役豁免：文件在 retired/ 归档（有意移出，仍可审计）；或 disposition=excluded（定向迁移，从不进 prod）
        if (v in av) { archived++; continue }
        if (rst[v] == "excluded") { excluded++; continue }
        printf "missing_on_disk\t%s\t%s\n", v, rfile[v]; missing++
        continue
      }
      if (rfile[v] != "database/migrations/" dfile[v]) {
        printf "file_mismatch\t%s\tmanifest=%s disk=%s\n", v, rfile[v], dfile[v]; mism++
      }
      if (!(rfile[v] in chk)) { printf "checksum_missing\t%s\t%s\n", v, rfile[v]; summiss++ }
      else if (chk[rfile[v]] != dhash[v]) {
        # 已在 I3 漂移登记表登记且未过期 → 只 WARN；否则阻断
        if (v in allowv) { printf "checksum_drift_registered\t%s\t%s\n", v, rfile[v]; driftreg++ }
        else { printf "checksum_mismatch\t%s\t%s\n", v, rfile[v]; sumbad++ }
      }
    }
    for (i = 1; i <= dn; i++) {
      v = dv[i]
      if (v in rfile) continue
      if ((v + 0) > (anchor + 0)) { printf "unregistered_pending\t%s\tdatabase/migrations/%s\n", v, dfile[v]; unp++ }
      else { unapplied++ }
    }
    printf "#SUMMARY\tregistered=%d\tdisk=%d\tanchor=%s\tmissing_on_disk=%d\tretired_archived=%d\texcluded_absent=%d\tfile_mismatch=%d\tchecksum_mismatch=%d\tchecksum_drift_registered=%d\tchecksum_missing=%d\tchecksum_duplicate=%d\tduplicate=%d\tunregistered_pending=%d\timplicit_applied=%d\n", \
      rn, dn, anchor, missing, archived, excluded, mism, sumbad, driftreg, summiss, sumdup, dups, unp, unapplied
  }
' "$REG_TSV" "$SUM_TSV" "$DISK_TSV" "$ARCH_TSV" "$ALLOW_TSV" > "$TMP_DIR/drift.tsv"

# 阻断项不计「已登记漂移」（后者只 WARN）
DRIFT_ITEMS="$(grep -v '^#SUMMARY' "$TMP_DIR/drift.tsv" | grep -v '^checksum_drift_registered' | grep -c . || true)"
DRIFT_WARN="$(grep '^checksum_drift_registered' "$TMP_DIR/drift.tsv" | grep -c . || true)"
SUMMARY="$(grep '^#SUMMARY' "$TMP_DIR/drift.tsv" | sed 's/^#SUMMARY\t//')"

log_info "manifest: $MANIFEST"
log_info "迁移目录: ${MIG_DIR}（14 位版本号 .sql）"
echo "统计: $SUMMARY"
echo ""

if (( ${DRIFT_WARN:-0} > 0 )); then
  echo ""
  echo "[WARN] checksum_drift_registered：${DRIFT_WARN} 条（在 I3 漂移登记表内且未过期，不阻断）"
  awk -F'\t' '$1 == "checksum_drift_registered" { printf "  %s  %s\n", $2, $3 }' "$TMP_DIR/drift.tsv"
fi

if (( DRIFT_ITEMS == 0 )); then
  log_ok "无漂移：manifest 登记、磁盘文件、checksums.txt 三者一致"
  exit 0
fi

log_drift "发现 $DRIFT_ITEMS 条漂移："
for kind in missing_on_disk file_mismatch checksum_mismatch checksum_missing checksum_duplicate duplicate unregistered_pending; do
  rows="$(awk -F'\t' -v k="$kind" '$1 == k { printf "  %s  %s\n", $2, $3 }' "$TMP_DIR/drift.tsv")"
  [[ -z "$rows" ]] && continue
  echo ""
  echo "[$kind] $(printf '%s\n' "$rows" | grep -c .) 条"
  printf '%s\n' "$rows"
done

if [[ "$MODE" == "check" ]]; then
  exit 1
fi
exit 0
