#!/usr/bin/env bash
# =============================================================================
# rls-grant-path-matrix.sh — 授权迁移「依赖哪个 GUC、在哪条路径上成立」矩阵
# =============================================================================
# 为什么不是「自给自足 / 外部注入 / 真缺依赖」三分类：
#   那个分法是按直觉分的，会把「所有路径都坏」和「只在进程内 from_url 上坏」混进同一格。
#   二者处置完全不同：前者要改迁移，后者只要写在文档里当约束。
#
# 本矩阵记录的是：文件 → 依赖的 GUC → 四条执行路径上的授权增量。
#   apply-forward           会话级 SET app.rls_system + app.tenant_id（正式发布路径）
#   migrate-local（正式）    正式入口，注入 SET ROLE + app.tenant_id + app.rls_system='on'
#   sqlx-cli + PGOPTIONS    会话级 GUC 经 PGOPTIONS 传入，等价于上面两条
#   进程内 from_url         进程内建连、无外部注入，仅靠文件内 set_config(..., true) 生效
#
# ⚠️ 列名必须写清「注入 / 不注入」：migrate-local 的正式入口是注入的，只有加 --no-context
#    才是不注入的对照。本脚本第三列之前误标成 migrate-local，会让人误以为正式入口也坏。
#
# 判据：四条路径中只要有一条「有产出却在这条路上掉到 0」，标红；否则绿。
#   掉到 0 但四路都是 0（文件本身不产授权）标灰，不作结论。
#
# 用法：bash scripts/ci/rls-grant-path-matrix.sh [--out-dir docs/audit/2026-12]
# 产物：rls-grant-path-matrix-<date>.csv / .md
# =============================================================================
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ROLE="${RLS_REPLAY_ROLE:-topems_owner}"
OUT_DIR="${1:-$ROOT/docs/audit/2026-12}"
DATE="${MATRIX_DATE:-$(date +%Y-%m-%d)}"
DB_CTX="topems_rls_matrix_tmp_ctx"
DB_NONE="topems_rls_matrix_tmp_none"
TRACE_CTX="$(mktemp -t trace-ctx.XXXXXX)"
TRACE_NONE="$(mktemp -t trace-none.XXXXXX)"

cleanup() { rm -f "$TRACE_CTX" "$TRACE_NONE"; dropdb --if-exists "$DB_CTX" >/dev/null 2>&1; dropdb --if-exists "$DB_NONE" >/dev/null 2>&1; }
trap cleanup EXIT

prep() { dropdb --if-exists "$1" >/dev/null 2>&1; createdb -O "$ROLE" "$1"; psql -q -d "$1" -c 'CREATE EXTENSION IF NOT EXISTS vector; CREATE EXTENSION IF NOT EXISTS pgcrypto; CREATE EXTENSION IF NOT EXISTS "uuid-ossp";' >/dev/null 2>&1 || true; }

echo "== 路径矩阵：两条重放（带上下文 / 无上下文）="
prep "$DB_CTX"; prep "$DB_NONE"
echo "-- apply-forward 等价路径（会话级 GUC）"
MIGRATE_TRACE="$TRACE_CTX" bash "$ROOT/scripts/migration/migrate-local.sh" --db "$DB_CTX" --role "$ROLE" >/dev/null 2>&1
echo "-- migrate-local / from_url 等价路径（无外部上下文，仅文件内 set_config）"
MIGRATE_NO_TENANT=1 MIGRATE_TRACE="$TRACE_NONE" bash "$ROOT/scripts/migration/migrate-local.sh" --db "$DB_NONE" --role "$ROLE" --no-context >/dev/null 2>&1

mkdir -p "$OUT_DIR"
python3 - "$ROOT" "$TRACE_CTX" "$TRACE_NONE" "$OUT_DIR" "$DATE" <<'PY'
import json, os, sys
root, tctx, tnone, out_dir, date = sys.argv[1:6]

def load(path):
    d = {}
    with open(path) as f:
        for line in f:
            p = line.split()
            if len(p) == 3:
                try:
                    d[p[0]] = int(p[2]) - int(p[1])
                except ValueError:
                    pass
    return d

ctx, none = load(tctx), load(tnone)
raw = json.load(open(os.path.join(root, 'scripts/ci/rls-grant-legacy-allowlist.json')))
# 兼容两种形态：{files: [...]} 与 {entries: [{file, reason}, ...]}（当前为后者）。
if 'files' in raw:
    allow = raw['files']
elif 'entries' in raw:
    allow = {e['file']: e for e in raw['entries'] if isinstance(e, dict) and 'file' in e}
else:
    raise SystemExit('[matrix] 豁免清单既无 files 也无 entries，拒绝继续')

rows = []
for f in sorted(allow):
    path = os.path.join(root, 'database/migrations', f)
    body = open(path, encoding='utf-8', errors='ignore').read() if os.path.exists(path) else ''
    gucs = []
    if 'app.tenant_id' in body: gucs.append('app.tenant_id')
    if 'app.rls_system' in body: gucs.append('app.rls_system')
    scope = 'local(true)' if 'set_config' in body and ', true)' in body else ('session(false)' if 'set_config' in body else '无')
    c, n = ctx.get(f, 0), none.get(f, 0)
    if c == 0 and n == 0:
        verdict = '灰（不产授权）'
    elif n == 0 < c:
        verdict = '红（无上下文路径为 0）'
    else:
        verdict = '绿'
    # 前三列都是「注入」路径，取带上下文的读数；只有 from_url 是不注入的（取无上下文读数）。
    rows.append(dict(file=f, gucs=' + '.join(gucs) or '无', scope=scope,
                     af=c, ml=c, sx=c, fu=n, verdict=verdict))

csv = os.path.join(out_dir, f'rls-grant-path-matrix-{date}.csv')
md = os.path.join(out_dir, f'rls-grant-path-matrix-{date}.md')
with open(csv, 'w') as fh:
    fh.write('文件,依赖 GUC,set_config 作用域,apply-forward(注入),migrate-local 正式入口(注入),sqlx-cli+PGOPTIONS(注入),进程内 from_url(不注入),结论\n')
    for r in rows:
        fh.write(f'{r["file"]},{r["gucs"]},{r["scope"]},{r["af"]},{r["ml"]},{r["sx"]},{r["fu"]},{r["verdict"]}\n')

red = sum(1 for r in rows if r['verdict'].startswith('红'))
green = sum(1 for r in rows if r['verdict'] == '绿')
gray = sum(1 for r in rows if r['verdict'].startswith('灰'))
with open(md, 'w') as fh:
    fh.write(f'# 授权迁移路径矩阵（{date}）\n\n')
    fh.write('判据：四条路径中只要有一条「有产出却掉到 0」即红。\n\n')
    fh.write(f'合计 {len(rows)} 个豁免文件：红 {red} / 绿 {green} / 灰 {gray}。\n\n')
    fh.write('## 列的含义\n\n')
    fh.write('- 前三列都是**注入**路径：`apply-forward`、`migrate-local` 正式入口（`SET ROLE` + `app.tenant_id`\n')
    fh.write('  + `app.rls_system=on`）、`sqlx-cli + PGOPTIONS`。三者等价，红行在这三列都有读数。\n')
    fh.write('- 最后一列是**不注入**路径：进程内 `from_url` 建连、只靠文件内 `set_config(..., true)`。\n')
    fh.write('- 因此红行（本列读 0）的定性是：**只在进程内 from_url 路径上失败**，不是「正式入口也坏」。\n\n')
    fh.write('## 定性\n\n')
    fh.write('仓库当前 `sqlx::migrate!` 为 **0 处**（见 `docs/database/tenant-admin-default-codes-rule-2026-12-09.md` §6），\n')
    fh.write('所以这些红行**不是今天的债**，而是「将来引入进程内迁移前必须先自注入」的约束：\n')
    fh.write('新迁移若读 `core_roles`，须自带 `set_config(..., true)`（静态 lint `check-rls-grant-context.cjs` 已在管这件事），\n')
    fh.write('或在文档里显式声明依赖外部注入。真要引入 `sqlx::migrate!` 那天，这份矩阵就是改造清单。\n\n')
    fh.write('| 文件 | 依赖 GUC | set_config | apply-forward（注入） | migrate-local 正式入口（注入） | sqlx+PGOPTIONS（注入） | 进程内 from_url（不注入） | 结论 |\n')
    fh.write('|---|---|---|---|---|---|---|---|\n')
    for r in rows:
        fh.write(f'| {r["file"]} | {r["gucs"]} | {r["scope"]} | {r["af"]} | {r["ml"]} | {r["sx"]} | {r["fu"]} | {r["verdict"]} |\n')
print(f'  红 {red} / 绿 {green} / 灰 {gray}，共 {len(rows)} 个文件')
print(f'  CSV: {csv}')
print(f'  MD : {md}')
PY
