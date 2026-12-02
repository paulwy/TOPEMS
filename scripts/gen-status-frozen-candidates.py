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

判定能不能冻结，不看列名，看**这张表有没有画生命周期**：如果表里存在
`started_at` / `completed_at` / `actual_start_date` / `execution_time_ms` /
`upload_progress` / `uploaded_at` / `error_message` / `result_data` 这类**过程痕迹列**，
说明设计上这一列本来就要流转，`pending` / `uploading` 只是起点。这种列冻结就是
把「本该流转、代码没写」固化成契约，绝不能加单值约束。

  - 无过程痕迹列 → `terminal`：配置/字典实体的启用态，`active` 就是终点，可冻结
  - 有过程痕迹列 → `transient`：任务/工单/上传实例，默认值是起点，必须补流转代码
  - 有过程痕迹列且默认值本身是完成态 → `misdefault`：默认值设反了，先改默认值

业务只需对 `terminal` 那几列签字；`transient` 不用签字，它本来就是待实现的代码活。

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

# 过程痕迹列：出现这些列说明该表的 status 是生命周期状态，默认值只是起点。
# 除了时间戳，还包括「异步任务产出物」——比如 embedding / embedding_model
# 只有向量化跑完才会被填，存在它们就说明 embedding_status 是要推进的进度标记。
PROCESS_MARKERS = {
    'execution_time_ms', 'duration_ms', 'upload_progress',
    'error_message', 'result_data', 'result_geometry', 'conclusion',
    'embedding', 'embedding_model',
}
# 审计列不算过程痕迹：每张表都有，不能据此认定它画了生命周期。
AUDIT_COLS = {
    'created_at', 'updated_at', 'deleted_at', 'created_date', 'updated_date', 'deleted_at_date',
    'created_by', 'updated_by', 'deleted_by', 'created_on', 'updated_on', 'deleted_on',
    'created_time', 'updated_time',
}


def is_process_marker(col: str) -> bool:
    """`write_off_date` / `completed_at` / `uploaded_at` 这类是过程痕迹；
    `created_at` / `updated_by` 这类审计列不是。"""
    if col in AUDIT_COLS:
        return False
    if col in PROCESS_MARKERS:
        return True
    return col.endswith(('_at', '_date')) or col.endswith('_by')
# 完成态字面：若 status 的默认值落在这些词上、而表又画了生命周期，说明默认值设反了。
# 已落地的冻结（迁移号 → 列）：这些列不再在候选文件里重复生成语句，
# 候选文件只保留尚未签字的部分，避免被二次应用时因约束已存在而报错。
APPLIED = {
    '20261202000015': [
        'rd.test_cases.status',
        'gis.factory_maps.status',
        'lims.qa_lab_processes.status',
        'lims.qa_lims_analytes.status',
    ],
}
APPLIED_KEYS = {k for v in APPLIED.values() for k in v}

DONE_LITERALS = {'completed', 'complete', 'success', 'succeeded', 'finished', 'done'}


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


def fetch_table_columns(items: list[dict], dsn: str) -> dict[str, set[str]]:
    """一次查完目标表的全部列名，用来判定这张表有没有画生命周期。"""
    pairs = sorted({(i['schema'], i['table']) for i in items})
    conds = ' or '.join(f"(n.nspname='{s}' and c.relname='{t}')" for s, t in pairs)
    sql = f"""
\\set ON_ERROR_STOP on
select n.nspname, c.relname, a.attname
from pg_attribute a
join pg_class c on c.oid = a.attrelid
join pg_namespace n on n.oid = c.relnamespace
where a.attnum > 0 and not a.attisdropped and ({conds});
"""
    with tempfile.NamedTemporaryFile('w', suffix='.sql', delete=False) as fh:
        fh.write(sql)
        path = fh.name
    p = subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-f', path], capture_output=True, text=True)
    os.unlink(path)
    out: dict[str, set[str]] = {}
    for line in p.stdout.splitlines():
        parts = line.split('\t')
        if len(parts) == 3:
            out.setdefault(f'{parts[0]}.{parts[1]}', set()).add(parts[2])
    if p.stderr.strip():
        print(p.stderr.strip()[:400], file=sys.stderr)
    return out


def classify_semantics(item: dict, table_cols: dict[str, set[str]]) -> tuple[str, str]:
    """terminal 可冻结；transient / misdefault 不能冻结；no_default 可删列。"""
    cols = table_cols.get(f"{item['schema']}.{item['table']}", set())
    hits = sorted(c for c in cols if is_process_marker(c))
    lit = item.get('default_literal')
    if not hits:
        if not lit:
            return 'no_default', '无 DEFAULT、表内无过程痕迹列、代码零写入，可删列'
        return 'terminal', '表内无过程痕迹列（配置/字典实体的启用态）'
    why = f"表内存在过程痕迹列 {', '.join(hits[:4])}{'…' if len(hits) > 4 else ''}"
    if not lit:
        return 'transient', why + "，且该列无 DEFAULT（连起点都没定义），先补 DEFAULT 再谈流转"
    if lit.lower() in DONE_LITERALS:
        return 'misdefault', why + f"，但默认值是完成态 '{lit}'，默认值设反了"
    return 'transient', why + f"，默认值 '{lit}' 只是起点"


def literal_of(expr: str) -> str | None:
    """从 `'pending'::character varying` 里取出 pending。"""
    m = re.match(r"^'((?:[^']|'')*)'::", expr) or re.match(r"^'((?:[^']|'')*)'$", expr)
    return m.group(1).replace("''", "'") if m else None


def render(items: list[dict], table_cols: dict[str, set[str]] | None = None) -> tuple[str, dict]:
    rows = []
    for i in items:
        expr = i.get('default_expr', '')
        rows.append({**i, 'default_literal': literal_of(expr) if expr else None})
    if table_cols is not None:  # --check 走的是 json 快照里的 semantics；--write 时实查表列重新判定
        for r in rows:
            r['semantics'], r['semantics_why'] = classify_semantics(r, table_cols)

    L = ['-- 冻结候选（未应用）：代码从不写、DB 有 DEFAULT 的状态列',
         '-- 生成：python3 scripts/gen-status-frozen-candidates.py --write',
         '-- 依据：docs/database/status-undecided-2026-11-30.md（11 列）+ pg_attrdef 实测',
         '--',
         '-- 本文件只含 terminal 列：表里没有任何过程痕迹列，这一列只是「配置是否生效」，',
         '-- 默认值就是终点，加单值约束不会挡住任何本该发生的流转。',
         '-- transient / misdefault 列不在此文件产生语句，见 md 第二节。',
         '--',
         '-- 什么时候用：把本文件挪进 database/migrations/ 并按账本版本号应用。',
         '-- 什么时候别用：业务改口要让它流转，就先补流转代码、反过来删掉这个约束。',
         '']

    for r in rows:
        if not r['default_literal'] or r.get('semantics') != 'terminal':
            continue
        if r['key'] in APPLIED_KEYS:
            L += [f"-- {r['key']}  已于 20261202000015 应用单值约束，此处不再重复生成", '']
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
    drops = [r for r in rows if r.get('semantics') == 'no_default']
    blocked = [r for r in rows if r.get('semantics') in ('transient', 'misdefault')]
    if blocked:
        L += ['-- ' + '=' * 68,
              '-- 以下列有 DEFAULT，但表里画了生命周期：默认值只是起点，不能冻结',
              '-- 加了单值约束就再也写不进推进值，等于把「流转没写」固化成契约。',
              '-- 这些列不进本文件，改列在 md 的「必须补流转代码」段。',
              '-- ' + '=' * 68]
        for r in blocked:
            L.append(f"-- {'不冻结' if r['semantics'] == 'transient' else '默认值错位'}  {r['key']}  "
                     f"DEFAULT {r['default_literal'] and chr(39) + r['default_literal'] + chr(39) or '（无）'}  "
                     f"<- {r['semantics_why']}")
        L.append('')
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
    L += ['-- terminal 列走冻结，无 DEFAULT 的走删列，两类都带断言，不会静默生效；',
          '-- transient / misdefault 列不产生任何语句，见 md 第二节。', '']
    sql = '\n'.join(L)

    term = [r for r in rows if r['default_literal'] and r.get('semantics') == 'terminal']
    rest = [r for r in rows if r.get('semantics') in ('transient', 'misdefault')]
    md = ['# 冻结候选：代码从不写、DB 有 DEFAULT 的 11 列（2026-11-30）', '',
          '`status-undecided` 判出 11 列「表在用、代码从不写」。查 `pg_attrdef` 后发现'
          '其中 10 列有 DEFAULT——代码不写，数据库自动填。所以结论修正为：', '',
          '> 初始值已经定义，只是代码从不推进它。这不是「多余列」，是「半成品或纯标签」。', '',
          '但「有 DEFAULT」还不够说明能不能冻结。真正的判据是**这张表有没有画生命周期**：'
          '列清单里若有 `started_at`、`completed_at`、`actual_start_date`、`execution_time_ms`、'
          '`upload_progress`、`error_message` 这类过程痕迹列，说明这一列本来就要流转，'
          '默认值只是起点。给这种列加单值约束，等于把「流转没写」固化成数据库契约。', '',
          '## 一、可冻结（terminal）：业务签字即可应用', '',
          '判据是**表内没有任何过程痕迹列**——这一列只记录「这条配置是否生效」，没有推进语义。', '',
          '| 列 | 默认值 | 状态 |', '| --- | --- | --- |']
    for r in term:
        state = '已应用 `20261202000015`' if r['key'] in APPLIED_KEYS else '待签字'
        md.append(f"| `{r['key']}` | `{r['default_literal']}` | {state} |")
    md += ['', '「已应用」的列此后只有默认值一种可能，讹误写入会被拦住（`NOT VALID` 只约束新写入）；'
           '「待签字」的列确认不需要流转后，按同样方式单独提交迁移。', '']
    md += ['## 二、不能冻结，待补流转代码', '']
    if rest:
        md += ['这些表的列清单里**已经有过程痕迹列**，设计时就画了生命周期；`status` 的默认值只是起点，'
               '代码本该推进它却从不写。加单值约束就再也写不进推进值，所以本文件绝不包含它们。', '',
               '| 列 | 默认值 | 过程痕迹列（证据） | 判定 |', '| --- | --- | --- | --- |']
        for r in rest:
            dv = f"`{r['default_literal']}`" if r['default_literal'] else '**无 DEFAULT**'
            md.append(f"| `{r['key']}` | {dv} | {r['semantics_why']} | {r['semantics']} |")
        md += ['', '落地前要补：谁在什么条件下把这一列改到什么值。`misdefault` 那列还要先把 DEFAULT '
               '改成起点值——它现在默认「已完成」，等于任务一创建就宣告结束。', '']
    else:
        md += ['本轮无此类列。', '']
    md += ['## 三、无 DEFAULT 且代码从不写：删列', '']
    if drops:
        for r in drops:
            md.append(f"- `{r['key']}`：既无 DEFAULT 又零写入，断言表为空后 `DROP COLUMN`")
    else:
        md.append('- 本轮无此类列')
    md += ['', '## 复跑', '', '```bash',
           'python3 scripts/gen-status-frozen-candidates.py --dsn "dbname=topems_prod" --write',
           'python3 scripts/gen-status-frozen-candidates.py --check', '```', '']

    payload = {'columns': [{k: r.get(k) for k in ('key', 'default_expr', 'default_literal',
                                                  'semantics', 'semantics_why')}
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
        sql_text = saved['sql']
        for c in saved['columns']:
            sc, tb, cl = c['key'].split('.')
            cn = f'ck_{tb}_{cl}_frozen'[:CNAME_MAX]
            if c.get('semantics') == 'no_default':
                continue
            if (c.get('semantics') == 'terminal' and cn not in sql_text
                    and c['key'] not in APPLIED_KEYS):
                fails.append(f"{c['key']}: 判为 terminal 但 SQL 里没有它的约束")
            if c.get('semantics') in ('transient', 'misdefault') and cn in sql_text:
                fails.append(f"{c['key']}: 判为 {c['semantics']} 却出现在 SQL 里，会固化未实现的流转")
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
        table_cols = fetch_table_columns(items, a.dsn)
        sql, payload = render(items, table_cols)
        OUT_SQL.parent.mkdir(exist_ok=True)
        OUT_SQL.write_text(sql, encoding='utf-8')
        OUT_MD.write_text(payload['md'], encoding='utf-8')
        json.dump(payload, open(OUT_JSON, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
        by: dict[str, int] = {}
        for c in payload['columns']:
            k = c.get('semantics') or 'no_default'
            by[k] = by.get(k, 0) + 1
        print(f"[frozen] {len(items)} 列，分类 {by}")
        print(f'[frozen] 已写 {OUT_SQL.relative_to(ROOT)} / {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
