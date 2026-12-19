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
import os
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
    # E 批：列上就有同义 PG enum。值集不是扫代码猜出来的，是库里写着的那串标签，
    # 而且写入端本来就 `$3::<enum>::text` 收口过 —— 比任何模块常量都硬。
    'E': {'version': '20261202000020', 'source': 'enum'},
    # F 批：候选里剩下的最后几列。依据都是模块常量 / 硬编码 ARRAY / 库列注释，
    # 逐列复核过写入值（见 docs/database/status-business-confirm-2026-11-30.md 的拍板记录）。
    'F': {'version': '20261202000022', 'source': 'rest'},
    # G 批：业务确认单里剩下的 9 列。逐列现查写入点后发现「要业务拍板」这个判断本身
    # 是错的 —— 值集在代码/前端/库默认值里已经写死，缺的只是把它抄下来。
    # 两列（hrm.employees.marital_status / wms.inbound_orders.inspection_status）
    # 无写点、无前端字段，不落约束，归「内部字段」，等有写入路径再定。
    'G': {'version': '20261202000024', 'source': 'manual'},
}

ENUM_SQL = (
    "select c.table_schema||'.'||c.table_name||'.'||c.column_name||'|'||t.typname||'|'||"
    "string_agg(e.enumlabel,',' order by e.enumsortorder) "
    "from information_schema.columns c "
    "join pg_namespace n on n.nspname=c.table_schema "
    "join pg_type t on t.typtype='e' and t.typnamespace=n.oid "
    " and (t.typname = c.table_name||'_'||c.column_name "
    "   or t.typname = rtrim(c.table_name,'s')||'_'||c.column_name "
    "   or t.typname = c.column_name) "
    "join pg_enum e on e.enumtypid=t.oid "
    "where c.column_name like '%status%' and c.data_type in ('character varying','text') "
    "group by c.table_schema, c.table_name, c.column_name, t.typname "
    "order by c.table_schema, c.table_name, c.column_name")


def _envfile_value(key: str) -> str:
    """从仓库根 .env 取一个键：钩子里没有 export 时，靠它拿到本机直连身份。"""
    p = ROOT / '.env'
    if not p.exists():
        return ''
    pat = re.compile(r'^\s*(?:export\s+)?' + re.escape(key) + r'\s*=\s*(.*)$')
    for line in p.read_text(encoding='utf-8', errors='replace').splitlines():
        m = pat.match(line)
        if m:
            return m.group(1).strip().strip('"').strip("'")
    return ''


def _db() -> str:
    """目标库连接串：TOPEMS_STATUS_DB（环境变量 > .env）> dbname=topems_prod 快照。
    本地 dev 库已到 head 时可写成 'host=127.0.0.1 dbname=topems user=topems password=…'。"""
    return (os.environ.get('TOPEMS_STATUS_DB') or _envfile_value('TOPEMS_STATUS_DB')
            or 'dbname=topems_prod')


def psql(sql: str) -> str:
    # 2026-12-12：原来写死 `-d topems_prod`，换库（夹具库/CI/scratch）直接连不上，
    # 门禁就变成「只在生产库名存在时才成立」。改由 TOPEMS_DSN / DATABASE_URL 覆盖；
    # 2026-12-14：再补 .env 回退（TOPEMS_STATUS_DB，见 _db()），钩子未 export 时也能连本机库。
    dsn = os.environ.get('TOPEMS_DSN') or os.environ.get('DATABASE_URL') or _db()
    r = subprocess.run(['psql', dsn, '-tAc', sql],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f'psql 失败：{r.stderr.strip()}\n{sql}')
    return r.stdout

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
        # 靠 PG enum 判闭合的列归 E 批（权威值源是库类型，不是流转边），
        # 否则同一列会同时出现在 C 和 E 两份迁移里。
        if r.get('enum'):
            continue
        table = f"{r['schema']}.{r['table']}"
        vals = ', '.join("'" + v.replace("'", "''") + "'" for v in r['allowed'])
        out.append({'key': r['key'], 'table': table, 'cname': cname(table, r['column']),
                    'expr': f"{r['column']} IN ({vals})",
                    'src': f"status-flow-closure（生产写读闭合，{r['owner']}）"})
    return out


def from_enum() -> list[dict]:
    """enum 命中的列，只收「已落地清单里没有」且「现有数据不越界」的。

    入库前必须查一次真实值：列是 varchar，历史上可以塞进枚举外的值（enum 只约束
    新写法，管不到老数据）。表 0 行时这一条自然成立。
    """
    landed = psql("select conname from pg_constraint where conname like '%\\_sc' escape '\\'")
    # 迁移文件里已经建过的同名约束同样算「已落地」：快照库还没 apply 到那条迁移时，
    # 只按库判会把同一列再收一次，前向演练立刻撞「constraint already exists」。
    have = set(landed.split()) | constraint_names_in_migrations()
    out = []
    for line in psql(ENUM_SQL).splitlines():
        if not line.strip():
            continue
        key, typ, labels = line.split('|')
        schema, table, column = key.split('.')
        full = f'{schema}.{table}'
        name = cname(full, column)
        if name in have:
            continue
        bad = psql(f'select string_agg(distinct {column}::text, \',\') '
                   f'from {full} where {column} is not null '
                   f'and {column}::text not in ('
                   + ', '.join("'" + v + "'" for v in labels.split(',')) + ')')
        if bad.strip():
            print(f'[enum] 跳过 {key}：已有越界值 {bad.strip()}', file=sys.stderr)
            continue
        vals = labels.split(',')
        q = ', '.join("'" + v + "'" for v in vals)
        out.append({'key': key, 'table': full, 'cname': name,
                    'expr': f'{column} IN ({q})',
                    'src': f'pg-enum（{typ}：{", ".join(vals)}）'})
    return out


def constraint_names_in_migrations() -> set[str]:
    """仓库迁移文件里 `ADD CONSTRAINT <name>_sc` 已声明的约束名。"""
    names: set[str] = set()
    for path in (ROOT / 'database/migrations').glob('*.sql'):
        try:
            text = path.read_text(encoding='utf-8')
        except OSError:
            continue
        names.update(re.findall(r'ADD CONSTRAINT\s+(\w+_sc)\b', text))
    return names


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


# G 批：人工复核过的最终值集。每条都要写清依据 —— 这批没有「自动推断」的余地，
# 依据弱的一律不进表。
MANUAL_STATUS: list[tuple[str, list[str], str]] = [
    ('bi.analytics_datasets.status', ['draft', 'published', 'archived'],
     'dataset.rs:327 INSERT 固定 draft + :598 publish 写 published；前端 DatasetPage.tsx:261-263 三色表'),
    ('bi.analytics_datasources.status', ['active', 'inactive', 'error'],
     '默认 inactive + 探测写 active/error（datasource.rs:920）；前端 DATA_SOURCE_STATUS_CONFIG 三项'),
    ('core.knowledge_bases.status', ['active', 'inactive'],
     'INSERT 固定 active（ai_knowledge/service.rs:139）+ update 参数化，handler 已有同款白名单'),
    ('lims.qa_lims_audit_logs.status', ['success', 'failure'],
     '服务端写日志固定 success（audit.rs:502/521），失败场景对应 error_message 列'),
    ('lims.qa_lims_test_methods.status', ['draft', 'published', 'archived'],
     'INSERT 固定 draft（test_method.rs:373）；前端 testMethod.ts 下拉三项（value 待修正为码值）'),
    ('wms.inbound_order_items.quality_status', ['pending', 'qualified', 'rejected'],
     'InboundItemQualityStatus::DB_VALUES（inbound_item_quality_status.rs:9），写入前已 from_db_str 校验'),
    ('gis.devices.status', ['active', 'inactive'],
     '默认 active + 鉴权判据 status != active（device.rs:1026）；update 参数化，handler 已加白名单'),
    ('lims.qa_lab_reagents.status', ['normal', 'low_stock', 'expired', 'disabled', 'depleted'],
     'INSERT 固定 normal + 查询排除 depleted（reagent.rs:145）；前端 reagent.ts 四项（value 待修正为码值）'),
    ('lims.qa_lims_method_categories.status', ['active', 'inactive', 'archived'],
     'INSERT 固定 active（test_method.rs:891）+ update 参数化，handler 已加白名单'),
]


def from_manual() -> list[dict]:
    out = []
    for key, values, why in MANUAL_STATUS:
        schema, table, column = key.split('.')
        full = f'{schema}.{table}'
        q = ', '.join(f"'{v}'" for v in values)
        out.append({'key': key, 'table': full, 'cname': cname(full, column),
                    'expr': f'{column} IN ({q})',
                    'src': f'人工复核 → {why}'})
    return out


def select(secs: dict[str, list[dict]], batch: str) -> list[dict]:
    if batch == 'C':
        # C 批的候选来自 closure 审计，同一列可能已被后续批次（G/F 等）落地 ——
        # 判据与 F 批一致：按其它批次迁移文件里声明的列排除，否则新克隆库上
        # 会误红成「C 批少一列」（wms.inbound_order_items.quality_status 即 G 批落地）。
        covered = covered_by_other_batches('C')
        return [c for c in from_closure() if c['key'] not in covered]
    if batch == 'D':
        return from_sibling()
    if batch == 'E':
        return from_enum()
    if batch == 'G':
        return from_manual()
    if batch == 'F':
        # 「剩下没落地的全部」：A/C/D/S 段里凡是库里还没有 _sc 约束的。
        # 另外要排除已被其他批次迁移文件覆盖的列 —— 判据不能只看库：
        # 新克隆的库/快照库里 A~D 尚未 apply 时，同一列会既在 A 批文件里、
        # 又被算进 F 批，生成出来就是重名约束，落地必冲突（status-apply 误红）。
        done = applied() | covered_by_other_batches('F')
        out = []
        for tag in sorted(secs):
            out += [c for c in secs[tag] if c['key'] not in done]
        for c in out:
            # rd.builds 的 INSERT（rd_ci_cd.rs:563）不带 status，走默认 'active'；
            # 而前端 STATUS_COLOR_MAP / LABEL_MAP 只有 failed/pending/running/success。
            # 默认值不改，约束一加，新建构建就违约 —— 这就是 status-default-conflict 拦的那类。
            if c['key'] == 'rd.builds.status':
                c['default_fix'] = 'pending'
        return out
    if batch == 'A':
        return secs.get('A', [])
    # B 批：D 段全部 + C 段里依据是模块常量的（`*_status.rs` 或 `DB_VALUES`）。
    # 其余 C 段（前端配色表、pg 列注释、历史候选 DDL）证据弱一档，继续等签字。
    hard_c = [c for c in secs.get('C', [])
              if '_status.rs' in c['src'] or 'DB_VALUES' in c['src']]
    return secs.get('D', []) + hard_c


def migration_path(batch: str) -> Path:
    return ROOT / f"database/migrations/{BATCHES[batch]['version']}_status_check_batch_{batch.lower()}.sql"


def covered_by_other_batches(batch: str) -> set[str]:
    """其他批次迁移文件里已声明的列（按 `-- schema.table.column  ←` 注释抽取）。

    文件是已评审的落地方案，F 批只承接「谁都没覆盖」的剩余列；
    用文件而不是库状态判，才能让门禁在任意库快照上都给出同一个答案。
    """
    keys: set[str] = set()
    for other in BATCHES:
        if other == batch:
            continue
        path = migration_path(other)
        if not path.exists():
            continue
        keys.update(re.findall(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←',
                               path.read_text(encoding='utf-8'), re.M))
    return keys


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
        if c.get('default_fix'):
            L += [f"-- {c['key']} 默认值也在词表外，先改：{c['default_fix']}",
                  f"ALTER TABLE {c['table']} ALTER COLUMN {c['key'].split('.')[-1]} "
                  f"SET DEFAULT '{c['default_fix']}';", '']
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


def live_tables() -> set[str]:
    # 走统一 psql()：连不上就显式报错。以前这里 capture_output 吞掉 psql 失败、返回空集，
    # 所有候选列都被判成「表已归档」而放行，断库变成绿灯。
    sql = ("select n.nspname||'.'||c.relname from pg_class c "
           "join pg_namespace n on n.oid=c.relnamespace where c.relkind in ('r','p')")
    return {l.strip() for l in psql(sql).splitlines() if l.strip()}


def applied() -> set[str]:
    sql = ("select c.relnamespace::regnamespace||'.'||c.relname||'.'||a.attname "
           "from pg_constraint con "
           "join pg_class c on c.oid=con.conrelid "
           "join pg_attribute a on a.attrelid=c.oid and a.attnum=con.conkey[1] "
           "where con.conname like '%\\_sc' and con.convalidated")
    return {l.strip() for l in psql(sql).splitlines() if l.strip()}


def selftest() -> int:
    """反证约束名生成与迁移渲染。

    `--check` 的语义是「磁盘上的迁移 == 按当前候选重算的结果」，所以渲染器一旦
    漏掉非空断言或丢掉 VALIDATE，比对会一直通过，而生成出来的迁移是半成品：
    在非空表上加约束会失败，NOT VALID 不 VALIDATE 则等于没生效。
    """
    bad: list[str] = []

    name = cname('mes.quality_inspections', 'status')
    if name != 'ck_quality_inspections_status_sc':
        bad.append(f'约束名期望 ck_quality_inspections_status_sc，实际 {name}')

    long_name = cname('wms.' + 'x' * 80, 'status')
    if len(long_name) > 63:
        bad.append(f'超长表名的约束名 {len(long_name)} 字符，超过 PG 的 63 上限')

    col = {
        'key': 'mes.demo_orders.status',
        'table': 'mes.demo_orders',
        'cname': cname('mes.demo_orders', 'status'),
        'expr': "status IN ('pending', 'done')",
        'src': 'status-flow-closure（生产写读闭合，mes）',
    }
    sql = render_migration([col], 'A')
    checks = [
        ('开启事务', 'BEGIN;' in sql),
        ('提交事务', 'COMMIT;' in sql),
        ('非空断言', 'IF EXISTS (SELECT 1 FROM mes.demo_orders)' in sql and 'RAISE EXCEPTION' in sql),
        ('NOT VALID', 'NOT VALID' in sql),
        ('真正生效的 VALIDATE', 'VALIDATE CONSTRAINT ' + col['cname'] in sql),
        ('候选来源写在注释里', '-- mes.demo_orders.status' in sql and 'status-flow-closure' in sql),
        ('列定义入 SQL', "CHECK (status IN ('pending', 'done'))" in sql),
    ]
    for label, ok in checks:
        if not ok:
            bad.append(f'渲染缺少：{label}')

    with_default = dict(col, default_fix='pending')
    sql2 = render_migration([with_default], 'F')
    if "SET DEFAULT 'pending'" not in sql2:
        bad.append('带 default_fix 的列没有先改默认值（约束一加就违约）')
    if sql2.index('SET DEFAULT') > sql2.index('ADD CONSTRAINT'):
        bad.append('SET DEFAULT 排在加约束之后（顺序反了就必然违约）')

    if bad:
        print('[Gate STATUS-APPLY] SELFTEST FAIL', file=sys.stderr)
        for b in bad:
            print(f'  - {b}', file=sys.stderr)
        return 1
    print('[Gate STATUS-APPLY] SELFTEST PASS：约束名与截断 / 非空断言 / NOT VALID+VALIDATE / 默认值先改')
    return 0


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
    # 候选段是重新生成的，整表归档之后某些列的表已经不存在（`_deprecated_*`）。
    # 这些列的表级处理已经落地，不能继续算进任何批次的「待落地」，否则历史批次的
    # 迁移文件（当时已应用、不可改）会和候选段永远对不上。
    _live = live_tables()
    cols = [c for c in cols if c['table'] in _live]
    path = migration_path(a.batch)
    if not cols and a.check:
        # 候选段已无「活表」候选：E/F 批是 enum 一次全收，A–D 批则是在
        # 20261202000023 那类整表归档之后表名全部变成 `_deprecated_*`。两种情况下
        # 「重新生成再比对」都会拿空集去比一个已存在的迁移文件，永远 FAIL。
        # 改成幂等校验：文件里的每列在库里都必须有已 VALIDATE 的约束；整表归档的
        # 列按表级处理豁免（与下面 `archived` 的口径一致）。
        if not path.exists():
            print(f'[apply] FAIL 缺迁移文件 {path.name}', file=sys.stderr)
            return 1
        in_file = re.findall(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←', path.read_text(encoding='utf-8'), re.M)
        live = live_tables()
        archived = [k for k in in_file if k.rsplit('.', 1)[0] not in live]
        keep = [k for k in in_file if k not in archived]
        if not keep and not archived:
            print(f'[apply] FAIL {a.batch} 批候选为空且迁移文件无列，无法判定', file=sys.stderr)
            return 1
        done = applied()
        miss = [k for k in keep if k not in done]
        if miss:
            print(f'[apply] FAIL {a.batch} 批 {len(miss)} 列约束未生效：{miss}', file=sys.stderr)
            return 1
        print(f'[apply] PASS {a.batch} 批候选已落地（{len(keep)} 列约束已 VALIDATE，'
              f'{len(archived)} 列随整表归档）')
        return 0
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
        # 迁移文件里可能留着「整表已归档」的列（20261202000023 把表改名成 _deprecated_*）。
        # 这类列的表级处理已经替代了列级约束，不再要求它出现在候选段里。
        live = live_tables()
        archived = {k for k in in_file if k.rsplit('.', 1)[0] not in live}
        if archived:
            in_file -= archived
            print(f'[apply] 跳过 {len(archived)} 列（表已整表归档）：{sorted(archived)}')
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
    if '--selftest' in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
