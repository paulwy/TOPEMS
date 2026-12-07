#!/usr/bin/env python3
"""把「只写不读」的内部列改写成开发侧的入参校验任务清单。

为什么不是「业务确认」
----------------------
`status-confirm-scope` 已经把「谁看得见」切过一刀，剩下的 internal 列定义是：既没有代码
读它的值做判断，也没有任何页面渲染它。这类列问业务「该有哪些值」是无效问题——业务看不到它，
答案只能是「随便」。

真实风险在调用方：接口传什么就写什么，而这一列没有消费者，错值永远不会暴露，直到某天有人
想用它做报表。所以治理位置是**写它的那个 handler**，不是 DB 的 `CHECK`。

  - 有 UPDATE handler → 在该 handler 的入参处限定枚举（serde enum / matches! 校验）
  - 只在 INSERT 里出现 → 插入时校验，值集确定后可以加 `NOT VALID` 约束
  - 一条写语句都没有 → 插入即 DB 默认值，先确认这列还有人打算用，否则就是死列

产物
----
  docs/database/status-input-tasks-2026-11-30.md
  docs/database/status-input-tasks-2026-11-30.json

用法
----
  python3 scripts/gen-status-input-tasks.py --write
  python3 scripts/gen-status-input-tasks.py --check
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCOPE = ROOT / 'docs/database/status-confirm-scope-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-input-tasks-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-input-tasks-2026-11-30.json'

DOMAIN = {
    'ai': ('AI 知识库', 'ai'),
    'bi': ('BI 分析', 'analytics'),
    'communication': ('消息通知', 'communication'),
    'core': ('平台核心', 'unified-core'),
    'ehs': ('EHS', 'ehs'),
    'finance': ('财务', 'finance'),
    'gis': ('GIS 空间', 'gis'),
    'hrm': ('人力', 'hrm'),
    'lims': ('实验室 LIMS', 'lims'),
    'mes': ('制造执行', 'mes'),
    'mobile': ('移动端', 'mobile'),
    'pm': ('项目管理', 'pm'),
    'public': ('平台公共', 'unified-core'),
    'qms': ('质量 QMS', 'qms'),
    'rd': ('研发', 'rd'),
    'rs': ('研发', 'rd'),
    'unified_core': ('平台核心', 'wms'),
    'wms': ('仓储 WMS', 'wms'),
    'plugin_finance': ('财务插件', 'plugin-registry'),
}

FN_RE = re.compile(r'\b(?:pub\s+)?(?:async\s+)?fn\s+([a-z_][a-z0-9_]*)')

ACTION = {
    'handler': '在该 handler 入参处限定枚举；DB 层不加 CHECK',
    'insert_only': '插入时校验；值集确定后可加 NOT VALID 约束',
    'none': '无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除',
}


def find_writers(schema: str, table: str, col: str, owner: str | None) -> list[dict]:
    svc = DOMAIN.get(schema, (None, None))[1] or owner
    base = ROOT / 'svc' / (svc or '')
    if not base.is_dir():
        return []
    c = re.escape(col)
    t = re.escape(table)
    # 用 f-string 拼，不用 .format：`{0,600}` 会被当成位置参数。
    set_pat = re.compile(rf'\bSET\s+(?:[a-z_][a-z0-9_]*\s*=\s*[^,;)]*?,\s*)*{c}\s*=', re.I)
    upd_pat = re.compile(rf'\bUPDATE\s+(?:[a-z_][a-z0-9_]*\.)?{t}\b', re.I)
    ins_pat = re.compile(
        rf'\bINSERT\s+INTO\s+(?:[a-z_][a-z0-9_]*\.)?{t}\s*\(([^){{}}]{{0,600}}?)\)', re.I)

    hits: list[dict] = []
    for f in sorted(base.rglob('*.rs')):
        rel = str(f.relative_to(ROOT))
        if '/tests/' in rel or '__tests__' in rel or rel.endswith('_test.rs'):
            continue
        try:
            text = f.read_text(encoding='utf-8', errors='ignore')
        except OSError:
            continue
        if col not in text:
            continue
        spots: list[tuple[int, str]] = []
        for m in set_pat.finditer(text):
            back = text[max(0, m.start() - 900):m.start()]
            ups = list(upd_pat.finditer(back))
            if ups:
                spots.append((ups[-1].start() + max(0, m.start() - 900), 'handler'))
        for m in ins_pat.finditer(text):
            if re.search(rf'\b{re.escape(col)}\b', m.group(1)):
                spots.append((m.start(), 'insert_only'))
        for start, kind in spots:
            fn = '?'
            for fm in FN_RE.finditer(text, 0, start):
                fn = fm.group(1)
            # 稳定标识 = 文件 + 函数；行号只留作参考，不参与判据。
            # 2026-12-07：`data_sync.rs` 上方加几行就被判「写入点漂移」，语义其实没变。
            hits.append({'kind': kind, 'fn': fn, 'file': rel,
                         'line': text.count(chr(10), 0, start) + 1})
        if hits:
            return hits[:2]
    return hits


def build() -> list[dict]:
    d = json.loads(SCOPE.read_text(encoding='utf-8'))
    rows = [r for r in d['rows'] if r['tier'] == 'internal']
    out = []
    for r in rows:
        w = find_writers(r['schema'], r['table'], r['column'], r.get('owner'))
        if not w:
            kind = 'none'
        elif any(x['kind'] == 'handler' for x in w):
            kind = 'handler'
        else:
            kind = 'insert_only'
        out.append({**r, 'kind': kind, 'writers': w, 'action': ACTION[kind]})
    return out


def render(rows: list[dict]) -> str:
    order = ['AI 知识库', 'BI 分析', 'GIS 空间', '人力', '实验室 LIMS',
             '仓储 WMS', '财务', '财务插件', '消息通知', '项目管理', '质量 QMS',
             '研发', '移动端', '平台核心', '平台公共', '制造执行']
    for r in rows:
        r['domain'] = DOMAIN.get(r['schema'], (r['schema'], None))[0]

    groups: dict[str, list[dict]] = {}
    for r in rows:
        groups.setdefault(r['domain'], []).append(r)

    n_h = sum(1 for r in rows if r['kind'] == 'handler')
    n_i = sum(1 for r in rows if r['kind'] == 'insert_only')
    n_n = sum(1 for r in rows if r['kind'] == 'none')

    L = ['# 只写不读列的入参校验任务（2026-11-30）', '',
         f'共 {len(rows)} 列，既没有代码读取比较、也没有页面渲染。这类列**不问业务**——'
         '业务看不到它，答案只能是「随便」。', '',
         '真实风险在调用方：接口传什么就写什么，而这一列没有消费者，错值永远不会暴露。'
         '所以治理动作落在**写它的那个 handler**，不是 DB 的 `CHECK`。', '',
         f'## 一、分布：{n_h} 列有更新 handler / {n_i} 列只在插入时写 / {n_n} 列无写语句', '',
         '| 类型 | 动作 |', '| --- | --- |',
         f"| handler（{n_h}） | {ACTION['handler']} |",
         f"| insert_only（{n_i}） | {ACTION['insert_only']} |",
         f"| none（{n_n}） | {ACTION['none']} |", '',
         '## 二、逐列任务', '']

    for dom in order + [d for d in groups if d not in order]:
        if dom not in groups:
            continue
        L += [f'### {dom}（{len(groups[dom])} 列）', '',
              '| 列 | 类型 | 写入点 | 动作 |', '| --- | --- | --- | --- |']
        for r in sorted(groups[dom], key=lambda x: x['key']):
            at = '<br>'.join(f"`{w['file']}` `{w['fn']}`" for w in r['writers']) or '—'
            L.append(f"| `{r['key']}` | {r['kind']} | {at} | {r['action']} |")
        L += ['']

    L += ['## 口径', '',
          f'{len(rows)} 列纯内部 = 有更新 handler {n_h} + 只在插入时写 {n_i} + 无写语句 {n_n}。', '',
          '这三类的处置完全不同，不能混成一句「加约束」：', '',
          f'- `handler` 的 {n_h} 列：DB 加 `CHECK` 能兜住「代码写错」，但调用方传错值是'
          '在 handler 内部被转成合法值的可能更大，必须在入参处拦。',
          f'- `insert_only` 的 {n_i} 列：值只有插入那一刻决定，值集确定后加 `NOT VALID` 是安全的。',
          f'- `none` 的 {n_n} 列：连写都没有，`CHECK` 约束永远为真（除非有人改默认值）。'
          '这类要先回答「还有人要用这列吗」，否则是死列。', '',
          '## 复跑', '', '```bash',
          'python3 scripts/gen-status-input-tasks.py --write',
          'python3 scripts/gen-status-input-tasks.py --check', '```', '']
    return '\n'.join(L)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    rows = build()
    md = render(rows)

    if a.check:
        if not OUT_JSON.exists():
            print('[input] FAIL 缺少快照，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        if not OUT_MD.exists() or OUT_MD.read_text(encoding='utf-8') != saved['md']:
            fails.append('md 与 json 快照不一致')
        if [r['key'] for r in saved['rows']] != [r['key'] for r in rows]:
            fails.append('列集合变了（scope 又收窄了？重出）')
        for old, new in zip(saved['rows'], rows):
            if old['kind'] != new['kind']:
                fails.append(f"{old['key']}: 写入类型从 {old['kind']} 变成 {new['kind']}")
            elif [(w['file'], w['fn']) for w in old['writers']] != [
                    (w['file'], w['fn']) for w in new['writers']]:
                fails.append(f"{old['key']}: 写入点漂移（文件或函数变了）")
        if fails:
            print(f'[input] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            return 1
        g: dict[str, int] = {}
        for r in saved['rows']:
            g[r['kind']] = g.get(r['kind'], 0) + 1
        print(f"[input] PASS {len(saved['rows'])} 列，{g}")
        return 0

    if a.write:
        OUT_JSON.write_text(json.dumps({'rows': rows, 'md': md}, ensure_ascii=False, indent=1),
                            encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        g: dict[str, int] = {}
        for r in rows:
            g[r['kind']] = g.get(r['kind'], 0) + 1
        print(f'[input] {len(rows)} 列，{g}')
        print(f'[input] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
