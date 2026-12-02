#!/usr/bin/env python3
"""B1 补证第六轮：同名列既有约束传播。

第五轮之前，`no_evidence` 里那 97 列的证据都挖在代码侧（`*_status.rs` 的 DB_VALUES、
OpenAPI、DTO、页面）。这批列剩下的共同点是：值来自绑定参数（`SET status = $1`、
`status = ANY($2::text[])`），代码里根本没有字面量。

但它们不是完全没有参照。库里已经有 120 条 `ck_*` 约束，其中 94 条是
`(col)::text = ANY (ARRAY['a','b',...])` 这种枚举形态。同一列名在别的表定过词表，
对「同业务对象的父子表」「同域配置表」就是有效参照。

本脚本把这种参照显式化，并分三档：

  - inherit_fk   子表这一列有外键指向父表，父表同名列有词表 → 强证据，可直接成候选
  - inherit_name 无外键，但同 schema 同列名的表词表完全一致 → 旁证，需业务确认后成候选
  - conflict     同名列表之间词表不一致 → 不能继承，列出各自词表供人裁决
  - none         找不到任何同名列参照 → 仍需业务从零给口径

用法
----
  python3 scripts/audit-status-sibling-vocabulary.py --dsn "dbname=topems_prod" --write
  python3 scripts/audit-status-sibling-vocabulary.py --check      # 不连库
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
CANDIDATES = ROOT / 'migrations_deferred/20261203000001_status_check_candidates.sql'
FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
OUT_JSON = ROOT / 'docs/database/status-sibling-vocabulary-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-sibling-vocabulary-2026-11-30.md'

# `(status)::text = ANY (ARRAY['active'::character varying, 'inactive'::text])`
ARRAY_RE = re.compile(r"ARRAY\[(.*?)\]", re.S)
LIT_RE = re.compile(r"'((?:[^']|'')*)'")
# 只把这些列名当成「同名列参照」的目标：纯业务无关的列（如 kind/type）不参与。
TARGET_SUFFIX = ('status', 'state')


def load_targets() -> list[dict]:
    """E1 + E2 里非 portal 的列（portal 那 35 列已归 unimplemented，不挖）。"""
    d = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    out: list[dict] = []
    for bucket in ('E2_table_unused', 'E1_table_live_column_unused'):
        for r in d[bucket]:
            if r['schema'] == 'portal':
                continue
            if not r['column'].endswith(TARGET_SUFFIX):
                continue
            out.append({'key': r['key'], 'schema': r['schema'],
                        'table': r['table'], 'column': r['column']})
    return out


def run_sql(sql: str, dsn: str) -> list[list[str]]:
    p = subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-c', sql],
                       capture_output=True, text=True)
    if p.returncode != 0:
        print(p.stderr.strip()[:600], file=sys.stderr)
        raise SystemExit(1)
    return [ln.split('\t') for ln in p.stdout.splitlines() if ln.strip()]


def parse_values(defn: str) -> list[str] | None:
    """从约束定义里取枚举字面量；取不到（>=、BETWEEN 之类）返回 None。"""
    m = ARRAY_RE.search(defn)
    if not m:
        return None
    vals = [v.replace("''", "'") for v in LIT_RE.findall(m.group(1))]
    return sorted(set(vals)) if vals else None


def collect_constraints(dsn: str) -> dict[tuple[str, str, str], list[str]]:
    rows = run_sql(
        "select n.nspname, c.relname, a.attname, pg_get_constraintdef(k.oid) "
        "from pg_constraint k "
        "join pg_class c on c.oid = k.conrelid "
        "join pg_namespace n on n.oid = c.relnamespace "
        "join pg_attribute a on a.attrelid = c.oid and a.attnum = k.conkey[1] "
        "where k.contype = 'c' and k.conname like 'ck\\_%' "
        "and array_length(k.conkey, 1) = 1", dsn)
    out: dict[tuple[str, str, str], list[str]] = {}
    for r in rows:
        if len(r) != 4:
            continue
        vals = parse_values(r[3])
        if vals:
            out[(r[0], r[1], r[2])] = vals
    return out


def collect_fk_parents(dsn: str) -> dict[tuple[str, str, str], str]:
    """子表列 → 父表名（同一 schema 内）。只取单列外键。"""
    rows = run_sql(
        "select ns.nspname, cs.relname, a.attname, cp.relname "
        "from pg_constraint k "
        "join pg_class cs on cs.oid = k.conrelid "
        "join pg_class cp on cp.oid = k.confrelid "
        "join pg_namespace ns on ns.oid = cs.relnamespace "
        "join pg_attribute a on a.attrelid = cs.oid and a.attnum = k.conkey[1] "
        "where k.contype = 'f' and array_length(k.conkey, 1) = 1", dsn)
    return {(r[0], r[1], r[2]): r[3] for r in rows if len(r) == 4}


def norm_table(tb: str) -> str:
    """`lims_inspection_records` / `inspection_records` / `qa_lims_inspection_records`
    是同一个业务对象的不同写法，归一到主体词。"""
    t = re.sub(r'^(qa_)?(lims_)?', '', tb)
    t = re.sub(r'^core_', '', t)
    t = re.sub(r'(_items|_records|_logs|_details)$', '', t)
    t = re.sub(r's$', '', t)
    return t


def load_known_vocab() -> dict[tuple[str, str], list[dict]]:
    """已确认词表池：(schema, column) → [{table, values, src}]。
    来源是 A/C 级补证，以及已经生成好的候选 SQL。池子只用于「同主体」比对。"""
    pool: dict[tuple[str, str], list[dict]] = {}
    ev = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    for bucket, src in (('A_confirmed', 'evidence'), ('C_single', 'evidence')):
        for r in ev[bucket]:
            vals = next((e.get('values') for e in r.get('evidence', []) if e.get('values')), None)
            if vals:
                pool.setdefault((r['schema'], r['column']), []).append(
                    {'table': r['table'], 'values': sorted(vals), 'src': src})
    # 候选 SQL 里已定型的词表也算已知
    if CANDIDATES.exists():
        for m in re.finditer(r"--\s*([\w.]+)\s+DEFAULT", CANDIDATES.read_text(encoding='utf-8')):
            pass  # 候选由证据 json 驱动，这里不重复解析
    return pool


def load_flow_vocab() -> dict[str, dict]:
    """流转设计里有真实状态机的列：值集（字面量 ∪ 迁移边目标）至少 2 个、且存在迁移边。
    单值 / 无边的不算——那只是「写死了一个初始值」，词表仍然开放。"""
    if not FLOW.exists():
        return {}
    d = json.loads(FLOW.read_text(encoding='utf-8'))
    out: dict[str, dict] = {}
    for c in d.get('columns', []):
        vals = set(c.get('values') or [])
        targets = {e.get('to') for e in (c.get('edges') or []) if e.get('to')}
        vals |= targets
        edges = c.get('edges') or []
        if len(vals) >= 2 and edges:
            out[c['key']] = {'values': sorted(vals), 'edges': len(edges),
                             'fns': sorted({e.get('fn') for e in edges if e.get('fn')})}
    return out


def build(targets: list[dict], cons: dict, fks: dict) -> list[dict]:
    # 列名 → [(schema, table, values)]
    by_name: dict[str, list[dict]] = {}
    for (sc, tb, cl), vals in cons.items():
        by_name.setdefault(cl, []).append({'schema': sc, 'table': tb, 'values': vals})
    # 已确认词表池（A/C 级）：(schema, column) → 条目
    pool = load_known_vocab()
    flow = load_flow_vocab()

    out = []
    for t in targets:
        cands = [c for c in by_name.get(t['column'], [])
                 if not (c['schema'] == t['schema'] and c['table'] == t['table'])]
        rec = {**t, 'siblings': cands}

        # 1) 外键父表同名列 → 强证据
        parent = fks.get((t['schema'], t['table'], t['column']))
        fk_hit = next((c for c in cands
                       if c['schema'] == t['schema'] and c['table'] == parent), None)

        same_schema = [c for c in cands if c['schema'] == t['schema']]
        # 已确认词表池里同 schema 的同名列，且表主体词一致才算数；
        # 裸 status 完全不靠同名列继承（各表业务语义差别太大）。
        known = [k for k in pool.get((t['schema'], t['column']), [])
                 if norm_table(k['table']) == norm_table(t['table'])
                 or t['table'].startswith(norm_table(k['table']) + '_')]
        known_sets = {tuple(k['values']) for k in known}
        pools = {tuple(c['values']) for c in same_schema}
        if t['column'] in ('status', 'state'):
            pools = set()  # 裸 status 不接受同名列旁证

        if fk_hit:
            rec['verdict'] = 'inherit_fk'
            rec['values'] = fk_hit['values']
            rec['why'] = f"外键指向 {t['schema']}.{parent}，该表同名列已有词表"
        elif t['key'] in flow:
            rec['verdict'] = 'upgrade_flow'
            rec['values'] = flow[t['key']]['values']
            rec['why'] = (f"流转设计里已抽出 {flow[t['key']]['edges']} 条迁移边"
                          f"（{', '.join(flow[t['key']]['fns'][:3])}），值集 {len(flow[t['key']]['values'])} 个")
        elif len(known_sets) == 1 and known:
            rec['verdict'] = 'inherit_subject'
            rec['values'] = known[0]['values']
            rec['why'] = (f"同主体词的表 {known[0]['table']} 已确认词表"
                          f"（来源 {known[0]['src']}）")
        elif len(known_sets) > 1:
            rec['verdict'] = 'conflict'
            rec['values'] = None
            rec['why'] = (f"同主体词的表有 {len(known_sets)} 种不同词表，"
                          f"不能直接继承")
        elif len(pools) == 1 and same_schema:
            rec['verdict'] = 'inherit_name'
            rec['values'] = same_schema[0]['values']
            rec['why'] = (f"同 schema 内 {len(same_schema)} 张表的同名列词表完全一致"
                          f"（{', '.join(c['table'] for c in same_schema[:3])}…）")
        elif len(pools) > 1:
            rec['verdict'] = 'conflict'
            rec['values'] = None
            rec['why'] = (f"同 schema 内同名列有 {len(pools)} 种不同词表，"
                          f"不能互相继承")
        else:
            rec['verdict'] = 'none'
            rec['values'] = None
            rec['why'] = '同 schema 内没有同名列的既有约束可比对'
        out.append(rec)
    return out


def render(rows: list[dict]) -> tuple[str, str]:
    buckets = {'inherit_fk': [], 'inherit_subject': [], 'upgrade_flow': [],
               'inherit_name': [], 'conflict': [], 'none': []}
    for r in rows:
        buckets[r['verdict']].append(r)

    md = ['# 同名列既有约束传播：67 列的最后一层证据（2026-11-30）', '',
          '这批列的值都来自绑定参数（`SET status = $1`、`status = ANY($2::text[])`），'
          '代码里没有字面量可挖。但库里已有 120 条 `ck_*` 约束，其中 94 条是枚举形态——'
          '同名列在别的表定过词表，对父子表、同域配置表就是有效参照。', '',
          f'## 一、强证据（inherit_fk）：{len(buckets["inherit_fk"])} 列', '',
          '子表这一列有外键指向父表，父表同名列已有词表。同一条业务链上的枚举必然一致，'
          '可以直接成候选。', '']
    if buckets['inherit_fk']:
        md += ['| 列 | 继承词表 | 依据 |', '| --- | --- | --- |']
        for r in buckets['inherit_fk']:
            md.append(f"| `{r['key']}` | `{', '.join(r['values'])}` | {r['why']} |")
    else:
        md += ['本轮无此类列。']

    md += ['', f'## 二、同主体已确认词表（inherit_subject）：{len(buckets["inherit_subject"])} 列', '',
           '同一业务对象在不同前缀下有多张表（如 `lims_inspection_records` 与 `inspection_records`），'
           '其中一张已经有 A/C 级确认的词表，另一张可以继承。', '']
    if buckets['inherit_subject']:
        md += ['| 列 | 继承词表 | 依据 |', '| --- | --- | --- |']
        for r in buckets['inherit_subject']:
            md.append(f"| `{r['key']}` | `{', '.join(r['values'])}` | {r['why']} |")
    else:
        md += ['本轮无此类列。']

    md += ['', f'## 三、可升格成候选（upgrade_flow）：{len(buckets["upgrade_flow"])} 列', '',
           '流转设计已经从代码里抽出真实的迁移边（谁在什么函数里把 status 改成什么值），'
           '值集至少 2 个。这类列可以直接生成 `NOT VALID` 约束候选，业务只需签字确认词表完整。', '']
    if buckets['upgrade_flow']:
        md += ['| 列 | 词表 | 状态机 |', '| --- | --- | --- |']
        for r in buckets['upgrade_flow']:
            md.append(f"| `{r['key']}` | `{', '.join(r['values'])}` | {r['why']} |")
    else:
        md += ['本轮无此类列。']

    md += ['', f'## 四、旁证（inherit_name）：{len(buckets["inherit_name"])} 列', '',
           '没有外键，但同 schema 内若干张表的同名列词表完全一致。这是旁证：'
           '说明该域里这个词表已经形成事实标准，但仍需业务点头才能写进 DDL。', '']
    if buckets['inherit_name']:
        md += ['| 列 | 参照词表 | 依据 |', '| --- | --- | --- |']
        for r in buckets['inherit_name']:
            md.append(f"| `{r['key']}` | `{', '.join(r['values'])}` | {r['why']} |")
    else:
        md += ['本轮无此类列。']

    md += ['', f'## 五、冲突（conflict）：{len(buckets["conflict"])} 列', '',
           '同 schema 内同名列存在多种词表。这不是数据缺陷，是各表业务语义确实不同，'
           '只能逐表定。', '']
    if buckets['conflict']:
        for r in buckets['conflict']:
            md.append(f"- `{r['key']}`：{r['why']}")
            for c in r['siblings'][:6]:
                md.append(f"  - `{c['schema']}.{c['table']}`：`{', '.join(c['values'])}`")
    else:
        md += ['本轮无此类列。']

    md += ['', f'## 六、仍无参照（none）：{len(buckets["none"])} 列', '',
           '同 schema 内找不到任何同名列的既有约束。这部分只能业务从零给口径。', '']
    if buckets['none']:
        md += ['| 列 | 说明 |', '| --- | --- |']
        for r in buckets['none']:
            md.append(f"| `{r['key']}` | {r['why']} |")
    else:
        md += ['本轮无此类列。']

    md += ['', '## 复跑', '', '```bash',
           'python3 scripts/audit-status-sibling-vocabulary.py --dsn "dbname=topems_prod" --write',
           'python3 scripts/audit-status-sibling-vocabulary.py --check', '```', '']
    return '\n'.join(md), json.dumps({'rows': rows}, ensure_ascii=False, indent=1)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default='dbname=topems_prod')
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    targets = load_targets()
    if a.check:
        if not OUT_JSON.exists():
            print('[sibling] FAIL 缺少快照，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        if not OUT_MD.exists() or OUT_MD.read_text(encoding='utf-8') != saved['md']:
            fails.append('md 与 json 快照不一致')
        saved_keys = {r['key'] for r in saved['rows']}
        now_keys = {t['key'] for t in targets}
        for k in sorted(saved_keys - now_keys):
            fails.append(f'{k}: 已不在待挖清单里（可能已补上证据或表已清理）')
        if fails:
            print(f'[sibling] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            return 1
        by = {}
        for r in saved['rows']:
            by[r['verdict']] = by.get(r['verdict'], 0) + 1
        print(f"[sibling] PASS {len(saved['rows'])} 列，分类 {by}")
        return 0

    if a.write:
        cons = collect_constraints(a.dsn)
        fks = collect_fk_parents(a.dsn)
        rows = build(targets, cons, fks)
        md, _ = render(rows)
        by: dict[str, int] = {}
        for r in rows:
            by[r['verdict']] = by.get(r['verdict'], 0) + 1
        OUT_JSON.write_text(json.dumps({'rows': rows, 'md': md},
                                       ensure_ascii=False, indent=1), encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        print(f'[sibling] {len(rows)} 列，分类 {by}')
        print(f'[sibling] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
