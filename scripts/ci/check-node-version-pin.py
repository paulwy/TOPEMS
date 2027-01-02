#!/usr/bin/env python3
"""禁止 workflow 里的 node-version 写「主版本别名」。

原因（有实跑证据，见 PR #1156 / run 48263632458）：
setup-node 解析版本要先拉 manifest。别名（'20'、'22'、'lts/*'）**没有 manifest
就完全无法解析**，只能报 "Unable to find Node version '20'"；精确版本（22.23.5）
在 manifest 拉不到时可以退化成直连下载，且池上 tool cache 已缓存 22.23.5，
命中即秒过。自托管池的出口 IP 是共享的（106.117.85.173），GitHub API 配额
（60 次/小时）会被同池作业一起打满，实测就是这样红的。

规则：node-version 的值必须是
  - `${{ ... }}` 表达式，或
  - 三段数字的精确版本（22.23.5 / v20.19.5）
`node-version-file:` 视为合规（不走 manifest 别名路径）。

用法：python3 scripts/ci/check-node-version-pin.py            # 全量
      python3 scripts/ci/check-node-version-pin.py --changed  # 只看 git 暂存/工作区变更
      python3 scripts/ci/check-node-version-pin.py --selftest # 自证（7 条样本，判红/放行双向）
"""

import re
import subprocess
import sys
from pathlib import Path

WORKFLOW_DIR = Path(".github/workflows")
EXACT = re.compile(r"^\s*['\"]?v?\d+\.\d+\.\d+['\"]?\s*$")


def changed_files() -> set[str]:
    out = subprocess.run(
        ["git", "diff", "--name-only", "--diff-filter=ACM", "HEAD"],
        capture_output=True, text=True, check=False,
    ).stdout
    staged = subprocess.run(
        ["git", "diff", "--cached", "--name-only", "--diff-filter=ACM"],
        capture_output=True, text=True, check=False,
    ).stdout
    return {l.strip() for l in (out + staged).splitlines() if l.strip()}


LINE_RE = re.compile(r"\s*node-version:\s*(.+)$")


def bad_lines(text: str, rel: str = "wf.yml") -> list:
    """逐行判 node-version 是否合规（自证与全量共用同一判据）。"""
    bad = []
    for i, line in enumerate(text.splitlines(), 1):
        m = LINE_RE.match(line)
        if not m:
            continue
        val = m.group(1).strip()
        if val.startswith("${{") or EXACT.match(val):
            continue
        bad.append((rel, i, val))
    return bad


# 自证样本：(标签, workflow 片段, 期望判红条数)
SELFTEST_CASES = [
    ("红/主版本别名 20", "      - uses: actions/setup-node@v4\n        with:\n          node-version: 20\n", 1),
    ("红/lts/*", "          node-version: 'lts/*'\n", 1),
    ("红/两段版本 22.12", "          node-version: 22.12\n", 1),
    ("绿/三段精确版本", "          node-version: 22.23.5\n", 0),
    ("绿/v 前缀精确版本", "          node-version: 'v20.19.5'\n", 0),
    ("绿/表达式", "          node-version: ${{ env.NODE_VERSION }}\n", 0),
    ("绿/无该键", "      - run: pnpm install\n", 0),
]


def selftest() -> int:
    bad = 0
    for label, text, expect in SELFTEST_CASES:
        got = len(bad_lines(text))
        ok = got == expect
        print(f"  {'PASS' if ok else 'FAIL'}  {label:<18} 期望判红 {expect} 实得 {got}")
        if not ok:
            bad += 1
    if bad:
        print(f"[Gate NVP] selftest FAIL（{bad}/{len(SELFTEST_CASES)} 项不符）")
        return 1
    print(f"[Gate NVP] selftest {len(SELFTEST_CASES)}/{len(SELFTEST_CASES)} 全过（判红/放行双向）")
    return 0


def main() -> int:
    if "--selftest" in sys.argv:
        return selftest()
    only_changed = "--changed" in sys.argv
    scope = changed_files() if only_changed else None

    files = sorted(WORKFLOW_DIR.glob("*.y*ml"))
    bad = []
    for f in files:
        rel = str(f)
        if scope is not None and rel not in scope:
            continue
        bad.extend(bad_lines(f.read_text(encoding="utf-8"), rel))

    if not bad:
        n = len([f for f in files if scope is None or str(f) in scope])
        print(f"[Gate NVP] PASS：{n} 个 workflow 无主版本别名")
        return 0

    print("[Gate NVP] FAIL：node-version 写了主版本别名，池上会解析失败")
    print("  别名必须先查 manifest 才能解析，池上共享 IP 打满 GitHub API 配额时直接红。")
    print("  改成精确版本（如 22.23.5，与 ci.yml 顶层 NODE_VERSION 一致）或 ${{ env.NODE_VERSION }}。\n")
    for rel, i, val in bad:
        print(f"  {rel}:{i}  node-version: {val}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
