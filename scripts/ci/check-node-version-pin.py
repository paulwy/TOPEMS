#!/usr/bin/env python3
"""禁止 workflow 里的 node-version 写「主版本别名」。

原因（有实跑证据，见 PR #1156 / run 48263632458）：
setup-node 解析版本要先拉 manifest。别名（'20'、'22'、'lts/*'）**没有 manifest
就完全无法解析**，只能报 "Unable to find Node version '20'"；精确版本（22.23.5）
在 manifest 拉不到时可以退化成直连下载（慢，但不会因为别名解析彻底失败）。
注意：池上 tool cache **并未**预置 22.23.5，首次仍要下载（见 run 49913057838）；
调用方若在 setup-node 前依赖 tool cache 命中，必须用 `if:` 显式跳过。自托管池的出口 IP 是共享的（106.117.85.173），GitHub API 配额
（60 次/小时）会被同池作业一起打满，实测就是这样红的。

规则：node-version 的值必须是
  - `${{ ... }}` 表达式，或
  - 三段数字的精确版本（22.23.5 / v20.19.5）
`node-version-file:` 视为合规（不走 manifest 别名路径）。

用法：python3 scripts/ci/check-node-version-pin.py            # 全量
      python3 scripts/ci/check-node-version-pin.py --changed  # 只看 git 暂存/工作区变更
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


def main() -> int:
    only_changed = "--changed" in sys.argv
    scope = changed_files() if only_changed else None

    files = sorted(WORKFLOW_DIR.glob("*.y*ml"))
    bad = []
    for f in files:
        rel = str(f)
        if scope is not None and rel not in scope:
            continue
        for i, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            m = re.match(r"\s*node-version:\s*(.+)$", line)
            if not m:
                continue
            val = m.group(1).strip()
            if val.startswith("${{") or EXACT.match(val):
                continue
            bad.append((rel, i, val))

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
