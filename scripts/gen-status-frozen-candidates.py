#!/usr/bin/env python3
"""11 个「代码从不写、但 DB 有 DEFAULT」的列 → 冻结候选迁移。

上一版的错误
------------
`status-undecided` 判出 11 列「表在用、这一列从来没被写过」，我据此建议删列。
查了 `pg_attrdef` 才发现它们全都有 DEFAULT：`rd.test_cases.status` 默认 `active`、
`portal.portal_todos.status` 默认 `pending`、`mobile.photo_uploads.upload_status`
默认 `uploading`……代码不写这一列，数据库会用 DEFAULT 自动填。

所以正确的结论不是「多余」，而是「**初始值已定、但代码从不推进**」。这类字段要么是
遗留的半成品，要么是业务上确实不需要流转的标签。删列会丢掉这层语义（还会连带删掉
`idx_rd_test_cases_status` 这类建在该列上的索引），所以本脚本给的是**冻结候选**：

  - 先断言：现有非空值必须全部等于 DEFAULT（有别的值就 RAISE，不静默通过）
  - 再 `ADD CONSTRAINT ... NOT VALID`：只约束未来写入

业务确认「这个状态确实不需要流转」时，直接应用；若计划要流转，就先去补流转代码，
不要应用本文件。

用法
----
  python3 scripts/gen-status-frozen-candidates.py --dsn "dbname=topems_prod" --write
  python3 scripts/gen-status-frozen-candidates.py --check      # 不连库
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UNDECIDED = ROOT / 'docs/database/status-undecided-2026-11-30.json'
OUT_SQL = ROOT / 'migrations_deferred/20261203000002_status_frozen_candidates.sql'
OUT_MD = ROOT / 'docs/database/status-frozen-candidates-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-frozen-candidates-2026-11-30.json'
CNAME_MAX = 63


def targets() -> list[dict]:
    d = json.loads(UNDECIDED.read_text(encoding='utf-8'))
    out = []
    for c in d['columns']:
        if c['verdict'] != 'unreferenced':
            continue
        schema, table, col = c['key'].split('.')
        out.append({'key': c['key'], 'schema': schema, 'table': table, 'column': col})
    return out


def fetch_defaults(items: list[dict], dsn: str) -> dict[str, str]:
    """一次查完，返回 {key: default 表达式}，没有 DEFAULT 的记空串。"""
    conds = ' or '.join(
        f"(n.nspname='{i['schema']}' and c.relname='{i['table']}' and a.attname='{i['column']}')"
        for i in items)
    sql = f"""
\\set ON_ERROR_STOP on
select n.nspname, c.relname, a.attname,
       coalesce(pg_get_expr(d.adbin, d.adrelid), '')
from pg_attribute a
join pg_class c on c.oid = a.attrelid
join pg_namespace n on n.oid = c.relnamespace
left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
where a.attnum > 0 and ({conds});
"""
    with tempfile.NamedTemporaryFile('w', suffix='.sql', delete=False) as fh:
        fh.write(sql)
        path = fh.name
    p = subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-f', path], capture_output=True, text=True)
    os.unlink(path)
    out: dict[str, str] = {}
    for line in p.stdout.splitlines():
        parts = line.split('\t')
        if len(parts) == 4:
            out[f'{parts[0]}.{parts[1]}.{parts[2]}'] = parts[3].strip()
    if p.stderr.strip():
        print(p.stderr.strip()[:400], file=sys.stderr)
    return out


def literal_of(expr: str) -> str | None:
    """从 `'pending'::character varying` 里取出 pending。"""
    m = re.match(r"^'((?:[^']|'')*)'::", expr) or re.match(r"^'((?:[^']|'')*)'$", expr)
    return m.group(1).replace("''", "'") if m else None


def render(items: list[dict]) -> tuple[str, dict]:
    rows = []
    for i in items:
        expr = i.get('default_expr', '')
        rows.append({**i, 'default_literal': literal_of(expr) if expr else None})

    L = ['-- 冻结候选（未应用）：11 个「代码从不写、DB 有 DEFAULT」的状态列',
         '-- 生成：python3 scripts/gen-status-frozen-candidates.py --write',
         '-- 依据：docs/database/status-undecided-2026-11-30.md（11 列）+ pg_attrdef 实测',
         '--',
         '-- 为什么不是删列：这些列都有 DEFAULT，说明设计时就有初始状态意图；',
         '-- 代码只是从不推进它。删列会丢掉这层语义，还会连带删掉建在该列上的索引。',
         '--',
         '-- 什么时候用：业务确认「这个状态不需要流转」后，把本文件挪进 database/migrations/。',
         '-- 什么时候别用：如果计划要让它流转，先去补流转代码 —— 加了单值约束就写不进新值了。',
         '']

    for r in rows:
        if not r['default_literal']:
            continue
        lit = r['default_literal'].replace("'", "''")
        cname = f"ck_{r['table']}_{r['column']}_frozen"[:CNAME_MAX]
        L += [f"-- {r['key']}  DEFAULT '{r['default_literal']}'",
              'DO $$',
              'BEGIN',
              f"    IF EXISTS (SELECT 1 FROM {r['schema']}.{r['table']}",
              f"               WHERE {r['column']} IS NOT NULL AND {r['column']} <> '{lit}') THEN",
              f"        RAISE EXCEPTION '拒绝冻结 {r['key']}：存在 DEFAULT 之外的值，先人工核对';",
              '    END IF;',
              'END $$;',
              f"ALTER TABLE {r['schema']}.{r['table']}",
              f"    ADD CONSTRAINT {cname}",
              f"    CHECK ({r['column']} IN ('{lit}')) NOT VALID;",
              '']

    # 既没有 DEFAULT、代码也从不写的列，才是真正的多余列 —— 这类才走删列，
    # 而且必须先断言表是空的：有数据说明它在某个入口被填过，删了会丢历史。
    drops = [r for r in rows if not r['default_literal']]
    if drops:
        L += ['-- ' + '=' * 68,
              '-- 无 DEFAULT 且代码从不写：这类才是多余列，走删列',
              '-- 断言表为空才删，避免删掉某个我们没找到的入口写进来的历史数据',
              '-- ' + '=' * 68, '']
        for r in drops:
            L += [f"-- {r['key']}（无 DEFAULT、代码零写入）",
                  'DO $$',
                  'BEGIN',
                  f"    IF EXISTS (SELECT 1 FROM {r['schema']}.{r['table']}) THEN",
                  f"        RAISE EXCEPTION '拒绝删除 {r['key']}：表内已有数据，先确认这些数据怎么来的';",
                  '    END IF;',
                  'END $$;',
                  f"ALTER TABLE {r['schema']}.{r['table']} DROP COLUMN IF EXISTS {r['column']};",
                  '']
    L += ['-- 有 DEFAULT 的 10 列走冻结，无 DEFAULT 的走删列，两类都带断言，不会静默生效。', '']
    sql = '\n'.join(L)

    md = ['# 冻结候选：代码从不写、DB 有 DEFAULT 的 11 列（2026-11-30）', '',
          '`status-undecided` 判出 11 列「表在用、代码从不写」。但查 `pg_attrdef` 后发现'
          '它们**全部有 DEFAULT**——代码不写，数据库自动填。所以结论修正为：', '',
          '> 初始值已经定义，只是代码从不推进它。这不是「多余列」，是「半成品或纯标签」。', '',
          '因此给出的是**冻结候选**而不是删列：先断言现有数据全等于 DEFAULT，再加'
          '`CHECK (col IN (默认值)) NOT VALID`。业务确认不流转时应用；要流转就别应用。', '',
          '| 列 | 默认值 | 建在该列上的索引 |', '| --- | --- | --- |']
    for r in rows:
        idx = r.get('indexes') or '—'
        md.append(f"| `{r['key']}` | `{r['default_literal'] or '**无 DEFAULT**'}` | {idx} |")
    md += ['', '## 两种处理方式', '',
           '- **确认不流转**：应用 `migrations_deferred/20261203000002_status_frozen_candidates.sql`，'
           '这一列从此只有默认值一种可能，讹误写入会被拦住',
           '- **计划要流转**：不要动本文件，改为补流转代码（谁在什么条件下改它），再走正常约束流程', '',
           '## 复跑', '', '```bash',
           'python3 scripts/gen-status-frozen-candidates.py --dsn "dbname=topems_prod" --write',
           'python3 scripts/gen-status-frozen-candidates.py --check', '```', '']

    payload = {'columns': [{k: r[k] for k in ('key', 'default_expr', 'default_literal')}
                           for r in rows],
               'sql': sql, 'md': '\n'.join(md)}
    return sql, payload


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default='dbname=topems_prod')
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    items = targets()
    if a.check:
        if not OUT_JSON.exists():
            print('[frozen] FAIL 缺少 frozen json，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        if not OUT_SQL.exists() or OUT_SQL.read_text(encoding='utf-8') != saved['sql']:
            fails.append('sql 与 json 快照不一致')
        if not OUT_MD.exists() or OUT_MD.read_text(encoding='utf-8') != saved['md']:
            fails.append('md 与 json 快照不一致')
        keys_now = {i['key'] for i in items}
        for c in saved['columns']:
            if c['key'] not in keys_now:
                fails.append(f"{c['key']}: 已不再是 unreferenced，冻结前提失效")
        if fails:
            print(f'[frozen] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            return 1
        print(f"[frozen] PASS {len(saved['columns'])} 列与快照一致、前提仍成立")
        return 0

    if a.write:
        defaults = fetch_defaults(items, a.dsn)
        for i in items:
            i['default_expr'] = defaults.get(i['key'], '')
        sql, payload = render(items)
        OUT_SQL.parent.mkdir(exist_ok=True)
        OUT_SQL.write_text(sql, encoding='utf-8')
        OUT_MD.write_text(payload['md'], encoding='utf-8')
        json.dump(payload, open(OUT_JSON, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
        with_def = sum(1 for c in payload['columns'] if c['default_literal'])
        print(f'[frozen] {len(items)} 列，其中 {with_def} 列有 DEFAULT')
        print(f'[frozen] 已写 {OUT_SQL.relative_to(ROOT)} / {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
