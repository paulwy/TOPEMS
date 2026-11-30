#!/usr/bin/env python3
"""状态列补证 · 存活判定：把「表还要不要」这个问题给出代码+数据侧的答案。

背景
----
status-evidence 只回答「这一列的词表是什么」。但 E1/E2 那 106 列里绝大多数表
在界面上完全看不到，真正卡住的不是词表而是「这张表还要不要」。本脚本用两个
客观信号把它拆开：

  1. 数据侧：表里有多少行（连库 count(*)）
  2. 代码侧：仓库里有没有以 INSERT/UPDATE/DELETE 形式写这张表

组合出四个桶：

  live            有数据                     → 活着，词表必须定
  code_ready      0 行，但代码里有写入语句   → 功能已就绪、从未跑过，上线即产生数据
  mentioned_only  0 行，无写入，但表名见于代码 → 大概率只被 SELECT/联查引用，未接通写入
  untouched       0 行，代码里连表名都没有   → 设计预留未实现

只有 untouched 是可以直接从「需要业务确认」里摘出去的：代码没实现，业务也无从确认。

用法
----
  python3 scripts/audit-status-liveness.py --dsn "dbname=topems_prod" --summary
  python3 scripts/audit-status-liveness.py --dsn "dbname=topems_prod" --write
  python3 scripts/audit-status-liveness.py --check     # 门禁：json 里的 untouched 必须仍零提及

`--check` 不需要连库，只校验代码侧：如果有人补了实现却没重跑本脚本，它会 FAIL。
行数会随时间变，所以行数不进 json（只进 md 供人看）。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
OUT_JSON = ROOT / 'docs/database/status-liveness-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-liveness-2026-11-30.md'
SCAN_ROOTS = ['svc', 'lib', 'apps/web/src']
EXTS = ('.rs', '.sql', '.ts', '.tsx')

WRITE_RE = re.compile(
    r'(?i)\b(?:insert\s+into|update|delete\s+from)\s+(?:only\s+)?([a-z_][a-z_0-9]*)\.([a-z_0-9]+)'
)


def load_targets() -> list[str]:
    d = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    keys = d.get('E1_table_live_column_unused', []) + d.get('E2_table_unused', [])
    return sorted({f"{x['schema']}.{x['table']}" for x in keys})


def live_tables(dsn: str) -> set[str]:
    p = subprocess.run(['psql', dsn, '-tAc',
                        "select n.nspname||'.'||c.relname from pg_class c "
                        "join pg_namespace n on n.oid=c.relnamespace "
                        "where c.relkind in ('r','p')"],
                       capture_output=True, text=True)
    return {l.strip() for l in p.stdout.splitlines() if l.strip()}


def scan_sources() -> tuple[set[str], list[str]]:
    """返回 (被写入的表, 全部源码文本小写)"""
    written: set[str] = set()
    blobs: list[str] = []
    for root in SCAN_ROOTS:
        for dp, dns, fns in os.walk(ROOT / root):
            dns[:] = [d for d in dns if d not in ('target', 'node_modules', '.git', 'dist')]
            for fn in fns:
                if not fn.endswith(EXTS):
                    continue
                try:
                    t = (Path(dp) / fn).read_text(encoding='utf-8', errors='ignore')
                except OSError:
                    continue
                low = t.lower()
                blobs.append(low)
                for m in WRITE_RE.finditer(t):
                    written.add(f'{m.group(1).lower()}.{m.group(2).lower()}')
    return written, blobs


def mentioned(table: str, blobs: list[str]) -> bool:
    name = table.split('.', 1)[1]
    pat = re.compile(r'\b' + re.escape(name) + r'\b')
    return any(pat.search(b) for b in blobs)


def count_rows(tables: list[str], dsn: str) -> dict[str, int]:
    sql = '\\set ON_ERROR_STOP off\n' + '\n'.join(
        f'select {i}, count(*) from {t};' for i, t in enumerate(tables))
    import tempfile
    with tempfile.NamedTemporaryFile('w', suffix='.sql', delete=False) as fh:
        fh.write(sql)
        path = fh.name
    p = subprocess.run(['psql', dsn, '-tA', '-F', '\t', '-f', path], capture_output=True, text=True)
    os.unlink(path)
    out: dict[str, int] = {}
    for line in p.stdout.splitlines():
        parts = line.split('\t')
        if len(parts) > 1 and parts[0].isdigit():
            out[tables[int(parts[0])]] = int(parts[1] or 0)
    return out


def build(rows: dict[str, int], written: set[str], blobs: list[str]) -> dict[str, list[str]]:
    buckets: dict[str, list[str]] = {'live': [], 'code_ready': [], 'mentioned_only': [], 'untouched': []}
    for t in rows:
        if rows[t] > 0:
            buckets['live'].append(t)
        elif t in written:
            buckets['code_ready'].append(t)
        elif mentioned(t, blobs):
            buckets['mentioned_only'].append(t)
        else:
            buckets['untouched'].append(t)
    return buckets


def write_docs(buckets: dict[str, list[str]], rows: dict[str, int]) -> None:
    total = sum(len(v) for v in buckets.values())
    by_schema = defaultdict(Counter)
    for b, tabs in buckets.items():
        for t in tabs:
            by_schema[b][t.split('.', 1)[0]] += 1

    L = ['# 状态列补证 · 表的存活判定（2026-11-30）', '',
         f'覆盖 status-evidence 里界面不可见的 {total} 张表。四个桶互斥，判据只有两个客观信号：'
         '表里有没有行、代码里有没有写它。', '',
         '| 桶 | 表数 | 含义 | 对词表工作的意义 |', '| --- | --- | --- | --- |',
         f"| live | {len(buckets['live'])} | 有数据 | 活着，词表必须定 |",
         f"| code_ready | {len(buckets['code_ready'])} | 0 行但有写入代码 | 功能已就绪、没跑过，一上线就有数据，词表要先定 |",
         f"| mentioned_only | {len(buckets['mentioned_only'])} | 0 行、无写入、表名见于代码 | 多半只被读引用，未接通写入 |",
         f"| untouched | {len(buckets['untouched'])} | 0 行、代码零提及 | 设计预留未实现，业务也无从确认 |", '']

    if buckets['live']:
        L += ['## live', '', '| 表 | 行数 |', '| --- | --- |']
        for t in buckets['live']:
            L.append(f'| `{t}` | {rows[t]} |')
        L.append('')

    for b, title, note in (
        ('code_ready', 'code_ready · 有代码没数据',
         '这些表的写入路径已经存在，只是从未跑过。列的词表可以在上线前直接按代码口径定，'
         '不需要业务从零设计——但要在业务确认时说明「代码现在这么写，是否同意」。'),
        ('mentioned_only', 'mentioned_only · 只读未写',
         '代码里出现表名但没有任何写入语句。要么是查询页在读一张还没人写的表，要么写入走的是动态表名拼接。'
         '这一桶需要人看一眼，不能自动判。'),
        ('untouched', 'untouched · 设计预留未实现',
         '0 行且代码里连表名都没有。这些列为它们定词表没有意义——表本身还没实现。'
         '处理方式是标注「未实现」，等对应功能上线时再补，而不是现在去问业务。'),
    ):
        if not buckets[b]:
            continue
        L += [f'## {title}（{len(buckets[b])} 张）', '', note, '',
              '按 schema 分布：' + '、'.join(f'`{k}` {v}' for k, v in sorted(by_schema[b].items())), '',
              '| 表 |', '| --- |']
        for t in buckets[b]:
            L.append(f'| `{t}` |')
        L.append('')

    L += ['## 复跑', '', '```bash',
          'python3 scripts/audit-status-liveness.py --dsn "dbname=topems_prod" --write',
          'python3 scripts/audit-status-liveness.py --check   # 不需要库',
          '```', '',
          '`--check` 校验 json 里的 `untouched` 在仓库里仍然零提及。有人补了实现却没重跑，它就会 FAIL。', '']
    OUT_MD.write_text('\n'.join(L), encoding='utf-8')


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default='dbname=topems_prod')
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--summary', action='store_true')
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()

    targets = load_targets()
    if not a.check:
        # 整表归档（`_deprecated_*`）之后，evidence 快照里的表名还在，但表已不存在。
        # 继续给它们 count(*) 只会得到一句 warning，还会把它们算进分层里。
        live = live_tables(a.dsn)
        gone = [t for t in targets if t not in live]
        if gone:
            print(f'[liveness] 跳过 {len(gone)} 张表（已整表归档 / 不存在）：{gone[:5]}…',
                  file=sys.stderr)
            targets = [t for t in targets if t in live]
    written, blobs = scan_sources()

    if a.check:
        if not OUT_JSON.exists():
            print('[liveness] FAIL 缺少 status-liveness json，先跑 --write', file=sys.stderr)
            return 1
        saved = json.loads(OUT_JSON.read_text(encoding='utf-8'))
        fails = []
        for t in saved.get('untouched', []):
            if t in written:
                fails.append(f'{t}: 已有写入语句，应从 untouched 移出')
            elif mentioned(t, blobs):
                fails.append(f'{t}: 代码里已出现表名，应重新分级')
        if fails:
            print(f'[liveness] FAIL {len(fails)} 张表的存活判定已过期：', file=sys.stderr)
            for f in fails:
                print(f'  - {f}', file=sys.stderr)
            print('[liveness] 重跑 --write 更新分层', file=sys.stderr)
            return 1
        print(f"[liveness] PASS untouched {len(saved.get('untouched', []))} 张仍零提及")
        return 0

    rows = count_rows(targets, a.dsn) if not a.check else {}
    missing = [t for t in targets if t not in rows]
    if missing:
        print(f'[liveness] 警告 {len(missing)} 张表无法统计行数：{missing[:5]}', file=sys.stderr)
        for t in missing:
            rows[t] = 0

    buckets = build(rows, written, blobs)
    for b in ('live', 'code_ready', 'mentioned_only', 'untouched'):
        print(f'  {b:<15} {len(buckets[b])}')

    if a.write:
        OUT_JSON.write_text(json.dumps(buckets, ensure_ascii=False, indent=1), encoding='utf-8')
        write_docs(buckets, rows)
        print(f'[liveness] 已写 {OUT_JSON.relative_to(ROOT)} 与 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
