#!/usr/bin/env python3
"""B5：核实 2026-11-14 那份 65 条时间/uuid 绑定清单还剩多少。

清单是只读扫描的一次性产物（docs/audit/2026-11/时间类型绑定缺陷清单-2026-11-14.md），
行号会漂移，所以不能按行号核对。这里按"文件 + 列名 + 占位符 cast"重新判：
同一文件里若还存在 `col = $n`（或 INSERT 列位）而该 SQL 字面量里没有 `$n::type`，
就认为仍未修——与 check-time-binding.mjs 的口径一致，多了 A 类（uuid）。

用法：
  python3 scripts/audit-time-binding-legacy.py
  python3 scripts/audit-time-binding-legacy.py --json
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIST = os.path.join(ROOT, 'docs', 'audit', '2026-11', '时间类型绑定缺陷清单-2026-11-14.md')

ROW_RE = re.compile(r'^\|\s*`([\w/]+\.rs):(\d+)`\s*\|\s*`([^`]*)`\s*\|\s*`([\w.]+):(\w+)`\s*\|\s*`([^`]*)`\s*\|\s*([ABCD])\b')
STR_RE = re.compile(r'r#+"(.*?)"#+|r"(.*?)"|"((?:[^"\\]|\\.)*)"', re.S)
LIT = re.compile(r"'([^']*)'|\"((?:[^\"\\]|\\.)*)\"")


def parse_list() -> list[dict]:
    items = []
    for line in open(LIST, encoding='utf-8'):
        m = ROW_RE.match(line.strip())
        if not m:
            continue
        items.append({
            'file': m.group(1),
            'line': int(m.group(2)),
            'func': m.group(3),
            'column': m.group(4),
            'pg_type': m.group(5),
            'bind': m.group(6),
            'class': m.group(7),
        })
    return items


def sql_literals(src: str) -> list[str]:
    out = []
    for m in STR_RE.finditer(src):
        text = m.group(1) or m.group(2) or m.group(3) or ''
        if re.search(r'\b(select|insert|update|delete)\b', text, re.I) and '$' in text:
            out.append(text)
    return out


def still_open(src: str, column: str) -> bool:
    """文件里是否还有该列的占位符没加类型转换。"""
    for sql in sql_literals(src):
        casted = {int(x) for x in re.findall(r'\$(\d+)\s*::', sql)}
        casted |= {int(x) for x in re.findall(r'cast\s*\(\s*\$(\d+)', sql, re.I)}
        for m in re.finditer(rf'\b{re.escape(column)}\s*(?:=|<>|<=|>=|<|>)\s*\$(\d+)', sql, re.I):
            if int(m.group(1)) not in casted:
                return True
        ins = re.search(r'insert\s+into\s+[\w."]+\s*\(([^)]*)\)\s*values\s*\(([^)]*)\)', sql, re.I | re.S)
        if ins:
            cols = [c.strip().strip('"').lower() for c in ins.group(1).split(',')]
            vals = [v.strip() for v in ins.group(2).split(',')]
            if column.lower() in cols:
                idx = cols.index(column.lower())
                vm = re.fullmatch(r'\$(\d+)', vals[idx]) if idx < len(vals) else None
                if vm and int(vm.group(1)) not in casted:
                    return True
    return False


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--json', action='store_true')
    args = ap.parse_args()

    items = parse_list()
    open_items, fixed, missing = [], [], []
    cache: dict[str, str] = {}
    for it in items:
        rel = os.path.join('svc', it['file'])
        path = os.path.join(ROOT, rel)
        if not os.path.exists(path):
            missing.append(it)
            continue
        if rel not in cache:
            cache[rel] = open(path, encoding='utf-8', errors='replace').read()
        (open_items if still_open(cache[rel], it['column']) else fixed).append(it)

    report = {
        'total': len(items),
        'still_open': len(open_items),
        'fixed': len(fixed),
        'missing_file': len(missing),
        'open_items': open_items,
    }
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0

    print(f'[B5] 2026-11-14 清单 {len(items)} 条 → 仍未修 {len(open_items)} / 已修 {len(fixed)} / 文件不存在 {len(missing)}')
    by_svc: dict[str, int] = {}
    for it in open_items:
        by_svc[it['file'].split('/')[0]] = by_svc.get(it['file'].split('/')[0], 0) + 1
    if by_svc:
        print('  按服务：' + '，'.join(f'{k} {v}' for k, v in sorted(by_svc.items(), key=lambda x: -x[1])))
    for it in open_items[:30]:
        print(f"  - {it['file']}:{it['line']} {it['func']} {it['column']}:{it['pg_type']} ← {it['bind']} ({it['class']})")
    if len(open_items) > 30:
        print(f'  … 其余 {len(open_items) - 30} 条见 --json')
    return 0


if __name__ == '__main__':
    sys.exit(main())
