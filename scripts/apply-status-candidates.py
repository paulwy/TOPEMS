#!/usr/bin/env python3
"""把候选迁移里「已经有代码口径、表里又没有数据」的那一批真正落地。

为什么要分批而不是一次性挪进 database/migrations/
--------------------------------------------------
`migrations_deferred/20261203000001_status_check_candidates.sql` 的 42 列证据强度不同：
A 段是模块头声明的唯一值源（`DB_VALUES`），C 段只有单源线索，S 段是从流转边反推的。
把 C/S 一起上，等于用弱证据给未来写入设闸门——业务写第一个合法新状态就被拒。

  A 批（20261202000016）  A 段 15 列：模块头声明唯一值源
  B 批（20261202000017）  D 段 + C 段中依据落在 `*_status.rs` / `DB_VALUES` 的列：
                          和 A 批同级，只是 evidence 把它们归错了档（C 段「单源线索」
                          没识别出 where 就是模块常量）

两批都要求「表里 0 行」：空表上加 NOT VALID 再 VALIDATE 没有历史数据风险，
若哪天业务要补新值，报错是可见的、删约束即可。

用法
----
  python3 scripts/apply-status-candidates.py --batch B --write-migration
  python3 scripts/apply-status-candidates.py --batch B --check
  python3 scripts/apply-status-candidates.py --batch B --apply --anchor 20261202000016
  python3 scripts/apply-status-candidates.py --batch B --verify
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CAND_SQL = ROOT / 'migrations_deferred/20261203000001_status_check_candidates.sql'
CLOSURE = ROOT / 'docs/database/status-flow-closure-2026-11-30.json'

BATCHES = {
    'A': {'version': '20261202000016'},
    'B': {'version': '20261202000017'},
    # C 批不是候选草稿里的某一段：它来自流转边的「闭合性」审计 ——
    # 值集本身是推出来的，但生产代码里出现的每个值都在集合内，且不是纯 tests/ 推的。
    'C': {'version': '20261202000018', 'source': 'closure'},
    # D 批：S 段里的「继承」列 —— 明细行状态跟主单同词表，主单已落地且代码从不同步写
    # 明细状态（只读），表 0 行，属于纯保险，不需要再逐行签字。
    'D': {'version': '20261202000019', 'source': 'sibling'},
}

CANDS_MD = ROOT / 'docs/database/status-check-candidates-2026-11-30.md'
SIBLING_ROW = re.compile(
    r"^\|\s*\d+\s*\|\s*`([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)`\s*\|\s*(.+?)\s*\|\s*其他\s*\|", re.M)

ALTER = re.compile(
    r'ALTER TABLE ([a-z_]+\.[a-z_0-9]+)\s+ADD CONSTRAINT (\w+)\s+CHECK \((.*?)\) NOT VALID;', re.S)
COL_LINE = re.compile(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←\s*(.+)$', re.M)


def parse_sections() -> dict[str, list[dict]]:
    """按 `-- A 级` / `-- C 级` 这类分隔注释切段，抽出每列的 ALTER 骨架。"""
    text = CAND_SQL.read_text(encoding='utf-8')
    marks = [(m.group(1), m.start()) for m in re.finditer(r'^-- ([A-Z]) 级', text, re.M)]
    out: dict[str, list[dict]] = {}
    for i, (tag, start) in enumerate(marks):
        end = marks[i + 1][1] if i + 1 < len(marks) else len(text)
        seg = text[start:end]
        cols = []
        for m in ALTER.finditer(seg):
            table, cname, expr = m.group(1), m.group(2), m.group(3).strip()
            # 一张表可能有多个状态列，必须取这个 ALTER 之前「最近」的那条列注释，
            # 不能按表名 search —— 那样同表三列会全指到第一条。
            before = seg[:m.start()]
            keys = list(COL_LINE.finditer(before))
            if not keys:
                continue
            k = keys[-1]
            cols.append({'key': k.group(1), 'table': table, 'cname': cname,
                         'expr': ' '.join(expr.split()), 'src': k.group(2).strip()})
        out[tag] = cols
    return out


def cname(table: str, column: str) -> str:
    return f"ck_{table.split('.')[-1]}_{column}_sc"[:63]


def from_closure() -> list[dict]:
    if not CLOSURE.exists():
        return []
    out = []
    for r in json.loads(CLOSURE.read_text(encoding='utf-8')).get('rows', []):
        if not r.get('closed'):
            continue
        table = f"{r['schema']}.{r['table']}"
        vals = ', '.join("'" + v.replace("'", "''") + "'" for v in r['allowed'])
        out.append({'key': r['key'], 'table': table, 'cname': cname(table, r['column']),
                    'expr': f"{r['column']} IN ({vals})",
                    'src': f"status-flow-closure（生产写读闭合，{r['owner']}）"})
    return out


def from_sibling() -> list[dict]:
    """取候选清单里标「其他」（同主体继承）的列，值集照抄主单。"""
    if not CANDS_MD.exists():
        return []
    out = []
    for m in SIBLING_ROW.finditer(CANDS_MD.read_text(encoding='utf-8')):
        key, raw = m.group(1), m.group(2)
        schema, table, column = key.split('.')
        values = re.findall(r"`([a-z_0-9]+)`", raw)
        if not values:
            continue
        full = f'{schema}.{table}'
        q = ', '.join("'" + v + "'" for v in values)
        out.append({'key': key, 'table': full, 'cname': cname(full, column),
                    'expr': f'{column} IN ({q})',
                    'src': 'sibling-vocabulary（同主体同词表继承，主单已落地）'})
    return out


def select(secs: dict[str, list[dict]], batch: str) -> list[dict]:
    if batch == 'C':
        return from_closure()
    if batch == 'D':
        return from_sibling()
    if batch == 'A':
        return secs.get('A', [])
    # B 批：D 段全部 + C 段里依据是模块常量的（`*_status.rs` 或 `DB_VALUES`）。
    # 其余 C 段（前端配色表、pg 列注释、历史候选 DDL）证据弱一档，继续等签字。
    hard_c = [c for c in secs.get('C', [])
              if '_status.rs' in c['src'] or 'DB_VALUES' in c['src']]
    return secs.get('D', []) + hard_c


def migration_path(batch: str) -> Path:
    return ROOT / f"database/migrations/{BATCHES[batch]['version']}_status_check_batch_{batch.lower()}.sql"


def render_migration(cols: list[dict], batch: str) -> str:
    L = [f'-- 状态值域 CHECK 约束 · {batch} 批（{len(cols)} 列）',
         '-- 生成：python3 scripts/apply-status-candidates.py --write-migration',
         '-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql',
         '--',
         '-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。',
         '-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；',
         '-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，',
         '-- 而不是让错值静默入库。',
         '',
         'BEGIN;', '']
    for c in cols:
        L += [f"-- {c['key']}  ← {c['src']}",
              'DO $$',
              'BEGIN',
              '    IF EXISTS (SELECT 1 FROM ' + c['table'] + ') THEN',
              f"        RAISE EXCEPTION '{c['table']} 非空，{batch} 批只允许在空表上落地';",
              '    END IF;',
              'END $$;',
              f"ALTER TABLE {c['table']}",
              f"    ADD CONSTRAINT {c['cname']}",
              f"    CHECK ({c['expr']}) NOT VALID;",
              f"ALTER TABLE {c['table']} VALIDATE CONSTRAINT {c['cname']};",
              '']
    L += ['COMMIT;', '']
    return '\n'.join(L)


def applied() -> set[str]:
    sql = ("select c.relnamespace::regnamespace||'.'||c.relname||'.'||a.attname "
           "from pg_constraint con "
           "join pg_class c on c.oid=con.conrelid "
           "join pg_attribute a on a.attrelid=c.oid and a.attnum=con.conkey[1] "
           "where con.conname like '%\\_sc' and con.convalidated")
    r = subprocess.run(['psql', '-d', 'topems_prod', '-tAc', sql], capture_output=True, text=True)
    return {l.strip() for l in r.stdout.splitlines() if l.strip()}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--batch', default='A', choices=sorted(BATCHES))
    ap.add_argument('--write-migration', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--verify', action='store_true')
    ap.add_argument('--anchor', default=None)
    a = ap.parse_args()

    cols = select(parse_sections(), a.batch)
    path = migration_path(a.batch)
    if not cols:
        print(f'[apply] FAIL {a.batch} 批没有可落地的列', file=sys.stderr)
        return 1

    if a.write_migration:
        path.write_text(render_migration(cols, a.batch), encoding='utf-8')
        print(f"[apply] 已写 {path.relative_to(ROOT)}（{len(cols)} 列）")
        return 0

    if a.check:
        if not path.exists():
            print(f'[apply] FAIL 缺迁移文件 {path.name}，先跑 --write-migration', file=sys.stderr)
            return 1
        text = path.read_text(encoding='utf-8')
        in_file = set(re.findall(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←', text, re.M))
        want = {c['key'] for c in cols}
        if in_file != want:
            print(f'[apply] FAIL {a.batch} 批迁移与候选不一致：多 {sorted(in_file - want)} 少 {sorted(want - in_file)}',
                  file=sys.stderr)
            return 1
        print(f'[apply] PASS {a.batch} 批迁移覆盖候选 {len(want)} 列')
        return 0

    if a.apply:
        anchor = a.anchor or BATCHES[a.batch]['version']
        r = subprocess.run(['bash', 'scripts/migration/apply-forward.sh', '--dsn', 'dbname=topems_prod',
                            '--anchor', anchor, '--only', BATCHES[a.batch]['version']],
                           capture_output=True, text=True)
        print(r.stdout[-2000:])
        if r.returncode:
            print(r.stderr[-2000:], file=sys.stderr)
        return r.returncode

    if a.verify:
        done = applied()
        miss = [c for c in cols if c['key'] not in done]
        if miss:
            print(f'[apply] {a.batch} 批 {len(miss)} 列约束未生效（或未 VALIDATE）：', file=sys.stderr)
            for c in miss:
                print(f"  - {c['key']}", file=sys.stderr)
            return 1
        print(f"[apply] PASS {a.batch} 批 {len(cols)} 列约束均已 VALIDATE")
        return 0
    return 0


if __name__ == '__main__':
    sys.exit(main())
