#!/usr/bin/env python3
"""把 TODO.md 里超长表格行的"执行证据"抽到独立文件（P2-9）。

背景：TODO.md 曾达 4.6MB，但只有 944 行——因为 152 个表格行的「验收」单元格里
堆了完整执行证据（单行 14K 字符）。TODO 是**活文档**，只应回答"还剩什么要做"；
证据属于**归档**，应放在 audit 下按时间线可查。

做法：
  - 阈值：单行 > --threshold 字符（默认 800）的表格行视为"带证据块"
  - 证据：整行原文按 ID 分节写入证据文件，一个字符不丢
  - TODO：该行替换为 `| ID | 任务（截断） | 证据见 <文件> §ID |`，保持可读与可追溯

用法：
  python3 scripts/split-todo-evidence.py               # dry-run
  python3 scripts/split-todo-evidence.py --apply
  python3 scripts/split-todo-evidence.py --check        # 门禁：还有超长行则 exit 1
"""
from __future__ import annotations

import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TODO = os.path.join(ROOT, 'TODO.md')
EVIDENCE_REL = 'docs/audit/2026-11/TODO-执行证据-2026-11.md'
EVIDENCE = os.path.join(ROOT, EVIDENCE_REL)


def cells(line: str) -> list[str]:
    return line.split('|')


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--threshold', type=int, default=800)
    args = ap.parse_args()

    raw = open(TODO, encoding='utf-8').read()
    lines = raw.split('\n')

    def is_header_or_sep(line: str) -> str | None:
        cs = cells(line)
        if len(cs) > 1 and cs[1].strip() in ('ID', ''):
            return 'header'
        body = ''.join(c.strip() for c in cs[1:-1])
        if body and set(body) <= set('-: '):
            return 'sep'
        return None

    # 只抽"数据行"：排除表头与分隔行（它们的超长只是列宽对齐，不是证据）
    long_idx = [
        i
        for i, l in enumerate(lines)
        if l.startswith('|') and len(l) > args.threshold and not is_header_or_sep(l)
    ]
    # 表头/分隔行的超长只是"列宽手工对齐"留下的空格，重建为紧凑版，不改列数
    head_idx = [
        i
        for i, l in enumerate(lines)
        if l.startswith('|') and len(l) > args.threshold and is_header_or_sep(l)
    ]
    total_bytes = len(raw.encode('utf-8'))

    if args.check:
        bad = long_idx + head_idx
        if bad:
            print(
                f'[Gate TODO-SIZE] FAIL：{len(bad)} 行表格超过 {args.threshold} 字符'
                f'（证据 {len(long_idx)} 行 / 表头 {len(head_idx)} 行），TODO.md {total_bytes/1048576:.1f}MB'
            )
            print('  修复：python3 scripts/split-todo-evidence.py --apply')
            return 1
        print(f'[Gate TODO-SIZE] PASS：TODO.md {total_bytes/1024:.0f}KB，无超长表格行')
        return 0

    if not long_idx and not head_idx:
        print('无超长行，无需处理')
        return 0

    # 组装证据文件
    ev: list[str] = [
        '# TODO 执行证据（自动抽取）',
        '',
        f'> 由 `scripts/split-todo-evidence.py` 从 `TODO.md` 抽取，来源版本见同批次提交。',
        f'> 共 {len(long_idx)} 条，按原始行顺序排列；每节保留**完整原始表格行**，未做任何裁剪。',
        '> 检索方式：按 ID（如 `W7-A`、`B43-09`）在本文件内搜索。',
        '',
    ]
    new_lines = list(lines)
    replaced = 0

    for i in head_idx:
        cs = cells(lines[i])
        names = [c.strip() for c in cs[1:-1]]
        if is_header_or_sep(lines[i]) == 'header':
            new_lines[i] = '| ' + ' | '.join(n or '—' for n in names) + ' |'
        else:
            new_lines[i] = '| ' + ' | '.join('---' for _ in names) + ' |'

    for i in long_idx:
        line = lines[i]
        cs = cells(line)
        task_id = cs[1].strip() if len(cs) > 1 else f'row{i+1}'
        task = cs[2].strip() if len(cs) > 2 else ''
        title = re.sub(r'\s+', ' ', task)[:80]
        ev.append(f'## {task_id} {title}')
        ev.append('')
        ev.append('```text')
        ev.append(line)
        ev.append('```')
        ev.append('')
        short_task = title if len(task) <= 80 else title + '…'
        ncols = max(len(cs) - 2, 2)  # split 结果首尾为空的列数；保持原表列数，不移位
        ev_cell = f'证据见 [{os.path.basename(EVIDENCE_REL)}]({EVIDENCE_REL})（搜 `{task_id}`）'
        row = [task_id, short_task, ev_cell] + ['—'] * max(ncols - 3, 0)
        new_lines[i] = '| ' + ' | '.join(row[:ncols]) + ' |'
        replaced += 1

    new_raw = '\n'.join(new_lines)
    ev_raw = '\n'.join(ev)

    print(f'TODO.md：{total_bytes/1048576:.2f}MB → {len(new_raw.encode("utf-8"))/1024:.0f}KB（替换 {replaced} 行）')
    print(f'证据文件：{len(ev_raw.encode("utf-8"))/1048576:.2f}MB → {EVIDENCE_REL}')

    if args.apply:
        open(TODO, 'w', encoding='utf-8').write(new_raw)
        os.makedirs(os.path.dirname(EVIDENCE), exist_ok=True)
        open(EVIDENCE, 'w', encoding='utf-8').write(ev_raw)
        print('已写入')
    else:
        print('dry-run，未写入。执行：--apply')
    return 0


if __name__ == '__main__':
    sys.exit(main())
