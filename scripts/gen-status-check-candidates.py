#!/usr/bin/env python3
"""把 status-evidence 的 A/C 级口径写成候选迁移，放在 migrations_deferred/ 等业务点头。

为什么不直接进 database/migrations/
------------------------------------
A 级是「代码这么说」，不等于「业务认这个」。批量上约束一旦口径错了，业务写第一个
新状态就会被 CHECK 拒掉（B1 回退 330 个 borrowed 就是这么踩的）。所以这里的产物是
**草稿**：`ADD CONSTRAINT ... NOT VALID` 只对未来写入生效，历史行不校验；等业务
确认值集、人肉看过一遍数据分布，再把它挪进 database/migrations/ 并追加 VALIDATE。

产物
----
  migrations_deferred/20261203000001_status_check_candidates.sql
  docs/database/status-check-candidates-2026-11-30.md   （给人看的确认清单）
  docs/database/status-pg-enums-2026-11-30.json         （库内枚举快照，人肉触发刷新）

库内枚举为什么要落快照
----------------------
D 段里「值本来就在数据库枚举里」的列只能靠查库拿到。原实现每次生成都直连
`dbname=topems_prod`：连得上和连不上会生成两份不同的草稿，`--check` 也就无法在
无库机器（CI 的 Gate ST、干净 worktree）上判真伪，只能整体 SKIP —— 于是「输入
改了、草稿没重生成」的漂移一路落进 main（2026-12-30：`lims.inspection_records`
被改名成 `_deprecated_` 后，草稿里还留着它）。现在生成只读快照，刷新快照是单独的
显式动作，人和评审都看得见。

用法
----
  python3 scripts/gen-status-check-candidates.py --write           # 只读快照，可在无库机器跑
  python3 scripts/gen-status-check-candidates.py --check           # sql/md 与输入是否同步
  python3 scripts/gen-status-check-candidates.py --refresh-enums   # 连库刷新枚举快照（需 DB）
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
UNDECIDED = ROOT / 'docs/database/status-undecided-2026-11-30.json'
OUT_SQL = ROOT / 'migrations_deferred/20261203000001_status_check_candidates.sql'
OUT_MD = ROOT / 'docs/database/status-check-candidates-2026-11-30.md'
SIBLING = ROOT / 'docs/database/status-sibling-vocabulary-2026-11-30.json'
CLOSURE = ROOT / 'docs/database/status-flow-closure-2026-11-30.json'
ENUM_SNAPSHOT = ROOT / 'docs/database/status-pg-enums-2026-11-30.json'
CNAME_MAX = 63


def load() -> tuple[list[dict], list[dict], list[dict]]:
    """A/C 两级，外加「证据自相矛盾」的一小撮单独拎出来。

    前端两个文件对同一列给出互不包含的值集时（rd.deploys：发布页按 active/inactive/archived，
    配置页还留着 success/failed/running），并集是两个页面都不认的第三种集合。
    把它们混在候选里，等于拿一个错误的闸门去等业务签字。
    """
    d = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    c_ok, conflicts = [], []
    for item in d.get('C_single', []):
        if any(ev.get('conflict') for ev in item.get('evidence', [])):
            conflicts.append(item)
        else:
            c_ok.append(item)
    return d.get('A_confirmed', []), c_ok, conflicts


DB_VALUES_RE = re.compile(r"DB_VALUES:\s*&'static\s*\[&'static\s*str\]\s*=\s*&\[([^\]]*)\]")


def load_contract_columns() -> list[dict]:
    """值域没写进 SQL、但后端枚举里有 DB_VALUES 的列（status-undecided 的 has_contract）。

    这类不需要业务设计值集 —— 值已经在代码里定死了，只是没进数据库。
    """
    if not UNDECIDED.exists():
        return []
    d = json.loads(UNDECIDED.read_text(encoding='utf-8'))
    out = []
    for c in d.get('columns', []):
        if c.get('verdict') != 'has_contract':
            continue
        values: list[str] = []
        where = ''
        for hit in c.get('hits', []):
            f = ROOT / hit['file']
            if not f.suffix == '.rs' or not f.exists():
                continue
            m = DB_VALUES_RE.search(f.read_text(encoding='utf-8', errors='ignore'))
            if m:
                values = [v.strip().strip('\'"') for v in m.group(1).split(',') if v.strip()]
                where = f"{hit['file']}::DB_VALUES"
                break
        if values:
            schema, table, col = c['key'].split('.')
            out.append({'key': c['key'], 'schema': schema, 'table': table, 'column': col,
                        'evidence': [{'values': values, 'where': where}]})
    return out


def load_sibling_columns() -> list[dict]:
    """第六轮补证的产物：同主体已确认词表、外键继承、以及流转设计里已抽出迁移边的列。

    这三档的共同点是「值集有代码侧依据、但还没进库」。它们跟 A/C/D 一样只是候选，
    不因为是继承来的就少一次业务确认 —— 继承错一次，整条业务链一起错。

    upgrade_flow 这一档要过 `status-flow-closure` 的闭合性检查才收：流转边只覆盖
    被迁移过的值，生产代码里还可能存在只在 WHERE 里出现的值（`quality_status = 'rejected'`）。
    没闭合的列在这里被剔掉 —— 它的值集本身就不成立，不是「待签字」的问题。
    """
    out = []
    closed: dict[str, dict] = {}
    if CLOSURE.exists():
        for r in json.loads(CLOSURE.read_text(encoding='utf-8')).get('rows', []):
            if r.get('closed'):
                closed[r['key']] = r
    if SIBLING.exists():
        d = json.loads(SIBLING.read_text(encoding='utf-8'))
        for r in d.get('rows', []):
            if r.get('verdict') in ('inherit_fk', 'inherit_subject'):
                if r.get('values'):
                    out.append({'key': r['key'], 'schema': r['schema'], 'table': r['table'],
                                'column': r['column'],
                                'evidence': [{'values': r['values'], 'where': r.get('why', '')}]})
    for key, r in sorted(closed.items()):
        out.append({'key': key, 'schema': r['schema'], 'table': r['table'],
                    'column': r['column'],
                    'evidence': [{'values': r['allowed'],
                                  'where': f"status-flow-closure（生产写读闭合，{r['owner']}）"}]})
    return out


ENUM_SQL = (
    "select c.table_schema||'.'||c.table_name||'.'||c.column_name||'='||t.typname||'='||"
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


def load_enum_columns() -> list[dict]:
    """库里的 PG 枚举：比任何代码扫描都硬的值源。

    `bi.reports.status` 的写入是 `$3::bi.report_status::text`，闭包审计按字面量扫不到，
    把它判成「值集只来自 tests」。但库里 `bi.report_status` 本来就是六值枚举——
    值在数据库里写着，反而没人看。这一档直接取枚举标签当值集。
    """
    if not ENUM_SNAPSHOT.exists():
        print(f'[candidates] 提示：缺少枚举快照 {ENUM_SNAPSHOT.relative_to(ROOT)}，'
              '本次按「库内枚举为空」生成（需要这一档时先跑 --refresh-enums）', file=sys.stderr)
        return []
    data = json.loads(ENUM_SNAPSHOT.read_text(encoding='utf-8'))
    out = []
    for row in data.get('columns', []):
        key, typ, vals = row['key'], row['type'], row['values']
        schema, table, column = key.split('.')
        out.append({'key': key, 'schema': schema, 'table': table, 'column': column,
                    'evidence': [{'values': list(vals),
                                  'where': f'pg-enum（{typ}）'}]})
    return out


def refresh_enums() -> int:
    """连库把 status 枚举列写成快照（唯一需要 DB 的入口，显式调用）。"""
    dsn = os.environ.get('TOPEMS_AUDIT_DSN') or os.environ.get('DATABASE_URL') or 'dbname=topems_prod'
    r = subprocess.run(['psql', dsn, '-tAc', ENUM_SQL], capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f'[candidates] FAIL 读库内枚举失败（{dsn}）：{r.stderr.strip()[:300]}')
    columns = []
    for line in r.stdout.splitlines():
        if not line.strip():
            continue
        key, typ, vals = line.split('=')
        columns.append({'key': key, 'type': typ, 'values': vals.split(',')})
    payload = {
        'note': '库内 status 枚举快照。由 scripts/gen-status-check-candidates.py --refresh-enums 生成，'
                '只读不手改；刷新后需重跑 --write 并一起提交。',
        'source_dsn': dsn if not dsn.startswith('dbname=') else 'dbname=topems_prod',
        'generated_at': subprocess.run(['date', '-u', '+%Y-%m-%dT%H:%M:%SZ'],
                                       capture_output=True, text=True).stdout.strip(),
        'query': ' '.join(ENUM_SQL.split()),
        'columns': columns,
    }
    ENUM_SNAPSHOT.write_text(json.dumps(payload, ensure_ascii=False, indent=1) + '\n', encoding='utf-8')
    print(f'[candidates] 已刷新 {ENUM_SNAPSHOT.relative_to(ROOT)}（{len(columns)} 列）')
    return 0


APPLIED_GLOB = 'database/migrations/*_status_check_batch_*.sql'


def load_applied() -> dict[str, str]:
    """已经落地的候选：key → 落地它的迁移版本。

    不标出来的话，这份清单会一直说「42 列待签字」，而其中一部分库里已经有约束了，
    业务签完也不知道该不该再执行一次。按 glob 扫，新增批次不用改这里。
    """
    import re as _re
    out: dict[str, str] = {}
    for p in sorted(ROOT.glob(APPLIED_GLOB)):
        ver = p.name.split('_')[0]
        for key in _re.findall(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←',
                               p.read_text(encoding='utf-8'), _re.M):
            out.setdefault(key, ver)
    return out


def values_of(item: dict) -> list[str]:
    """取该列所有证据来源的并集，保持稳定顺序。"""
    seen: list[str] = []
    for ev in item.get('evidence', []):
        for v in ev.get('values', []):
            if v not in seen:
                seen.append(v)
    return seen


def cname(item: dict) -> str:
    return f"ck_{item['table']}_{item['column']}_sc"[:CNAME_MAX]


def evidence_kind(item: dict) -> str:
    """这一列的值集是从哪类证据得来的——决定它能不能不签字直接落地。

    A/B 段都有「代码里写死的唯一值源」，这一类是可以机械判定的；其余三类
    只是「有人这么设计过」或「页面这么显示」，照抄就等于把设计意图当成已实现事实。
    """
    where = (item.get('evidence') or [{}])[0].get('where', '')
    if '_status.rs' in where or 'DB_VALUES' in where:
        return '模块常量'
    if '-check-candidates-' in where:
        return '历史草案'
    if 'STATUS_COLOR_MAP' in where or 'STATUS_LABEL_MAP' in where:
        return '前端表'
    if 'col_description' in where:
        return '库列注释'
    if 'models/mod.rs' in where:
        return 'Rust 枚举'
    if 'status-flow-closure' in where:
        return '写读闭合'
    if 'pg-enum' in where:
        return '库内枚举'
    return '其他'


def lit(v: str) -> str:
    return "'" + v.replace("'", "''") + "'"


def render_sql(a: list[dict], c: list[dict], d: list[dict] | None = None,
               s: list[dict] | None = None, done: dict[str, str] | None = None) -> str:
    done = done or {}
    L = ['-- 候选迁移（未应用）：no_evidence 列的状态 CHECK 约束',
         '-- 生成：python3 scripts/gen-status-check-candidates.py --write',
         f'-- 依据：docs/database/status-evidence-2026-11-30.json（A 级 {len(a)} / C 级 {len(c)}）',
         f'-- 其中 {len(done)} 列已落地（{", ".join(sorted(set(done.values())))}），',
         '-- 本文件保留它们仅为追溯；重复执行会因约束已存在而失败。',
         '--',
         '-- 使用方式：',
         '--   1. 业务逐行确认值集（清单 docs/database/status-check-candidates-2026-11-30.md）',
         '--   2. 挪进 database/migrations/ 并把版本号改成当前账本之后',
         '--   3. 先跑 NOT VALID（本文件内容），再单独 VALIDATE，确认历史行没有违例',
         '--',
         '-- 全部用 NOT VALID：对既有行不做校验，只拦未来写入。空表上这是唯一安全的加法；',
         '-- 有数据的列（hrm.employees 等）必须等 VALIDATE 通过才算真正落地。',
         '']

    for title, items in (('A 级 · 模块声明为该列唯一值源', a),
                         ('C 级 · 单源线索，需业务复核', c),
                         ('D 级 · 值在枚举 DB_VALUES 里，只是没进库', d or []),
                         ('S 级 · 继承 / 流转边 / 库内枚举', s or [])):
        if not items:
            continue
        L += [f'-- {"=" * 70}', f'-- {title}（{len(items)} 列）', f'-- {"=" * 70}', '']
        for it in items:
            vals = values_of(it)
            if not vals:
                continue
            mark = f'  -- ✅ 已落地（{done[it["key"]]}）' if it['key'] in done else ''
            L.append(f"-- {it['key']}  ← {it['evidence'][0]['where'] if it.get('evidence') else '?'}{mark}")
            L.append(f"--   证据类型：{evidence_kind(it)}")
            L.append(f"ALTER TABLE {it['schema']}.{it['table']}")
            L.append(f"    ADD CONSTRAINT {cname(it)}")
            L.append(f"    CHECK ({it['column']} IN ({', '.join(lit(v) for v in vals)})) NOT VALID;")
            L.append(f"-- ALTER TABLE {it['schema']}.{it['table']} VALIDATE CONSTRAINT {cname(it)};")
            L.append('')
    return '\n'.join(L)


def render_md(a: list[dict], c: list[dict], d: list[dict] | None = None,
              s: list[dict] | None = None, done: dict[str, str] | None = None,
              conflicts: list[dict] | None = None) -> str:
    d, s, done, conflicts = d or [], s or [], done or {}, conflicts or []
    cand_keys = {it['key'] for it in a + c + d + s}
    # 已落地集合里有候选表之外的列（G 批 9 列是按人工复核直接落地的，
    # 不属于 A/C/D/S 任何证据段），总量取并集，否则「剩余」会算成负数。
    total = len(cand_keys | set(done))
    pending = len(cand_keys - set(done))
    vers = ', '.join(f'`{v}`' for v in sorted(set(done.values())))
    L = ['# 状态 CHECK 约束候选清单（2026-11-30）', '',
         f'来自 `status-evidence` 的 A/C/D 三级与 `status-sibling-vocabulary` 的 S 级'
         f'（含库内 PG 枚举），共 {total} 列。'
         f'其中 **{len(done)} 列已落地**（{vers}，空表上 NOT VALID + VALIDATE），'
         f'剩余 {pending} 列待签字。草稿在 '
         '`migrations_deferred/20261203000001_status_check_candidates.sql`。', '',
         '确认方式：对每一行回答「代码现在的这几个值，就是业务要的吗」。同意就在清单上打勾，'
         '有异议直接写出正确值集——不需要重新描述业务，只要纠偏。', '']

    for title, items, note in (
        ('A 级 · 可直接点头（%d 列）' % len(a), a,
         '模块头声明「该列唯一值源」，且归属服务的写入 SQL 里没有词表外字面量（已机械校验）。'),
        ('C 级 · 单源线索（%d 列）' % len(c), c,
         '只有一个来源给出值集，没有第二个来源交叉验证。业务确认时请多看一眼是否有遗漏值。'),
        ('D 级 · 枚举已定值（%d 列）' % len(d), d,
         '这些列的值在 `*_status.rs` 的 `DB_VALUES` 里写死了，SQL 只是没写死。'),
        ('S 级 · 继承 / 流转边 / 库内枚举（%d 列）' % len(s), s,
         '「写读闭合」＝流转边抽出的值集，且该服务里所有 `列 = \'值\'`（生产代码，'
         '不含 `tests/`）都落在集合内；「其他」＝外键/同主体继承；'
         '「库内枚举」＝列上有对应的 PG enum 类型，标签就是值集（比代码扫描权威）。'),
    ):
        if not items:
            continue
        L += [f'## {title}', '', note, '',
              '| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |', '| --- | --- | --- | --- | --- | --- |']
        for i, it in enumerate(items, 1):
            vals = ', '.join(f'`{v}`' for v in values_of(it))
            where = it['evidence'][0]['where'] if it.get('evidence') else '—'
            done_mark = f'✅ {done[it["key"]]}' if it['key'] in done else '☐'
            L.append(f"| {i} | `{it['key']}` | {vals} | {evidence_kind(it)} | `{where}` | {done_mark} |")
        L.append('')

    if conflicts:
        L += ['## 证据自相矛盾（%d 列，不进候选）' % len(conflicts), '',
              '同一列在前端多个文件里的常量互不包含，并集是两个页面都不认的第三种集合。'
              '这类列先生成不出闸门——先把页面统一，再回来看值集。', '',
              '| # | 列 | 并集（不可用） | 冲突来源 |', '| --- | --- | --- | --- |']
        for i, it in enumerate(conflicts, 1):
            vals = ', '.join(f'`{v}`' for v in values_of(it))
            where = it['evidence'][0]['where'] if it.get('evidence') else '—'
            L.append(f"| {i} | `{it['key']}` | {vals} | `{where}` |")
        L.append('')

    L += ['## 证据类型说明', '',
          '- **模块常量**：`*_status.rs` 里的 `DB_VALUES`，代码写死的唯一值源。A/B 批已落地的全是这一类。',
          '- **历史草案**：`docs/database/*-check-candidates-2026-11-22.sql`，上一轮的设计目标，未实施。'
          '照抄前必须复核前提——这些草案假设的旧约束（如 `ck_batches_status_standard`）现在库里已不存在。',
          '- **前端表**：`STATUS_COLOR_MAP` / `STATUS_LABEL_MAP`，页面只对认识的键配色，'
          '未知值降级 `default` 而不报错，因此它证明「页面见过这些值」，不证明「只有这些值」。',
          '- **库列注释 / Rust 枚举**：单点信息，无第二来源交叉。', '']

    L += ['## 复跑', '', '```bash', 'python3 scripts/gen-status-check-candidates.py --write',
          'python3 scripts/gen-status-check-candidates.py --check', '```', '',
          '`--check` 比对生成结果与已存文件，evidence json 变了而草稿没跟着变就 FAIL。', '']
    return '\n'.join(L)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--refresh-enums', action='store_true')
    args = ap.parse_args()

    if args.refresh_enums:
        return refresh_enums()

    a, c, conflicts = load()
    d = load_contract_columns()
    done = load_applied()
    # enum 命中优先：库里写着的标签比「代码里有枚举但没 DB_VALUES」硬。
    enums = {it['key']: it for it in load_enum_columns()}
    for group in (a, c, d):
        for it in group:
            if it['key'] in enums:
                it['evidence'] = enums[it['key']]['evidence'] + it['evidence']
    # 已落地列不过滤：S 段要给读者看全貌（落地项打 ✅），只有 A/C/D 已收录的才去重。
    seen = {it['key'] for it in (*a, *c, *d)}
    s = [it for it in (load_sibling_columns() + list(enums.values())) if it['key'] not in seen]
    dedup, keys = [], set()
    for it in s:
        if it['key'] in keys:
            continue
        keys.add(it['key'])
        dedup.append(it)
    s = dedup
    sql = render_sql(a, c, d, s, done)
    md = render_md(a, c, d, s, done, conflicts)

    if args.check:
        fails = []
        for path, text in ((OUT_SQL, sql), (OUT_MD, md)):
            if not path.exists():
                fails.append(f'缺少 {path.relative_to(ROOT)}')
            elif path.read_text(encoding='utf-8') != text:
                fails.append(f'{path.relative_to(ROOT)} 与 evidence json 不同步')
        if fails:
            print(f'[candidates] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            print('[candidates] 重跑 --write', file=sys.stderr)
            return 1
        print(f'[candidates] PASS 候选 {len(a) + len(c) + len(d) + len(s)} 列与 evidence 一致')
        return 0

    if args.write:
        OUT_SQL.parent.mkdir(exist_ok=True)
        OUT_SQL.write_text(sql, encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        print(f'[candidates] 已写 {OUT_SQL.relative_to(ROOT)}（{len(a) + len(c) + len(d) + len(s)} 列）')
        print(f'[candidates] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
