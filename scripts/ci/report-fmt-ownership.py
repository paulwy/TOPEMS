#!/usr/bin/env python3
"""cargo fmt 违规的归属报告器（默认不阻断）。

为什么需要它
------------
`cargo fmt --all --check` 是全仓库口径：他人 staged / 未暂存的文件一旦格式不合规，
门禁就红，但输出只有「Diff in <path>:<line>:」——不告诉这是哪个服务的、是否已落库。
46G 仓库里没法一眼判断一条红该不该自己修，于是每次都要人肉 grep + git status。

本脚本把 fmt 违规按「归属」× 「工作区状态」聚合：

  归属 = svc/<服务> / lib/<crate> / apps/<前端> / 其它顶层目录
  状态 = 已 staged 未提交 / 工作区已改未暂存 / 已提交（HEAD 内既有）

默认永远 exit 0：只报归属，不阻断。`--strict` 只在存在「已提交却 fmt 不合规」
的文件时判红——那才是真问题（HEAD 被 --no-verify 塞进了坏格式）；staged / unstaged
的归属不在本侧，不该由本侧承担。

用法
----
  python3 scripts/ci/report-fmt-ownership.py                  # 摘要（按归属一行一条）
  python3 scripts/ci/report-fmt-ownership.py --detail         # 逐文件
  python3 scripts/ci/report-fmt-ownership.py --md <out.md>    # 生成快照文档
  python3 scripts/ci/report-fmt-ownership.py --json
  python3 scripts/ci/report-fmt-ownership.py --strict         # 仅「已提交」违规判红
  python3 scripts/ci/report-fmt-ownership.py --input fmt.txt  # 复用已有 fmt 输出（离线/回归）

退出码：0 报告完成 / 1 仅 --strict 且存在已提交违规
"""
from __future__ import annotations

import argparse
import collections
import datetime
import io
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DIFF_RE = re.compile(r'^Diff in (.+?):(\d+):$', re.M)


def collect(input_path: str | None) -> dict:
    """返回 {相对路径: 违规处数}。"""
    if input_path:
        text = io.open(input_path, encoding='utf-8', errors='replace').read()
    else:
        try:
            proc = subprocess.run(['cargo', 'fmt', '--all', '--check'],
                                  cwd=ROOT, capture_output=True, text=True, timeout=900)
        except (OSError, subprocess.SubprocessError) as exc:
            print(f'[Gate FMT-OWNER] ERROR 无法执行 cargo fmt：{exc}', file=sys.stderr)
            return {}
        text = (proc.stdout or '') + (proc.stderr or '')
    hits = collections.Counter()
    for m in DIFF_RE.finditer(text):
        path = m.group(1)
        rel = os.path.relpath(path, ROOT) if os.path.isabs(path) else path
        hits[rel.replace('/', os.sep)] += 1
    return dict(hits)


def git_marks() -> dict:
    """相对路径 → 状态标签。'' 表示已提交且工作区干净。"""
    try:
        out = subprocess.run(['git', '-C', ROOT, 'status', '--porcelain'],
                             capture_output=True, text=True, timeout=120)
    except (OSError, subprocess.SubprocessError):
        return {}
    if out.returncode != 0:
        return {}
    marks = {}
    for line in out.stdout.splitlines():
        if len(line) < 4:
            continue
        xy, path = line[:2], line[3:].strip().strip('"')
        if ' -> ' in path:
            path = path.split(' -> ', 1)[1]
        if xy == '??':
            marks[path] = '未跟踪'
        elif xy[0] != ' ':
            marks[path] = '已 staged，未提交'
        elif xy[1] != ' ':
            marks[path] = '工作区已改，未暂存'
    return marks


def owner_of(rel: str) -> str:
    parts = rel.split(os.sep)
    if len(parts) >= 2 and parts[0] in ('svc', 'lib', 'apps'):
        return f'{parts[0]}/{parts[1]}'
    return parts[0]


def build(hits: dict, marks: dict) -> dict:
    groups: dict[str, list[dict]] = collections.defaultdict(list)
    for rel, n in hits.items():
        status = marks.get(rel, '')
        groups[owner_of(rel)].append({
            'file': rel.replace(os.sep, '/'),
            'hunks': n,
            'status': status or '已提交，HEAD 内既有',
            'committed': status == '',
        })
    for files in groups.values():
        files.sort(key=lambda f: (-f['hunks'], f['file']))
    return {
        'generated_at': datetime.datetime.now().strftime('%Y-%m-%d %H:%M'),
        'total_hunks': sum(hits.values()),
        'total_files': len(hits),
        'owners': len(groups),
        'groups': {k: groups[k] for k in sorted(groups, key=lambda k: -sum(f['hunks'] for f in groups[k]))},
    }


def status_mix(files: list[dict]) -> str:
    c = collections.Counter(f['status'] for f in files)
    return ' / '.join(f'{k} {v}' for k, v in c.most_common())


def render_summary(r: dict, detail: bool = False) -> None:
    print(f"[Gate FMT-OWNER] {r['total_hunks']} 处 / {r['total_files']} 个文件 / "
          f"{r['owners']} 个归属（不阻断，只报归属）")
    for owner, files in r['groups'].items():
        hunks = sum(f['hunks'] for f in files)
        print(f'  {owner:<26} {hunks:>4} 处 / {len(files):>2} 文件   {status_mix(files)}')
        if detail:
            for f in files:
                print(f"      {f['hunks']:>3} 处  {f['file']}  （{f['status']}）")
    committed = [f for files in r['groups'].values() for f in files if f['committed']]
    if committed:
        print(f'[Gate FMT-OWNER] 其中 {len(committed)} 个文件已提交却格式不合规（HEAD 内真问题，--strict 会判红）：')
        for f in committed[:10]:
            print(f"    - {f['file']}（{f['hunks']} 处）")
    else:
        print('[Gate FMT-OWNER] 没有「已提交却不合规」的文件——全部违规都落在工作区未落库的改动上。')


def render_md(r: dict) -> str:
    lines = [
        f"# cargo fmt 违规归属快照（{r['generated_at']}）",
        '',
        f"合计 **{r['total_hunks']} 处** / **{r['total_files']} 个文件** / **{r['owners']} 个归属**。"
        "本表**不阻断**，用途是判断一条 `cargo-fmt-check` 红该不该由自己修。",
        '',
        '| 归属 | 处数 | 文件数 | 工作区状态 | 文件（处数） |',
        '| --- | ---: | ---: | --- | --- |',
    ]
    for owner, files in r['groups'].items():
        hunks = sum(f['hunks'] for f in files)
        flist = '<br>'.join(f"`{os.path.basename(f['file'])}` {f['hunks']}" for f in files[:8])
        if len(files) > 8:
            flist += f'<br>… 另 {len(files) - 8} 个'
        lines.append(f'| `{owner}` | {hunks} | {len(files)} | {status_mix(files)} | {flist} |')
    committed = [f for files in r['groups'].values() for f in files if f['committed']]
    lines += ['', '## 判读口径', '',
              '- **已 staged，未提交**：本侧提交纪律是 `git add` 后立即按路径提交，不跨轮挂 staged；'
              '长期挂在 staged 的是他人留在同一工作区的改动，格式问题随其提交一并解决。',
              '- **工作区已改，未暂存**：同上，归属看改动人，不由本侧代跑 `cargo fmt`（会改他人未完成的工作）。',
              '- **已提交，HEAD 内既有**：这是真问题，任何人都该修；`--strict` 只对这类判红。', '']
    if committed:
        lines.append('## 已提交却不合规（HEAD 内真问题）')
        lines.append('')
        for f in committed:
            lines.append(f"- `{f['file']}`（{f['hunks']} 处）")
        lines.append('')
    else:
        lines += ['## 已提交却不合规', '', '无。全部违规都在工作区未落库的改动上。', '']
    lines += ['## 复跑', '', '```', 'python3 scripts/ci/report-fmt-ownership.py --md docs/audit/2026-11/fmt-ownership.md', '```', '']
    return '\n'.join(lines)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--detail', action='store_true', help='逐文件展开')
    ap.add_argument('--json', action='store_true')
    ap.add_argument('--md', metavar='PATH', help='写 markdown 快照')
    ap.add_argument('--strict', action='store_true', help='仅「已提交却不合规」判红')
    ap.add_argument('--input', metavar='PATH', help='复用已有 cargo fmt 输出')
    args = ap.parse_args()

    hits = collect(args.input)
    if not hits:
        # 零违规同样要落快照：否则文档会停留在上一次「153 处」的状态，
        # 读者看到的是过期红条，比没有文档更误导。
        print('[Gate FMT-OWNER] 0 处格式违规')
        if args.md:
            os.makedirs(os.path.dirname(os.path.abspath(args.md)), exist_ok=True)
            now = datetime.datetime.now().strftime('%Y-%m-%d %H:%M')
            io.open(args.md, 'w', encoding='utf-8').write(
                f'# cargo fmt 违规归属快照（{now}）\n\n'
                '合计 **0 处** / **0 个文件** / **0 个归属**：全仓 `cargo fmt --all --check` 通过。\n\n'
                '## 判读口径\n\n'
                '- 本表不阻断；只有「已提交却不合规」才是必须由任何人修的真问题（`--strict` 判红）。\n'
                '- 复跑：`python3 scripts/ci/report-fmt-ownership.py --md docs/audit/2026-11/fmt-ownership-2026-12-01.md`\n'
            )
            print(f'[Gate FMT-OWNER] 快照写入 {args.md}')
        return 0
    r = build(hits, git_marks())

    if args.json:
        print(json.dumps(r, ensure_ascii=False, indent=2))
    else:
        render_summary(r, args.detail)
    if args.md:
        os.makedirs(os.path.dirname(os.path.abspath(args.md)), exist_ok=True)
        io.open(args.md, 'w', encoding='utf-8').write(render_md(r))
        print(f'[Gate FMT-OWNER] 快照写入 {args.md}')

    if args.strict:
        committed = [f for files in r['groups'].values() for f in files if f['committed']]
        if committed:
            print(f'[Gate FMT-OWNER] FAIL：{len(committed)} 个已提交文件格式不合规', file=sys.stderr)
            return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
