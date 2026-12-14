#!/usr/bin/env python3
"""状态列默认值 vs CHECK 约束：加约束前必须比一次。

为什么要有这条门禁
------------------
`status varchar DEFAULT 'active'` 配 `CHECK (status IN ('available','full','inactive','partial'))`
是两条互斥的事实：任何不显式传 status 的 INSERT 都会走默认值，然后立刻被自己表上的
约束拒掉。这类错在空表上 VALIDATE 完全看不出来——表里没数据，约束自然"通过"，
等业务第一次插数据才 500。

68 条 `_sc` 约束扫一遍，命中 6 处，其中 `srm.suppliers.status` 最严重：
约束值是 borrowed 来的一套通用文档词表（active/archived/awarded/draft/published…），
而模块里 `SUPPLIER_STATES` 是 pending/approved/active/suspended/blacklisted/terminated/rejected
——供应商审核通过（approved）、拉黑（blacklisted）全都会被拒。

判据
----
只看单列约束（`conkey` 长度 1），取该列 `pg_attrdef` 里的字符串默认值；
默认值是函数调用（`gen_random_uuid()`）或非字符串时跳过——那不是状态值。

用法
----
  python3 scripts/audit-status-default-conflict.py            # 报告
  python3 scripts/audit-status-default-conflict.py --check    # 门禁，有冲突即 FAIL
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def _envfile_value(key: str) -> str:
    """从仓库根 .env 取一个键：钩子里没有 export 时，靠它拿到本机直连身份。"""
    path = os.path.join(ROOT, '.env')
    if not os.path.exists(path):
        return ''
    pat = re.compile(r'^\s*(?:export\s+)?' + re.escape(key) + r'\s*=\s*(.*)$')
    with open(path, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            m = pat.match(line.rstrip('\n'))
            if m:
                return m.group(1).strip().strip('"').strip("'")
    return ''


def default_dsn() -> str:
    """TOPEMS_DSN（环境变量 > .env）> dbname=topems_prod 快照。"""
    return os.environ.get('TOPEMS_DSN') or _envfile_value('TOPEMS_DSN') or 'dbname=topems_prod'

# tests-only 死表：约束留着不影响生产，归档时整表一起走，不为它单独改默认。
EXEMPT = {
    'lims.inspection_records.status': '仅 tests/ 引用的 lims 旧表，待整表归档',
}

SQL = """
select con.conrelid::regclass||'|'||a.attname||'|'||pg_get_constraintdef(con.oid)||'|'
    ||coalesce(pg_get_expr(d.adbin, d.adrelid), '')
from pg_constraint con
join pg_class c on c.oid = con.conrelid
join pg_attribute a on a.attrelid = con.conrelid and a.attnum = con.conkey[1]
left join pg_attrdef d on d.adrelid = con.conrelid and d.adnum = a.attnum
where con.conname like '%\\_sc' escape '\\'
  and con.contype = 'c'
  and array_length(con.conkey, 1) = 1
  and c.relname not like '\\_deprecated\\_%' escape '\\'
order by 1
"""


def _psql(sql: str, dsn: str) -> subprocess.CompletedProcess:
    return subprocess.run(['psql', '-w', dsn, '-tAc', sql],
                          capture_output=True, text=True)


def scan(dsn: str) -> list[dict]:
    r = _psql(SQL, dsn)
    if r.returncode != 0:
        raise SystemExit(f'psql 失败：{r.stderr.strip()}')
    out = []
    for line in r.stdout.splitlines():
        parts = line.split('|')
        if len(parts) < 4:
            continue
        table, column, defn, default = parts[0], parts[1], parts[2], parts[3]
        m = re.search(r'ARRAY\[(.*?)\]', defn)
        if not m:
            continue
        allowed = set(re.findall(r"'([^']*)'", m.group(1)))
        dm = re.fullmatch(r"'([^']*)'::[a-z ]+", default.strip())
        if not dm:
            continue
        value = dm.group(1)
        if value in allowed:
            continue
        out.append({'key': f'{table}.{column}', 'default': value,
                    'allowed': sorted(allowed)})
    return out


PROBE_SETUP = ("DROP SCHEMA IF EXISTS probe_tmp CASCADE;"
               "CREATE SCHEMA probe_tmp;"
               "CREATE TABLE probe_tmp.probe_tbl("
               "status text DEFAULT 'zzz',"
               "constraint probe_tbl_status_sc check (status in ('a','b')));")
PROBE_TEARDOWN = "DROP SCHEMA IF EXISTS probe_tmp CASCADE;"


def probe(dsn: str) -> int:
    """反证：造一条 DEFAULT 'zzz' 但 CHECK 只允许 a/b 的列，--check 必须判红。"""
    r0 = _psql(PROBE_SETUP, dsn)
    if r0.returncode != 0:
        raise SystemExit(f'probe 准备失败：{r0.stderr.strip()}')
    try:
        r = subprocess.run([sys.executable, __file__, '--check', '--dsn', dsn],
                           capture_output=True, text=True)
        hit = 'probe_tbl' in (r.stdout + r.stderr)
        ok = r.returncode == 1 and hit
        print(f"[probe] 注入 probe_tmp.probe_tbl(status DEFAULT 'zzz' / CHECK in a,b) → "
              f'rc={r.returncode} 命中={hit}：{"判红正确" if ok else "判据失灵"}')
        return 0 if ok else 1
    finally:
        _psql(PROBE_TEARDOWN, dsn)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--probe', action='store_true',
                    help='反证：临时造默认值越界列，断言 --check 判红后清理')
    ap.add_argument('--dsn', default=None,
                    help='libpq 连接串（默认取 TOPEMS_DSN 环境变量或 .env，再退 dbname=topems_prod）')
    args = ap.parse_args()
    if not args.dsn:
        args.dsn = default_dsn()

    if args.probe:
        return probe(args.dsn)

    rows = scan(args.dsn)
    live = [r for r in rows if r['key'] not in EXEMPT]
    for r in live:
        print(f"  ✗ {r['key']}  DEFAULT '{r['default']}' 不在约束内 "
              f"（允许 {', '.join(r['allowed'])}）", file=sys.stderr)
    for key, why in EXEMPT.items():
        hit = [r for r in rows if r['key'] == key]
        if hit:
            print(f"  - {key} 已豁免：{why}", file=sys.stderr)

    if live:
        if args.check:
            print(f'[status-default-conflict] FAIL {len(live)} 处默认值会被自己的约束拒掉',
                  file=sys.stderr)
            return 1
        print(f'[status-default-conflict] {len(live)} 处冲突（未 --check，不判失败）')
        return 0
    print('[status-default-conflict] PASS 所有状态列默认值都落在自己的约束内')
    return 0


if __name__ == '__main__':
    sys.exit(main())
