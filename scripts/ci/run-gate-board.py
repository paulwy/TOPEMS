#!/usr/bin/env python3
"""门禁看板：按 lefthook.yml 的 pre-push 命令逐条复跑，产出一张「哪条红、红在哪」的看板。

为什么需要
----------
pre-push 有 52 条门禁，但 lefthook 在第一条红处就会中止，平时只能看到「最前面那条」。
审计收尾阶段要回答的是「当前 HEAD 到底还红几条、每条归谁」——那就得允许失败继续跑完。

用法
----
  python3 scripts/ci/run-gate-board.py                 # 全跑，默认每条 900s 超时
  python3 scripts/ci/run-gate-board.py --skip-heavy    # 跳过 cargo/clippy/gitleaks/迁移演练等重项
  python3 scripts/ci/run-gate-board.py --only status-  # 只跑名字含该子串的条目
  python3 scripts/ci/run-gate-board.py --json /tmp/gate-board.json --md docs/audit/gate-board.md
  python3 scripts/ci/run-gate-board.py --selftest       # 自检 PASS/SKIP/FAIL 判定（不跑真门禁）
  python3 scripts/ci/run-gate-board.py --fail-on-skip   # 连 SKIP 都算不通过（可信度自证）

退出码：0 全绿（SKIP 默认不算红）；1 有红或（--fail-on-skip 时）有跳过；--exit-zero 强制 0。

判定
----
* PASS：退出码 0
* FAIL：退出码非 0
* SKIP：命令自身打印 SKIP（门禁自带的开关，如 cargo test 默认移出 push 链路）
* TIMEOUT：超过 --timeout 被终止

注意：本脚本只读不写仓内文件（除 --json/--md 指定的产物），不修改任何基线。
"""

from __future__ import annotations

import argparse
import json
import os
import re

import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LEFTHOOK = ROOT / "lefthook.yml"

HEAVY_HINTS = (
    "cargo",
    "clippy",
    "gitleaks",
    "run-migration-drill",
    "shellcheck",
    "design-tokens",
    "token-layer",
    "audit-portal-frontend-coverage",
)

SKIP_RE = re.compile(r"\bSKIP\b")
# 只有「门禁级 SKIP」才算跳过：行首 SKIP，或带 [Gate X] 前缀的 SKIP。
# 子检查里的「xxx → SKIP（无输入）」是正常输出（如 schema-defense 的 TABLE_DEFS 契约表为 0），
# 不能把整条门禁判成跳过——那会把「跑了且通过」误记成「没跑」。
ANSI_RE = re.compile(r"\x1b\[[0-9;]*m")
GATE_SKIP_RE = re.compile(r"^(?:\[Gate [^\]]+\]\s*)?SKIP\b")


def is_gate_skip(out: str) -> bool:
    for line in ANSI_RE.sub("", out).splitlines():
        if GATE_SKIP_RE.match(line.strip()):
            return True
    return False


# 看板的意义是「全量真跑」，所以默认强制那些按 git diff 范围自动跳过的门禁。
FORCE_ENV = {
    "MIGRATION_DRIFT_FORCE": "1",
    "MIGRATION_INSERT_SHAPE_FORCE": "1",
}


def load_commands() -> list[tuple[str, str]]:
    import yaml

    data = yaml.safe_load(LEFTHOOK.read_text(encoding="utf-8"))
    commands = data["pre-push"]["commands"]
    out = []
    for name, spec in commands.items():
        run = spec.get("run")
        if not run:
            continue
        # 保留换行：lefthook 的多行 run 本身是合法 shell 脚本，压成一行会把
        # `VAR=x if ...; then` 之类的结构拆坏。
        out.append((name, str(run).strip()))
    return out


def tail(text: str, lines: int = 6, width: int = 160) -> str:
    rows = [ln.rstrip() for ln in text.strip().splitlines() if ln.strip()]
    rows = rows[-lines:]
    return "\n".join(r[:width] for r in rows)


def run_one(name: str, command: str, timeout: int, force: bool = True) -> dict:
    started = time.time()
    try:
        proc = subprocess.run(
            ["bash", "-c", command],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=timeout,
            env={**os.environ, **(FORCE_ENV if force else {})},
        )
        out = (proc.stdout or "") + (proc.stderr or "")
        code = proc.returncode
    except subprocess.TimeoutExpired as exc:
        out = ((exc.stdout or "") if isinstance(exc.stdout, str) else "") + (
            (exc.stderr or "") if isinstance(exc.stderr, str) else ""
        )
        code = None
    elapsed = round(time.time() - started, 1)

    if code is None:
        status = "TIMEOUT"
    elif code == 0:
        status = "SKIP" if is_gate_skip(out) else "PASS"
    else:
        status = "FAIL"

    return {
        "name": name,
        "command": command,
        "status": status,
        "code": code,
        "seconds": elapsed,
        "tail": tail(out),
    }


SELFTEST_CASES = [
    # (说明, 命令, 期望状态)
    ("门禁级 SKIP（[Gate X] 前缀）", "printf '[Gate DRIFT] SKIP 本次推送未涉及迁移\\n'", "SKIP"),
    ("门禁级 SKIP（行首）", "printf 'SKIP 无 DSN\\n'", "SKIP"),
    ("带 ANSI 色码的 SKIP", "printf '\\033[33m[Gate STATUS-CODE] SKIP\\033[0m 无 DSN\\n'", "SKIP"),
    # 关键反例：子检查的 → SKIP 不能把整条判成跳过
    ("子检查 SKIP 不算跳过", "printf 'TABLE_DEFS 契约表数: 0 → SKIP（无输入）\\nPASS 7 张表\\n'", "PASS"),
    ("正常通过", "printf 'PASS 7 张表\\n'", "PASS"),
    ("失败退出", "exit 1", "FAIL"),
]


def selftest() -> int:
    bad = 0
    for desc, script, expect in SELFTEST_CASES:
        r = run_one(desc, script, 30)
        ok = r["status"] == expect
        print(f"[selftest] {'PASS' if ok else 'FAIL'} {desc}：期望 {expect}，实际 {r['status']}")
        if not ok:
            bad += 1
    print(f"[selftest] {len(SELFTEST_CASES) - bad}/{len(SELFTEST_CASES)} 组通过")
    return 0 if bad == 0 else 1


def render_md(results: list[dict]) -> str:
    counts: dict[str, int] = {}
    for r in results:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    head = (
        "| # | 门禁 | 结果 | 用时(s) | 失败尾部 |\n"
        "|---|---|---|---|---|\n"
    )
    lines = []
    for i, r in enumerate(results, 1):
        t = r["tail"].splitlines()
        tail_one = (t[-1] if t else "").replace("|", "\\|")[:120]
        lines.append(
            f"| {i} | `{r['name']}` | {r['status']} | {r['seconds']} | {tail_one} |"
        )
    summary = " / ".join(f"{k} {v}" for k, v in sorted(counts.items()))
    return f"摘要：{summary}\n\n{head}" + "\n".join(lines) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--skip-heavy", action="store_true")
    ap.add_argument("--only", default="")
    ap.add_argument("--selftest", action="store_true", help="自检判定逻辑（不跑真门禁）")
    ap.add_argument(
        "--no-force",
        action="store_true",
        help="不注入 MIGRATION_*_FORCE（按门禁自己的 git diff 范围判跳过）",
    )
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--json", default="")
    ap.add_argument("--md", default="")
    ap.add_argument(
        "--fail-on-skip",
        action="store_true",
        help="SKIP 也判非 0（用于「全链路无静默跳过」的可信度验证）",
    )
    ap.add_argument(
        "--exit-zero",
        action="store_true",
        help="即使有红也退出 0（仅在需要「看完再决定」的人工巡检里用）",
    )
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    commands = load_commands()
    if args.only:
        commands = [c for c in commands if args.only in c[0]]
    if args.skip_heavy:
        commands = [
            c for c in commands if not any(h in c[1] for h in HEAVY_HINTS) and not any(h in c[0] for h in HEAVY_HINTS)
        ]

    results: list[dict] = []
    for i, (name, command) in enumerate(commands, 1):
        print(f"[{i}/{len(commands)}] {name} ...", end="", flush=True)
        r = run_one(name, command, args.timeout, force=not args.no_force)
        results.append(r)
        print(f" {r['status']} ({r['seconds']}s)", flush=True)
        if r["status"] in ("FAIL", "TIMEOUT") and r["tail"]:
            for ln in r["tail"].splitlines()[-3:]:
                print(f"      {ln}")

    red = [r for r in results if r["status"] in ("FAIL", "TIMEOUT")]
    skipped = [r for r in results if r["status"] == "SKIP"]
    print()
    print(f"合计 {len(results)} 条：红 {len(red)} 条 / 跳过（SKIP）{len(skipped)} 条")
    for r in red:
        print(f"  ✗ {r['name']}: {r['status']}")
    # SKIP 必须显式列出来：静默跳过会让「全绿」变成伪证（无 DSN、缺工具时的典型形态）
    for r in skipped:
        print(f"  - {r['name']}: SKIP（该门禁自报跳过，未真正执行）")
    if not args.no_force:
        print("  说明：默认已注入 MIGRATION_DRIFT_FORCE=1 / MIGRATION_INSERT_SHAPE_FORCE=1，"
              "按 git diff 范围自动跳过的门禁在这里会真跑；--no-force 可还原。")

    if args.json:
        Path(args.json).write_text(
            json.dumps(results, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        print(f"JSON → {args.json}")
    if args.md:
        Path(args.md).write_text(render_md(results), encoding="utf-8")
        print(f"Markdown → {args.md}")

    if args.exit_zero:
        return 0
    if red:
        return 1
    if args.fail_on_skip and skipped:
        print(f"\n--fail-on-skip：{len(skipped)} 条门禁被跳过，判非 0")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
