#!/usr/bin/env python3
"""B1 补证：为 no_evidence 的 status 列挖代码侧证据，缩小需要业务确认的范围。

为什么需要这个脚本
------------------
`gen-status-check-constraints.py` 只能看数据库：表空 + 同域无既有 CHECK 值集，就判
no_evidence，一律推给业务。但这批列里有相当一部分在代码里其实有明确口径——状态模块
的文件头注释直接写「schema.table.column 的唯一值源」，历史候选 DDL 写明了值集来源，
前端有 STATUS_CONFIG 常量。这些证据散在仓库里，不扫就只能整批问业务。

本脚本不改数据库、不生成迁移，只做一件事：把 137 个 no_evidence 列按"代码侧证据强度"
重新分层，让业务只需裁定真正含糊的那几条。

分级（自上而下，先命中先定级）
------------------------------
  A_confirmed   两个以上独立来源给出一致值集；或命中状态模块（S1，注释声明唯一值源）
  B_conflict    多个来源都有值，但值集不一致 —— 必须业务裁定，不能自动采用
  C_single      只有一个来源有值 —— 可作为候选，仍需业务确认
  D_no_evidence_has_ui   无代码证据，但前端找得到对应页面/表单
  E_no_evidence_no_ui    无代码证据，前端也找不到对应界面（疑似未开发功能或死列）
  X_deprecated  表已改名 `_deprecated_*` —— 不该再问业务，应从 catalog 剔除

证据源
------
  S1 状态模块     svc/**/modules/*_status.rs 的 `pub enum X` + `DB_VALUES`，
                  取 enum 定义上方注释里的 `schema.table.column` 三元组作为绑定依据
  S2 枚举名匹配   兜底：{Entity}{Column} / {Column} 命名的 Rust enum，且 enum 所在
                  服务 == 该表的运行时归属服务（跨域同名枚举是噪声，不计入）
  S3 历史候选 DDL docs/database/*status-check-candidates*.sql 里的
                  `ALTER TABLE x.y ADD CONSTRAINT ... CHECK (col ... ARRAY[...])`
  S4 前端配置     apps/web 中直接引用该表的文件里的 STATUS/STATE 常量对象
  S5 列注释       pg col_description 里写了取值的（如 "success/failed"）

A 级还要额外过一道「写入自洽」：模块声明了词表，但写入 SQL 里如果还写着词表外的裸字面量，
说明声明与使用点已经脱节，这份词表不能算数，直接降 B 交业务裁定。判定只在「同一段 SQL 上下文
里出现过该表名」时生效，否则 `status = 'active'` 这种会到处误命中。

用法
----
  python3 scripts/audit-status-evidence.py                      # 只打印分层摘要
  python3 scripts/audit-status-evidence.py --write              # 同时写文档 + JSON
  python3 scripts/audit-status-evidence.py --dsn "dbname=topems_prod" --write
"""
from __future__ import annotations

import argparse
import collections
import glob
import importlib.util
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_MD = os.path.join(ROOT, 'docs', 'database', 'status-evidence-2026-11-30.md')
OUT_JSON = os.path.join(ROOT, 'docs', 'database', 'status-evidence-2026-11-30.json')

# 历史残留 `plugin_*` schema → 真身服务 schema 的显式白名单归一（与 dead-column 报告同口径）。
# 只列已核实真身的映射；规则推导可能误伤 plugin_code / plugin_crm 等其他 plugin_ 前缀。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)

TRIP = re.compile(r'\b([a-z][a-z0-9_]*)\.([a-z][a-z0-9_]*)\.([a-z][a-z0-9_]*)\b')
VAL_LIT = re.compile(r'"([a-z][a-z0-9_]{1,24})"')
# 头注释常把多列写成 `schema.table.col_a / col_b / col_c`——后两个是裸列名，
# TRIP 抓不到。不展开就会漏证：outbound_execution_status.rs 明确声明了 3 列共用一套值，
# 旧逻辑只绑到第一个 picking_status，packing_status / shipping_status 白掉进「无证据」。
TRIP_BARE = re.compile(r'\b([a-z][a-z0-9_]*)\.([a-z][a-z0-9_]*)\.([a-z][a-z0-9_]*)((?:\s*/\s*`?[a-z][a-z0-9_]*`?)+)')


def trips_of(text: str) -> list[str]:
    """注释里声明的所有「schema.table.column」，展开 `a.b.c / d / e` 的裸列名缩写。"""
    out: list[str] = []
    for m in TRIP_BARE.finditer(text):
        s, t, c, tail = m.group(1), m.group(2), m.group(3), m.group(4)
        out.append(f'{s}.{t}.{c}')
        for b in re.findall(r'/\s*`?([a-z][a-z0-9_]*)`?', tail):
            out.append(f'{s}.{t}.{b}')
    for m in TRIP.finditer(text):
        out.append('.'.join(m.groups()))
    return list(dict.fromkeys(out))


def load_gen():
    """复用生成器的 catalog 加载 / 探针 / 分级，避免两套逻辑漂移。"""
    path = os.path.join(ROOT, 'scripts', 'gen-status-check-constraints.py')
    spec = importlib.util.spec_from_file_location('gen_status_check', path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def read(path: str) -> str:
    try:
        with open(path, encoding='utf-8', errors='ignore') as fh:
            return fh.read()
    except OSError:
        return ''


def walk_sources(suffixes: tuple[str, ...], roots: tuple[str, ...]) -> list[str]:
    out = []
    for root in roots:
        base = os.path.join(ROOT, root)
        if not os.path.isdir(base):
            continue
        for dp, dirs, files in os.walk(base):
            dirs[:] = [d for d in dirs if d not in ('node_modules', 'target', '.git')]
            for f in files:
                if f.endswith(suffixes):
                    out.append(os.path.join(dp, f))
    return out


def camel(s: str) -> str:
    return ''.join(w.capitalize() for w in re.split(r'[_\-\s]+', s) if w)


def singular(s: str) -> str:
    if s.endswith('ies') and len(s) > 3:
        return s[:-3] + 'y'
    if s.endswith(('sses', 'shes', 'ches', 'xes', 'zes')):
        return s[:-2]
    if s.endswith('s') and not s.endswith('ss'):
        return s[:-1]
    return s


def svc_of(path: str) -> str:
    m = re.match(r'^(?:.*/)?svc/([^/]+)/', path)
    if m:
        return m.group(1)
    m = re.match(r'^(?:.*/)?svc/([^/]+)/', path.replace(ROOT + os.sep, ''))
    return m.group(1) if m else ''


def rel(path: str) -> str:
    return os.path.relpath(path, ROOT)


# ---------------------------------------------------------------- 证据源

def scan_status_modules() -> list[dict]:
    """S1：状态模块。按 enum 段落切，取该 enum 前注释里的三元组作为绑定的列。"""
    mods = []
    for path in walk_sources('.rs', ('svc', 'lib', 'packages')):
        src = read(path)
        if 'DB_VALUES' not in src:
            continue
        positions = [(m.group(1), m.start()) for m in re.finditer(r'pub enum (\w+)', src)]
        parsed = []
        for i, (name, start) in enumerate(positions):
            end = positions[i + 1][1] if i + 1 < len(positions) else len(src)
            seg = src[start:end]
            m = re.search(r'(?:pub )?const DB_VALUES\s*:\s*\[&(?:\'static )?str;\s*\d+\]\s*=\s*\[([^\]]*)\]', seg)
            if not m:
                continue
            values = VAL_LIT.findall(m.group(1))
            if not values or len(values) > 40:
                continue
            prev = positions[i - 1][1] if i > 0 else 0
            parsed.append({'enum': name, 'values': values, 'ctx': src[prev:start]})
        if not parsed:
            continue
        # 头部注释可能一口气声明多列，且文件里对应多个 enum —— 按出现顺序一一绑定。
        # 只绑注释里声明过的那前几个 enum，剩下的用自己的段前注释（settlement_center_status.rs
        # 就是这种：头注释声明 2 列，文件里有 3 个 enum）。
        head = src[:positions[0][1]] if positions else src[:3000]
        head_trips = trips_of(head)
        if 1 < len(head_trips) <= len(parsed):
            for item, trip in zip(parsed, head_trips):
                mods.append({'key': trip, 'values': item['values'],
                             'where': f"{rel(path)}::{item['enum']}", 'note': '模块头声明唯一值源'})
            continue
        if len(head_trips) > len(parsed):
            # 头注释声明 N 列、文件只有 1 个 enum：这是「一组列共用一套值」，
            # 不是顺序绑定。全部绑同一个 enum，不要因为数量不等就丢掉。
            if len(parsed) == 1:
                for trip in head_trips:
                    mods.append({'key': trip, 'values': parsed[0]['values'],
                                 'where': f"{rel(path)}::{parsed[0]['enum']}",
                                 'note': '模块头声明多列共用值集'})
                continue
        for item in parsed:
            trips = trips_of(item['ctx'])
            if not trips:
                trips = trips_of(src[max(0, positions[0][1] - 4000):positions[0][1]])
            for trip in trips:
                mods.append({'key': trip, 'values': item['values'],
                             'where': f"{rel(path)}::{item['enum']}", 'note': '模块头声明唯一值源'})
    return mods


def scan_rust_enums() -> list[dict]:
    """S2 的枚举池：所有 Status/State 结尾的 enum 及其 DB 值集（取 DB_VALUES 或 variant snake_case）。"""
    out = []
    for path in walk_sources('.rs', ('svc', 'lib', 'packages')):
        src = read(path)
        if 'enum ' not in src:
            continue
        for m in re.finditer(r'pub enum (\w+(?:Status|State)\w*)\s*\{', src):
            name = m.group(1)
            depth, j = 0, src.find('{', m.end() - 1)
            while j < len(src):
                if src[j] == '{':
                    depth += 1
                elif src[j] == '}':
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            body = src[m.end():j]
            after = src[j:j + 2500]
            db = re.search(r'(?:pub )?const DB_VALUES\s*:\s*\[&(?:\'static )?str;\s*\d+\]\s*=\s*\[([^\]]*)\]', after)
            if db:
                values = VAL_LIT.findall(db.group(1))
            else:
                values = []
                pending = None
                for line in body.split('\n'):
                    t = line.strip()
                    r = re.match(r'#\[(?:serde|sqlx)\(rename\s*=\s*"([^"]+)"', t)
                    if r:
                        pending = r.group(1)
                        continue
                    v = re.match(r'([A-Z][A-Za-z0-9_]*)\s*(?:\{|,|\(|$)', t)
                    if v and not t.startswith(('/', '#', '//')):
                        values.append(pending or re.sub(r'(?<!^)(?=[A-Z])', '_', v.group(1)).lower())
                        pending = None
            if 1 < len(values) <= 40:
                out.append({'enum': name, 'values': values, 'file': rel(path),
                            'line': src[:m.start()].count('\n') + 1})
    return out


def scan_candidate_ddl() -> list[dict]:
    """S3：docs/database 下的历史候选 CHECK 草稿。"""
    out = []
    for path in sorted(glob.glob(os.path.join(ROOT, 'docs', 'database', '*status-check-candidates*.sql'))):
        src = read(path)
        src_note = ''
        for line in src.split('\n'):
            if '来源' in line:
                src_note = line.strip(' -\t')
                break
        for stmt in src.split(';'):
            m = re.search(r'ALTER\s+TABLE\s+([a-z_]+)\.([a-z_]+)', stmt, re.I)
            arr = re.search(r'ARRAY\s*\[([^\]]*)\]', stmt, re.I)
            col = re.search(r'CHECK\s*\(\s*(\w+)', stmt, re.I)
            if not (m and arr and col):
                continue
            values = re.findall(r"'([^']+)'", arr.group(1))
            if values:
                out.append({'key': f'{m.group(1)}.{m.group(2)}.{col.group(1)}', 'values': values,
                            'where': rel(path), 'note': src_note[:120]})
    return out


def scan_column_comments(dsn: str, cols: list[dict]) -> list[dict]:
    """S5：pg 列注释里直接写了取值。"""
    parts = []
    for i, c in enumerate(cols):
        parts.append(
            f"select {i}, col_description('{c['schema']}.{c['table']}'::regclass, "
            f"(select attnum from pg_attribute where attrelid='{c['schema']}.{c['table']}'::regclass "
            f"and attname='{c['column']}'))"
        )
    sql = '\\set ON_ERROR_STOP off\n' + ';\n'.join(parts) + ';\n'
    tmp = os.path.join(ROOT, 'tmp', f'.status-evidence-{os.getpid()}.sql')
    os.makedirs(os.path.dirname(tmp), exist_ok=True)
    with open(tmp, 'w', encoding='utf-8') as fh:
        fh.write(sql)
    try:
        out = subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-f', tmp],
                             capture_output=True, text=True).stdout
    finally:
        os.unlink(tmp)
    res = []
    for line in out.splitlines():
        p = line.split('\t')
        if len(p) >= 2 and p[1].strip():
            c = cols[int(p[0])]
            values = [v.strip() for v in re.split(r'[/、,，|：:]', p[1])
                      if re.match(r'^[a-z][a-z0-9_]*$', v.strip())]
            if len(values) >= 2:
                res.append({'key': f"{c['schema']}.{c['table']}.{c['column']}",
                            'values': values, 'where': 'pg col_description', 'note': p[1].strip()[:120]})
    return res


STATUS_CONST_OBJ = re.compile(r'(?:export\s+)?const\s+(\w*(?:STATUS|STATE)\w*)\s*(?::[^=]+)?=\s*\{([^{}]*)\}', re.S)
STATUS_CONST_ARR = re.compile(r'(?:export\s+)?const\s+(\w*(?:STATUS|STATE)\w*)\s*(?::[^=]+)?=\s*\[([^\[\]]*)\]', re.S)
FE_NOISE = {'label', 'color', 'value', 'primary', 'success', 'warning', 'default', 'error',
            'info', 'secondary', 'text', 'title', 'icon'}
# MUI 颜色名。`STATUS_COLOR_MAP` 这类对象是「状态值 → 颜色」的映射，键才是状态值；
# 但 success / error / warning 这些词同时是状态名又是颜色名，按 FE_NOISE 一律剔键
# 会把 rd.builds 的 success 状态整条抹掉，生成出一个会拒绝合法值的候选。
PALETTE = {'default', 'primary', 'secondary', 'success', 'error', 'warning', 'info', 'text', 'inherit'}


def scan_frontend(tables: set[str], ref_map: dict[str, list[str]]) -> list[dict]:
    """S4：前端 STATUS/STATE 常量。只在"该表被前端直接引用"且常量/文件名带表主体词时采信。"""
    out = []
    for key in sorted(tables):
        files = [f for f in ref_map.get(key, []) if f.startswith('apps/web/src')]
        if not files:
            continue
        base = key.split('.', 1)[1]
        for pre in UI_PREFIX:
            if base.startswith(pre) and len(base) > len(pre) + 3:
                base = base[len(pre):]
                break
        stem = singular(base).split('_')[-1] if '_' in base else singular(base)
        if len(stem) < 4:
            continue
        values, wheres = set(), []
        for f in files:
            src = read(os.path.join(ROOT, f))
            fname = os.path.basename(f).lower()
            for m in STATUS_CONST_OBJ.finditer(src):
                if stem not in m.group(1).lower() and stem not in fname:
                    continue
                pairs = re.findall(r'["\']?([A-Za-z][A-Za-z0-9_]*)["\']?\s*:\s*["\']([A-Za-z][A-Za-z0-9_]*)["\']',
                                   m.group(2))
                is_palette = bool(pairs) and all(v.lower() in PALETTE for _, v in pairs)
                if is_palette:
                    # 「状态 → 颜色」映射：键是值集，值只是配色，校验方向反过来用。
                    got = [k for k, _ in pairs if not k.isupper()]
                    got = [v for v in (x.lower() for x in got) if re.fullmatch(r'[a-z][a-z0-9_]*', v)]
                else:
                    got = [v for v in re.findall(r'["\']?([a-z][a-z0-9_]*)["\']?\s*:', m.group(2))
                           if v not in FE_NOISE]
                if len(got) >= 2:
                    values |= set(got)
                    wheres.append((f'{f}#{m.group(1)}', set(got)))
            for m in STATUS_CONST_ARR.finditer(src):
                if stem not in m.group(1).lower() and stem not in fname:
                    continue
                got = re.findall(r"value:\s*'([a-z][a-z0-9_]*)'", m.group(2))
                if len(got) >= 2:
                    values |= set(got)
                    wheres.append((f'{f}#{m.group(1)}', set(got)))
        if values:
            # 值集是多源并集，where 也必须写全——只记第一个来源会让人以为值集来自那一个常量。
            uniq = sorted({w for w, _ in wheres})
            # 两个来源的值集互不包含＝前端自己都没定下来（rd.deploys 就是这样：
            # release.ts 按 active/inactive/archived，deploy.ts 还留着 success/failed）。
            # 这种并集不能当候选：合出来的集合两个页面都不认。
            sets = [s for _, s in wheres if s]
            conflict = any(not (a <= b or b <= a) for i, a in enumerate(sets) for b in sets[i + 1:])
            out.append({'table': key, 'values': sorted(values),
                        'where': ' + '.join(uniq),
                        'note': '前端源冲突' if conflict else '前端状态常量',
                        **({'conflict': True} if conflict else {})})
    return out


def build_ref_map(keys: list[tuple[str, str]]) -> dict[str, list[str]]:
    """表 → 引用它的源码文件（相对路径）。表名按 "schema.table" 或带引号的裸表名匹配。"""
    files = walk_sources(('.rs', '.ts', '.tsx', '.yaml', '.yml'), ('svc', 'lib', 'apps/web/src', 'packages'))
    texts = [(rel(p), read(p)) for p in files]
    out = {}
    for schema, table in keys:
        real = resolve_schema(schema)
        q = re.compile(re.escape(f'{schema}.{table}'))
        qr = re.compile(re.escape(f'{real}.{table}')) if real != schema else q
        t = re.compile(r'["\'`]' + re.escape(table) + r'["\'`]')
        out[f'{schema}.{table}'] = [p for p, s in texts if q.search(s) or qr.search(s) or t.search(s)]
    return out


def table_owner(ref_map: dict[str, list[str]]) -> dict[str, str]:
    out = {}
    for key, files in ref_map.items():
        c = collections.Counter(svc_of(f) for f in files if svc_of(f))
        out[key] = c.most_common(1)[0][0] if c else ''
    return out


UI_PREFIX = ('portal_', 'qa_lims_', 'qa_lab_', 'qa_', 'core_', 'federation_', 'intelligent_gw_',
             'lims_', 'analytics_', 'portal')


def ui_markers(schema: str, table: str) -> list[str]:
    """把表名转成前端文件名里可能出现的词（保守，宁可漏判也不误判）。"""
    base = table
    for pre in UI_PREFIX:
        if base.startswith(pre) and len(base) > len(pre) + 3:
            base = base[len(pre):]
            break
    words = [w for w in base.split('_') if w]
    if not words:
        return []
    # 只用整表名的驼峰形式（含单数化）；不拆末词，避免 records / status 这类通用词误命中
    marks = {camel(base), camel(singular(base))}
    return [m for m in marks if len(m) >= 6]


def scan_ui_presence(keys: list[tuple[str, str, str]]) -> dict[str, tuple[str, bool]]:
    """判断该表在前端有没有页面，以及该列有没有在页面里出现过。

    返回 {schema.table: (命中的前端文件, 该列是否在页面出现)}。

    列级判定只对具名列（`inspection_status`、`marital_status` 这种）做；`status` / `state`
    是通用列名，任何页面都会出现，判了也是假阳性，一律按 False 处理（保守）。
    """
    files = walk_sources(('.ts', '.tsx'), ('apps/web/src/components', 'apps/web/src/schemas', 'apps/web/src/module-configs'))
    names = [(rel(p), os.path.basename(p), p) for p in files]
    out = {}
    for schema, table, col in keys:
        marks = ui_markers(schema, table)
        hit = ''
        for path, base, full in names:
            low = base.lower()
            if any(m.lower() in low for m in marks):
                hit = path
                break
        shown = False
        if hit and col not in ('status', 'state'):
            # 用完整列名判定，不拆词干：`approval_status` 拆成 `approval` 会被页面上的
            # 「审批」按钮文案 / handleApprove 误命中，而页面实际判断的可能是另一列。
            src = read(os.path.join(ROOT, hit))
            shown = col in src or camel(col) in src
        out[f'{schema}.{table}'] = (hit, shown)
    return out


# ---------------------------------------------------------------- 汇总

def scan_write_literals(items: list[dict]) -> dict[str, list[str]]:
    """写入自洽校验：模块声明了词表，但写入 SQL 里如果还写着词表外的裸字面量，那份词表就是假的。

    只在「同一段 SQL 上下文里出现过该表名」时才计入 —— `status = 'active'` 这种在别的表的
    语句里到处都是，不限定表名会把噪声当成证据（第一版就是这么误报 2 条的）。
    """
    if not items:
        return {}
    cache = {}
    for svc in {it['owner'] for it in items if it['owner']}:
        files = walk_sources('.rs', (f'svc/{svc}',))
        cache[svc] = [(rel(p), read(p)) for p in files]
    out = {}
    for it in items:
        allowed = set()
        for e in it['evidence']:
            allowed |= set(e['values'])
        bad = []
        for path, src in cache.get(it['owner'], []):
            for m in re.finditer(rf"\b{re.escape(it['column'])}\s*=\s*'([a-z][a-z0-9_]*)'", src):
                ctx = src[max(0, m.start() - 900):m.start() + 200]
                if not re.search(rf'\b{re.escape(it["table"])}\b', ctx):
                    continue
                if m.group(1) not in allowed:
                    line = src[:m.start()].count('\n') + 1
                    bad.append(f'{path}:{line} 写了 {m.group(1)}')
        if bad:
            out[it['key']] = bad
    return out


def classify(evidence: list[dict], ui_hit: str, col_shown: bool, table: str) -> str:
    if table.startswith('_deprecated_'):
        return 'X_deprecated'
    vals = {tuple(sorted(set(e['values']))) for e in evidence}
    # 多个来源（含 S1 内部多 enum 误绑）给出不同值集 → 一律交业务裁定，不能挑一个用
    if len(vals) >= 2:
        return 'B_conflict'
    # S1 是模块头注释显式声明的「该列唯一值源」，单源即足以定级
    if any(e['src'] == 'S1_状态模块' for e in evidence):
        return 'A_confirmed'
    if len(evidence) >= 2 and len(vals) == 1:
        return 'A_confirmed'
    if evidence:
        return 'C_single'
    # 界面能直接看到这一列，业务看页面就能回答
    if ui_hit and col_shown:
        return 'D_has_ui_column'
    # 表有页面但这列从没在页面出现 —— 字段只走接口，或功能没做
    if ui_hit:
        return 'E1_table_live_column_unused'
    return 'E2_table_unused'


def frontend_const_values(path: str, name: str) -> set[str] | None:
    """从单个前端文件里取某个 STATUS/STATE 常量的值集，供 --check 复核。

    抽取规则必须和 scan_frontend 保持一致：`X_COLOR_MAP` 是「状态 → 颜色」，
    键才是值集。两条路径用了不同规则的话，门禁会把正确的写法和自己判成不一致。
    """
    full = os.path.join(ROOT, path)
    if not os.path.isfile(full):
        return None
    src = read(full)
    for m in STATUS_CONST_OBJ.finditer(src):
        if m.group(1) != name:
            continue
        pairs = re.findall(r'["\']?([A-Za-z][A-Za-z0-9_]*)["\']?\s*:\s*["\']([A-Za-z][A-Za-z0-9_]*)["\']',
                           m.group(2))
        if pairs and all(v.lower() in PALETTE for _, v in pairs):
            got = [re.sub(r'(?<!^)(?=[A-Z])', '_', k).lower() for k, _ in pairs if not k.isupper()]
            return {v for v in got if re.fullmatch(r'[a-z][a-z0-9_]*', v)}
        return {v for v in re.findall(r'["\']?([a-z][a-z0-9_]*)["\']?\s*:', m.group(2))
                if v not in FE_NOISE}
    for m in STATUS_CONST_ARR.finditer(src):
        if m.group(1) == name:
            return set(re.findall(r"value:\s*'([a-z][a-z0-9_]*)'", m.group(2)))
    return None


def verify_doc() -> int:
    """--check：JSON 里记录的每条证据必须仍然成立（文件在、enum 在、值集未变）。

    这是防"文档过期"的门禁：状态模块或历史候选 DDL 被改了而文档没重跑时，
    A 级列的词表就与代码脱节了，必须报出来而不是悄悄留着。
    """
    if not os.path.isfile(OUT_JSON):
        print(f'[evidence] 缺少 {rel(OUT_JSON)}，先跑 --write', file=sys.stderr)
        return 1
    groups = json.load(open(OUT_JSON, encoding='utf-8'))
    fails = []
    for items in groups.values():
        for it in items:
            for e in it.get('evidence', []):
                where = e.get('where', '')
                path_part = where.split('#')[0].split('::')[0].split(':')[0]
                if not path_part or path_part == 'pg col_description':
                    continue
                full = os.path.join(ROOT, path_part)
                if not os.path.isfile(full):
                    fails.append(f"{it['key']}: 证据文件已不存在 {where}")
                    continue
                if '::' in where:
                    enum = where.split('::', 1)[1]
                    src = read(full)
                    m = re.search(rf'pub enum {re.escape(enum)}\b', src)
                    if not m:
                        fails.append(f"{it['key']}: {path_part} 里找不到 enum {enum}")
                        continue
                    # 取该 enum 到下一个 pub enum 之间的片段
                    nxt = re.search(r'pub enum \w+', src[m.end():])
                    seg = src[m.end(): m.end() + nxt.start()] if nxt else src[m.end():]
                    db = re.search(r'(?:pub )?const DB_VALUES\s*:\s*\[&(?:\'static )?str;\s*\d+\]\s*=\s*\[([^\]]*)\]', seg)
                    if db:
                        # 有 DB_VALUES 就严格比它 —— 不能退到"段内出现过该字面量"，
                        # 因为 as_str()/Display 里的 match 分支会让旧值残留，探针就测不出来
                        pool = set(VAL_LIT.findall(db.group(1)))
                    else:
                        pool = set(VAL_LIT.findall(seg))
                        body = seg.split('impl', 1)[0]
                        for v in re.findall(r'\n\s*([A-Z][A-Za-z0-9_]*)', body):
                            pool.add(re.sub(r'(?<!^)(?=[A-Z])', '_', v).lower())
                    missing = [v for v in e['values'] if v not in pool]
                    if missing:
                        fails.append(f"{it['key']}: {enum} 已不含 {','.join(missing)}（文档 "
                                     f"{','.join(e['values'])}）")
                elif '#' in where:
                    # 前端常量证据：原来只查了「文件在」，常量被改名/改值都不会报。
                    # 结果就是页面换了值域、文档里的候选仍在等人签字。
                    # 值集是多源并集，所以校验也必须按并集比——逐源比会把正确结果判成缺值。
                    total: set[str] = set()
                    for part in where.split(' + '):
                        fp, _, const = part.partition('#')
                        got = frontend_const_values(fp, const)
                        if got is None:
                            fails.append(f"{it['key']}: {part} 里找不到该常量")
                            continue
                        total |= got
                    missing = [v for v in e['values'] if v not in total]
                    extra = sorted(total - set(e['values']))
                    if missing:
                        fails.append(f"{it['key']}: 前端常量已不含 {','.join(missing)}"
                                     f"（文档 {','.join(e['values'])}）")
                    if extra:
                        # 代码多出来的值同样要报：候选少了值，签下去就是拒绝合法写入。
                        fails.append(f"{it['key']}: 前端常量新增 {','.join(extra)} 未进文档")
    # A 级的词表还必须与写入代码一致：模块说一套、SQL 写另一套时，这份词表不能用
    for key, bad in scan_write_literals(groups.get('A_confirmed', [])).items():
        fails.append(f'{key}: 写入 SQL 出现词表外字面量 → {bad[0]}')

    if fails:
        print(f'[evidence] FAIL {len(fails)} 处证据与代码脱节：', file=sys.stderr)
        for f in fails:
            print(f'  - {f}', file=sys.stderr)
        return 1
    print('[evidence] PASS 文档中的代码证据仍全部成立')
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default=os.environ.get('TOPEMS_AUDIT_DSN', 'dbname=topems_prod'))
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    args = ap.parse_args()

    if args.check:
        return verify_doc()

    gen = load_gen()
    catalog = json.load(open(gen.CATALOG, encoding='utf-8'))
    uncovered, constraints = catalog['uncovered'], catalog['constraints']
    probed = gen.probe(args.dsn, uncovered)
    buckets = gen.classify(uncovered, constraints, probed)
    cols = buckets['no_evidence']
    if not cols:
        print('[evidence] 没有 no_evidence 列，无需补证', file=sys.stderr)
        return 0

    keys = [(c['schema'], c['table']) for c in cols]
    ref_map = build_ref_map(list(dict.fromkeys(keys)))
    owner = table_owner(ref_map)
    idx = {f"{c['schema']}.{c['table']}.{c['column']}" for c in cols}

    evidence: dict[str, list[dict]] = collections.defaultdict(list)
    for e in scan_status_modules():
        if e['key'] in idx:
            evidence[e['key']].append({**e, 'src': 'S1_状态模块'})
    for e in scan_candidate_ddl():
        if e['key'] in idx:
            evidence[e['key']].append({**e, 'src': 'S3_历史候选DDL'})
    for e in scan_column_comments(args.dsn, cols):
        if e['key'] in idx:
            evidence[e['key']].append({**e, 'src': 'S5_列注释'})

    # S2 兜底：仅当该列还没有 S1 证据、且 enum 所在服务 == 表归属服务时才采信
    have = set(evidence)
    enum_pool = scan_rust_enums()
    dup = collections.Counter(e['enum'] for e in enum_pool)
    for c in cols:
        key = f"{c['schema']}.{c['table']}.{c['column']}"
        if key in have:
            continue
        own = owner.get(f"{c['schema']}.{c['table']}", '')
        cands = {f'{camel(singular(c["table"]))}{camel(c["column"])}',
                 f'{camel(singular(c["table"]))}Status' if c['column'] in ('status', 'state') else '',
                 camel(c['column'])}
        for e in enum_pool:
            if e['enum'] not in cands or svc_of(e['file']) != own or not own:
                continue
            note = f'枚举名匹配，同属 {own}'
            if dup[e['enum']] > 1:
                note += f'；全仓有 {dup[e["enum"]]} 处同名枚举，需核对是否同一套值'
            evidence[key].append({'key': key, 'values': e['values'],
                                  'where': f"{e['file']}:{e['line']}::{e['enum']}",
                                  'note': note, 'src': 'S2_枚举名匹配'})
            break

    tables = {f"{c['schema']}.{c['table']}" for c in cols}
    for e in scan_frontend(tables, ref_map):
        key = f"{e['table']}.status"
        if key in idx:
            evidence[key].append({'key': key, 'values': e['values'], 'where': e['where'],
                                  'note': e['note'], 'src': 'S4_前端CONFIG',
                                  **({'conflict': True} if e.get('conflict') else {})})

    ui = scan_ui_presence([(c['schema'], c['table'], c['column']) for c in cols])
    groups = collections.defaultdict(list)
    for c in cols:
        key = f"{c['schema']}.{c['table']}.{c['column']}"
        ui_hit, col_shown = ui.get(f"{c['schema']}.{c['table']}", ('', False))
        g = classify(evidence.get(key, []), ui_hit, col_shown, c['table'])
        groups[g].append({'key': key, 'schema': c['schema'], 'table': c['table'], 'column': c['column'],
                          'evidence': evidence.get(key, []),
                          'ui': ui_hit, 'ui_column_shown': col_shown,
                          'owner': owner.get(f"{c['schema']}.{c['table']}", '')})

    # A 级还要过一道写入自洽：模块声明的词表，写入 SQL 里必须真的只用这些值。
    # 出现词表外字面量说明「声明」与「使用点」已经脱节，那份词表不能算数，降 B 由业务裁定。
    offenders = scan_write_literals(groups.get('A_confirmed', []))
    if offenders:
        keep = []
        for it in groups.get('A_confirmed', []):
            if it['key'] in offenders:
                it['write_offenders'] = offenders[it['key']]
                groups['B_conflict'].append(it)
            else:
                keep.append(it)
        groups['A_confirmed'] = keep

    order = ['A_confirmed', 'B_conflict', 'C_single', 'D_has_ui_column',
             'E1_table_live_column_unused', 'E2_table_unused', 'X_deprecated']
    print(f'[evidence] no_evidence {len(cols)} 列')
    for g in order:
        print(f'  {g:26s} {len(groups.get(g, [])):3d}')
    need_biz = sum(len(groups.get(g, [])) for g in order[1:-1])
    print(f'  → 可由代码证据直接落地的 {len(groups.get("A_confirmed", []))} 列；'
          f'仍需业务处理 {need_biz} 列；建议剔除 {len(groups.get("X_deprecated", []))} 列')

    if args.write:
        write_docs(groups, order, len(cols))
    return 0


HEAD = {
    'A_confirmed': ('A 级 · 代码侧明确声明', '命中状态模块的「该列唯一值源」声明，或多个独立来源给出一致值集，'
                                          '且写入 SQL 里没有词表外的裸字面量（写入自洽已校验）。'
                                          '这是代码当前的口径，业务点头即可并入词表；但这不等于业务真相，'
                                          '确认时请顺带核一眼「代码现在的口径是否就是业务要的口径」。'),
    'B_conflict': ('B 级 · 来源冲突', '多个来源都有值但互不一致。**不能用任何一方的值直接加约束**，'
                                    '必须业务裁定到底以哪套为准（或重新定义）。'),
    'C_single': ('C 级 · 单源线索', '只有一个来源有值。可作为候选提交业务确认，不能自动采用。'),
    'D_has_ui_column': ('D 级 · 界面能看到这一列', '代码里没有取值口径，但该列名确实出现在前端页面里。'
                                                '业务打开页面就能回答，成本最低。'),
    'E1_table_live_column_unused': ('E1 · 表有页面，但这列界面上没有', '表本身是活的（有页面在读写），'
                                                                   '可该列从没在页面出现过 —— 多半是只给接口用，'
                                                                   '或者功能做到一半。业务要先判断「这个字段还要不要展示/使用」。'),
    'E2_table_unused': ('E2 · 表也找不到页面', '代码与前端文件名里都找不到对应页面。这类要么是未开发功能，'
                                             '要么是死表 —— 也可能页面用了别的命名。建议先判断'
                                             '「这张表还要不要」，再谈词表。'),
    'X_deprecated': ('X · 已弃用表', '表已改名 `_deprecated_*`，列不该再进 B1 清单。'
                                    '建议从 `status-check-catalog.json` 剔除，不要拿去问业务。'),
}


def write_docs(groups, order, total):
    lines = [
        f'# status 列代码侧证据挖掘（no_evidence {total}）',
        '',
        '> 生成器：`scripts/audit-status-evidence.py --write`（重跑会覆盖本文件，勿手改）',
        f'> 输入：`docs/database/status-check-catalog.json` 的 no_evidence 分级，当前 **{total} 列**',
        '',
        '## 结论',
        '',
    ]
    for g in order:
        n = len(groups.get(g, []))
        if n:
            lines.append(f'- **{HEAD[g][0]}**：{n} 列')
    evidence_n = sum(len(groups.get(g, [])) for g in ('A_confirmed', 'B_conflict', 'C_single'))
    blind_n = sum(len(groups.get(g, [])) for g in ('D_has_ui_column',
                                                  'E1_table_live_column_unused', 'E2_table_unused'))
    lines += [
        '',
        f'**一句话**：{total} 列里只有 {evidence_n} 列在代码里有取值口径，剩下 {blind_n} 列'
        f'在界面上根本看不到（要么字段只给接口用，要么表本身没人用）。所以这批不该按「{total} 个词表」'
        '去问业务，而应先问「这些表和字段还要不要」——不要的列，补约束没有意义。',
        '',
        'A 级可以一次性确认后进批次 2；B 级需要业务裁定；C 级是候选；',
        'D/E1/E2 三级按「界面上能不能看到」区分，回答成本依次降低、越往后越接近「删掉算了」。',
        '',
    ]
    for g in order:
        items = groups.get(g, [])
        if not items:
            continue
        lines += [f'## {HEAD[g][0]}（{len(items)} 列）', '', HEAD[g][1], '']
        if g in ('A_confirmed', 'B_conflict', 'C_single'):
            lines += ['| 列 | 候选值集 | 来源 |', '| --- | --- | --- |']
            for it in sorted(items, key=lambda x: x['key']):
                for e in it['evidence']:
                    vals = ', '.join(f'`{v}`' for v in e['values'])
                    lines.append(f"| `{it['key']}` | {vals} | {e['src']} · `{e['where']}` — {e['note']} |")
            lines.append('')
        else:
            lines += ['| 列 | 表归属服务 | 前端页面 | 该列在页面出现 |', '| --- | --- | --- | --- |']
            for it in sorted(items, key=lambda x: x['key']):
                lines.append(f"| `{it['key']}` | {it['owner'] or '—'} | {it['ui'] or '（无）'} | "
                             f"{'是' if it.get('ui_column_shown') else '否'} |")
            lines.append('')
    lines += [
        '## 复跑',
        '',
        '```bash',
        'python3 scripts/audit-status-evidence.py            # 只看分层',
        'python3 scripts/audit-status-evidence.py --write    # 重写本文件 + JSON',
        '```',
        '',
        '脚本不写数据库、不生成迁移。A 级确认后，仍需业务明确词表才会进',
        '`gen-status-check-constraints.py` 的输入 —— 代码证据只缩小提问范围，不替代业务确认。',
        '',
    ]
    os.makedirs(os.path.dirname(OUT_MD), exist_ok=True)
    with open(OUT_MD, 'w', encoding='utf-8') as fh:
        fh.write('\n'.join(lines))
    with open(OUT_JSON, 'w', encoding='utf-8') as fh:
        json.dump(groups, fh, ensure_ascii=False, indent=1)
    print(f'[evidence] 已写 {rel(OUT_MD)} 与 {rel(OUT_JSON)}')


if __name__ == '__main__':
    sys.exit(main())
