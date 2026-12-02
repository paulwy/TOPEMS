#!/usr/bin/env python3
"""B1：给"有依据"的 status 类列补 CHECK 约束（生成迁移草案）。

为什么需要这个脚本，而不是直接写一份 665 列的迁移
--------------------------------------------------
`docs/database/status-check-catalog.json` 里 665 个 status 类列没有 CHECK/枚举。
但"没有约束"不等于"随便挑一组值加上去就行"——`CHECK ... NOT VALID` 对**新写入同样生效**，
词表猜错就是把业务的合法新值挡在门外，比没有约束更糟（没人会想到去看约束定义）。

所以先分级，只给有依据的列生成：

  ready      表里有数据，且实测 distinct ⊆ 同 schema 同列名已有约束的值集
             → 实测没跑出词表外的值，收紧到词表是安全的
  borrowed   表为空（或列全空），同 schema 同列名已有约束
             → 值集来自本域既有约定（不是我们编的），空表加约束零风险
  data_only  有数据但同域无词表 → 只有"现状"，不生成（会把现状冻结，见下）
  no_evidence 空表且同域无词表 → 无依据，需业务确认
  archive    archive schema 的历史归档表 → 跳过（回填历史数据时不该被拦）

用法
----
  python3 scripts/gen-status-check-constraints.py --summary     # 只看分级
  python3 scripts/gen-status-check-constraints.py --write       # 生成迁移文件
  python3 scripts/gen-status-check-constraints.py --write --domain finance,wms

生成的迁移：database/migrations/20261202000007_status_check_batch1.sql
（版本号写死，重跑幂等；已应用后不要改版本号，改内容请新增迁移）
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CATALOG = os.path.join(ROOT, 'docs', 'database', 'status-check-catalog.json')
MIGRATION = os.path.join(ROOT, 'database', 'migrations', '20261202000007_status_check_batch1.sql')

# 用户指定顺序：业务主流程优先
DOMAIN_ORDER = ['finance', 'wms', 'scm', 'mes', 'hrm', 'erp', 'crm', 'qms', 'srm',
                'pdm', 'pm', 'tms', 'ehs', 'master_data', 'integration', 'public',
                'mobile', 'rs', 'ai', 'iam', 'gis', 'lims', 'portal', 'core']


def psql(dsn: str, sql: str, allow_errors: bool = False) -> str:
    """执行 SQL。allow_errors=True 时用临时文件 + ON_ERROR_STOP=off：
    单表缺失/权限问题只丢那一列的结果，不让整批 665 条全废（catalog 是快照，可能过期）。"""
    if not allow_errors:
        return subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-c', sql],
                              capture_output=True, text=True, check=True).stdout
    import tempfile
    with tempfile.NamedTemporaryFile('w', suffix='.sql', delete=False, encoding='utf-8') as fh:
        fh.write('\\set ON_ERROR_STOP off\n' + sql)
        path = fh.name
    try:
        return subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-f', path],
                              capture_output=True, text=True, check=True).stdout
    finally:
        os.unlink(path)


def probe(dsn: str, cols: list[dict]) -> dict[int, tuple[int, set[str]]]:
    """一次查询拿所有列的 (行数, distinct 值集)——避免 665 次往返。"""
    parts = []
    for i, u in enumerate(cols):
        tbl = f"{u['schema']}.{u['table']}"
        col = u['column']
        parts.append(
            f"select {i}, (select count(*) from {tbl}), "
            f"(select string_agg(distinct {col}::text, chr(1)) from {tbl} where {col} is not null)"
        )
    out = psql(dsn, ';\n'.join(parts) + ';\n', allow_errors=True)
    res: dict[int, tuple[int, set[str]]] = {}
    for line in out.splitlines():
        p = line.split('\t')
        if len(p) < 3:
            continue
        vals = {v for v in p[2].split('\x01') if v}
        res[int(p[0])] = (int(p[1] or 0), vals)
    return res


# 表的存活判定（scripts/audit-status-liveness.py 产出）。这里只读 untouched 一桶：
# 0 行、代码里连表名都没有的表，是设计预留未实现，给它们的列定词表没有意义。
# 文件不存在时退化为空集，保持本脚本可独立运行。
def load_unimplemented():
    path = os.path.join(ROOT, 'docs/database/status-liveness-2026-11-30.json')
    if not os.path.exists(path):
        return set()
    with open(path, encoding='utf-8') as fh:
        return set(json.load(fh).get('untouched', []))


# 结果语义表：status 存的是"操作结果"，不是业务状态机。
# 这类表不许借用同 schema 邻居的业务状态词表——audit_logs 写 success/error/not_found，
# 借用 active/approved/... 会把合法写入挡在门外（2026-12-02 dev 对齐时
# wms/scm/mes/srm.audit_logs 就是这么被 borrowed 坑到的）。
RESULT_SEMANTIC_SUFFIXES = (
    'audit_logs', 'usage_logs', 'sync_records', 'sync_record_details',
    'sync_logs', 'import_records', 'delivery_logs',
)
RESULT_VOCAB = ('success', 'failed', 'error', 'pending', 'unknown', 'not_found')


def is_result_semantic(table: str) -> bool:
    return any(table == s or table.endswith('_' + s) for s in RESULT_SEMANTIC_SUFFIXES)


def classify(uncovered, constraints, probed):
    vocab: dict[tuple[str, str], set[str]] = defaultdict(set)
    for c in constraints:
        for col in c['columns']:
            vocab[(c['schema'], col)] |= set(c['values'])

    unimplemented = load_unimplemented()
    buckets: dict[str, list[dict]] = defaultdict(list)
    for i, u in enumerate(uncovered):
        if i not in probed:
            buckets['table_missing'].append(u)
            continue
        rows, vals = probed[i]
        if u['schema'] == 'archive' or u['table'].startswith('_deprecated_'):
            # 归档 schema 与已改名 `_deprecated_*` 的表都不该再进约束清单：
            # 前者是历史数据回填，后者已确认弃用，给它们加约束只是噪声。
            buckets['archive'].append(u)
            continue
        if f"{u['schema']}.{u['table']}" in unimplemented:
            buckets['unimplemented'].append(u)
            continue
        v = vocab.get((u['schema'], u['column']), set())
        # 结果语义表用固定结果集，不参与 borrowed 借用
        allowed = set(RESULT_VOCAB) if is_result_semantic(u['table']) else v
        if rows > 0 and vals and allowed and vals <= allowed:
            buckets['ready'].append({**u, 'values': sorted(allowed)})
        elif rows == 0 and allowed:
            buckets['borrowed'].append({**u, 'values': sorted(allowed)})
        elif rows > 0 and vals:
            buckets['data_only'].append({**u, 'values': sorted(vals)})
        else:
            buckets['no_evidence'].append(u)
    return buckets


CONSTRAINT_MAX = 63


def cname(u: dict) -> str:
    raw = f"ck_{u['table']}_{u['column']}_sc"
    return raw[:CONSTRAINT_MAX]


def sql_literal(v: str) -> str:
    return "'" + v.replace("'", "''") + "'"


def emit_block(u: dict) -> str:
    tbl = f"{u['schema']}.{u['table']}"
    col = u['column']
    cn = cname(u)
    values = ', '.join(sql_literal(v) for v in u['values'])
    return f"""-- {tbl}.{col}（{len(u['values'])} 值）
DO $$
BEGIN
  IF to_regclass('{tbl}') IS NULL THEN
    RAISE NOTICE 'skip {tbl}: 表不存在';
    RETURN;
  END IF;
  IF EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = '{tbl}'::regclass AND conname = '{cn}'
  ) THEN
    RETURN;
  END IF;
  ALTER TABLE {tbl}
    ADD CONSTRAINT {cn}
    CHECK ({col} IS NULL OR {col} IN ({values})) NOT VALID;
  ALTER TABLE {tbl} VALIDATE CONSTRAINT {cn};
END $$;
"""


def render(addable: list[dict]) -> str:
    addable = sorted(addable, key=lambda u: (DOMAIN_ORDER.index(u['schema']) if u['schema'] in DOMAIN_ORDER else 99,
                                             u['schema'], u['table'], u['column']))
    by_domain = defaultdict(list)
    for u in addable:
        by_domain[u['schema']].append(u)
    head = f"""-- B1（2026-11-30）：status 类列补 CHECK —— 批次 1（有依据的 {len(addable)} 列）
--
-- 生成器：scripts/gen-status-check-constraints.py --write（重跑幂等，勿手改）
--
-- 只收两类有依据的列：
--   ready    表有数据，实测 distinct ⊆ 同 schema 同列名已有约束的值集
--   borrowed 表为空，值集取自同 schema 同列名已有约束（本域既有约定）
-- 未收：data_only（只有现状，会把现状冻结）、no_evidence（无依据，需业务确认）、
--       archive（历史归档表，回填时不该被拦）。分级明细见 --summary。
--
-- 每列都是 ADD ... NOT VALID + VALIDATE：NOT VALID 让加约束只拿 ACCESS EXCLUSIVE 一瞬，
-- VALIDATE 用 SHARE UPDATE EXCLUSIVE 扫存量；值集已确认覆盖存量，校验必过。
-- 注意 NOT VALID 对新写入一样生效——这正是约束的意义，也是"不猜词表"的理由。

"""
    body = []
    for dom in sorted(by_domain, key=lambda d: DOMAIN_ORDER.index(d) if d in DOMAIN_ORDER else 99):
        body.append(f"\n-- ============ {dom}（{len(by_domain[dom])} 列）============\n")
        for u in by_domain[dom]:
            body.append(emit_block(u))
    return head + ''.join(body)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default=os.environ.get('TOPEMS_AUDIT_DSN', 'dbname=topems_prod'))
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--summary', action='store_true')
    ap.add_argument('--domain', default='', help='逗号分隔，只生成这些 schema')
    args = ap.parse_args()

    cat = json.load(open(CATALOG, encoding='utf-8'))
    uncovered, constraints = cat['uncovered'], cat['constraints']
    probed = probe(args.dsn, uncovered)
    buckets = classify(uncovered, constraints, probed)

    order = ['ready', 'borrowed', 'data_only', 'no_evidence', 'unimplemented', 'archive', 'table_missing']
    if args.summary or not args.write:
        print(f'[B1] catalog v{cat.get("catalog_version")} / uncovered {len(uncovered)} 列')
        for k in order:
            doms = defaultdict(int)
            for u in buckets.get(k, []):
                doms[u['schema']] += 1
            top = ', '.join(f'{d}:{n}' for d, n in sorted(doms.items(), key=lambda kv: -kv[1])[:6])
            print(f'  {k:14s} {len(buckets.get(k, [])):4d}  {top}')
        print(f'  → 本轮可生成 {len(buckets["ready"]) + len(buckets["borrowed"])} 列')

    if not args.write:
        return 0

    allow = {d.strip() for d in args.domain.split(',') if d.strip()}
    addable = buckets['ready'] + buckets['borrowed']
    if allow:
        addable = [u for u in addable if u['schema'] in allow]
    if not addable:
        print('[B1] 没有可生成的列', file=sys.stderr)
        return 1

    sql = render(addable)
    with open(MIGRATION, 'w', encoding='utf-8') as fh:
        fh.write(sql)
    print(f'[B1] 已写入 {os.path.relpath(MIGRATION, ROOT)}：{len(addable)} 列')
    return 0


if __name__ == '__main__':
    sys.exit(main())
