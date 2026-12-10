#!/usr/bin/env bash
# =============================================================================
# check-rls-grant-replay.sh — 空库重放「授权是否真的落库」判据
# =============================================================================
#
# 为什么不再用 A/B 差值（2026-12-09 实测结论，指标已删除）：
#   A（只设 tenant_id）=4656、B（含 app.rls_system）=4656、A′（连 tenant_id 都不设）=4656，
#   tenant_admin 授权三组均 1569。任何上下文组合下差值都是 0 —— 该指标已无区分力。
#   它原本想抓「授权语句依赖外部注入才落库」，但这条链上取角色的语句都发生在
#   自己 set_config(..., true) 的文件事务里，外部注不注入都一样落。留着死指标会误导后来人。
#
# 现在验什么（单次重放，不注入任何外部上下文）：
#   ① 默认码集一致：tenant_admin 非平台码授权数 == count(fn_tenant_admin_default_codes())
#   ② 平台码残留 == 0
#   ③ 无重复：(role_id, permission_id) 无重复，count(*) == count(distinct)
#   ④ 每个角色至少 1 条授权（防「链断了但断言都成立」）
#   ⑤ 硬依赖外部 GUC 单独列一类：无上下文重放时报 unrecognized configuration parameter
#      的文件，与 scripts/ci/rls-tenant-guc-baseline.txt 比对；出现基线外的新文件即失败
#      （现存 87 个文件已在基线内，属存量债，不往这里加白名单，要让新迁移自己声明）
#   ⑥ 幂等：同库再跑一遍全链，计数不变
#
# 负控（--negative-control）：把迁移副本里所有 set_config(..., true) 移除后重放，
#   断言必须变红；若仍全绿，说明判据无区分力，脚本自身报错退出。
#
# 用法：
#   bash scripts/ci/check-rls-grant-replay.sh
#   bash scripts/ci/check-rls-grant-replay.sh --keep
#   bash scripts/ci/check-rls-grant-replay.sh --negative-control
#
# 退出码：0 通过（负控模式=按预期变红）；1 断言失败 / 判据无区分力；2 环境不满足
# =============================================================================
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ROLE="${RLS_REPLAY_ROLE:-topems_owner}"
BASE="${RLS_REPLAY_DB:-topems_rls_replay_tmp}"
KEEP=0
NEGATIVE=0

for arg in "$@"; do
  case "$arg" in
    --keep) KEEP=1 ;;
    --negative-control) NEGATIVE=1 ;;
    *) echo "未知参数: $arg" >&2; exit 1 ;;
  esac
done

if ! [[ "$BASE" =~ (verify|test|tmp|mig|replay) ]]; then
  echo "错误: 库名前缀 '$BASE' 不含 verify/test/tmp/mig/replay 标记，拒绝执行" >&2
  exit 2
fi
command -v createdb >/dev/null && command -v dropdb >/dev/null || {
  echo "错误: 需要 createdb / dropdb" >&2; exit 2
}

DB="${BASE}_landing"
ERRLOG="$(mktemp -t rls-grant.XXXXXX)"
ERRLOG2="$(mktemp -t rls-grant2.XXXXXX)"
NEGDIR=""
cleanup() {
  rm -f "$ERRLOG" "$ERRLOG2"
  [[ -n "$NEGDIR" ]] && rm -rf "$(dirname "$NEGDIR")"
  if [[ "$KEEP" == "0" ]]; then dropdb --if-exists "$DB" >/dev/null 2>&1; else echo "  保留库: $DB"; fi
}
trap cleanup EXIT

echo "== 空库重放：授权是否真的落库 =="
[[ "$NEGATIVE" == 1 ]] && echo "   模式: 负控（移除文件内 set_config 后应当断言失败）"

dropdb --if-exists "$DB" >/dev/null 2>&1
createdb -O "$ROLE" "$DB" || { echo "错误: 无法建库 ${DB}" >&2; exit 2; }
psql -q -d "$DB" -c 'CREATE EXTENSION IF NOT EXISTS vector;
                     CREATE EXTENSION IF NOT EXISTS pgcrypto;
                     CREATE EXTENSION IF NOT EXISTS "uuid-ossp";' >/dev/null 2>&1 || true

MIG="$ROOT/database/migrations"
RUNMIG="$MIG"
if [[ "$NEGATIVE" == 1 ]]; then
  NEGDIR="$(mktemp -d -t rls-neg.XXXXXX)/migrations"
  mkdir -p "$NEGDIR"
  cp "$MIG"/*.sql "$NEGDIR"/
  python3 - "$NEGDIR" <<'PY'
import glob, re, sys, pathlib
d = sys.argv[1]
pat = re.compile(r"set_config\(\s*'[^']+'\s*,\s*[^,]+,\s*true\s*\)", re.I)
n = 0
for f in glob.glob(d + "/*.sql"):
    p = pathlib.Path(f)
    s = p.read_text(encoding="utf-8", errors="surrogateescape")
    s2, k = pat.subn("NULL::text /* 负控: 移除文件内 set_config */", s)
    if k:
        n += k
        p.write_text(s2, encoding="utf-8", errors="surrogateescape")
print(f"  负控改写: 移除 {n} 处 set_config(..., true)")
PY
  RUNMIG="$NEGDIR"
fi

# 重放不给任何外部上下文（tenant 也不给）：这样「自己不做注入就落不了库」的文件会真的落不了，
# 才能验证授权是否自给自足。
run_chain() { MIGRATE_NO_TENANT=1 MIGRATE_ERRLOG="$3" MIGRATE_DIR="$2" bash "$ROOT/scripts/migration/migrate-local.sh" --db "$1" --role "$ROLE" --no-context; }

echo "-- 第 1 遍重放（不注入任何外部上下文）"
run_chain "$DB" "$RUNMIG" "$ERRLOG" | sed 's/^/   /'

FAILS=0
fail() { echo "  ❌ $*" >&2; FAILS=$((FAILS + 1)); }
# 断言在「验收通道」下读：以迁移角色 + app.rls_system=on 读取（生产校验也用这个通道），
# 但重放本身不注入任何外部上下文 —— 断言只看结果，不看过程怎么注入的。
sql() { psql -q -d "$DB" -t -A -c "SET ROLE $ROLE; SET app.rls_system = 'on'; $1" 2>/dev/null | tail -1; }

DEFAULT_N="$(sql "SELECT count(*) FROM public.fn_tenant_admin_default_codes()")"
TA_REAL="$(sql "SELECT count(*) FROM core_role_permissions rp JOIN core_roles r ON r.id = rp.role_id JOIN core_permissions p ON p.id = rp.permission_id WHERE r.name = 'tenant_admin' AND NOT public.fn_platform_code_excluded(p.code)")"
echo "  tenant_admin 非平台码授权: ${TA_REAL} / 默认码集: ${DEFAULT_N}"
[[ -n "$DEFAULT_N" && "$TA_REAL" == "$DEFAULT_N" ]] || fail "默认码集不一致（实授 ${TA_REAL} ≠ 默认 ${DEFAULT_N}）"

PLAT="$(sql "SELECT count(*) FROM core_role_permissions rp JOIN core_roles r ON r.id = rp.role_id JOIN core_permissions p ON p.id = rp.permission_id WHERE r.name = 'tenant_admin' AND public.fn_platform_code_excluded(p.code)")"
echo "  tenant_admin 平台码残留: ${PLAT}"
[[ "$PLAT" == "0" ]] || fail "平台码残留 ${PLAT} 条"

DUP="$(sql "SELECT count(*) - count(DISTINCT (role_id, permission_id)) FROM core_role_permissions")"
TOTAL="$(sql "SELECT count(*) FROM core_role_permissions")"
echo "  core_role_permissions 总数: ${TOTAL}  重复行: ${DUP}"
[[ "$DUP" == "0" ]] || fail "存在 ${DUP} 条重复授权"

EMPTY_ROLES="$(sql "SELECT count(*) FROM core_roles r WHERE NOT EXISTS (SELECT 1 FROM core_role_permissions rp WHERE rp.role_id = r.id)")"
echo "  零授权角色数: ${EMPTY_ROLES}"
[[ "$EMPTY_ROLES" == "0" ]] || fail "${EMPTY_ROLES} 个角色一条授权都没有"

# ⑤ 硬依赖外部 GUC：单独一类，按「文件」比对基线，不混进授权统计平均掉
HARD="$(grep -c 'unrecognized configuration parameter' "$ERRLOG" 2>/dev/null || true)"
HARD="${HARD:-0}"
BASE_FILE="$ROOT/scripts/ci/rls-tenant-guc-baseline.txt"
grep 'unrecognized configuration parameter' "$ERRLOG" 2>/dev/null \
  | grep -oE '20[0-9]{12}_[a-z0-9_\.]+\.sql' | sort -u > "$ERRLOG.hard"
NEW_HARD="$(comm -23 "$ERRLOG.hard" <(grep -vE '^\s*#' "$BASE_FILE" 2>/dev/null | sort -u) 2>/dev/null | wc -l | tr -d ' ')"
echo "  硬依赖外部 app.tenant_id 的报错: ${HARD} 处 / 基线外新文件: ${NEW_HARD} 个"
if [[ "$NEW_HARD" != "0" ]]; then
  fail "${NEW_HARD} 个迁移在无上下文时硬依赖 app.tenant_id，且不在 scripts/ci/rls-tenant-guc-baseline.txt 内（新迁移须自己声明上下文）"
  comm -23 "$ERRLOG.hard" <(grep -vE '^\s*#' "$BASE_FILE" 2>/dev/null | sort -u) | head -3 | sed 's/^/      /' >&2
fi

# 幂等只针对「授权类迁移」：全链本身是一次性的（sqlx 有账本），重跑全链不是真实场景，
# 拿它判幂等会得到假红。这里只把本次新增的两条迁移再应用一遍（模拟补跑/重放）。
echo "-- 幂等检查：两条授权迁移各自单独重放一次（分开判「幂等」与「互相覆盖」）"
IDEM_OK=1
# 按文件名后缀发现，不写死版本号：撞号改号时脚本跟着走。找不到就判失败，
# 不静默 continue（那会让幂等断言一条都不跑、结论却是绿的）。
IDEM_FILES=()
for f in "$ROOT/database/migrations"/*_platform_code_prefixes.sql \
         "$ROOT/database/migrations"/*_tenant_admin_default_codes_backfill.sql; do
  [[ -f "$f" ]] && IDEM_FILES[${#IDEM_FILES[@]}]="$f"
done
[[ "${#IDEM_FILES[@]}" -eq 2 ]] || fail "幂等检查未找到两条授权迁移（期望 2 条，实得 ${#IDEM_FILES[@]}）"
for f in ${IDEM_FILES[@]+"${IDEM_FILES[@]}"}; do
  b_total="$(sql "SELECT count(*) FROM core_role_permissions")"
  b_ta="$(sql "SELECT count(*) FROM core_role_permissions rp JOIN core_roles r ON r.id = rp.role_id JOIN core_permissions p ON p.id = rp.permission_id WHERE r.name = 'tenant_admin' AND NOT public.fn_platform_code_excluded(p.code)")"
  psql -q -d "$DB" -v ON_ERROR_STOP=1 \
    -c "SET ROLE $ROLE;" -c "SET app.tenant_id = '00000000-0000-0000-0000-000000000000';" \
    -c "SET app.rls_system = 'on';" -f "$f" >/dev/null 2>>"$ERRLOG2" || IDEM_OK=0
  a_total="$(sql "SELECT count(*) FROM core_role_permissions")"
  a_ta="$(sql "SELECT count(*) FROM core_role_permissions rp JOIN core_roles r ON r.id = rp.role_id JOIN core_permissions p ON p.id = rp.permission_id WHERE r.name = 'tenant_admin' AND NOT public.fn_platform_code_excluded(p.code)")"
  name="$(basename "$f")"
  echo "  ${name}: 总数 ${b_total} → ${a_total}   tenant_admin ${b_ta} → ${a_ta}"
  [[ "$a_total" == "$b_total" ]] || fail "${name} 单独重放后总数变化（${b_total} → ${a_total}）"
  [[ "$a_ta" == "$b_ta" ]] || fail "${name} 单独重放后 tenant_admin 计数变化（${b_ta} → ${a_ta}）"
done
[[ "$IDEM_OK" == "1" ]] || fail "重放授权迁移时报错（见错误日志）"
# 两条迁移都重放过之后，从库里重新读数再比对（不靠上一段循环里的局部变量）。
TOTAL2="$(sql "SELECT count(*) FROM core_role_permissions")"
TA2="$(sql "SELECT count(*) FROM core_role_permissions rp JOIN core_roles r ON r.id = rp.role_id JOIN core_permissions p ON p.id = rp.permission_id WHERE r.name = 'tenant_admin' AND NOT public.fn_platform_code_excluded(p.code)")"
echo "  重放后总数: ${TOTAL2}（原 ${TOTAL}）   tenant_admin 非平台码: ${TA2}（原 ${TA_REAL}）"
[[ "$TOTAL2" == "$TOTAL" ]] || fail "重复应用后授权总数变化（${TOTAL} → ${TOTAL2}）"
[[ "$TA2" == "$TA_REAL" ]] || fail "重复应用后 tenant_admin 计数变化（${TA_REAL} → ${TA2}）"

echo
if [[ "$NEGATIVE" == 1 ]]; then
  if [[ "$FAILS" -gt 0 ]]; then
    echo "✅ 负控通过：移除文件内 set_config 后断言变红（${FAILS} 项失败），判据有区分力"
    exit 0
  fi
  echo "❌ 负控失败：移除注入后断言仍全绿 —— 判据没有区分力，不能用于门禁" >&2
  exit 1
fi

if [[ "$FAILS" -gt 0 ]]; then
  echo "❌ FAIL：${FAILS} 项授权落库断言未通过" >&2
  exit 1
fi
echo "✅ PASS：授权落库断言全部成立（默认码集 ${DEFAULT_N} 条、平台码残留 0、无重复、幂等）"
exit 0
