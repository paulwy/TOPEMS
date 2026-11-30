#!/usr/bin/env python3
"""把候选迁移里「已经有代码口径、表里又没有数据」的那一批真正落地。

为什么候选要分批而不是一次性挪进 database/migrations/
----------------------------------------------------
`migrations_deferred/20261203000001_status_check_candidates.sql` 的 42 列证据强度不同：
A 段是模块头声明的唯一值源（`DB_VALUES`），C 段只有单源线索，S 段是从流转边反推的。
把 C/S 一起上，等于用弱证据给未来写入设闸门——业务写第一个合法新状态就被拒。

所以只先落 A 段，且必须满足「表里 0 行」：空表上加 NOT VALID 再 VALIDATE 没有历史数据
风险，若哪天业务要补新值，报错是可见的、删约束即可。

产物
----
  database/migrations/20261202000016_status_check_batch_a.sql

用法
----
  python3 scripts/apply-status-candidates.py --write-migration
  python3 scripts/apply-status-candidates.py --check        # 迁移文件与候选 A 段是否同步
  python3 scripts/apply-status-candidates.py --apply --anchor 938
  python3 scripts/apply-status-candidates.py --verify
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
MIGRATION = ROOT / 'database/migrations/20261202000016_status_check_batch_a.sql'
VERSION = '20261202000016'

SECTION = re.compile(r'^-- ([A-Z]) 级')
COL = re.compile(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←\s*(.+)$', re.M)
ALTER = re.compile(
    r'ALTER TABLE ([a-z_]+\.[a-z_0-9]+)\s+ADD CONSTRAINT (\w+)\s+CHECK \((.*?)\) NOT VALID;', re.S)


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
            keys = list(re.finditer(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←\s*(.+)$', before, re.M))
            if not keys:
                continue
            k = keys[-1]
            cols.append({'key': k.group(1), 'table': table, 'cname': cname,
                         'expr': ' '.join(expr.split()), 'src': k.group(2).strip()})
        out[tag] = cols
    return out


def render_migration(cols: list[dict]) -> str:
    L = ['-- 状态值域 CHECK 约束 · A 批（15 列）',
         '-- 生成：python3 scripts/apply-status-candidates.py --write-migration',
         '-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql 的 A 段',
         '--        （模块头声明的 DB_VALUES 唯一值源）',
         '--',
         '-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。',
         '-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；',
         '-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，',
         '-- 而不是让错值静默进库。',
         '',
         'BEGIN;', '']
    for c in cols:
        schema, table = c['table'].split('.')
        L += [f"-- {c['key']}  ← {c['src']}",
              'DO $$',
              'BEGIN',
              '    IF EXISTS (SELECT 1 FROM ' + c['table'] + ') THEN',
              f"        RAISE EXCEPTION '{c['table']} 非空，A 批只允许在空表上落地';",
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
    ap.add_argument('--write-migration', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--verify', action='store_true')
    ap.add_argument('--anchor', default='938')
    a = ap.parse_args()

    secs = parse_sections()
    batch = secs.get('A', [])
    if not batch:
        print('[apply] FAIL 候选里没有 A 段', file=sys.stderr)
        return 1

    if a.write_migration:
        MIGRATION.write_text(render_migration(batch), encoding='utf-8')
        print(f"[apply] 已写 {MIGRATION.relative_to(ROOT)}（{len(batch)} 列）")
        return 0

    if a.check:
        if not MIGRATION.exists():
            print('[apply] FAIL 缺迁移文件，先跑 --write-migration', file=sys.stderr)
            return 1
        text = MIGRATION.read_text(encoding='utf-8')
        in_file = set(re.findall(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←', text, re.M))
        want = {c['key'] for c in batch}
        if in_file != want:
            print(f'[apply] FAIL 迁移文件与候选 A 段不一致：多 {sorted(in_file - want)} 少 {sorted(want - in_file)}',
                  file=sys.stderr)
            return 1
        print(f'[apply] PASS 迁移文件覆盖候选 A 段 {len(want)} 列')
        return 0

    if a.apply:
        r = subprocess.run(['bash', 'scripts/migration/apply-forward.sh', '--dsn', 'dbname=topems_prod',
                            '--anchor', a.anchor, '--only', VERSION], capture_output=True, text=True)
        print(r.stdout[-2000:])
        if r.returncode:
            print(r.stderr[-2000:], file=sys.stderr)
            return r.returncode
        return main.__wrapped__() if False else 0

    if a.verify:
        done = applied()
        miss = [c for c in batch if c['key'] not in done]
        if miss:
            print(f'[apply] FAIL {len(miss)} 列约束未生效（或未 VALIDATE）：', file=sys.stderr)
            for c in miss:
                print(f"  - {c['key']}", file=sys.stderr)
            return 1
        print(f"[apply] PASS A 批 {len(batch)} 列约束均已 VALIDATE")
        return 0
    return 0


if __name__ == '__main__':
    sys.exit(main())
