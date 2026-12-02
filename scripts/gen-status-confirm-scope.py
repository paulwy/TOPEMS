#!/usr/bin/env python3
"""把「第六轮之后仍无参照」的 59 列按「谁看得见」再切一刀。

为什么要切
----------
前面几轮都在找「这一列该有哪些值」。但还有另一半问题一直没问：**这一列的值有谁在看**。

  - 代码里 `if status == "qualified"` 读过它 → 值错会导致逻辑错，必须精确
  - 页面列表里有它但没渲染 → 可能是待做的 UI 需求，产品决定要不要展示
  - 既没读、页面也没展示 → 只写不读，DB 层加 CHECK 对任何人都没有意义，
    该治的是接口入参校验，不是数据字典

分完这一刀，「需要业务从零给词表」的范围就从 59 收敛到真正有人在看的那部分，
其余转成开发侧的接口契约任务。

用法
----
  python3 scripts/gen-status-confirm-scope.py --write
  python3 scripts/gen-status-confirm-scope.py --check      # 不连库
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SIBLING = ROOT / 'docs/database/status-sibling-vocabulary-2026-11-30.json'
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
CAND_SQL = ROOT / 'migrations_deferred/20261203000001_status_check_candidates.sql'
FROZEN = ROOT / 'docs/database/status-frozen-candidates-2026-11-30.json'
OUT_JSON = ROOT / 'docs/database/status-confirm-scope-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-confirm-scope-2026-11-30.md'

SETTLED_NOTE = {
    'candidate': '已并入候选迁移 `20261203000001`，等业务逐行签字即可',
    'terminal': '已冻结并应用（`20261202000015`），状态集不可再增',
    'transient': '不是终点态，加 `CHECK` 会锁死流转，待补流转代码',
    'misdefault': '默认值本身是错的（默认已完成），待改起点值',
    'applied': '已冻结并应用（`20261202000015`），状态集不可再增',
    'landed': '已落地 CHECK 约束（空表 NOT VALID + VALIDATE），不再是待签项',
    'closure': '生产代码写读闭合，已进候选迁移，不必再问业务值集',
    'dropped': '已判定为多余列',
}


def load_settled() -> dict[str, str]:
    """在前几轮已经拿到结论的列。

    这个脚本只覆盖「第六轮之后仍无参照」的 59 列，但后面几轮（冻结候选、候选迁移）
    又把这批里的若干列定掉了。不扣掉这些列，同一列会同时出现在三份文档里，互相打脸：
    候选迁移说「可以加约束了，签字吧」，确认单又反过来问业务「这列该有哪些值」。
    """
    import re as _re

    done: dict[str, str] = {}
    if CAND_SQL.exists():
        for m in _re.finditer(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←', CAND_SQL.read_text(encoding='utf-8'), _re.M):
            done[m.group(1)] = 'candidate'
    # 候选里已经进库的那些：说「等签字」就是错的，业务签了也没事干。
    for batch in sorted(ROOT.glob('database/migrations/*_status_check_batch_*.sql')):
        for m in _re.finditer(r'^-- ([a-z_]+\.[a-z_0-9]+\.[a-z_0-9]+)\s+←',
                              batch.read_text(encoding='utf-8'), _re.M):
            done[m.group(1)] = 'landed'
    if FROZEN.exists():
        for c in json.loads(FROZEN.read_text(encoding='utf-8'))['columns']:
            sem = c.get('semantics')
            if sem in SETTLED_NOTE:
                done[c['key']] = sem
    closure = ROOT / 'docs/database/status-flow-closure-2026-11-30.json'
    if closure.exists():
        for r in json.loads(closure.read_text(encoding='utf-8')).get('rows', []):
            if r.get('closed'):
                done[r['key']] = 'closure'
    applied = ROOT / 'database/migrations/20261202000015_status_frozen_terminal.sql'
    if applied.exists():
        for m in _re.finditer(r'ALTER TABLE ([a-z_]+\.[a-z_0-9]+)\s+ADD CONSTRAINT ck_[a-z_0-9]+_\w+_frozen',
                              applied.read_text(encoding='utf-8')):
            done.setdefault(m.group(1), 'applied')
    return done


def collect() -> tuple[list[dict], list[dict]]:
    sib = json.loads(SIBLING.read_text(encoding='utf-8'))
    none = [r for r in sib['rows'] if r.get('verdict') == 'none']

    ev = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    evk: dict[str, dict] = {}
    for b in ('E1_table_live_column_unused', 'E2_table_unused'):
        for r in ev[b]:
            evk[r['key']] = r

    flow: dict[str, dict] = {}
    if FLOW.exists():
        flow = {c['key']: c for c in json.loads(FLOW.read_text(encoding='utf-8'))['columns']}

    settled = load_settled()
    out = []
    done = []
    for r in none:
        k = r['key']
        e = evk.get(k, {})
        f = flow.get(k, {})
        reads = f.get('read_values') or []
        ui = e.get('ui') or ''
        shown = bool(e.get('ui_column_shown'))

        if k in settled:
            done.append({'key': k, 'schema': r['schema'], 'table': r['table'],
                         'column': r['column'], 'kind': settled[k],
                         'note': SETTLED_NOTE.get(settled[k], '')})
            continue

        if reads:
            tier = 'logic_read'
            why = f"代码里按值做了比较：{', '.join(reads[:4])}"
        elif ui and shown:
            tier = 'user_visible'
            why = f"页面 {ui} 渲染了这一列"
        elif ui:
            tier = 'page_pending'
            why = f"表有页面 {ui}，但该列没在页面上出现"
        else:
            tier = 'internal'
            why = '既没有被代码读取比较，也没有出现在任何页面'

        out.append({'key': k, 'schema': r['schema'], 'table': r['table'],
                    'column': r['column'], 'owner': e.get('owner') or r.get('owner'),
                    'tier': tier, 'why': why,
                    'read_values': reads, 'ui': ui, 'ui_column_shown': shown})
    return out, done


def render(rows: list[dict], done: list[dict]) -> str:
    b: dict[str, list[dict]] = {}
    for r in rows:
        b.setdefault(r['tier'], []).append(r)
    n_logic = len(b.get('logic_read', []))
    n_visible = len(b.get('user_visible', []))
    n_page = len(b.get('page_pending', []))
    n_internal = len(b.get('internal', []))
    n_done = len(done)
    n_all = len(rows) + n_done

    L = ['# 剩余列按「谁看得见」分层（2026-11-30）', '',
         f'第六轮之后有 {n_all} 列找不到任何词表参照。它们值都来自接口入参，所以不是「值不知道」，'
         '而是「该允许哪些值」没人定义过。', '',
         f'其中 {n_done} 列后来已经被冻结候选/候选迁移定掉了（见末节），'
         f'这里只谈剩下 {len(rows)} 列。', '',
         '但还有另一半问题没问：**这一列的值有谁在看**。没人读的列，DB 层加 `CHECK` 只是'
         '把没人校验的东西换个地方锁死；该治的是接口入参。', '',
         f'## 一、逻辑依赖（logic_read）：{n_logic} 列', '',
         '代码里确实拿这个值和常量做过比较。值不对会直接导致分支走错。', '']
    if b.get('logic_read'):
        L += ['| 列 | 读取处用到的值 | 依据 |', '| --- | --- | --- |']
        for r in b['logic_read']:
            L.append(f"| `{r['key']}` | `{', '.join(r['read_values'])}` | {r['why']} |")
    else:
        L.append('本轮无此类列。')

    L += ['', f'## 二、用户可见（user_visible）：{n_visible} 列', '',
          '页面真的渲染了这一列。这类必须由业务定义词表——用户会直接看到错值。', '']
    if b.get('user_visible'):
        L += ['| 列 | 页面 |', '| --- | --- |']
        for r in b['user_visible']:
            L.append(f"| `{r['key']}` | `{r['ui']}` |")
    else:
        L.append('本轮无此类列。')

    L += ['', f'## 三、页面待定（page_pending）：{n_page} 列', '',
          '表有页面，但这一列没在页面上出现。它不是「内部字段」，也不是「已经展示」。'
          '这属于产品要回答的问题：这个状态要不要给用户看。', '',
          '- 要展示 → 按业务词表定义，再补 UI\n'
          '- 不展示 → 降级成内部字段，按下节处理', '']
    if b.get('page_pending'):
        L += ['| 列 | 页面 | 建议 |', '| --- | --- | --- |']
        for r in b['page_pending']:
            L.append(f"| `{r['key']}` | `{r['ui']}` | 产品确认是否展示 |")
    else:
        L.append('本轮无此类列。')

    L += ['', f'## 四、纯内部（internal）：{n_internal} 列', '',
          '既没有被代码读取比较，也没有出现在任何页面。只有写入、没有读取。', '',
          f'**这 {n_internal} 列不需要业务从零给词表**。正确的治理位置是接口入参校验：'
          '在写这一列的那个 handler 里限定允许值，而不是在 DB 加 `CHECK`。'
          'DB 层加约束只能拦住「代码写了错值」，拦不住「调用方传了错值」——而后者才是真实风险，'
          '因为这一列没有别的消费者会暴露问题。', '']
    if b.get('internal'):
        L += ['| 列 | 归属服务 |', '| --- | --- |']
        for r in b['internal']:
            L.append(f"| `{r['key']}` | `{r['owner'] or '—'}` |")
    else:
        L.append('本轮无此类列。')

    L += ['', f'## 五、已定，不再询问（{n_done} 列）', '',
          '这几列在本轮分层之后又被冻结候选与候选迁移处理过。列在这里是为了让这份文档与'
          '`status-frozen-candidates` / `status-check-candidates` 对得上——同一列不该在两份清单里'
          '给出相反的结论。', '']
    if done:
        L += ['| 列 | 归入 | 说明 |', '| --- | --- | --- |']
        for r in done:
            L.append(f"| `{r['key']}` | {r['kind']} | {r['note']} |")
    else:
        L.append('无。')

    L += ['', '## 口径', '',
          f'{n_all} 列 = 已定 {n_done} + 待分层 {len(rows)}'
          f'（逻辑依赖 {n_logic} + 用户可见 {n_visible} + 页面待定 {n_page} + 纯内部 {n_internal}）。', '',
          f'**需要业务给口径的只有 {n_logic + n_visible + n_page} 列**'
          f'（逻辑依赖 + 用户可见 + 页面待定），其余编入开发侧的入参校验任务。', '',
          '## 复跑', '', '```bash',
          'python3 scripts/gen-status-confirm-scope.py --write',
          'python3 scripts/gen-status-confirm-scope.py --check', '```', '']
    return '\n'.join(L)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    rows, done = collect()
    md = render(rows, done)

    if a.check:
        if not OUT_JSON.exists():
            print('[scope] FAIL 缺少快照，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        if not OUT_MD.exists() or OUT_MD.read_text(encoding='utf-8') != saved['md']:
            fails.append('md 与 json 快照不一致')
        if [r['key'] for r in saved['rows']] != [r['key'] for r in rows]:
            fails.append('分层对象变了（列集合或顺序不一致）')
        for old, new in zip(saved['rows'], rows):
            if old['tier'] != new['tier']:
                fails.append(f"{old['key']}: 分层从 {old['tier']} 变成 {new['tier']}")
        if [r['key'] for r in saved.get('settled', [])] != [r['key'] for r in done]:
            fails.append('已定列集合变了（冻结/候选又推进了？重出）')
        if fails:
            print(f'[scope] FAIL {len(fails)} 处：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            return 1
        by: dict[str, int] = {}
        for r in saved['rows']:
            by[r['tier']] = by.get(r['tier'], 0) + 1
        print(f"[scope] PASS {len(saved['rows'])} 列，分层 {by}")
        return 0

    if a.write:
        OUT_JSON.write_text(json.dumps({'rows': rows, 'settled': done, 'md': md},
                                       ensure_ascii=False, indent=1), encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        by: dict[str, int] = {}
        for r in rows:
            by[r['tier']] = by.get(r['tier'], 0) + 1
        print(f'[scope] {len(rows)} 列，分层 {by}')
        print(f'[scope] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
