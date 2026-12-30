#!/usr/bin/env python3
"""把「功能已就绪但从未跑过」的 63 列状态流转，从代码里挖成业务设计初稿。

为什么不是让业务从零设计
------------------------
这 60 张表全是 0 行。问业务「这个 status 有哪些值」，得到的大概率是「按你们写的来」。
但真正的信息在代码里：谁在什么条件下把 status 从 A 改成 B，`UPDATE ... SET status='B'
WHERE status='A'` 这种语句就是一条现成的迁移边。本脚本把这些边抽出来，画成迁移图，
业务只需回答「这条边对不对、缺哪条」，而不是从白纸开始画。

抽取方式
--------
  初始值    INSERT INTO 里该列的字面量（按列名定位，不靠位置猜）
  迁移边    UPDATE ... SET col='B' 的窗口内，WHERE 里同一列的 col='A'  → A→B
  判断点    代码里 `col == "x"` / `col = 'x'` 的比较处，说明该值有分支语义

引用只写「文件 + 函数名」，不写行号：行号会随任意一次编辑漂移，`--check` 逐字比对
会让这份生成文档在每次批量改动后都假红一次（2026-12 的 90+ 批收口期间反复触发）。
`fn()` 名足够 grep 到落点。
  孤立值    enum 里声明了，但既没有写入边、也没被判断过

孤立值最值得看：声明了却从来没被写、也没被读的值，多半是设计期的遗留。

用法
----
  python3 scripts/gen-status-flow-design.py --write
  python3 scripts/gen-status-flow-design.py --check
"""

from __future__ import annotations

import argparse
import bisect
import json
import os
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIVENESS = ROOT / 'docs/database/status-liveness-2026-11-30.json'
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-flow-design-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
SCAN_ROOTS = ['svc', 'lib']
WINDOW = 1600

# 历史残留 `plugin_*` schema → 真身服务 schema 的显式白名单归一（与 evidence/dead-column 同口径）。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)


def load_targets() -> list[dict]:
    live = json.loads(LIVENESS.read_text(encoding='utf-8'))
    ev = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    ready = set(live['code_ready'])
    items = []
    for group, kind in (('E1_table_live_column_unused', 'E1'), ('E2_table_unused', 'E2')):
        for x in ev.get(group, []):
            if f"{x['schema']}.{x['table']}" in ready:
                items.append({**x, 'tier': kind})
    return sorted(items, key=lambda x: x['key'])


def read_sources() -> dict[str, str]:
    src: dict[str, str] = {}
    for root in SCAN_ROOTS:
        for dp, dns, fns in os.walk(ROOT / root):
            dns[:] = sorted(d for d in dns if d not in ('target', 'node_modules'))
            for fn in sorted(fns):
                if fn.endswith('.rs'):
                    p = Path(dp) / fn
                    src[str(p.relative_to(ROOT))] = p.read_text(encoding='utf-8', errors='ignore')
    return src


# 每列的判定都要看「文件正文小写」「所在 fn」「行号」，旧实现把这些在 56 列 × 2233 文件
# 的循环里逐次重算：`text.lower()` 被调 15 万次、单次 --check 69 秒，Gate ST 里是最大耗时段。
# 三者都是同一份文件的纯函数，按路径缓存一次即可，判定结果逐字不变。
_LOWER: dict[str, str] = {}
_FNS: dict[str, tuple[list[int], list[str]]] = {}
_LINE_STARTS: dict[str, list[int]] = {}
_FN_RE = re.compile(r'(?:pub\s+)?(?:async\s+)?fn\s+([a-z_][a-z_0-9]*)')


def lower_of(path: str, text: str) -> str:
    low = _LOWER.get(path)
    if low is None:
        low = text.lower()
        _LOWER[path] = low
    return low


def fn_index(path: str, text: str) -> tuple[list[int], list[str]]:
    got = _FNS.get(path)
    if got is None:
        starts: list[int] = []
        names: list[str] = []
        for m in _FN_RE.finditer(text):
            starts.append(m.start())
            names.append(m.group(1))
        got = (starts, names)
        _FNS[path] = got
    return got


def nl_index(path: str, text: str) -> list[int]:
    got = _LINE_STARTS.get(path)
    if got is None:
        got = [0] + [i + 1 for i, ch in enumerate(text) if ch == '\n']
        _LINE_STARTS[path] = got
    return got


def enclosing_fn(path: str, text: str, pos: int) -> str:
    """往上找最近的 `fn name` 或 `async fn name`。

    旧实现每遇到一处命中就把整个文件前缀重扫一遍（56 列 × 数千处命中 → 分钟级），
    这里把每个文件的 fn 位置建一次索引，按位置二分。
    """
    starts, names = fn_index(path, text)
    i = bisect.bisect_left(starts, pos) - 1
    return names[i] if i >= 0 else '?'


def line_of(path: str, text: str, pos: int) -> int:
    """行号：一次性记下行首偏移，按位置二分（旧实现每次从头 number 换行，重复 O(n)）。"""
    starts = nl_index(path, text)
    return bisect.bisect_right(starts, pos)


def split_top(s: str) -> list[str]:
    """按逗号切，忽略括号内的逗号。"""
    out, depth, cur = [], 0, []
    for ch in s:
        if ch == '(':
            depth += 1
        elif ch == ')':
            depth -= 1
        if ch == ',' and depth == 0:
            out.append(''.join(cur).strip())
            cur = []
        else:
            cur.append(ch)
    if ''.join(cur).strip():
        out.append(''.join(cur).strip())
    return out


QUOTED = re.compile(r"^'([^']*)'$")


def unquote(tok: str) -> str | None:
    m = QUOTED.match(tok.strip())
    return m.group(1) if m else None


# Rust 里的 SQL 常量：raw string（r#"..."# / r"..."）与普通单行字符串
SQL_LIT = re.compile(r'r(#+)?"(.*?)"\1|"(?:[^"\\]|\\.)*"', re.S)


def depth_prefix(text: str) -> list[int]:
    """每个位置之前的括号深度，用来排除子查询里的同名列。"""
    out = [0] * (len(text) + 1)
    d = 0
    for i, ch in enumerate(text):
        out[i] = d
        if ch == '(':
            d += 1
        elif ch == ')':
            d = max(0, d - 1)
    out[len(text)] = d
    return out


def set_clause_assignments(body: str) -> list[tuple[str, str]]:
    """解析 SET 子句里的 (左值, 右值字面量)。

    `SET document_count = (SELECT COUNT(*) ... WHERE status='ready')` 这种，
    左值是 document_count，右值子查询里的 status 不算这一列的赋值 —— 第一版
    用 `SET ... status = 'x'` 的正则跨过了括号，把子查询读了进来。
    """
    m = re.search(r'(?i)\bSET\b', body)
    if not m:
        return []
    tail = body[m.end():]
    stop = re.search(r'(?i)\b(?:WHERE|ORDER\s+BY|RETURNING|FROM)\b|;', tail)
    clause = tail[: stop.start()] if stop else tail
    out: list[tuple[str, str]] = []
    for part in split_top(clause):
        if '=' not in part:
            continue
        lhs, rhs = part.split('=', 1)
        lhs = lhs.strip().strip('"').lower()
        lit = unquote(rhs.strip())
        if lit is not None:
            out.append((lhs, lit))
    return out


def placeholder_index(v: str) -> int | None:
    """`$6` → 6；不是占位符返回 None。"""
    m = re.fullmatch(r'\$\s*(\d+)', v.strip())
    return int(m.group(1)) if m else None


def bind_exprs_after(text: str, pos: int) -> list[str]:
    """从 pos 起按出现顺序取 `.bind(<expr>)` 的表达式（按括号配平截取）。"""
    out: list[str] = []
    for m in re.finditer(r'\.bind\s*\(', text[pos:]):
        start = pos + m.end() - 1
        depth, i = 0, start
        while i < len(text):
            ch = text[i]
            if ch == '(':
                depth += 1
            elif ch == ')':
                depth -= 1
                if depth == 0:
                    break
            i += 1
        out.append(text[start + 1:i])
    return out


def bind_default_literal(expr: str) -> str | None:
    """`req.status.as_deref().unwrap_or("planning")` → planning。

    只认「列默认值被 unwrap_or 挪出 SQL 字面量」这一种写法。`unwrap_or_else`、
    变量/常量引用、三元表达式一律不猜——宁可漏判，也不把不相关的默认值算到这一列头上。
    """
    m = re.search(r'unwrap_or\s*\(\s*(?:Some\s*\(\s*)?["\']([a-z_][a-z_0-9]*)["\']', expr)
    return m.group(1) if m else None


def scan_column(full: str, col: str, src: dict[str, str], real: str | None = None) -> dict:
    """在「包含该表的 SQL 字面量」内部取证据。

    两条铁律：
    - 只在 SQL 字面量内匹配，不能用文件级窗口 —— 相邻两条 SQL 会互相污染，
      `update_document()` 里的 UPDATE 会把别的表的状态算到这一列头上；
    - SET / WHERE 必须落在同一段 SQL 里，跨语句拼出来的边是假的。

    `real` 为真身 schema 全名（旧名归一后）；文件 / SQL 体匹配旧名或真身名任一即认。
    """
    names = [full] + ([real] if real and real != full else [])
    ins: list[tuple[str, int, str, str]] = []
    edges: list[tuple[str, int, str, str, str]] = []
    checks: list[tuple[str, int, str, str]] = []

    for path, text in src.items():
        low = lower_of(path, text)
        if not any(n in low for n in names):
            continue
        # 该文件的比较点（Rust 侧的 == / != 判断），用于确认值「有分支语义」
        for m in sql_free_cmp(text, col):
            checks.append((path, line_of(path, text, m[0]), enclosing_fn(path, text, m[0]), m[1]))
        for sm in SQL_LIT.finditer(text):
            body = sm.group(2) if sm.group(2) is not None else sm.group(0)
            if not body or not any(n in body.lower() for n in names):
                continue
            offset = sm.start() + (sm.group(0).find(body) if sm.group(2) is not None else 0)
            fn = enclosing_fn(path, text, sm.start())
            ln = line_of(path, text, sm.start())

            full_pat = '|'.join(re.escape(n) for n in names)
            m = re.search(rf'(?is)INSERT\s+INTO\s+(?:{full_pat})\s*\(([^)]*)\)\s*VALUES\s*\((.*?)\)', body)
            if m:
                cols = [c.strip().strip('"').lower() for c in split_top(m.group(1))]
                vals = split_top(m.group(2))
                if col.lower() in cols and cols.index(col.lower()) < len(vals):
                    v = unquote(vals[cols.index(col.lower())])
                    if v is not None:
                        ins.append((path, ln, fn, v))
                    else:
                        # 该列是 $n 占位符时，真正的默认值可能挪到了 Rust 侧的 bind 表达式里：
                        #   .bind(req.status.as_deref().unwrap_or("planning"))
                        # 只认 unwrap_or 里的字面量，不猜 ENUM / 常量数组（那部分由 status-evidence 提供）。
                        ph = placeholder_index(vals[cols.index(col.lower())])
                        if ph is not None:
                            binds = bind_exprs_after(text, sm.start())
                            if 0 < ph <= len(binds):
                                lit = bind_default_literal(binds[ph - 1])
                                if lit is not None:
                                    ins.append((path, ln, fn, lit))

            assigns = set_clause_assignments(body)
            to = next((v for lhs, v in assigns if lhs == col.lower()), None)
            if to is not None:
                dp = depth_prefix(body)
                where_pos = re.search(r'(?i)\bWHERE\b', body)
                start = where_pos.start() if where_pos else 0
                froms = []
                for w in re.finditer(rf'(?i)\b{re.escape(col)}\s*=\s*\'([^\']*)\'', body):
                    # 只看 WHERE 之后、且不在子查询括号里的条件
                    if w.start() < start or dp[w.start()] != 0 or w.group(1) == to:
                        continue
                    froms.append(w.group(1))
                for f in (dict.fromkeys(froms) or ['*']):
                    edges.append((path, ln, fn, f, to))

    edges = list(dict.fromkeys(edges))
    ins = list(dict.fromkeys(ins))
    checks = list(dict.fromkeys(checks))
    return {'insert': ins, 'edges': edges, 'checks': checks}


def sql_free_cmp(text: str, col: str):
    """代码侧 `col == "x"` / `col != "x"`，且该行不是 SQL 字面量里的（行内无 SELECT/UPDATE 之类）。"""
    pat = re.compile(rf'\b{re.escape(col)}\b\s*(?:==|!=)\s*"([a-z_][a-z_0-9]*)"')
    for m in pat.finditer(text):
        line_start = text.rfind('\n', 0, m.start()) + 1
        line_end = text.find('\n', m.end())
        line = text[line_start: line_end if line_end > 0 else len(text)].lower()
        if any(k in line for k in ('select ', 'update ', 'insert ', 'where ')):
            continue
        yield (m.start(), m.group(1))


def declared_values(item: dict, scan: dict) -> list[str]:
    vals: list[str] = []
    for ev in item.get('evidence', []):
        for v in ev.get('values', []):
            if v not in vals:
                vals.append(v)
    for _, _, _, v in scan['insert']:
        if v not in vals:
            vals.append(v)
    for _, _, _, _, to in scan['edges']:
        if to not in vals:
            vals.append(to)
    return [v for v in vals if v and v != '*']


def build() -> tuple[str, dict]:
    items = load_targets()
    src = read_sources()
    rows = []
    for it in items:
        full = f"{it['schema']}.{it['table']}"
        real_schema = resolve_schema(it['schema'])
        real = f"{real_schema}.{it['table']}" if real_schema != it['schema'] else None
        scan = scan_column(full, it['column'], src, real)
        vals = declared_values(it, scan)
        written = {v for _, _, _, v in scan['insert']}
        written |= {b for _, _, _, _, b in scan['edges']}
        read = {v for _, _, _, v in scan['checks']}
        read |= {a for _, _, _, a, _ in scan['edges'] if a != '*'}
        # 只被读不写入：判断分支里有，但代码从不把它写进库 —— 这个值永远不会出现在数据里
        read_only = [v for v in vals if v in read and v not in written]
        never = [v for v in vals if v not in read and v not in written]
        rows.append({**it, 'scan': scan, 'values': vals,
                     'read_only': read_only, 'never': never})

    total_edges = sum(len(r['scan']['edges']) for r in rows)
    with_insert = sum(1 for r in rows if r['scan']['insert'])
    with_edge = sum(1 for r in rows if r['scan']['edges'])
    ro_cols = sum(1 for r in rows if r['read_only'])
    never_cols = sum(1 for r in rows if r['never'])

    L = ['# 状态流转业务设计初稿（2026-11-30）', '',
         f'覆盖 `status-liveness` 里 code_ready 桶的 {len(rows)} 列——这些表的写入代码已经存在，'
         '但从未跑过，所以库里没有数据可以反推口径。本文件不猜业务，只把代码里已经写好的流转'
         '**抽出来给人确认**。', '',
         '| 指标 | 数量 |', '| --- | --- |',
         f'| 列 | {len(rows)} |',
         f'| 有初始值（INSERT 里写死） | {with_insert} |',
         f'| 有迁移边（UPDATE 带前置状态） | {with_edge} |',
         f'| 迁移边总数 | {total_edges} |',
         f'| 含「只读不写」值的列 | {ro_cols} |',
         f'| 含「从未出现」值的列 | {never_cols} |', '',
         '「只读不写」比「从未出现」更值得警惕：判断分支在比较它，但代码从不写这个值——'
         '要么写入路径没写完，要么那条分支是死代码。', '',
         '## 这份设计成立的前提', '',
         '三个条件同时满足才有意义，缺一个就会退化成「问业务，业务反问你们怎么写的」：', '',
         '1. **每列有归属人**。不是「业务部门」这种集体名词，而是能对「入库单检验状态有哪几步」'
         '一句话拍板的那个岗位。63 列分布在 wms / lims / gis / bi / mes 五个域，归属人不超过五个。',
         '2. **承认代码现状是起点**。这不是让业务从零设计，而是拿代码已经写好的流转去核对。'
         '业务说「不对」时才需要重画，说「对」就直接进候选迁移。',
         '3. **接受空表的事实**。这 60 张表一行数据都没有，没有任何线上样本可以参考，'
         '所以判断依据只能是流程本身，不是「以前怎么填的」。', '',
         '## 怎么用这份东西', '',
         '对每一列，业务只需要回答三个问题，不需要重新描述业务流程：', '',
         '1. **值集对不对**：缺哪个值、哪个值其实不会出现',
         '2. **边对不对**：这条流转在真实业务里允许吗，有没有漏掉的跳转',
         '3. **只读不写的值怎么处理**：判断分支在用它、但代码从不写入 —— 补写入路径还是删分支', '',
         '全部确认后，值集写进 `docs/database/status-check-candidates-2026-11-30.md` 同款格式，'
         '走 `migrations_deferred/` 候选迁移。', '',
         '## 总览', '',
         '| 列 | 档 | 值集 | 边 | 初始值 | 只读不写 |', '| --- | --- | --- | --- | --- | --- |']
    for r in rows:
        vals = ', '.join(f'`{v}`' for v in r['values']) or '—'
        uniq = list(dict.fromkeys((a, b) for _, _, _, a, b in r['scan']['edges']))
        done = '、'.join(f'{a}→{b}' for a, b in uniq) or '—'
        ins = '、'.join(f'`{v}`' for _, _, _, v in r['scan']['insert']) or '—'
        orp = '、'.join(f'`{v}`' for v in r['read_only']) or '—'
        L.append(f"| `{r['key']}` | {r['tier']} | {vals} | {done} | {ins} | {orp} |")
    L.append('')

    for r in rows:
        L += [f"### `{r['key']}`", '']
        sc = r['scan']
        if r['values']:
            L.append('值集：' + '、'.join(f'`{v}`' for v in r['values']))
        if r['read_only']:
            L.append('')
            L.append('**只读不写**（判断分支在用它，但从没有代码把它写进库，'
                     '意味着这个值实际不会出现在数据里）：'
                     + '、'.join(f'`{v}`' for v in r['read_only']))
        if r['never']:
            L.append('')
            L.append('**从未出现**（值集里有，但代码既不写也不读，多半是设计遗留）：'
                     + '、'.join(f'`{v}`' for v in r['never']))
        if sc['insert']:
            L += ['', '初始值：']
            for p, ln, fn, v in sc['insert']:
                L.append(f'- `{v}` ← `{p}` · `{fn}()`')
        if sc['edges']:
            L += ['', '迁移边：']
            for p, ln, fn, a, b in sc['edges']:
                arrow = '任意 →' if a == '*' else f'{a} →'
                L.append(f'- {arrow} `{b}` ← `{p}` · `{fn}()`')
        if sc['checks']:
            vs = list(dict.fromkeys(v for _, _, _, v in sc['checks']))
            L += ['', '被判断过（说明有分支语义）：' + '、'.join(f'`{v}`' for v in vs)]
        if not (sc['insert'] or sc['edges'] or sc['checks']):
            if not r['values']:
                L += ['', '> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— '
                          '值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句'
                          '「谁传的、传什么」，业务才能确认。']
            else:
                L += ['', '> 代码里只有直接置位、没有前置状态条件，说明这一列是流水线式的「谁写谁定」，'
                          '迁移图需要业务补。']
        L.append('')

    L += ['## 复跑', '', '```bash', 'python3 scripts/gen-status-flow-design.py --write',
          'python3 scripts/gen-status-flow-design.py --check', '```', '',
          '`--check` 重新生成并与已存文件逐字比对。代码里的流转变了而文档没更新就 FAIL。', '']
    payload = {
        'generated_from': 'docs/database/status-evidence-2026-11-30.json + docs/database/status-liveness-2026-11-30.json',
        'columns': [
            {'key': r['key'], 'tier': r['tier'], 'values': r['values'],
             'insert_values': [v for _, _, _, v in r['scan']['insert']],
             'edges': [{'from': a, 'to': b, 'where': p, 'fn': fn}
                       for p, ln, fn, a, b in r['scan']['edges']],
             'read_values': sorted({v for _, _, _, v in r['scan']['checks']})}
            for r in rows
        ],
        'stats': {'cols': len(rows), 'edges': total_edges,
                  'with_insert': with_insert, 'with_edge': with_edge},
    }
    return '\n'.join(L), payload


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()
    text, stat = build()
    if a.check:
        if not OUT_MD.exists():
            print('[flow-design] FAIL 缺少文档，先 --write', file=sys.stderr)
            return 1
        if OUT_MD.read_text(encoding='utf-8') != text:
            print('[flow-design] FAIL 文档与代码里的流转不一致，重跑 --write', file=sys.stderr)
            return 1
        want_json = json.dumps(stat, ensure_ascii=False, indent=1)
        if not OUT_JSON.exists() or OUT_JSON.read_text(encoding='utf-8') != want_json:
            print('[flow-design] FAIL 同名 json 与代码不同步，重跑 --write', file=sys.stderr)
            return 1
        print(f"[flow-design] PASS {stat['stats']['cols']} 列 / {stat['stats']['edges']} 条边与代码一致")
        return 0
    if a.write:
        OUT_MD.write_text(text, encoding='utf-8')
        OUT_JSON.write_text(json.dumps(stat, ensure_ascii=False, indent=1), encoding='utf-8')
        print(f"[flow-design] 已写 {OUT_MD.relative_to(ROOT)}（{stat['stats']['cols']} 列 / "
              f"{stat['stats']['edges']} 条边）与同名 json")
    return 0


if __name__ == '__main__':
    sys.exit(main())
