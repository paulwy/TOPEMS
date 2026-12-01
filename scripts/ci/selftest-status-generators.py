#!/usr/bin/env python3
"""生成型 status 判据的反证（mutation selftest）。

这些判据（`--check`）的形态都是「重算 → 与磁盘上的生成物比对」，长期只见过 PASS：
没人知道它们是真在比对，还是无论如何都放行。本脚本对每个生成物做一次可逆扰动，
断言 `--check` 必须转红，还原后必须转绿。两次都对，才算判据在生效。

扰动在**真实文件**上做（这些生成物就是判据的输入），所以每条都：
  1. 读原始字节存内存；
  2. try 里改文件、跑 check 期望非 0；
  3. finally 里按原字节写回；
  4. 再跑一次 check 期望 0——确认还原干净，不是靠运气绿的。

用法::

    python3 scripts/ci/selftest-status-generators.py
    TOPEMS_AUDIT_DSN="dbname=topems_prod" python3 scripts/ci/selftest-status-generators.py

退出码：0=全部双分支通过，1=有判据没红或还原后不绿。
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DSN = os.environ.get("TOPEMS_AUDIT_DSN", "dbname=topems_prod")


def _mutate_evidence(path: str) -> str:
    data = json.load(open(path, encoding="utf-8"))
    row = data["A_confirmed"][0]
    row["evidence"] = [{"file": "svc/__probe__/none.rs", "line": 1,
                        "values": ["totally_bogus_value"]}]
    json.dump(data, open(path, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
    return f"{row['key']} 的代码证据换成不存在的文件"


def _mutate_flow(path: str) -> str:
    data = json.load(open(path, encoding="utf-8"))
    col = data["columns"][0]
    col["values"] = list(col.get("values") or []) + ["bogus_probe_value"]
    json.dump(data, open(path, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
    return f"{col['key']} 的值集塞入 bogus_probe_value"


def _mutate_candidates(path: str) -> str:
    text = open(path, encoding="utf-8").read()
    m = re.search(r"CHECK \(status IN \((.*?)\)\)", text)
    if not m:
        raise SystemExit("候选 SQL 里找不到 CHECK (status IN (...))，变异方式需要更新")
    new = text[: m.start(1)] + m.group(1).replace("'", "'x", 1) + text[m.end(1):]
    open(path, "w", encoding="utf-8").write(new)
    return f"候选 SQL 首个值加后缀（{new[m.start(1):m.end(1)][:40]}…）"


CASES = [
    {
        "name": "status-evidence",
        "target": "docs/database/status-evidence-2026-11-30.json",
        "cmd": ["python3", "scripts/audit-status-evidence.py", "--check", "--dsn", DSN],
        "mutate": _mutate_evidence,
    },
    {
        "name": "status-flow-design",
        "target": "docs/database/status-flow-design-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-flow-design.py", "--check"],
        "mutate": _mutate_flow,
    },
    {
        "name": "status-candidates",
        "target": "migrations_deferred/20261203000001_status_check_candidates.sql",
        "cmd": ["python3", "scripts/gen-status-check-candidates.py", "--check"],
        "mutate": _mutate_candidates,
    },
]


def run(cmd):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=300)


def main() -> int:
    failures = []
    for case in CASES:
        target = os.path.join(ROOT, case["target"])
        if not os.path.exists(target):
            failures.append(f"{case['name']}: 目标文件不存在 {case['target']}")
            continue
        original = open(target, "rb").read()
        desc = ""
        try:
            desc = case["mutate"](target)
            bad = run(case["cmd"])
            if bad.returncode == 0:
                failures.append(f"{case['name']}: 改坏后仍 PASS（判据没在比对）—— {desc}")
        finally:
            with open(target, "wb") as fh:
                fh.write(original)
        good = run(case["cmd"])
        if good.returncode != 0:
            failures.append(f"{case['name']}: 还原后仍 FAIL，文件可能没还原干净\n{(good.stdout + good.stderr).strip()[-400:]}")
            continue
        if not failures or not any(f.startswith(case["name"]) for f in failures):
            print(f"  ✓ {case['name']}：改坏转红、还原转绿 —— {desc}")

    if failures:
        print("SELFTEST FAIL")
        for f in failures:
            print("  -", f)
        return 1
    print(f"SELFTEST PASS：{len(CASES)} 条生成型判据均双分支成立")
    return 0


if __name__ == "__main__":
    sys.exit(main())
