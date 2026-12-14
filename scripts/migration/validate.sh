#!/usr/bin/env bash
# shellcheck disable=SC2034
# Migration validation script for TOPEMS
# Checks filename format, version ordering, idempotency, down migrations,
# checksums, and optional schema drift via DATABASE_URL.
#
# 用法：
#   bash scripts/migration/validate.sh            # 校验 + 重写 database/checksums.txt
#   bash scripts/migration/validate.sh --check    # 只读校验：不写文件；未登记的新迁移也算错误
#   bash scripts/migration/validate.sh --check --audit-all   # 恢复历史全量风格口径（仅供审计）
#
# 说明：默认模式会把「当前磁盘内容」写成新 checksums.txt，等于给已改动/新加的文件做
#       背书。只想判断「有没有漂移」时用 --check（pre-commit / 巡检 / 复核他人分支）。
#
# 口径：风格类检查（版本顺序 / 幂等 / down 文件 / 单一职责）只对版本号 > 账本 anchor 的
#       待应用迁移生效；<= anchor 的迁移已进生产账本、内容被 checksums.txt 锁定不得再改，
#       对它们只校验文件名与 checksum。历史既成事实不再计入告警数（--audit-all 可看全貌）。
#
# Designed to be portable across bash 3.2+ (macOS) and bash 4+ (Linux).

set -euo pipefail

# --check：只读校验，不改写 checksums.txt；未在 checksums.txt 登记的文件视为错误。
CHECK_ONLY=0
# --audit-all：对历史已应用迁移也跑风格类检查（审计用；门禁不要带）。
AUDIT_ALL=0
for _arg in "$@"; do
  case "$_arg" in
    --check) CHECK_ONLY=1 ;;
    --audit-all) AUDIT_ALL=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *)
      echo "未知参数: ${_arg}（仅支持 --check / --audit-all）" >&2
      exit 2
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MIGRATION_DIRS=(
  "database/migrations"
  "migrations"
)
# Service-level migrations
while IFS= read -r -d '' svc_dir; do
  MIGRATION_DIRS+=("${svc_dir#"$REPO_ROOT"/}")
done < <(find "$REPO_ROOT/svc" -mindepth 2 -maxdepth 2 -type d -name migrations -print0 2>/dev/null | sort -z)

CHECKSUM_FILE="database/checksums.txt"
CHECKSUM_PATH="$REPO_ROOT/$CHECKSUM_FILE"

# 基线锚点 = 生产账本已应用 max（database/migration_manifest.yaml 的
# ledger_evidence.current_prod.anchor）。<= anchor 的迁移内容被 checksums.txt 锁死、
# 不得再改，风格类检查对它们无执行意义；只对 > anchor 的待应用迁移生效。
ANCHOR=""
MANIFEST_FILE="$REPO_ROOT/database/migration_manifest.yaml"
if [[ -f "$MANIFEST_FILE" ]]; then
  ANCHOR="$(awk '
    /^ledger_evidence:/ { inblock = 1; next }
    inblock && /^  current_prod:/ { incp = 1; next }
    incp && /anchor:[[:space:]]*"/ {
      s = $0; sub(/.*anchor:[[:space:]]*"/, "", s); sub(/".*/, "", s); print s; exit
    }
    incp && /^  [a-z_]+:/ && !/^  current_prod:/ { incp = 0 }
  ' "$MANIFEST_FILE")"
fi

# 返回 0 表示该版本属「已应用历史」，跳过风格检查。
in_baseline() {
  local v="$1"
  (( AUDIT_ALL == 0 )) || return 1
  [[ -n "$ANCHOR" && -n "$v" ]] || return 1
  (( 10#$v <= 10#$ANCHOR ))
}

# manifest 里登记为「已补投进生产账本」的版本（pending_forward_patches 与
# backfilled_legacy_versions 两段中 status: applied 的条目）。
#
# 为什么版本序检查要认这份清单：序列检查按 git「文件首次加入的提交顺序」比较版本号，
# 只能识别「后加的迁移版本号更小」。但按窗口票据补投的迁移天生满足这个形态——它在
# 更新的版本之后才落进账本（例：20261211224628 于 2026-12-12 才应用，而仓库里
# 20261212051240 更早入库），账本事实正确，判据却会把它当成误插队。
# 这里以 manifest 的 status/ledger_evidence 为权威，而不是放宽阈值或改基线。
MANIFEST_APPLIED_VERSIONS=""
if [[ -f "$MANIFEST_FILE" ]]; then
  MANIFEST_APPLIED_VERSIONS="$(awk '
    /^[A-Za-z_]+:/ { sec = $0; sub(/:.*/, "", sec); next }
    sec != "pending_forward_patches" && sec != "backfilled_legacy_versions" { next }
    /^  - version:/ {
      if (ver != "" && st == "applied") print ver
      ver = $0; sub(/^[^"]*"/, "", ver); sub(/".*/, "", ver); st = ""; next
    }
    /^    status:/ { st = $0; sub(/^[^:]*:[[:space:]]*/, "", st); sub(/[[:space:]]+$/, "", st) }
    END { if (ver != "" && st == "applied") print ver }
  ' "$MANIFEST_FILE")"
fi

# 返回 0 表示该版本已在 manifest 登记为「补投已应用」。
in_manifest_applied() {
  local v="$1"
  [[ -n "$v" && -n "$MANIFEST_APPLIED_VERSIONS" ]] || return 1
  grep -qx -- "$v" <<<"$MANIFEST_APPLIED_VERSIONS"
}

# Counters and collectors
ERRORS=0
WARNINGS=0
INVALID_FILES=()
ORDER_ISSUES=()
IDEMPOTENCY_WARNINGS=()
DOWN_MIGRATION_WARNINGS=()
CHECKSUM_ERRORS=()
DUP_VERSIONS=0
SCHEMA_DRIFT=()
BASELINE_ORDER=0
BASELINE_IDEMPOTENCY=0
BASELINE_DOWN=0
BASELINE_SINGLE=0

# Terminal colors
if [[ -t 1 ]]; then
  RED='\033[0;31m'
  YELLOW='\033[1;33m'
  GREEN='\033[0;32m'
  BLUE='\033[0;34m'
  NC='\033[0m'
else
  RED=''
  YELLOW=''
  GREEN=''
  BLUE=''
  NC=''
fi

log_info() { echo -e "${BLUE}[INFO]${NC} $*"; }
log_ok()   { echo -e "${GREEN}[OK]${NC}   $*"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $*"; WARNINGS=$((WARNINGS + 1)); }
log_err()  { echo -e "${RED}[ERR]${NC}  $*"; ERRORS=$((ERRORS + 1)); }

# Normalize path to repo-relative
rel_path() {
  local path="$1"
  echo "${path#"$REPO_ROOT"/}"
}

# Extract version/timestamp from filename
extract_version() {
  local name="$1"
  # Timestamp: YYYYMMDDhhmmss
  if [[ "$name" =~ ^([0-9]{14})_.*\.sql$ ]]; then
    echo "${BASH_REMATCH[1]}"
    return
  fi
  # Legacy sequential: NNN-name.sql or NNN_name.sql
  if [[ "$name" =~ ^([0-9]{3})[-_].*\.sql$ ]]; then
    echo "${BASH_REMATCH[1]}"
    return
  fi
  # Special files like rls_remaining_tables.sql get no version
  echo ""
}

# Check if filename is a valid migration file
is_valid_migration_name() {
  local name="$1"
  [[ "$name" =~ ^[0-9]{14}_.*\.sql$ ]] || \
  [[ "$name" =~ ^[0-9]{3}[-_].*\.sql$ ]] || \
  [[ "$name" =~ ^rls_.*\.sql$ ]]
}

# Check idempotency keywords in file content
check_idempotency() {
  local file="$1"
  local lowered
  lowered="$(tr '[:upper:]' '[:lower:]' < "$file")"

  if [[ "$lowered" =~ if[[:space:]]+not[[:space:]]+exists ]] || \
     [[ "$lowered" =~ create[[:space:]]+or[[:space:]]+replace ]] || \
     [[ "$lowered" =~ drop[[:space:]]+table[[:space:]]+if[[:space:]]+exists ]] || \
     [[ "$lowered" =~ \$\$[[:space:]]*(declare|begin) ]]; then
    return 0
  fi
  return 1
}

# Check single-responsibility: a migration should not mix many DDL statements
# across multiple schemas. Flags over-broad "rehome" style migrations for audit.
check_single_responsibility() {
  local file="$1"
  local ddl_count schema_count line scopes raw
  ddl_count=$(grep -c -E '^[[:space:]]*(ALTER TABLE|CREATE TABLE|DROP TABLE|ALTER TABLE.*SET SCHEMA|COMMENT ON)' "$file" 2>/dev/null || true)
  # Distinct schemas touched by SET SCHEMA / schema-qualified table refs
  # （set -euo pipefail 下 grep 无匹配返回 1 会使整个命令替换失败 → 脚本崩溃；
  #   加 `|| true` 使无 DDL 引用的迁移文件正常返回空 scopes，B4 根因修复）
  scopes=$(grep -o -E 'SET SCHEMA [a-zA-Z_]+|(ALTER|CREATE|DROP) TABLE [a-zA-Z_]+\.' "$file" 2>/dev/null     | sed -E 's/SET SCHEMA //; s/(ALTER|CREATE|DROP) TABLE //; s/\.$//' | sort -u || true)
  schema_count=$(printf '%s\n' "$scopes" | grep -c -E '[a-zA-Z_]+' 2>/dev/null || true)
  if (( ddl_count > 40 )); then
    echo "HIGH"
  elif (( ddl_count > 15 )); then
    echo "MEDIUM"
  elif (( schema_count >= 3 )); then
    echo "MULTI-SCHEMA"
  else
    echo "OK"
  fi
}

# Compute sha256 of a file
sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# Look up a previous checksum by relative path
get_prev_checksum() {
  local rel="$1"
  if [[ -f "$CHECKSUM_PATH" ]]; then
    grep -F "  $rel" "$CHECKSUM_PATH" 2>/dev/null | awk '{print $1}' | tail -n 1 || true
  fi
}

# Main
log_info "TOPEMS Migration Validator"
log_info "Repository root: $REPO_ROOT"
log_info "Scanning migration directories..."

TOTAL_FILES=0
VALID_FILES=()

for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  log_info "Checking $dir"

  # Gather .sql files (exclude backups)
  files=()
  while IFS= read -r -d '' f; do
    files+=("$f")
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)

  for file in "${files[@]}"; do
    name="$(basename "$file")"
    rel="$(rel_path "$file")"
    TOTAL_FILES=$((TOTAL_FILES + 1))
    VALID_FILES+=("$rel")

    # Filename format check
    if ! is_valid_migration_name "$name"; then
      INVALID_FILES+=("$rel")
      log_err "Invalid filename: $rel"
      continue
    fi
  done

  # Version uniqueness: two files sharing one version collapse into a single sqlx
  # migration row, so the second is silently skipped and the ledger points at the
  # wrong file. Catch it here instead of at apply time.
  dup_versions="$(for f in "${files[@]}"; do basename "$f" | cut -c1-14; done | sort | uniq -d)"
  if [[ -n "$dup_versions" ]]; then
    while IFS= read -r dv; do
      [[ -z "$dv" ]] && continue
      DUP_VERSIONS=$((DUP_VERSIONS + 1))
      for f in "${files[@]}"; do
        [[ "$(basename "$f" | cut -c1-14)" == "$dv" ]] || continue
        log_err "Duplicate migration version $dv: $(rel_path "$f")"
      done
    done <<< "$dup_versions"
  fi
done

if [[ ${#INVALID_FILES[@]} -eq 0 ]]; then
  log_ok "All $TOTAL_FILES migration filenames are valid"
else
  log_err "${#INVALID_FILES[@]} invalid migration filename(s) found"
fi

# Version ordering check (within each directory)
log_info "Checking version ordering..."
ORDER_OK=true
for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue

  ordered_versions=()

  if git -C "$REPO_ROOT" rev-parse --git-dir >/dev/null 2>&1; then
    # Process commits in chronological order (oldest first).
    # Within each commit, sort added migration files by version so bulk additions
    # are checked in a deterministic order.
    while IFS= read -r commit; do
      [[ -z "$commit" ]] && continue
      commit_versions=()
      while IFS= read -r file; do
        [[ -z "$file" || ! -f "$REPO_ROOT/$file" ]] && continue
        version="$(extract_version "$(basename "$file")")"
        [[ -z "$version" ]] && continue
        commit_versions+=("$version")
      done < <(git -C "$REPO_ROOT" diff-tree --no-commit-id --name-only -r "$commit" -- "$dir/*.sql" 2>/dev/null)

      # Sort versions within the commit numerically
      if (( ${#commit_versions[@]} > 0 )); then
        while IFS= read -r v; do
          ordered_versions+=("$v")
        done < <(printf '%s\n' "${commit_versions[@]}" | sort -n)
      fi
    done < <(git -C "$REPO_ROOT" log --diff-filter=A --format='%H' --reverse -- "$dir/*.sql" 2>/dev/null)
  fi

  # Fallback to filesystem order if git is unavailable or no tracked files
  if (( ${#ordered_versions[@]} == 0 )); then
    while IFS= read -r -d '' file; do
      version="$(extract_version "$(basename "$file")")"
      [[ -z "$version" ]] && continue
      ordered_versions+=("$version")
    done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)
  fi

  prev_version=""
  if (( ${#ordered_versions[@]} > 0 )); then
    for version in "${ordered_versions[@]}"; do
      if [[ -n "$prev_version" ]] && (( 10#$version <= 10#$prev_version )); then
        if in_baseline "$version" || in_manifest_applied "$version"; then
          BASELINE_ORDER=$((BASELINE_ORDER + 1))
        else
          ORDER_ISSUES+=("$dir: $version <= previous ($prev_version)")
          ORDER_OK=false
        fi
      fi
      prev_version="$version"
    done
  fi
done

if $ORDER_OK; then
  log_ok "Migration versions are strictly increasing (待应用区间)"
else
  if [[ "${STRICT_MODE:-false}" == "true" ]]; then
    log_err "Migration version ordering issues found (STRICT_MODE enabled)"
  else
    log_warn "Migration version ordering issues found (treating as warning; set STRICT_MODE=true to fail)"
  fi
  for issue in "${ORDER_ISSUES[@]}"; do
    echo "  - $issue"
  done
fi

# Idempotency check
log_info "Checking idempotency..."
IDEMPOTENT_OK=true
for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  while IFS= read -r -d '' file; do
    if in_baseline "$(extract_version "$(basename "$file")")"; then
      BASELINE_IDEMPOTENCY=$((BASELINE_IDEMPOTENCY + 1))
      continue
    fi
    if ! check_idempotency "$file"; then
      rel="$(rel_path "$file")"
      IDEMPOTENCY_WARNINGS+=("$rel")
      IDEMPOTENT_OK=false
    fi
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)
done

if $IDEMPOTENT_OK; then
  log_ok "All migrations appear idempotent"
else
  log_warn "${#IDEMPOTENCY_WARNINGS[@]} migration(s) may not be idempotent"
  for f in "${IDEMPOTENCY_WARNINGS[@]}"; do
    echo "  - $f"
  done
fi

# Down migration presence check
log_info "Checking for down migrations..."
DOWN_OK=true
for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  while IFS= read -r -d '' file; do
    name="$(basename "$file")"
    [[ "$name" == *.down.sql ]] && continue
    if in_baseline "$(extract_version "$name")"; then
      BASELINE_DOWN=$((BASELINE_DOWN + 1))
      continue
    fi
    base="${name%.sql}"
    down_file="$full_dir/${base}.down.sql"
    # 仓库现行回滚约定是 database/rollback/<base>.rollback.sql（全仓 224 个，无 .down.sql）；
    # 两种都认，避免把「已有回滚脚本」误判成缺失。
    rollback_file="$REPO_ROOT/database/rollback/${base}.rollback.sql"
    if [[ ! -f "$down_file" && ! -f "$rollback_file" ]]; then
      rel="$(rel_path "$file")"
      DOWN_MIGRATION_WARNINGS+=("$rel")
      DOWN_OK=false
    fi
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' ! -name '*.down.sql' -print0 | sort -z)
done

if $DOWN_OK; then
  log_ok "All up migrations have corresponding down migrations"
else
  log_warn "${#DOWN_MIGRATION_WARNINGS[@]} up migration(s) missing down migrations"
  for f in "${DOWN_MIGRATION_WARNINGS[@]}"; do
    echo "  - $f"
  done
fi

# Single-responsibility check (audit over-broad migrations, non-blocking)
log_info "Checking migration single-responsibility..."
SINGLE_RESPONSIBILITY_WARNINGS=()
for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  while IFS= read -r -d '' file; do
    if in_baseline "$(extract_version "$(basename "$file")")"; then
      BASELINE_SINGLE=$((BASELINE_SINGLE + 1))
      continue
    fi
    res="$(check_single_responsibility "$file")"
    if [[ "$res" != "OK" ]]; then
      rel="$(rel_path "$file")"
      SINGLE_RESPONSIBILITY_WARNINGS+=("$rel ($res: $(grep -c -E '^[[:space:]]*(ALTER TABLE|CREATE TABLE|DROP TABLE)' "$file" 2>/dev/null || true) DDL)")
    fi
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)
done
if [[ ${#SINGLE_RESPONSIBILITY_WARNINGS[@]} -eq 0 ]]; then
  log_ok "All migrations are single-responsibility"
else
  log_warn "${#SINGLE_RESPONSIBILITY_WARNINGS[@]} migration(s) flagged as multi-responsibility (audit; not blocking)"
  for w in "${SINGLE_RESPONSIBILITY_WARNINGS[@]}"; do
    echo "  - $w"
  done
fi

# 事务控制语句检查：迁移文件不得自带 BEGIN/COMMIT/ROLLBACK。
# 文件内 COMMIT 会让外层 --single-transaction 提前结束，账本写入落到事务外，
# 一旦被守卫拒绝就留下「DDL 已提交、账本未写」的半应用态。
log_info "Checking explicit transaction control..."
TRANSACTION_ALLOWLIST_FILE="$REPO_ROOT/scripts/migration/legacy-transaction-block-allowlist.txt"
TRANSACTION_ALLOWLIST=()
if [[ -f "$TRANSACTION_ALLOWLIST_FILE" ]]; then
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%%#*}"
    line="$(printf '%s' "$line" | tr -d '[:space:]')"
    [[ -n "$line" ]] && TRANSACTION_ALLOWLIST+=("$line")
  done < "$TRANSACTION_ALLOWLIST_FILE"
fi

transaction_allowed() {
  local needle="$1" x
  for x in ${TRANSACTION_ALLOWLIST[@]+"${TRANSACTION_ALLOWLIST[@]}"}; do
    [[ "$x" == "$needle" ]] && return 0
  done
  return 1
}

TRANSACTION_VIOLATIONS=()
for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  while IFS= read -r -d '' file; do
    if grep -qE '^[[:space:]]*(BEGIN|COMMIT|ROLLBACK)[[:space:]]*;' "$file"; then
      version="$(extract_version "$(basename "$file")")"
      if [[ -z "$version" ]] || ! transaction_allowed "$version"; then
        TRANSACTION_VIOLATIONS+=("$(rel_path "$file")")
      fi
    fi
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' ! -name '*.down.sql' -print0 | sort -z)
done

if [[ ${#TRANSACTION_VIOLATIONS[@]} -eq 0 ]]; then
  log_ok "No migration manages its own transaction (BEGIN/COMMIT/ROLLBACK)"
else
  log_err "${#TRANSACTION_VIOLATIONS[@]} migration(s) contain explicit BEGIN/COMMIT/ROLLBACK (would break single-transaction + ledger atomicity)"
  for f in "${TRANSACTION_VIOLATIONS[@]}"; do
    echo "  - $f"
  done
  echo "  迁移文件不得自带事务控制：外层 --single-transaction 会被文件内 COMMIT 提前结束，"
  echo "  账本写入落到事务外，被拒时产生「DDL 已提交、账本未写」半应用态。"
fi

# Checksum check
log_info "Checking checksums..."
mkdir -p "$(dirname "$CHECKSUM_PATH")"

CHECKSUM_OK=true
CHECKSUM_TMP="$(mktemp)"
trap 'rm -f "$CHECKSUM_TMP"' EXIT

for dir in "${MIGRATION_DIRS[@]}"; do
  full_dir="$REPO_ROOT/$dir"
  [[ -d "$full_dir" ]] || continue
  while IFS= read -r -d '' file; do
    rel="$(rel_path "$file")"
    hash="$(sha256_file "$file")"
    echo "$hash  $rel" >> "$CHECKSUM_TMP"
    prev_hash="$(get_prev_checksum "$rel")"
    if [[ -n "$prev_hash" && "$prev_hash" != "$hash" ]]; then
      CHECKSUM_ERRORS+=("$rel")
      CHECKSUM_OK=false
    elif [[ -z "$prev_hash" && $CHECK_ONLY -eq 1 ]]; then
      # 只读模式下，未登记 = 有人新增/重命名了迁移却没更新 checksums.txt，必须拦住
      CHECKSUM_ERRORS+=("$rel (未登记)")
      CHECKSUM_OK=false
    fi
  done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)
done

# Check for removed files (present in checksum file but not found)
if [[ -f "$CHECKSUM_PATH" ]]; then
  while read -r hash rel; do
    [[ -z "$hash" || "$hash" =~ ^# || -z "$rel" ]] && continue
    if [[ ! -f "$REPO_ROOT/$rel" ]]; then
      CHECKSUM_ERRORS+=("$rel (removed)")
      CHECKSUM_OK=false
    fi
  done < "$CHECKSUM_PATH"
fi

# Write new checksums（-u 去重：防止外部手工追加造成的重复行被原样固化）
# --check 模式下绝不写文件：只判断漂移，不给任何改动背书。
if (( CHECK_ONLY == 0 )); then
  {
    echo "# TOPEMS migration checksums (SHA-256)"
    echo "# Generated by scripts/migration/validate.sh"
    echo "# DO NOT EDIT MANUALLY"
    sort -u "$CHECKSUM_TMP"
  } > "$CHECKSUM_PATH"
fi

if $CHECKSUM_OK; then
  if (( CHECK_ONLY == 1 )); then
    log_ok "Checksums verified（只读模式，未改写 ${CHECKSUM_FILE}）"
  else
    log_ok "Checksums verified / updated at ${CHECKSUM_FILE}"
  fi
else
  # 写模式：文件刚按磁盘内容重写过，漂移已自行消解——列出改了什么，但不判失败。
  # （此前写模式会把「已经修好」也判成 ERR/exit 1，开发者看到红却不知道其实已修复。）
  (( CHECK_ONLY == 0 )) || log_err "Checksum mismatch or missing migrations detected"
  for f in "${CHECKSUM_ERRORS[@]}"; do
    echo "  - $f"
  done
  if (( CHECK_ONLY == 1 )); then
    echo "  只读模式未改写文件；确认改动无误后去掉 --check 运行一次，把新 checksum 登记进 $CHECKSUM_FILE"
  else
    log_ok "已按磁盘内容重写 ${CHECKSUM_FILE}（上述 ${#CHECKSUM_ERRORS[@]} 处漂移已登记/清理）"
  fi
fi

# Schema drift check (optional)
if [[ -n "${DATABASE_URL:-}" ]]; then
  log_info "DATABASE_URL is set; checking _sqlx_migrations..."
  if ! command -v psql >/dev/null 2>&1; then
    log_warn "psql not found; skipping schema drift check"
  else
    if psql "$DATABASE_URL" -c "SELECT 1 FROM _sqlx_migrations LIMIT 1" >/dev/null 2>&1; then
      log_ok "_sqlx_migrations table exists"

      applied_count=$(psql "$DATABASE_URL" -t -A -c "SELECT COUNT(*) FROM _sqlx_migrations WHERE success = true" 2>/dev/null | tr -d ' ')
      log_info "Applied successful migrations in database: ${applied_count:-0}"

      # _sqlx_migrations 无 plugin_code 列（sqlx-cli 结构：version/description/installed_on/success/checksum/execution_time_ms），
      # 跨服务同版本号会视为已应用（提示级别，不阻断）
      missing_in_db=()
      for dir in "${MIGRATION_DIRS[@]}"; do
        full_dir="$REPO_ROOT/$dir"
        [[ -d "$full_dir" ]] || continue
        while IFS= read -r -d '' file; do
          name="$(basename "$file")"
          version="$(extract_version "$name")"
          [[ -z "$version" ]] && continue
          found=$(psql "$DATABASE_URL" -t -A -c "SELECT COUNT(*) FROM _sqlx_migrations WHERE version = '$version' AND success = true" 2>/dev/null | tr -d ' ')
          if [[ "${found:-0}" -eq 0 ]]; then
            missing_in_db+=("$(rel_path "$file")")
          fi
        done < <(find "$full_dir" -maxdepth 1 -type f \( -name '*.sql' \) ! -name '*.backup' ! -name '*.sql.backup' -print0 | sort -z)
      done

      if [[ ${#missing_in_db[@]} -eq 0 ]]; then
        log_ok "All local migrations are recorded in _sqlx_migrations"
      else
        log_warn "${#missing_in_db[@]} local migration(s) not found in _sqlx_migrations"
        for f in "${missing_in_db[@]}"; do
          echo "  - $f"
        done
      fi
    else
      SCHEMA_DRIFT+=("_sqlx_migrations table not found")
      log_err "_sqlx_migrations table does not exist or is not accessible"
    fi
  fi
else
  log_info "DATABASE_URL not set; skipping schema drift check"
fi

# Summary
log_info "Validation Summary"
echo ""
echo "Total migration files checked: $TOTAL_FILES"
if (( AUDIT_ALL == 0 )); then
  if [[ -n "$ANCHOR" ]]; then
    echo "Baseline anchor (已应用, 仅校验名称/checksum): $ANCHOR"
    echo "Historical files skipped by baseline: order=$BASELINE_ORDER idem=$BASELINE_IDEMPOTENCY down=$BASELINE_DOWN single=$BASELINE_SINGLE"
  else
    echo "Baseline anchor: (未找到 migration_manifest.yaml current_prod.anchor → 按全量口径)"
  fi
fi
echo "Invalid filenames:             ${#INVALID_FILES[@]}"
echo "Version ordering issues:       ${#ORDER_ISSUES[@]}"
echo "Idempotency warnings:          ${#IDEMPOTENCY_WARNINGS[@]}"
echo "Multi-responsibility flags:    ${#SINGLE_RESPONSIBILITY_WARNINGS[@]}"
echo "Explicit transaction blocks:   ${#TRANSACTION_VIOLATIONS[@]}"
echo "Missing down migrations:       ${#DOWN_MIGRATION_WARNINGS[@]}"
echo "Checksum errors:               ${#CHECKSUM_ERRORS[@]}"
echo "Duplicate versions:            $DUP_VERSIONS"
echo "Schema drift issues:           ${#SCHEMA_DRIFT[@]}"
echo "Errors:                        $ERRORS"
echo "Warnings:                      $WARNINGS"
echo ""

# GitHub Actions step summary
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "## Migration Validation Summary"
    echo ""
    echo "| Check | Count | Status |"
    echo "|-------|-------|--------|"
    echo "| Total migration files | $TOTAL_FILES | - |"
    echo "| Invalid filenames | ${#INVALID_FILES[@]} | $([ ${#INVALID_FILES[@]} -eq 0 ] && echo '✅' || echo '❌') |"
    echo "| Version ordering issues | ${#ORDER_ISSUES[@]} | $([ ${#ORDER_ISSUES[@]} -eq 0 ] && echo '✅' || echo '❌') |"
    echo "| Idempotency warnings | ${#IDEMPOTENCY_WARNINGS[@]} | $([ ${#IDEMPOTENCY_WARNINGS[@]} -eq 0 ] && echo '✅' || echo '⚠️') |"
    echo "| Multi-responsibility flags | ${#SINGLE_RESPONSIBILITY_WARNINGS[@]} | $([ ${#SINGLE_RESPONSIBILITY_WARNINGS[@]} -eq 0 ] && echo '✅' || echo '⚠️') |"
    echo "| Explicit transaction blocks | ${#TRANSACTION_VIOLATIONS[@]} | $([ ${#TRANSACTION_VIOLATIONS[@]} -eq 0 ] && echo '✅' || echo '❌') |"
    echo "| Missing down migrations | ${#DOWN_MIGRATION_WARNINGS[@]} | $([ ${#DOWN_MIGRATION_WARNINGS[@]} -eq 0 ] && echo '✅' || echo '⚠️') |"
    echo "| Checksum errors | ${#CHECKSUM_ERRORS[@]} | $([ ${#CHECKSUM_ERRORS[@]} -eq 0 ] && echo '✅' || echo '❌') |"
    echo "| Schema drift issues | ${#SCHEMA_DRIFT[@]} | $([ ${#SCHEMA_DRIFT[@]} -eq 0 ] && echo '✅' || echo '❌') |"
    echo ""
    if [[ $ERRORS -gt 0 ]]; then
      echo "❌ **Migration validation failed with $ERRORS error(s).**"
    else
      echo "✅ **Migration validation passed.**"
    fi
  } >> "$GITHUB_STEP_SUMMARY"
fi

if [[ $ERRORS -gt 0 ]]; then
  exit 1
fi
exit 0
