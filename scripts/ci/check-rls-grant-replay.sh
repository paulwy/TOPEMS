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
# ⚠️ 2026-12-09 未定论：语义对齐后 A=4656 / B=4656 / 差 0，但第三条对照 A′（连
#   app.tenant_id 也不设）=4656 与 B 相同 —— 说明这个差值已经失去区分力，0 不是
#   「债还完了」，可能是「门禁测不到东西」。在把判据换成「授权是否真的落库」之前，
#   基线保持 442，不得据此归零。
# 2026-12-09 语义对齐后实测（本机 Homebrew PG 18.4）：A=4656，B=4656，差 0 条。
#   此前 A=3209 / B=4656 / 差 1447，其中 1005 是 20261209250000 回填的镜像、442 是存量。
#   1447 全部是重放语义差，不是「依赖外部注入」：本脚本原先用 psql 逐语句自动提交，
#   文件内 set_config(..., true)（is_local）在语句结束时即失效；而 sqlx 与 apply-forward
#   都是「一个文件一个事务」，该设置覆盖整个文件。改成每文件一事务后，A 侧也落库，
#   差值归 0 —— 存量那 442 也同属此类（都是自己写了 set_config 的授权迁移）。
#   实现见 scripts/migration/migrate-local.sh 的 runfile()：只对「自写 set_config(..., true)」
#   且自己不带 BEGIN 的文件套 --single-transaction，其余保持逐语句，避免存量 341 条
#   可容忍 ERROR 把整文件作废（那样会 A=B=642）。
#   空库还需超级用户预建 vector/pgcrypto/uuid-ossp：迁移里 CREATE EXTENSION 以迁移角色
#   执行会失败，套事务后一条 ERROR 即回滚整文件。
#   差值不为 0 时才是真的「依赖外部注入 RLS 上下文」才落授权，那时才人工上调基线。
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
  # 扩展由超级用户预建：迁移里 CREATE EXTENSION 以 topems_owner 身份会因权限失败，
  # 在「每文件一个事务」语义下这条 ERROR 会把该文件剩余语句整体作废（A=B=642 就是这样来的）。
  psql -q -d "$db" -c 'CREATE EXTENSION IF NOT EXISTS vector;
                       CREATE EXTENSION IF NOT EXISTS pgcrypto;
                       CREATE EXTENSION IF NOT EXISTS "uuid-ossp";' >/dev/null 2>&1 || true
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
# 存量基线：2026-12-09 语义对齐（每文件一事务）后实测 0 条；逐语句自动提交的旧语义下是 442 条。
# 超过基线说明又引入了「依赖外部注入 app.rls_system」的迁移，而不是写法问题。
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
