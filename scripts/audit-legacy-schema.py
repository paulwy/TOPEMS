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
#
# 2026-12-12：白名单原来只有 plugin_finance，而 database/migrations/000_create_schemas.sql
# 一次就 CREATE SCHEMA IF NOT EXISTS 了 20 个 plugin_*。结果是「凡是由迁移链建出来的库必然判红」
# （本地 topems / gate_v4 各 15 个红；生产快照里只剩 plugin_finance，所以生产侥幸绿）。
# 本门禁的目的是「不许再长出新的一次性 schema」，不是让基线迁移自己犯规：
# 基线创建的那 20 个按历史遗留登记，后续新增仍照拦——要加就得改这里、走评审。
PLUGIN_ALLOW_BASELINE = {
    'plugin_ai', 'plugin_bi', 'plugin_crm', 'plugin_ehs', 'plugin_erp', 'plugin_finance',
    'plugin_gis', 'plugin_hrm', 'plugin_integration', 'plugin_lims', 'plugin_mes',
    'plugin_mobile', 'plugin_pdm', 'plugin_pm', 'plugin_portal', 'plugin_qms',
    'plugin_report', 'plugin_rs', 'plugin_scm', 'plugin_wms',
}
PLUGIN_ALLOW = PLUGIN_ALLOW_BASELINE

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
  and has_table_privilege(c.oid, 'SELECT')
order by 1
"""

# 没有 SELECT 权限的表：不算漂移，但也不能假装看过——单独列出来，看它落不落在三条不变式里。
UNREADABLE_SQL = """
select n.nspname||'.'||c.relname
from pg_class c join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not like 'pg\\_%'
  and n.nspname <> 'information_schema'
  and not has_table_privilege(c.oid, 'SELECT')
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


def classify(rows: dict[str, int], unreadable: list[str],
             plugins: list[str], lims: list[str]) -> tuple[list[str], list[str]]:
    """把一次巡检结果分成 (必须判红的漂移, 可放行的「读不到」)。

    读不到的表不能一律放行：`_deprecated_*` 与 lims 在役判定都依赖行数，
    这类表读不到就是「无法判定」，必须判红并让人去补 GRANT；
    archive 下的一次性归档表（如 `archive.drop_*`）不参与任何不变式，读不到只登记不阻塞。
    """
    fails: list[str] = []
    skipped: list[str] = []

    dep = [(k, v) for k, v in rows.items() if k.split('.')[1].startswith('_deprecated_') and v]
    for k, v in dep:
        fails.append(f'{k} 有 {v} 行：废弃表只允许读，不允许写')

    for k in unreadable:
        table = k.split('.', 1)[1]
        if table.startswith('_deprecated_') or k.startswith('lims.'):
            fails.append(f'{k} 无 SELECT 权限，无法判定是否违规：请补只读 GRANT 后复核')
        else:
            skipped.append(k)

    for s in plugins:
        if s not in PLUGIN_ALLOW:
            fails.append(f'schema {s} 不在白名单：空的 plugin_* schema 不许再长出来')

    stray = [t for t in lims
             if not t.startswith('qa_') and not t.startswith('_deprecated_') and t not in LIMS_SERVING]
    for t in stray:
        fails.append(f'lims.{t} 既没归档也不在白名单：先查有没有消费者，再决定归档或登记')
    return fails, skipped


def selftest() -> int:
    """离线反证 classify()：防止「权限不足」被悄悄当成干净。"""
    cases: list[tuple[str, dict[str, int], list[str], list[str], list[str], list[str], list[str]]] = [
        ('废弃表有行 → 红', {'public._deprecated_x_20261130': 0, 'public._deprecated_y': 3}, [], [], [], ['public._deprecated_y 有 3 行：废弃表只允许读，不允许写'], []),
        ('废弃表读不到 → 红（不能静默放行）', {}, ['public._deprecated_z'], [], [], ['public._deprecated_z 无 SELECT 权限，无法判定是否违规：请补只读 GRANT 后复核'], []),
        ('archive 归档表读不到 → 只登记不阻塞', {'public.ok': 0}, ['archive.drop_20261211_x'], [], [], [], ['archive.drop_20261211_x']),
        ('lims 表读不到 → 红', {}, ['lims.lims_safety_tasks'], [], [], ['lims.lims_safety_tasks 无 SELECT 权限，无法判定是否违规：请补只读 GRANT 后复核'], []),
        ('plugin_* 白名单外 → 红', {}, [], ['plugin_finance', 'plugin_erp'], [], ['schema plugin_erp 不在白名单：空的 plugin_* schema 不许再长出来'], []),
        ('lims 游离表 → 红', {'lims.lims_stray': 1}, [], [], ['lims_stray'], ['lims.lims_stray 既没归档也不在白名单：先查有没有消费者，再决定归档或登记'], []),
        ('干净库 → 全绿', {'public.t': 0}, [], ['plugin_finance'], ['qa_a', 'lims_safety_tasks'], [], []),
    ]
    bad = 0
    for name, rows, unread, plugins, lims, want_fails, want_skip in cases:
        fails, skip = classify(rows, unread, plugins, lims)
        ok = fails == want_fails and skip == want_skip
        print(f'[selftest] {name}: {"OK" if ok else f"FAIL got fails={fails} skip={skip}"}')
        bad += 0 if ok else 1
    print(f'[selftest] {len(cases) - bad}/{len(cases)} 通过')
    return 0 if bad == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--dsn', help='目标库 DSN（默认 TOPEMS_AUDIT_DSN 或 dbname=topems_prod）')
    ap.add_argument('--probe', action='store_true',
                    help='反证：临时造违规对象，断言 --check 判红后清理')
    ap.add_argument('--selftest', action='store_true',
                    help='离线反证 classify()：权限不足/漂移/放行三类判定')
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    global DSN
    if args.dsn:
        DSN = args.dsn

    if args.probe:
        return probe()

    rows = {}
    for line in psql(ROWS_SQL):
        key, n = line.rsplit('|', 1)
        rows[key] = int(n)

    unreadable = psql(UNREADABLE_SQL)
    plugins = psql("select nspname from pg_namespace where nspname like 'plugin\\_%' escape '\\'")
    lims = [k.split('.', 1)[1] for k in rows if k.startswith('lims.')]

    fails, skipped = classify(rows, unreadable, plugins, lims)

    for f in fails:
        print(f'  ✗ {f}', file=sys.stderr)
    for k in skipped:
        print(f'  · 跳过 {k}（无 SELECT 权限，且不参与废弃表/lims 不变式）')
    if fails:
        if args.check:
            print(f'[legacy-schema] FAIL {len(fails)} 处', file=sys.stderr)
            return 1
        print(f'[legacy-schema] {len(fails)} 处异常（未 --check，不判失败）')
        return 0

    dep = sum(1 for k in rows if k.split('.')[1].startswith('_deprecated_'))
    print(f'[legacy-schema] PASS 归档表 {dep} 张全空；plugin_* 只剩 '
          f'{", ".join(sorted(PLUGIN_ALLOW))}；lims 在役旧表 {len(LIMS_SERVING)} 张'
          + (f'；{len(skipped)} 张无权限表已登记' if skipped else ''))
    return 0


if __name__ == '__main__':
    sys.exit(main())
