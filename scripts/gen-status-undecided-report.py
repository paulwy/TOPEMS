#!/usr/bin/env python3
"""35 个「值域空白」列的去留决策单。

问题
----
status-flow-design 里有 35 列，写入时值是绑定参数、代码里没有字面量、也没有状态比较。
值域可能藏在三个地方：后端 DTO、OpenAPI 契约、前端下拉。本脚本把这三个地方都翻一遍，
给出「这一列到底有没有人定义过值域」的客观答案，而不是让业务凭记忆回答。

判定（按证据强度从高到低）
--------------------------
  has_contract    OpenAPI / 枚举里给出了取值 → 有值域定义，只是没落进 SQL，补后端枚举即可
  passthrough     只出现在 DTO / SQL 里，没有任何取值约束 → 纯透传，接口契约缺一段
  fe_only         只在页面代码里出现 → 前端自造，后端未认
  unreferenced    三个地方都没有 → 没有任何人定义过，建议标注未实现或删列

用法
----
  python3 scripts/gen-status-undecided-report.py --write
  python3 scripts/gen-status-undecided-report.py --check    # 不重扫全文，只校验 unreferenced 仍零引用
"""

from __future__ import annotations

import argparse
import bisect
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-undecided-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-undecided-2026-11-30.json'
SRC_ROOTS = ['svc', 'lib', 'apps/web/src']
CONTRACT_DIRS = ['docs/api']
EXTS = ('.rs', '.ts', '.tsx', '.yaml', '.yml', '.json')
GENERIC = {'status', 'state', 'phase', 'stage', 'result'}


def camel(snake: str) -> str:
    parts = snake.split('_')
    return parts[0] + ''.join(p.capitalize() for p in parts[1:])


def load_blank_columns() -> list[dict]:
    d = json.loads(FLOW.read_text(encoding='utf-8'))
    return [c for c in d['columns'] if not c['values']]


def read_tree(roots: list[str], exts: tuple[str, ...]) -> dict[str, str]:
    out: dict[str, str] = {}
    for root in roots:
        base = ROOT / root
        if not base.exists():
            continue
        for dp, dns, fns in os.walk(base):
            dns[:] = [d for d in dns if d not in ('target', 'node_modules', 'dist', '.git')]
            for fn in fns:
                if fn.endswith(exts):
                    p = Path(dp) / fn
                    try:
                        out[str(p.relative_to(ROOT))] = p.read_text(encoding='utf-8', errors='ignore')
                    except OSError:
                        pass
    return out


ENUM_HINT = re.compile(r'(?i)\benum\s+([A-Za-z_][A-Za-z_0-9]*)')
SQL_LIT = re.compile(r'r(#+)?"(.*?)"\1', re.S)


def table_stem(table: str) -> str:
    """表名的主体词，用于判断一个枚举是不是这张表的。

    devices → Device / inbound_orders → InboundOrder / qa_fmea_items → QaFmeaItem
    """
    base = table[:-1] if table.endswith('s') else table
    return ''.join(p.capitalize() for p in base.split('_'))


def build_text_index(src: list[tuple[str, str, str]]) -> tuple[str, list[int], list[int]]:
    """把所有源文件的小写正文拼成一段语料，供「表归属」证据一次检索。

    旧实现里每判定一列，就要把正文从头扫两遍（`schema.table` 与 `"table"` 各一次），
    35 列合计十几亿次字符比较，`--check` 单次 100 秒量级，CI 上两跑就撞 300 秒上限。
    拼成语料后同一张表只扫一遍，判据口径不变，耗时降到秒级。
    """
    chunks: list[str] = []
    starts: list[int] = []
    order: list[int] = []
    pos = 0
    for i, (_path, _text, low) in enumerate(src):
        starts.append(pos)
        order.append(i)
        chunks.append(low)
        chunks.append('\x00')
        pos += len(low) + 1
    return ''.join(chunks), starts, order


def files_containing(corpus: str, starts: list[int], order: list[int],
                     probes: list[str]) -> set[int]:
    """语料里出现过任一探针的文件下标集合（探针不含分隔符，不会跨文件）。"""
    hit: set[int] = set()
    for probe in probes:
        pos = 0
        while True:
            k = corpus.find(probe, pos)
            if k < 0:
                break
            hit.add(order[bisect.bisect_right(starts, k) - 1])
            pos = k + 1
    return hit


def table_probes(schema: str, table: str) -> list[str]:
    """一张表的两个正文归属探针：全限定名与带引号的裸表名。"""
    return [f'{schema}.{table}'.lower(), f'"{table.lower()}"']


def evidence_for(col: str, schema: str, table: str, src: list[tuple[str, str, str]],
                 table_files: set[int]) -> dict:
    """只有三类证据算数：DTO 字段定义、SQL 里出现该列、名字对得上的枚举。

    弱证据（字符串里出现过一次）一律丢弃 —— 上一版就是被 `list_devices` 这种函数名
    和别的表的 `ProjectApprovalStatus` 骗过去，15 列被判成「有契约」。
    """
    hits: list[tuple[str, str, str]] = []
    stem = table_stem(table)
    stem_low = stem.lower()
    segs = [seg for seg in table.split('_') if len(seg) >= 6]
    # DTO 证据必须挂在「名字对得上的结构体」里：`struct InboundOrderItem { inspection_status: ... }`
    # 单纯在某个文件里出现 `status: String` 不算 —— 那是任意一张表的 status。
    parts = table.split('_')
    names = {stem}
    if len(parts) > 2:
        # 明细表的字段常被塞进父表结构体（inbound_order_items 的 inspection_status
        # 实际写在 struct InboundOrder 里），父表名也算
        names.add(''.join(p.capitalize() for p in parts[:-1]))
    dto_re = re.compile(
        '(?is)\\b(?:struct|interface|class)\\s+(?:'
        + '|'.join(re.escape(n) for n in sorted(names, key=len, reverse=True))
        + r')\w*\s*\{[^}]*?\b' + re.escape(col) + r'\s*:')

    for idx, (path, text, low) in enumerate(src):
        # 归属约束：文件路径要带这个表的主体词，或正文里出现 schema.table 全限定名。
        # 少了这条，`HashMap` 会让 gis.maps 命中所有含 map 的文件，`device_id` 同理。
        # 正文那一侧由 files_containing 预先算好（table_files），这里只查路径。
        path_low = path.lower().replace('_', '')
        if idx not in table_files and stem_low not in path_low \
                and not any(seg in path_low for seg in segs):
            continue
        is_contract = path.startswith(tuple(CONTRACT_DIRS))

        if dto_re.search(text):
            # 页面里的 interface 与后端 struct 同等对待，只是记到 fe_type 便于区分责任方
            hits.append((path, 'fe_type' if path.startswith('apps/web/src') else 'dto', col))
            continue
        if is_contract and col in low:
            # yaml 里只要出现 status 和任意 enum: 就会被误当取值来源，
            # 所以契约只记 contract，不升 has_contract —— 取值必须由后端枚举兜住
            kind = 'contract'
            hits.append((path, kind, col))
            continue
        for sm in SQL_LIT.finditer(text):
            body = sm.group(2) or ''
            if re.search(rf'(?i)\b{re.escape(col)}\b', body) and table.lower() in body.lower():
                hits.append((path, 'sql', col))
                break
        else:
            for m in ENUM_HINT.finditer(text):
                name = m.group(1)
                if stem.lower() in name.lower():
                    hits.append((path, 'enum_def', name))
                    break

    table_in_code = bool(table_files)
    kinds = {k for _, k, _ in hits}
    if 'enum_def' in kinds:
        verdict = 'has_contract'
    elif 'contract' in kinds:
        verdict = 'contract'
    elif 'sql' in kinds or 'dto' in kinds:
        verdict = 'passthrough'
    elif 'fe_type' in kinds:
        verdict = 'fe_only'
    else:
        verdict = 'unreferenced'
    return {'verdict': verdict, 'hits': hits, 'table_in_code': table_in_code}


ACTION = {
    'has_contract': '契约里已有取值，把枚举搬进后端 `*_status.rs` 并补 CHECK',
    'contract': '契约里出现过但没给取值，补一段 enum 即可',
    'passthrough': '纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串',
    'fe_only': '前端自造取值：后端不认，需确认以后端还是前端为准',
    'unreferenced': '没有任何地方定义过取值：要么补定义，要么标注「未实现」等上线时再定',
}


def build(only_keys: set[str] | None = None) -> tuple[str, dict]:
    """重算决策单。`only_keys` 给出时只判这些列（`--check` 用，省掉无关列的重扫）。"""
    cols = load_blank_columns()
    if only_keys is not None:
        cols = [c for c in cols if c['key'] in only_keys]
    raw = read_tree(SRC_ROOTS, ('.rs', '.ts', '.tsx'))
    raw.update(read_tree(CONTRACT_DIRS, ('.yaml', '.yml', '.json')))
    src = [(p, t, t.lower()) for p, t in raw.items()]
    corpus, starts, order = build_text_index(src)
    table_cache: dict[tuple[str, str], set[int]] = {}

    rows = []
    for c in cols:
        schema, table, col = c['key'].split('.')
        key = (schema, table)
        if key not in table_cache:
            table_cache[key] = files_containing(corpus, starts, order, table_probes(schema, table))
        ev = evidence_for(col, schema, table, src, table_cache[key])
        rows.append({**c, 'schema': schema, 'table': table, 'column': col, **ev})

    from collections import Counter
    dist = Counter(r['verdict'] for r in rows)
    L = ['# 值域空白列的决策单（2026-11-30）', '',
         f'来自 `status-flow-design` 里值集为空的 {len(rows)} 列：写入时值是绑定参数，'
         '后端没有字面量，也没有状态比较。这些列真正的问题不是「词表是什么」，而是'
         '「有没有人定义过它」。', '',
         '判定只看客观证据：OpenAPI 契约、后端枚举、DTO 字段、页面代码，四个地方都翻了。', '',
         '| 判定 | 列数 | 含义 |', '| --- | --- | --- |',
         f"| has_contract | {dist.get('has_contract', 0)} | 契约或枚举里已给出取值 |",
         f"| contract | {dist.get('contract', 0)} | 契约里提到该字段但没给取值 |",
         f"| passthrough | {dist.get('passthrough', 0)} | 只出现在 DTO / SQL，无任何取值约束 |",
         f"| fe_only | {dist.get('fe_only', 0)} | 只在页面代码里出现 |",
         f"| unreferenced | {dist.get('unreferenced', 0)} | 三处都没有，没有任何人定义过 |", '']

    for v, title in (('has_contract', 'has_contract · 有契约'),
                     ('contract', 'contract · 契约缺取值'),
                     ('passthrough', 'passthrough · 纯透传'),
                     ('fe_only', 'fe_only · 仅前端'),
                     ('unreferenced', 'unreferenced · 无人定义')):
        group = [r for r in rows if r['verdict'] == v]
        if not group:
            continue
        L += [f'## {title}（{len(group)} 列）', '',
              '| 列 | 表是否在代码里 | 证据 | 建议动作 |', '| --- | --- | --- | --- |']
        for r in group:
            ev = '<br>'.join(f'`{p}`（{k}）' for p, k, _ in r['hits'][:3]) or '—'
            live = '在用' if r.get('table_in_code') else '**整张表都没人碰**'
            action = ACTION[v]
            if v == 'unreferenced' and r.get('table_in_code'):
                action = '表在用，但这一列从来没被写过：大概率是多余的列，优先删'
            L.append(f"| `{r['key']}` | {live} | {ev} | {action} |")
        L.append('')

    L += ['## 怎么用', '',
          '- `unreferenced` 与 `fe_only`：不需要业务确认值域，需要的是「这列留不留」的决定',
          '- `passthrough`：需要开发补枚举 + 入参校验，业务只需点头值集',
          '- `has_contract` / `contract`：值已经有了，纯属落地没做完，直接做', '',
          '## 复跑', '', '```bash',
          'python3 scripts/gen-status-undecided-report.py --write',
          'python3 scripts/gen-status-undecided-report.py --check', '```', '',
          '`--check` 只校验 `unreferenced` 那批仍零引用：一旦有人在代码里用了这些列，判定就过期了。', '']

    payload = {
        'columns': [{'key': r['key'], 'verdict': r['verdict'],
                     'table_in_code': r.get('table_in_code', False),
                     'hits': [{'file': p, 'kind': k} for p, k, _ in r['hits']]}
                    for r in rows],
        'stats': dict(dist),
    }
    return '\n'.join(L), payload


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    if a.check:
        # `--check` 只需要回答「已判 unreferenced 的那批列是否仍然零引用」，
        # 不必重算全部列；旧实现无条件跑完整 build()，在 CI 上曾连续撞 300 秒超时。
        if not OUT_JSON.exists():
            print('[undecided] FAIL 1 处：', file=sys.stderr)
            print('  - 缺少 status-undecided json，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        watched = [c['key'] for c in saved['columns'] if c['verdict'] == 'unreferenced']
        _text, payload = build(only_keys=set(watched))
        now = {c['key']: c['verdict'] for c in payload['columns']}
        fails = [f"{k}: 已不再零引用（现在 {now.get(k)}），判定过期"
                 for k in watched if now.get(k) != 'unreferenced']
        if fails:
            print(f'[undecided] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            return 1
        print(f"[undecided] PASS {len(watched)} 列仍无人定义")
        return 0

    text, payload = build()
    if a.write:
        OUT_MD.write_text(text, encoding='utf-8')
        OUT_JSON.write_text(json.dumps(payload, ensure_ascii=False, indent=1), encoding='utf-8')
        print('[undecided] 分布：' + ' / '.join(f'{k} {v}' for k, v in payload['stats'].items()))
        print(f'[undecided] 已写 {OUT_MD.relative_to(ROOT)} 与同名 json')
    return 0


if __name__ == '__main__':
    sys.exit(main())
