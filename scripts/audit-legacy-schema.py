#!/usr/bin/env python3
"""归档区的看门狗：废弃表必须是空的，空的 plugin_* schema 不许再长出来。

为什么要有这条
--------------
`20261202000023` 把 lims 的 11 张旧表改名为 `_deprecated_<原名>_20261130`，并删掉
19 个空的 plugin_* schema。这两件事都是「一次性动作」，但都有回潮路径：

- 改名后的表还在 schema 里，只要有人（旧分支的代码、某个一次性脚本、psql 手滑）
  INSERT 进去，就变成一张「没人读、但一直在长」的影子表——比直接 DROP 更糟，
  因为它永远不报错。
- `plugin_*` 是插件期约定，新建插件若照抄老代码 `CREATE SCHEMA plugin_xxx`，
  空壳 schema 会一批批回来。

所以这里守三条：
1. 所有 `_deprecated_*` 表必须 0 行（回滚/审计可以读，不可以写）。
2. 现存 `plugin_*` schema 只能是白名单里的（目前只有 plugin_finance：它的表还挂在
   lib/shared-boundary 的跨 schema 测试上，要删得先改测试）。
3. lims 里非 `qa_`、非 `_deprecated_` 的表只能是仍在用的那 3 张
   （lims_inspection_records / lims_safety_tasks / maintenance_records）。

用法
----
  python3 scripts/audit-legacy-schema.py            # 报告
  python3 scripts/audit-legacy-schema.py --check    # 门禁
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys

DSN = os.environ.get('TOPEMS_AUDIT_DSN') or 'dbname=topems_prod'

# plugin_finance：表与 finance.accounting_subjects 同构、0 行，但
# lib/shared-boundary/tests/basic.rs 拿它做跨 schema 边界测试，删它要先改测试。
PLUGIN_ALLOW = {'plugin_finance'}

# lims 里还在用的旧表（非 qa_ 前缀、未归档）：有真实引用，逐表另议。
LIMS_SERVING = {'lims_inspection_records', 'lims_safety_tasks', 'maintenance_records'}

ROWS_SQL = """
select n.nspname||'.'||c.relname||'|'
    || (xpath('/row/c/text()', query_to_xml(
            format('select count(*) as c from %I.%I', n.nspname, c.relname),
            false, true, '')))[1]::text
from pg_class c join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not like 'pg\\_%'
  and n.nspname <> 'information_schema'
order by 1
"""


def psql(sql: str) -> list[str]:
    r = subprocess.run(['psql', '-d', DSN, '-tAc', sql],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f'psql 失败：{r.stderr.strip()}')
    return [l for l in r.stdout.splitlines() if l.strip()]


PROBE_SETUP = ("DROP SCHEMA IF EXISTS probe_tmp CASCADE;"
               "CREATE SCHEMA probe_tmp;"
               "CREATE TABLE probe_tmp._deprecated_probe(id int);"
               "INSERT INTO probe_tmp._deprecated_probe VALUES (1);")
PROBE_TEARDOWN = "DROP SCHEMA IF EXISTS probe_tmp CASCADE;"


def probe() -> int:
    """反证：真库里造一张「有 1 行的废弃表」，--check 必须判红，然后清理。

    绿的探针只证明「当前库干净」，证明不了「库里脏了它会喊」。
    """
    psql(PROBE_SETUP)
    try:
        r = subprocess.run([sys.executable, __file__, '--check', '--dsn', DSN],
                           capture_output=True, text=True)
        hit = '_deprecated_probe' in (r.stdout + r.stderr)
        ok = r.returncode == 1 and hit
        print(f'[probe] 注入 probe_tmp._deprecated_probe(1 行) → rc={r.returncode} '
              f'命中={hit}：{"判红正确" if ok else "判据失灵"}')
        return 0 if ok else 1
    finally:
        psql(PROBE_TEARDOWN)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--dsn', help='目标库 DSN（默认 TOPEMS_AUDIT_DSN 或 dbname=topems_prod）')
    ap.add_argument('--probe', action='store_true',
                    help='反证：临时造违规对象，断言 --check 判红后清理')
    args = ap.parse_args()
    global DSN
    if args.dsn:
        DSN = args.dsn

    if args.probe:
        return probe()

    fails: list[str] = []

    rows = {}
    for line in psql(ROWS_SQL):
        key, n = line.rsplit('|', 1)
        rows[key] = int(n)

    # 1) 废弃表必须空
    dirty = [(k, v) for k, v in rows.items() if k.split('.')[1].startswith('_deprecated_') and v]
    for k, v in dirty:
        fails.append(f'{k} 有 {v} 行：废弃表只允许读，不允许写')

    # 2) plugin_* schema 白名单
    extra = [s for s in psql("select nspname from pg_namespace where nspname like 'plugin\\_%' escape '\\'")
             if s not in PLUGIN_ALLOW]
    for s in extra:
        fails.append(f'schema {s} 不在白名单：空的 plugin_* schema 不许再长出来')

    # 3) lims 非 qa_ / 非 deprecated 的表必须白名单
    lims = [k.split('.', 1)[1] for k in rows if k.startswith('lims.')]
    stray = [t for t in lims
             if not t.startswith('qa_') and not t.startswith('_deprecated_') and t not in LIMS_SERVING]
    for t in stray:
        fails.append(f'lims.{t} 既没归档也不在白名单：先查有没有消费者，再决定归档或登记')

    for f in fails:
        print(f'  ✗ {f}', file=sys.stderr)
    if fails:
        if args.check:
            print(f'[legacy-schema] FAIL {len(fails)} 处', file=sys.stderr)
            return 1
        print(f'[legacy-schema] {len(fails)} 处异常（未 --check，不判失败）')
        return 0

    dep = sum(1 for k in rows if k.split('.')[1].startswith('_deprecated_'))
    print(f'[legacy-schema] PASS 归档表 {dep} 张全空；plugin_* 只剩 '
          f'{", ".join(sorted(PLUGIN_ALLOW))}；lims 在役旧表 {len(LIMS_SERVING)} 张')
    return 0


if __name__ == '__main__':
    sys.exit(main())
