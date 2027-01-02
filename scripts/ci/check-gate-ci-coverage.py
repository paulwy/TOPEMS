#!/usr/bin/env python3
"""门禁运行面覆盖：`scripts/ci` 下的门禁脚本必须「本地钩子与 CI 两边都跑」，否则登记进基线。

背景（2027-01-02 普查）
────────────────────────────────────────────────────────────────────────────
lefthook 引用了 151 个 `scripts/ci/**` 文件、CI workflow 引用 124 个，两边都有的只有 74 个 ——
也就是**约 50 个门禁只在开发者本机跑**。这不是配置洁癖：仓库的合并主路径是网页端 Merge 按钮，
它不执行任何本地钩子；一条「只挂 lefthook」的门禁在真实合并路径上等于不存在，改了判据也不会
拦下任何东西（第 56 轮就是这么发现 `check-nonblocking-aggregation.mjs` 从未在 CI 跑过的）。

判据
────────────────────────────────────────────────────────────────────────────
1. 取 `lefthook.yml` 里出现的 `scripts/ci/**` 门禁脚本集合 L，与 `.github/workflows/*.yml` 里
   出现的集合 C。
2. 对 `L - C` 的每个门禁，必须出现在基线 `scripts/ci/gate-ci-coverage-baseline.json` 里（带理由），
   否则 ERROR —— 新门禁默认要求两边都挂，要例外就必须显式登记。
3. 基线里的条目若已接入 CI，打 INFO「可移除」，不判红（避免为了清一行白改一个 PR）。
4. 数据件（`*-baseline.json`、`*allow*`、`lib/` 等）不参与：它们不是门禁入口，是判据输入。

只算**门禁入口**：路径落在 `scripts/ci/` 下、后缀 `sh|mjs|cjs|py|js`，且没有被数据件命名规则排除。

退出码：0 = 无 ERROR；1 = 有 ERROR；2 = 用法/环境错误。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

BASELINE = Path('scripts/ci/gate-ci-coverage-baseline.json')

# 门禁入口的形态；数据件、库文件按命名排除（它们不是入口，列为「例外」会把真入口一起漏掉）。
SCRIPT_RE = re.compile(r'(scripts/ci/[A-Za-z0-9_.\-/]+\.(?:sh|mjs|cjs|py|js))')
DATA_RE = re.compile(r'(/lib/|/data/|baseline|allow|notes|watch|conflicts|inventory)')


def collect(paths: list[Path]) -> set[str]:
    found: set[str] = set()
    for p in paths:
        if not p.is_file():
            continue
        for m in SCRIPT_RE.findall(p.read_text(encoding='utf-8', errors='replace')):
            if DATA_RE.search(m):
                continue
            found.add(m)
    return found


def load(root: Path) -> tuple[set[str], set[str]]:
    lh = collect([root / 'lefthook.yml'])
    ci = collect(sorted((root / '.github' / 'workflows').glob('*.yml')))
    return lh, ci


def check_gate(root: Path, baseline: dict) -> list[tuple[str, str]]:
    """返回 [(level, msg)]。level ∈ {ERROR, INFO}。"""
    lh, ci = load(root)
    findings: list[tuple[str, str]] = []
    for name in sorted(lh - ci):
        if name not in baseline:
            findings.append(
                ('ERROR', f'`{name}` 只挂在 lefthook，CI 侧不跑（网页端合并不执行钩子，等于在真实合并路径上不存在）')
            )
    for name in sorted(baseline):
        if name in ci:
            findings.append(('INFO', f'`{name}` 已接入 CI，可从基线移除'))
    return findings


def run(root: Path) -> int:
    bpath = root / BASELINE
    if not bpath.is_file():
        print(f'FAIL 找不到基线 {BASELINE}', file=sys.stderr)
        return 2
    baseline = json.loads(bpath.read_text(encoding='utf-8'))
    base = baseline.get('entries', {})
    lh, ci = load(root)
    findings = check_gate(root, base)
    errors = [m for lvl, m in findings if lvl == 'ERROR']
    infos = [m for lvl, m in findings if lvl == 'INFO']

    print(f'gate-ci-coverage: lefthook 引用 {len(lh)} 个门禁，CI 引用 {len(ci)} 个，两边都跑 {len(lh & ci)} 个')
    print(f'  只在 lefthook: {len(lh - ci)}（其中基线登记 {len(base)}，未登记 {len((lh - ci) - set(base))}）')
    for m in errors:
        print(f'  ❌ {m}')
    for m in infos:
        print(f'  ·  {m}')
    if errors:
        print(f'gate-ci-coverage: FAIL（{len(errors)} 条未登记）')
        return 1
    print('gate-ci-coverage: PASS（未接入 CI 的门禁全部已登记）')
    return 0


# ── 自证 ────────────────────────────────────────────────────────────────────
# (标签, lefthook.yml 内容, workflows/x.yml 各行, 基线 entries, 期望 ERROR 数)
CASES = [
    (
        'registered_passes',
        'lefthook:\n  pre-commit:\n    run: bash scripts/ci/a.sh\n',
        ['jobs: {}'],
        {'scripts/ci/a.sh': '历史门禁，接入 CI 依赖 DB'},
        0,
    ),
    (
        'unregistered_fails',
        'lefthook:\n  pre-commit:\n    run: bash scripts/ci/new.sh\n',
        ['jobs: {}'],
        {},
        1,
    ),
    (
        'ci_side_counts_as_covered',
        'lefthook:\n  pre-commit:\n    run: bash scripts/ci/new.sh\n',
        ['jobs:', '  g:', '    steps:', '      - run: node scripts/ci/new.sh'],
        {},
        0,
    ),
    (
        'data_file_not_a_gate',
        'lefthook:\n  pre-commit:\n    run: node scripts/ci/x-baseline.json\n',
        ['jobs: {}'],
        {},
        0,
    ),
]


def selftest() -> int:
    fails = 0
    for name, lh_body, ci_lines, base, want in CASES:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            root.joinpath('lefthook.yml').write_text(lh_body, encoding='utf-8')
            wf = root / '.github' / 'workflows'
            wf.mkdir(parents=True)
            (wf / 'x.yml').write_text('\n'.join(ci_lines) + '\n', encoding='utf-8')
            got = check_gate(root, base)
            got_err = sum(1 for lvl, _ in got if lvl == 'ERROR')
            ok = got_err == want
            if not ok:
                fails += 1
            print(f"  {'PASS' if ok else 'FAIL'}  {name:<28} 期望 ERROR={want} 实得 {got_err}")
    total = len(CASES)
    if fails:
        print(f'selftest: {fails}/{total} 例失败')
        return 1
    print(f'selftest: {total}/{total} 全过（登记放行 / 未登记判红 / CI 侧计入 / 数据件不计）')
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description='门禁运行面覆盖判据（lefthook ↔ CI）')
    ap.add_argument('--check', action='store_true', help='扫描并判红（默认行为，可显式写出）')
    ap.add_argument('--selftest', action='store_true', help='自证（不读仓库）')
    ap.add_argument('--root', default=None, help='仓库根目录，默认从脚本位置推断')
    ap.add_argument('--list', action='store_true', help='只打印差集，便于生成基线')
    args = ap.parse_args()

    if args.selftest:
        return selftest()
    root = Path(args.root) if args.root else Path(__file__).resolve().parents[2]
    if args.list:
        lh, ci = load(root)
        for n in sorted(lh - ci):
            print(n)
        return 0
    # 默认即判红（--check 可显式写出）
    return run(root)


if __name__ == '__main__':
    raise SystemExit(main())
