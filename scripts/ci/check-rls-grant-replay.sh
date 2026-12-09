#!/usr/bin/env bash
# =============================================================================
# check-rls-grant-replay.sh — 空库 A/B 重放对照（重量级门禁）
# =============================================================================
#
# 验什么：
#   「历史授权迁移是否真的落库」这件事，静态 lint（check-rls-grant-context.cjs）
#   证明不了 —— 它只检查文件里有没有写 set_config，不检查重放时 GUC 是否真的生效。
#   本脚本用同一条迁移链重放两遍，只差一个变量：
#       A 只设 app.tenant_id（不设 app.rls_system）
#       B 两者都设
#   断言 core_role_permissions 计数差不超过存量基线（2026-12-09 实测 438），
#   修完存量后基线下调为 0；超过基线即说明又引入了「依赖外部注入」的迁移。
#   基线只能人工下调（脚本提示、不自动改），避免自动刷写成取消复核。
#
# ⚠️ 差值上升是合法动作，但必须先确认再人工上调，不要当成 bug 去改死数：
#     ① 起因只能是「新增同类迁移」——即新增的授权 INSERT 依赖外部注入才落库。
#        这类文件在静态判据里同样会进豁免清单，两者应一起复核。
#     ② 若新迁移自己写了 set_config(..., true)（事务内局部），它在 sqlx（每文件一个事务）
#        与 apply-forward（会话级 SET 在前）下都能落库，但在本脚本「每语句自动提交」的
#        psql 重放语义下不生效，会让差值虚高。2026-12-09 就出现过一例：
#         database/migrations/20261209130000_declare_nav_permission_codes.sql
#         （4 个导航码 + 12 条授权）让差值 438 → 442，其中 4 条属这种语义差。
#     ③ 上调时在提交信息里写清「新增了哪个文件、为什么它算同类」，基线数字随之改。
#
# 2026-12-09 实测基线（本机 Homebrew PG 18.4）：A=3209，B=3651，差 442 条，
#   覆盖 442 个码、归属 41 个文件，最大单点 20261204360000_b2_1b_role_grant_backfill.sql（368）。
#   442 = 438（40 个历史文件）+ 4（20261209130000 导航码迁移里 4 个 domain_manager 授权，
#   该文件 admin/tenant_admin 那 8 条由回填覆盖，其余 4 条只在本文件授）。
#   差值不为 0 时说明存量里还有迁移依赖「外部注入 RLS 上下文」才能落授权。
#
# 定位：分钟级（两个库 × 全量迁移），不进 pre-commit；用于预发布 / nightly。
#   提交闸口上的静态判据见 scripts/ci/check-rls-grant-context.cjs。
#
# 用法：
#   bash scripts/ci/check-rls-grant-replay.sh
#   bash scripts/ci/check-rls-grant-replay.sh --keep     # 保留两个对照库便于手工排查
#
# 前置：本机可 createdb / dropdb（超级用户或同权限），能 SET ROLE <迁移角色>。
# 退出码：0 差值为 0；1 差值非 0；2 环境不满足
# =============================================================================
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ROLE="${RLS_REPLAY_ROLE:-topems_owner}"
BASE="${RLS_REPLAY_DB:-topems_rls_replay_tmp}"
KEEP=0
[[ "${1:-}" == "--keep" ]] && KEEP=1

# 库名守卫：只允许临时/验证类库名，防误删
if ! [[ "$BASE" =~ (verify|test|tmp|mig|replay) ]]; then
  echo "错误: 库名前缀 '$BASE' 不含 verify/test/tmp/mig/replay 标记，拒绝执行" >&2
  exit 2
fi

command -v createdb >/dev/null && command -v dropdb >/dev/null || {
  echo "错误: 需要 createdb / dropdb" >&2
  exit 2
}

DB_CTX="${BASE}_ctx"
DB_NONE="${BASE}_none"

cleanup() {
  if [[ "$KEEP" == "0" ]]; then
    dropdb --if-exists "$DB_CTX" >/dev/null 2>&1
    dropdb --if-exists "$DB_NONE" >/dev/null 2>&1
  else
    echo "  保留对照库: $DB_CTX / $DB_NONE"
  fi
}
trap cleanup EXIT

echo "== 空库 A/B 重放对照 =="
for db in "$DB_CTX" "$DB_NONE"; do
  dropdb --if-exists "$db" >/dev/null 2>&1
  createdb -O "$ROLE" "$db" || { echo "错误: 无法建库 ${db}（需要建库权限）" >&2; exit 2; }
done

echo "-- B: 注入 app.rls_system（正常路径）"
bash "$ROOT/scripts/migration/migrate-local.sh" --db "$DB_CTX" --role "$ROLE" | sed 's/^/   /'
echo "-- A: 只设 app.tenant_id（对照）"
bash "$ROOT/scripts/migration/migrate-local.sh" --db "$DB_NONE" --role "$ROLE" --no-context | sed 's/^/   /'

N_CTX="$(psql -q -d "$DB_CTX" -t -A -c 'SELECT count(*) FROM core_role_permissions')"
N_NONE="$(psql -q -d "$DB_NONE" -t -A -c 'SELECT count(*) FROM core_role_permissions')"
N_PERMS_CTX="$(psql -q -d "$DB_CTX" -t -A -c 'SELECT count(*) FROM core_permissions')"
N_PERMS_NONE="$(psql -q -d "$DB_NONE" -t -A -c 'SELECT count(*) FROM core_permissions')"

echo
echo "  core_permissions:        A=$N_PERMS_NONE  B=$N_PERMS_CTX"
echo "  core_role_permissions:   A=${N_NONE}  B=${N_CTX}"

if [[ "$N_PERMS_NONE" != "$N_PERMS_CTX" ]]; then
  echo "❌ 权限码计数不一致（A=${N_PERMS_NONE} vs B=${N_PERMS_CTX}）——码本身不该受 RLS 影响，先查迁移链" >&2
  exit 1
fi

LOST=$((N_CTX - N_NONE))
# 存量基线：2026-12-09 实测 438 条（40 个文件，最大单点 20261204360000 回填 368）。
# 修存量后实测会下降，此时脚本提示下调基线；超过基线说明又引入了依赖外部注入的迁移。
EXPECT_DELTA="${RLS_REPLAY_EXPECT_DELTA:-442}"
echo "  依赖注入才落库的授权: ${LOST} 条（存量基线 ${EXPECT_DELTA}）"

if [[ "$LOST" -gt "$EXPECT_DELTA" ]]; then
  echo "❌ FAIL：${LOST} 条角色授权依赖「外部注入 app.rls_system」才落库，超出存量基线 ${EXPECT_DELTA}" >&2
  echo "   A（不注入）= ${N_NONE}，B（注入）= ${N_CTX}" >&2
  echo "   含义：任何绕过 apply-forward 的重放（sqlx migrate run 裸跑、psql 直放、克隆库验收）" >&2
  echo "   都会在这些授权上静默空转 —— 账本 success、授权缺失、不报警。" >&2
  echo "   排查：bash scripts/ci/check-rls-grant-replay.sh --keep 保留两库，按 (role, code) 求差定位文件。" >&2
  exit 1
fi

if [[ "$LOST" -lt "$EXPECT_DELTA" ]]; then
  echo "✅ PASS：差值 ${LOST} 条，低于基线 ${EXPECT_DELTA}——请把脚本内 EXPECT_DELTA 下调到 ${LOST}（脚本自动刷写等于取消复核）"
  exit 0
fi

echo "✅ PASS：差值 ${LOST} 条，与存量基线一致（A=${N_NONE} / B=${N_CTX}）"
exit 0
