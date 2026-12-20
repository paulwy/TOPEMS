#!/usr/bin/env python3
"""E1 列的「要不要留」裁决：把主观问题换成四个可测信号。

E1 = 表有页面、但这列界面上从没出现过。之前的问法是「业务要不要展示」，
但决策其实取决于四件能测的事：

  1. 表里有数据吗（总行数 / 该列非空数）
  2. 生产代码写它吗（`SET <col>` / INSERT 列清单里含它）
  3. 生产代码读它吗（WHERE / ORDER BY / 取值）
  4. 前端 API 类型里有这个字段吗（apps/web/src 的 interface）

判据（按优先级，命中即停）：
  live_data    有非空值      → 现役字段，必须定值集，不能删
  code_ready   零数据但有写点 → 功能就绪未上线，值集可从写点直接推，进候选
  fe_only      零写但前端有字段 → 契约虚设，先删前端字段或补后端写入
  dead         零数据零写零前端 → 死列，建议删列或归档表

输出 docs/database/status-dead-columns-2026-11-30.{md,json}。

复跑：
  python3 scripts/gen-status-dead-column-report.py --write
  python3 scripts/gen-status-dead-column-report.py --check

退出码：0 一致 / 1 漂移（或 --probe 判据失灵）/ 2 环境未达标（库不可达、
或目标库落后于仓库迁移 head 且未设 STATUS_DEAD_COLUMNS_ALLOW_STALE=1）。
落后库上 --check 一律不判定——旧库算出的「无漂移」是假绿。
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
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-dead-columns-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-dead-columns-2026-11-30.json'
# 目标库：默认仍是本机的 topems_prod 快照副本，但允许用 STATUS_DEAD_COLUMNS_DSN 覆盖。
# 背景（2026-12-12）：这里曾经写死 `psql -d topems_prod`，而 verdict 里的 `landed` 判据要查
# pg_constraint 中已校验的 `*_sc` 约束。谁的本机快照旧，就会看到「判定漂移」的假红——而且
# 方向可能是反的（基线是 landed、算出来 code_ready_param），很容易被误当成代码退化。
# 因此加两件事：目标可覆盖 + 跑之前先断言目标库不落后于仓库迁移 head。
# 门禁统一变量 TOPEMS_DSN 也认，避免同一批脚本两套开关。
_DSN_ENV = os.environ.get('STATUS_DEAD_COLUMNS_DSN') or os.environ.get('TOPEMS_DSN')
DSN = _DSN_ENV or 'dbname=topems_prod'
DSN_SOURCE = ('STATUS_DEAD_COLUMNS_DSN' if os.environ.get('STATUS_DEAD_COLUMNS_DSN')
              else 'TOPEMS_DSN' if os.environ.get('TOPEMS_DSN') else '默认(dbname=topems_prod)')
STALE_DB_HINT = ''
WEB = ROOT / 'apps/web/src'


def psql(sql: str) -> str:
    r = subprocess.run(['psql', '-d', DSN, '-tAc', sql], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()


def migration_head() -> str | None:
    """仓库里最大的 14 位迁移前缀（忽略 013_login_log.sql 这类无前缀的历史文件）。"""
    versions = []
    for p in (ROOT / 'database/migrations').glob('*.sql'):
        m = re.match(r'^(\d{14})_', p.name)
        if m:
            versions.append(m.group(1))
    return max(versions) if versions else None


def assert_target_is_fresh() -> str | None:
    """目标库落后于迁移 head 时返回告警文案（None 表示新鲜或无从判断）。

    调用方按用途决定后果：--check 上落后即 rc=2 不判定（旧库比对没有意义）；
    --write 允许继续但打 WARN，产物只当草稿。STATUS_DEAD_COLUMNS_ALLOW_STALE=1 可
    强制放行，但只用于诊断，结论不得作为合并依据。
    """
    head = migration_head()
    if not head:
        return None
    try:
        applied = psql("select coalesce(max(version), 0) from _sqlx_migrations where success")
    except RuntimeError:
        return '[dead-columns] NOTE 目标库没有 _sqlx_migrations，跳过迁移新鲜度校验（结果请自行判断）'
    applied = (applied or '0').strip()
    if not applied.isdigit() or len(applied) < 14:
        return f'[dead-columns] NOTE 目标库 max(_sqlx_migrations.version)={applied!r} 非 14 位版本号，跳过新鲜度校验'
    if applied >= head:
        return None
    msg = (
        f'目标库落后仓库迁移：已应用到 {applied}，仓库 head 是 {head}。\n'
        f'  旧库会让 verdict 按「约束还不存在」来算，产出与代码无关的假漂移。\n'
        f'  修：刷新本机快照，或显式指定一个已到 head 的库：\n'
        f'    STATUS_DEAD_COLUMNS_DSN="dbname=<库名>" python3 scripts/gen-status-dead-column-report.py --check\n'
        f'  确要用旧库做诊断（结果不可用于 --check）：追加 STATUS_DEAD_COLUMNS_ALLOW_STALE=1'
    )
    return msg


def e1_rows() -> list[dict]:
    d = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    return d.get('E1_table_live_column_unused', [])


# 历史残留 `plugin_*` schema → 真身服务 schema 的显式白名单归一。
# 旧 schema 仅作为生成物 key 保留；源码全名、服务目录、前端 API 目录定位按真身 schema 扫描。
# 只列已核实真身的映射，规则推导可能误伤 plugin_code / plugin_crm 等其他 plugin_ 前缀。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)


# 单表模块常把表名收进 `const TABLE: &str = "schema.table"`，SQL 再用
# `format!("INSERT/UPDATE {} ...", TABLE)` 或 `{TABLE}` 占位——静态正则在 SQL
# 文本里看不到表名，会把现役列误判成死列。这里把文件级常量解析出来，作为占位 SQL
# 的表名绑定。只认 `const TABLE: &str = "s.t"` 这一种显式形态，不做变量名规则推导。
CONST_TABLE = re.compile(
    r'const\s+TABLE\s*:\s*&str\s*=\s*"([a-z][a-z0-9_]*)\.([a-z0-9_]*)"')
# format! 位置占位 `{}` 或命名占位 `{TABLE}`（其余 `{COLS}` 等不是表名槽位）。
PLACEHOLDER = re.compile(r'\{\s*(?:TABLE)?\s*\}')


def const_table_of(src: str) -> tuple[str, str] | None:
    m = CONST_TABLE.search(src)
    return (m.group(1), m.group(2)) if m else None


def const_bound(src: str, real: str, table: str) -> bool:
    """该文件的 `const TABLE` 是否就绑定当前裁决列所属的表。"""
    c = const_table_of(src)
    return c is not None and c == (real, table)


def pg_enums() -> dict[str, list[str]]:
    """库里已有的枚举类型：`schema.typname -> [值...]`。

    这是比代码扫描更硬的值源：`bi.reports.status` 的写入虽然是 `$3::bi.report_status::text`，
    但 enum 本身就把值锁成 6 个（draft/published/archived/pending/scheduled/cancelled）。
    闭包审计只看代码字面量，会把它判成「值集只来自 tests」——一个库里明摆着的事实被漏了。
    """
    sql = ("select n.nspname||'.'||t.typname||'='||string_agg(e.enumlabel,',' order by e.enumsortorder) "
           "from pg_type t join pg_namespace n on n.oid=t.typnamespace "
           "join pg_enum e on e.enumtypid=t.oid where t.typtype='e' group by n.nspname,t.typname")
    out = {}
    for line in psql(sql).splitlines():
        if '=' not in line:
            continue
        k, v = line.split('=', 1)
        out[k] = v.split(',')
    return out


def enum_for(schema: str, table: str, column: str, enums: dict[str, list[str]]):
    for typ in (f'{schema}.{table}_{column}', f'{schema}.{table.rstrip("s")}_{column}',
                f'{schema}.{column}'):
        if typ in enums:
            return typ, enums[typ]
    return None


def all_svc_files() -> list[Path]:
    out = []
    for d in (ROOT / 'svc').iterdir():
        if d.is_dir() and (d / 'src').is_dir():
            out += list((d / 'src').rglob('*.rs'))
    return out


def schema_svc_dir(schema: str) -> Path | None:
    """schema 对应的服务目录（存在才算）。裸表名只在这样的目录里认。"""
    for name in (resolve_schema(schema), schema, schema.replace('_', '-')):
        d = ROOT / 'svc' / name / 'src'
        if d.is_dir():
            return d
    return None


def service_files(schema: str, table: str, owner: str) -> list[Path]:
    """该列所属服务的生产源码（不含 tests/ 与 target/）。

    evidence 里的 owner 会串表——`bi.reports` 被判给 hrm（hrm 里也有 reports），
    真身是 analytics 在读。所以 owner 目录必须自己提到这张表才算数，否则回退全量扫描：
    「零写」结论如果建立在扫错服务上，会直接把现役列判成死列。
    """
    real = resolve_schema(schema)
    cand: list[Path] = []
    if owner and owner != '—' and (ROOT / 'svc' / owner / 'src').is_dir():
        cand = list((ROOT / 'svc' / owner / 'src').rglob('*.rs'))
        # 只认 `schema.table` 全名：裸表名 `"reports"` 在 hrm 的路由里也有，
        # 拿它做校验等于没校验（bi.reports 会继续被扫成 hrm 的表）。
        if cand and not any(f'{real}.{table}' in p.read_text(encoding='utf-8', errors='ignore')
                            for p in cand):
            cand = []
    if not cand:
        cand = all_svc_files()
    return cand


def strip_comments(src: str) -> str:
    """去掉 `//` 行注释与 `/* */` 块注释：注释里提到某列不代表代码在写它。"""
    src = re.sub(r'/\*.*?\*/', '', src, flags=re.S)
    return re.sub(r'//[^\n]*', '', src)


def write_sites(files: list[Path], schema: str, table: str, column: str) -> list[str]:
    """写点：`SET <col> =` 或 INSERT 列清单里含该列。

    只在一个文件里同时出现表名与该列时才认；注释剥掉后再判，因为
    `salary_adjustment_status.rs` 的头注释就写着「approval_status 当前没有任何代码读写」——
    把注释当写点会让死列伪装成活列。
    """
    real = resolve_schema(schema)
    svc_dir = schema_svc_dir(schema)
    set_pat = re.compile(rf'\bSET\b[^;]{{0,400}}?\b{re.escape(column)}\s*=')
    ins_pat = re.compile(rf'INSERT\s+INTO\s+(?:{re.escape(real)}\.)?{re.escape(table)}\b', re.I)
    ins_const = re.compile(r'INSERT\s+INTO\s*(?:\{\}|\{TABLE\})\b', re.I)
    hits = []
    for p in files:
        raw = p.read_text(encoding='utf-8', errors='ignore')
        if table not in raw or column not in raw:
            continue
        src = strip_comments(raw)
        rel = p.relative_to(ROOT)
        const_bound_here = const_bound(src, real, table)
        done = False
        for m in set_pat.finditer(src):
            ctx = src[max(0, m.start() - 1200):m.start()]
            # 全名或裸表名都认：`lims` 服务大量用 search_path + `qa_lims_test_methods` 这种裸名。
            # `\b` 保证 `qa_lab_inspection_reports` 不会被当成 `reports`。
            bare_ok = bool(svc_dir) and svc_dir in p.parents
            # 常量绑定：SQL 表名是 `{}`/`{TABLE}` 占位时，靠文件级 const TABLE 认定本表。
            const_ok = const_bound_here and bool(PLACEHOLDER.search(ctx))
            if f'{real}.{table}' in ctx or (bare_ok and re.search(rf'\b{re.escape(table)}\b', ctx)) or const_ok:
                line = src[:m.start()].count('\n') + 1
                tail = src[m.start():m.start() + 160]
                kind = 'SET(param)' if ('$' in tail.split('\n')[0]) else 'SET(literal)'
                hits.append(f'{rel}:{line} {kind}')
                done = True
                break
        if done:
            continue
        bare_ok = bool(svc_dir) and svc_dir in p.parents
        ins_use = ins_pat if bare_ok else re.compile(
            rf'INSERT\s+INTO\s+{re.escape(real)}\.{re.escape(table)}\b', re.I)
        for m in ins_use.finditer(src):
            seg = src[m.end():m.end() + 1200]
            cols = seg.split(')', 1)[0]
            if re.search(rf'\b{re.escape(column)}\b', cols):
                line = src[:m.start()].count('\n') + 1
                hits.append(f'{rel}:{line} INSERT')
                break
        if not done:
            # 占位 INSERT：表名走 const TABLE，SQL 文本里是 `{}`/`{TABLE}`。
            for m in ins_const.finditer(src):
                if not const_bound_here:
                    break
                seg = src[m.end():m.end() + 1200]
                cols = seg.split(')', 1)[0]
                if re.search(rf'\b{re.escape(column)}\b', cols):
                    line = src[:m.start()].count('\n') + 1
                    hits.append(f'{rel}:{line} INSERT')
                    break
    return hits


def table_wired(files: list[Path], schema: str, table: str) -> bool:
    """这张表有没有被别的列写过——有，就说明表是活的，只是这列没做。"""
    real = resolve_schema(schema)
    full = re.compile(rf'(INSERT\s+INTO|UPDATE)\s+{re.escape(real)}\.{re.escape(table)}\b', re.I)
    bare = re.compile(rf'(INSERT\s+INTO|UPDATE)\s+{re.escape(table)}\b', re.I)
    const_write = re.compile(r'(INSERT\s+INTO|UPDATE)\s*(?:\{\}|\{TABLE\})\b', re.I)
    svc_dir = schema_svc_dir(schema)
    for p in files:
        src = strip_comments(p.read_text(encoding='utf-8', errors='ignore'))
        if full.search(src):
            return True
        if svc_dir and svc_dir in p.parents and bare.search(src):
            return True
        if const_bound(src, real, table) and const_write.search(src):
            return True
    return False


def read_mentions(files: list[Path], schema: str, table: str, column: str) -> list[str]:
    """读点：`FROM <schema>.<table>` 语句的 SELECT 列表或 WHERE 里出现了该列。

    读比写更难判：列被读但从不写，说明读它的逻辑恒为空转（NULL 不参与比较），
    这种列不能删——删了接口契约就断——但也不能加约束，得先决定补写入还是删过滤。
    """
    real = resolve_schema(schema)
    from_pat = re.compile(rf'FROM\s+(?:{re.escape(real)}\.)?{re.escape(table)}\b', re.I)
    from_const = re.compile(r'FROM\s*(?:\{\}|\{TABLE\})\b', re.I)
    hits = []
    for p in files:
        src = strip_comments(p.read_text(encoding='utf-8', errors='ignore'))
        rel = p.relative_to(ROOT)
        matched = False
        for m in from_pat.finditer(src):
            seg = src[max(0, m.start() - 900):m.start() + 500]
            if re.search(rf'\b{re.escape(column)}\b', seg) or re.search(r'SELECT\s+\*', seg, re.I):
                line = src[:m.start()].count('\n') + 1
                hits.append(f'{rel}:{line} SELECT')
                matched = True
                break
        if not matched and const_bound(src, real, table):
            for m in from_const.finditer(src):
                seg = src[max(0, m.start() - 900):m.start() + 500]
                if re.search(rf'\b{re.escape(column)}\b', seg) or re.search(r'SELECT\s+\*', seg, re.I):
                    line = src[:m.start()].count('\n') + 1
                    hits.append(f'{rel}:{line} SELECT')
                    break
    return hits


def fe_mentions(schema: str, column: str) -> list[str]:
    """前端 API 层里同名字段的 interface 文件。

    必须限定在 `apps/web/src/api/<schema>/`：字段名 `status` 全仓有上万处，
    不按 schema 收口就会把 `sw.ts` 的 HTTP `status: 503`、`api/wms/types.ts` 的
    `approval_status` 全算成「前端在用这一列」。
    """
    base = WEB / 'api' / resolve_schema(schema)
    if not base.is_dir():
        return []
    if column == 'status':
        # 泛名 `status` 在任何一个 schema 的 API 文件里都能命中，列级前端证据不成立。
        # 只有像 `inspection_status` 这种具体字段名才认。
        return []
    pat = re.compile(rf'^\s*{re.escape(column)}\??\s*:', re.M)
    out = []
    for p in base.rglob('*'):
        if p.suffix not in ('.ts', '.tsx') or '__tests__' in p.parts:
            continue
        try:
            src = p.read_text(encoding='utf-8', errors='ignore')
        except OSError:
            continue
        if pat.search(src):
            out.append(str(p.relative_to(ROOT)))
    return out


def classify(rows: int, nonnull: int, writes: list[str], fe: list[str],
             reads: list[str], wired: bool = False) -> str:
    if nonnull:
        return 'live_data'
    if rows and not writes:
        # 表在产用（有行）但这列从来没写过任何值：不是死列，是「从没启用的字段」。
        # 删列会删掉业务本来要用的位置，正确动作是补展示/写入，不是删。
        return 'table_live_column_empty'
    if writes:
        # 有写点不等于值集可推：`SET status = COALESCE($5, status)` 是前端传什么写什么，
        # 推出来的集合只是「代码目前用过的值」，签下去会挡前端新选项。
        literal = [w for w in writes if 'literal' in w]
        return 'code_ready_literal' if literal and len(literal) == len(writes) else 'code_ready_param'
    if fe:
        return 'fe_only'
    # 零写但有人读：列恒为 NULL，读它的条件永远不成立。删列会断契约，加约束没意义，
    # 真正要做的是决定「补写入」还是「删掉这段读」。
    if reads:
        return 'dead_but_read'
    # 表本身有写入（别的列在写）而这一列从没写过：表是活的，这列是没做完，
    # 动作是「补实现」，不是「归档表」。
    return 'table_wired_column_unused' if wired else 'dead'


def landed() -> set[str]:
    sql = ("select c.relnamespace::regnamespace||'.'||c.relname||'.'||a.attname "
           "from pg_constraint con join pg_class c on c.oid=con.conrelid "
           "join pg_attribute a on a.attrelid=c.oid and a.attnum=con.conkey[1] "
           "where con.conname like '%\\_sc' and con.convalidated")
    return {l.strip() for l in psql(sql).splitlines() if l.strip()}


def disposition_of(schema: str, table: str) -> tuple[str, str]:
    """整表下线的方式：改名归档还是直接删除。

    两种处置的列级结论相同（表级处理替代列级），但可追溯性不同：改名归档的数据
    还在 `_deprecated_*` 里，直接删除只能靠迁移文件回滚。判据按可测信号推导，
    不在代码里维护表名清单：
      1. 同 schema 下存在 `<table>` 的 `_deprecated_<table>_20261130` → renamed；
      2. 否则扫 `database/migrations` 里对该表的 `DROP TABLE` → dropped，并记下迁移版本。
    """
    dep = f'{schema}._deprecated_{table}_20261130'
    if psql(f"select to_regclass('{dep}') is not null").strip() == 't':
        return 'renamed', dep
    pat = re.compile(rf'drop\s+table[^;]*?\b{re.escape(schema)}\.{re.escape(table)}\b', re.I | re.S)
    ver = ''
    for f in sorted((ROOT / 'database/migrations').glob('*.sql')):
        try:
            txt = f.read_text(encoding='utf-8', errors='ignore')
        except OSError:
            continue
        if pat.search(txt):
            ver = f.name.split('_')[0]
    return 'dropped', ver


def lims_legacy_tables() -> list[dict]:
    """lims schema 里没有 `qa_` 前缀的旧表：与新表并存的新旧两套。

    这不是状态列的问题，但同一批「要不要」的判断：`lims.samples` 零行零引用，
    代码读写的是 `public.qa_lab_samples`。表级结论比列级更彻底——整表归档优先于删列。
    """
    names = psql("select table_name from information_schema.tables "
                 "where table_schema='lims' and table_type='BASE TABLE' "
                 "and table_name not like 'qa\\_%' and table_name not like '\\_deprecated%' "
                 "order by 1").splitlines()
    files = all_svc_files()
    text = {p: p.read_text(encoding='utf-8', errors='ignore') for p in files}
    out = []
    for t in names:
        n = int(psql(f'select count(*) from lims.{t}') or 0)
        refs = sum(1 for src in text.values() if f'lims.{t}' in src)
        out.append({'table': t, 'rows': n, 'refs': refs})
    return out


def collect(counts: dict | None = None) -> list[dict]:
    """counts=None 时查活库行数（--write）；给定时用报告快照里的 rows/nonnull（--check）。

    --check 不能查活库：表行数随业务随时变，`wms.inbound_orders` 从有行到零行就会把
    `table_live_column_empty` 翻成 `fe_only`，而代码一个字没改——这条门禁因此反复假红。
    判定里真正该被门禁盯住的是代码侧信号（写点/读点/前端字段/枚举），不是生产行数。
    """
    out = []
    done = landed()
    enums = pg_enums()
    for r in e1_rows():
        key, schema, table, column = r['key'], r['schema'], r['table'], r['column']
        # 表已整表归档（20261202000023 把 lims 旧表改名成 _deprecated_*_20261130）：
        # 列级裁决没有意义了，表级结论已经落地。
        if psql(f"select to_regclass('{schema}.{table}') is null") .strip() == 't':
            disp, ref = disposition_of(schema, table)
            out.append({**r, 'rows': 0, 'nonnull': 0, 'writes': [], 'fe': [], 'reads': [],
                        'enum': None, 'verdict': 'landed' if r['key'] in done else 'archived',
                        'disposition': disp, 'disposition_ref': ref})
            continue
        if counts is not None and r['key'] in counts:
            stored = counts[r['key']]
            total, nonnull = int(stored.get('rows', 0)), int(stored.get('nonnull', 0))
        else:
            total = int(psql(f'SELECT count(*) FROM {schema}.{table}') or 0)
            nonnull = int(psql(f'SELECT count({column}) FROM {schema}.{table}') or 0)
        svc_files = service_files(schema, table, r.get('owner', ''))
        writes = write_sites(svc_files, schema, table, column)
        reads = read_mentions(svc_files, schema, table, column)
        fe = fe_mentions(schema, column)
        wired = table_wired(svc_files, schema, table) if not writes else False
        verdict = 'landed' if r['key'] in done else classify(total, nonnull, writes, fe, reads, wired)
        found = enum_for(schema, table, column, enums)
        if found and verdict not in ('landed', 'live_data'):
            verdict = 'enum_typed'
        out.append({**r, 'rows': total, 'nonnull': nonnull,
                    'writes': writes, 'fe': fe, 'reads': reads,
                    'enum': {'type': found[0], 'values': found[1]} if found else None,
                    'verdict': verdict})
    return out


LABEL = {
    'archived': '整表已归档（表级处理替代列级）',
    'live_data': '有数据 · 现役字段',
    'code_ready_literal': '零数据 · 写点全字面量（值集可直接推）',
    'code_ready_param': '零数据 · 写点含参数化（值集推不出完整集合）',
    'table_live_column_empty': '表在用 · 该列从未启用',
    'enum_typed': '库里有同名枚举（值集权威，可直接进候选）',
    'table_wired_column_unused': '表在写别的列 · 这列没做',
    'dead_but_read': '零写但被读 · 读逻辑恒空转',
    'fe_only': '零写 · 仅前端有字段',
    'dead': '零非空、零写、无前端字段 · 死列',
    'landed': '已落地约束（不在本裁决范围）',
}

ADVICE = {
    'archived': '整表已下线（改名归档到 `_deprecated_*` 或直接 DROP），列级不再处理；具体方式见下表',
    'live_data': '必须定值集，不能删；按实测值 + 写点字面量并集出约束',
    'code_ready_literal': '值集从写点直接推，可直接进候选（无需业务逐列点头）',
    'code_ready_param': '写入口是 `$N`，前端传什么写什么；必须业务给完整集合',
    'table_live_column_empty': '不要删：表在产用，补前端展示/写入渠道后再定值集',
    'enum_typed': '值集取 `<schema>.<enum>` 的标签，不用问业务；写入口的参数化也被 enum 收口了',
    'table_wired_column_unused': '表是活的，这列缺实现；补写入后再定值集，别归档',
    'dead_but_read': '不能删：后端在 SELECT/WHERE 用它，但从不写。先定补写入还是删这段读',
    'fe_only': '契约虚设：先删前端字段，或补后端写入路径',
    'dead': '建议删列或整表归档；留着只会让下一轮审计重复分类',
    'landed': '已由 A/B/C/D 批落地，见 status-check-candidates',
}


def disposition_label(row: dict) -> str:
    """归档方式的人读文案：数据还在不在、回滚靠改名还是靠迁移，一眼可见。"""
    disp = row.get('disposition')
    ref = row.get('disposition_ref') or ''
    if disp == 'renamed':
        return f'改名归档 `{ref}`' if ref else '改名归档'
    if disp == 'dropped':
        return f'直接删除（迁移 `{ref}`）' if ref else '直接删除（回滚只能靠迁移）'
    return '—'


def render(rows: list[dict]) -> str:
    n = len(rows)
    order = ['landed', 'archived', 'live_data', 'enum_typed', 'table_live_column_empty', 'code_ready_literal',
             'code_ready_param', 'fe_only', 'table_wired_column_unused', 'dead_but_read', 'dead']
    cnt = {k: sum(1 for r in rows if r['verdict'] == k) for k in order}
    L = ['# 状态列死活裁决（2026-11-30）', '',
         f'E1 的 {n} 列，表有页面但列从未在界面出现。把它当「词表要不要定」来问是错的问题——'
         '先看这列到底有没有人写、有没有数据、前端有没有字段。判据见 '
         '`scripts/gen-status-dead-column-report.py` 顶部注释。', '',
         '| 判定 | 列数 | 处理 |', '| --- | --- | --- |']
    for k in order:
        L.append(f'| {LABEL[k]} | **{cnt[k]}** | {ADVICE[k]} |')
    L.append('')

    for k in order:
        sub = [r for r in rows if r['verdict'] == k]
        if not sub:
            continue
        if k == 'archived':
            L += [f'## {LABEL[k]}（{len(sub)} 列）', '', f'> {ADVICE[k]}', '',
                  '| 列 | 表级处理 | 表行数 | 该列非空 | 写点 | 前端字段 |',
                  '| --- | --- | --- | --- | --- | --- |']
            for r in sub:
                w = r['writes'][0] if r['writes'] else '—'
                f = r['fe'][0] if r['fe'] else '—'
                L.append(f"| `{r['key']}` | {disposition_label(r)} | {r['rows']} | {r['nonnull']} | "
                         f"`{w}` | `{f}` |")
            L.append('')
            continue
        L += [f'## {LABEL[k]}（{len(sub)} 列）', '', f'> {ADVICE[k]}', '',
              '| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |', '| --- | --- | --- | --- | --- |']
        for r in sub:
            w = r['writes'][0] if r['writes'] else '—'
            f = r['fe'][0] if r['fe'] else '—'
            L.append(f"| `{r['key']}` | {r['rows']} | {r['nonnull']} | "
                     f"`{w}` | `{f}` |")
        L.append('')
        if k == 'enum_typed':
            L += ['| 列 | 枚举类型 | 值集 |', '| --- | --- | --- |']
            for r in sub:
                e = r['enum'] or {}
                L.append(f"| `{r['key']}` | `{e.get('type', '—')}` | "
                         + ', '.join(f'`{v}`' for v in e.get('values', [])) + ' |')
            L.append('')

    legacy = lims_legacy_tables()
    if legacy:
        dead_t = [t for t in legacy if t['rows'] == 0 and t['refs'] == 0]
        L += ['## 附：lims 新旧表并存（表级，顺带）', '',
              f'`lims` schema 里有 {len(legacy)} 张没有 `qa_` 前缀的旧表，与另一套 `qa_` 前缀表并存。'
              f'其中 **{len(dead_t)} 张零行、零代码引用**——这些都该整表归档，比逐列定词表彻底：', '',
              '| 表 | 行数 | 代码引用文件数 | 建议 |', '| --- | --- | --- | --- |']
        for t in legacy:
            advice = '整表归档' if (t['rows'] == 0 and t['refs'] == 0) else '有人用，逐表看'
            L.append(f"| `lims.{t['table']}` | {t['rows']} | {t['refs']} | {advice} |")
        L.append('')

    L += ['## 复跑', '', '```bash',
          'python3 scripts/gen-status-dead-column-report.py --write',
          'python3 scripts/gen-status-dead-column-report.py --check', '```', '']
    return '\n'.join(L)


def probe() -> int:
    """反证：把报告副本里的一列判定改掉，--check 必须报「判定漂移」。

    只改临时副本（--report），真实报告一个字节都不动——门禁的反证本身
    不能变成对受保护数据的写操作。
    """
    import tempfile

    if not OUT_JSON.exists():
        print('[probe] 真实报告不存在，先 --write', file=sys.stderr)
        return 1
    data = json.loads(OUT_JSON.read_text(encoding='utf-8'))
    if not data.get('rows'):
        print('[probe] 报告无 rows，无法构造漂移', file=sys.stderr)
        return 1
    flipped = json.loads(json.dumps(data))
    target = flipped['rows'][0]
    target['verdict'] = '__probe_flipped__'
    with tempfile.TemporaryDirectory() as tmp:
        bad = Path(tmp) / 'bad.json'
        bad.write_text(json.dumps(flipped, ensure_ascii=False), encoding='utf-8')
        # 反证只验「判据能不能判红」，不验环境新鲜度：库里落后时 --check 会先 rc=2
        # 退出，那样 probe 会在旧库机器上永远报「判据失灵」，把环境问题伪装成判据问题。
        env = {**os.environ, 'STATUS_DEAD_COLUMNS_ALLOW_STALE': '1'}
        r = subprocess.run([sys.executable, __file__, '--check', '--report', str(bad)],
                           capture_output=True, text=True, env=env)
        hit = '判定漂移' in (r.stdout + r.stderr) and target['key'] in (r.stdout + r.stderr)
        ok = r.returncode == 1 and hit
        print(f"[probe] 改坏 {target['key']} 的判定 → rc={r.returncode} 命中={hit}："
              f'{"判红正确" if ok else "判据失灵"}')

    # 归档方式的区分必须真的落到 md 上，且老报告（没有 disposition 字段）不能炸
    base = {'rows': 0, 'nonnull': 0, 'writes': [], 'fe': [], 'reads': [], 'enum': None,
            'verdict': 'archived', 'schema': 'x', 'table': 'y', 'column': 'status'}
    sample = [
        {**base, 'key': 'x.y.status', 'disposition': 'renamed',
         'disposition_ref': 'x._deprecated_y_20261130'},
        {**base, 'key': 'p.q.status', 'disposition': 'dropped', 'disposition_ref': '20261212051240'},
        {**base, 'key': 'u.v.status'},
    ]
    try:
        md = render(sample)
    except (RuntimeError, OSError, ValueError) as exc:
        print(f'[probe] render 归档小节失败：{exc}', file=sys.stderr)
        return 1
    checks = {
        'renamed 标出改名归档': '改名归档 `x._deprecated_y_20261130`' in md,
        'dropped 标出迁移版本': '直接删除（迁移 `20261212051240`）' in md,
        '缺 disposition 走兜底': '| `u.v.status` | — |' in md,
    }
    for name, okk in checks.items():
        print(f'[probe] {name}：{"ok" if okk else "失灵"}')
    return 0 if ok and all(checks.values()) else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--probe', action='store_true',
                    help='反证：拿一份改坏的报告副本跑 --check，断言判红（不碰真实报告）')
    ap.add_argument('--report', type=str, default=None,
                    help='--check 比对的报告路径（默认 docs/database/status-dead-columns-2026-11-30.json）')
    a = ap.parse_args()

    global STALE_DB_HINT

    if a.probe:
        return probe()

    print(f'[dead-columns] 目标库 {DSN}（来源 {DSN_SOURCE}）', file=sys.stderr)
    stale = assert_target_is_fresh()
    if stale:
        if stale.startswith('[dead-columns] NOTE'):
            print(stale, file=sys.stderr)
        elif os.environ.get('STATUS_DEAD_COLUMNS_ALLOW_STALE') == '1':
            # 显式放行：只剩诊断用途。把「结论不可用于 --check」再说一遍，
            # 因为下面 --check 会照常返回 0/1，容易被当成合并依据。
            print('[dead-columns] WARN ' + stale, file=sys.stderr)
            print('[dead-columns] WARN STATUS_DEAD_COLUMNS_ALLOW_STALE=1 已放行：'
                  '本次结论仅诊断用，不可作为合并依据', file=sys.stderr)
            STALE_DB_HINT = (
                '  ⚠ 目标库落后于仓库迁移 head（见上，已按 ALLOW_STALE=1 放行）。'
                '本次 verdict 可能按「约束尚未创建」计算，结论仅诊断用。'
            )
        elif a.check:
            # 门禁口径：环境没达标就不判。旧库上「刚好无漂移」的绿是假绿——
            # 这正是本脚本存在的理由，不能在 --check 上退化成 WARN。
            print('[dead-columns] ERROR 环境未达标，--check 不执行判定（rc=2）：' + stale,
                  file=sys.stderr)
            return 2
        else:
            # --write 仍允许（刷新报告本身需要能跑），但必须说清这份报告是拿旧库写的。
            STALE_DB_HINT = (
                '  ⚠ 目标库落后于仓库迁移 head（见上）。本次 verdict 可能按「约束尚未创建」计算，'
                '漂移结论请先刷新库或换库复查。'
            )
            print('[dead-columns] WARN ' + stale, file=sys.stderr)
            print('[dead-columns] WARN 正在用旧库 --write：产物只当草稿，'
                  '刷新库后需重跑并与 --check 对齐', file=sys.stderr)

    old_rows: list[dict] = []
    if a.check:
        report = Path(a.report) if a.report else OUT_JSON
        if not report.exists():
            print('[dead-columns] FAIL 缺报告，先跑 --write', file=sys.stderr)
            return 1
        old_rows = json.loads(report.read_text(encoding='utf-8'))['rows']
    try:
        rows = collect({r['key']: r for r in old_rows} if a.check else None)
    except (RuntimeError, OSError, ValueError) as exc:
        # fail-closed：psql 缺失 / 库不可达 / 证据文件坏 → 明确报错并 rc=2，
        # 绝不产出空报告让 --check 或 --write 在“没有库”的情况下假装通过。
        print(f'[dead-columns] ERROR 无法取数（psql 缺失或库不可达）：{exc}', file=sys.stderr)
        return 2
    md = render(rows)
    payload = json.dumps({'generated': '2026-11-30', 'rows': rows}, ensure_ascii=False, indent=2) + '\n'

    if a.check:
        old = {r['key']: r['verdict'] for r in old_rows}
        new = {r['key']: r['verdict'] for r in rows}
        # 只比判定，不比整篇 md：报告里有表行数，而生产库行数随时在变，
        # 拿整篇文本比对会让这条门禁天天假 FAIL。行数用报告快照（见 collect），
        # 所以这里的漂移只可能来自代码侧信号变化，消息也按「代码变了」写。
        drift = {k: (old.get(k), new[k]) for k in new if old.get(k) != new[k]}
        if drift:
            print(f'[dead-columns] FAIL {len(drift)} 列判定漂移（代码侧信号变了），重跑 --write：',
                  file=sys.stderr)
            if STALE_DB_HINT:
                print(STALE_DB_HINT, file=sys.stderr)
            for k, (o, n) in list(drift.items())[:5]:
                print(f'  - {k}: {o} → {n}', file=sys.stderr)
            return 1
        print(f'[dead-columns] PASS {len(rows)} 列判定未漂移')
        return 0

    OUT_MD.write_text(md, encoding='utf-8')
    OUT_JSON.write_text(payload, encoding='utf-8')
    cnt = {}
    for r in rows:
        cnt[r['verdict']] = cnt.get(r['verdict'], 0) + 1
    print(f'[dead-columns] 已写 {OUT_MD.relative_to(ROOT)}（{len(rows)} 列，{cnt}）')
    return 0


if __name__ == '__main__':
    sys.exit(main())
