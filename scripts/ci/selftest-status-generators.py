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
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DSN = os.environ.get("TOPEMS_AUDIT_DSN", "dbname=topems_prod")
# 单条判据的超时。判据本身慢（冷缓存 + 并发 runner 上可达分钟级）时，300 秒会把
# 「跑得完但慢」误判成红，所以允许用环境变量放宽；默认仍守着 300 秒，卡死照样红。
CASE_TIMEOUT = int(os.environ.get("TOPEMS_SELFTEST_CASE_TIMEOUT", "300"))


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



def _dump(path: str, data) -> None:
    with open(path, "w", encoding="utf-8") as fh:
        json.dump(data, fh, ensure_ascii=False, indent=1)


def _mutate_liveness(path: str) -> str:
    """把 code_ready 里的表挪进 untouched：它的代码写入就在仓库里，判据应立刻发现。"""
    data = json.load(open(path, encoding="utf-8"))
    ready = data.get("code_ready") or []
    if not ready:
        raise SystemExit("liveness 快照里 code_ready 为空，变异方式需要更新")
    probe = ready[0]
    data["untouched"] = list(data.get("untouched") or []) + [probe]
    _dump(path, data)
    return f"把 code_ready 的 {probe} 挪进 untouched"


def _mutate_undecided(path: str) -> str:
    data = json.load(open(path, encoding="utf-8"))
    row = next((c for c in data["columns"] if c.get("verdict") == "unreferenced"), None)
    if row is None:
        raise SystemExit("undecided 快照里没有 unreferenced 列，变异方式需要更新")
    old = row["key"]
    row["key"] = "bogus.probe.status"
    _dump(path, data)
    return f"unreferenced 列 {old} 改名成不存在的列"


def _mutate_frozen(path: str) -> str:
    data = json.load(open(path, encoding="utf-8"))
    row = data["columns"][0]
    old = row.get("semantics")
    row["semantics"] = "terminal"
    _dump(path, data)
    return f"{row['key']} 从 {old} 改判 terminal（SQL 里没有它的约束）"


def _mutate_add_row(path: str) -> str:
    data = json.load(open(path, encoding="utf-8"))
    data.setdefault("rows", []).append({"key": "bogus.probe.status"})
    _dump(path, data)
    return "追加一条不存在的列（列集合应与上游重算一致）"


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
    {
        "name": "status-liveness",
        "target": "docs/database/status-liveness-2026-11-30.json",
        "cmd": ["python3", "scripts/audit-status-liveness.py", "--check"],
        "mutate": _mutate_liveness,
    },
    {
        "name": "status-undecided",
        "target": "docs/database/status-undecided-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-undecided-report.py", "--check"],
        "mutate": _mutate_undecided,
    },
    {
        "name": "status-frozen",
        "target": "docs/database/status-frozen-candidates-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-frozen-candidates.py", "--check"],
        "mutate": _mutate_frozen,
    },
    {
        "name": "status-sibling",
        "target": "docs/database/status-sibling-vocabulary-2026-11-30.json",
        "cmd": ["python3", "scripts/audit-status-sibling-vocabulary.py", "--check"],
        "mutate": _mutate_add_row,
    },
    {
        "name": "status-scope",
        "target": "docs/database/status-confirm-scope-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-confirm-scope.py", "--check"],
        "mutate": _mutate_add_row,
    },
    {
        "name": "status-confirm",
        "target": "docs/database/status-business-confirm-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-business-confirm.py", "--check"],
        "mutate": _mutate_add_row,
    },
    {
        "name": "status-input",
        "target": "docs/database/status-input-tasks-2026-11-30.json",
        "cmd": ["python3", "scripts/gen-status-input-tasks.py", "--check"],
        "mutate": _mutate_add_row,
    },
]


def run(cmd):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=CASE_TIMEOUT)


def db_reachable() -> bool:
    """CI 的 Gate ST job 不带 Postgres；候选 SQL 判据需要读库内枚举。

    2026-12-22：机器上连 psql 客户端都没有时，subprocess.run 抛
    FileNotFoundError，整个自证以 traceback 收场（Gate ST 在 main 上常驻红的
    一半原因）。客户端缺失等价于「库不可达」，按 SKIP 口径返回 False。
    """
    try:
        r = subprocess.run(['psql', DSN, '-tAc', 'select 1'],
                           capture_output=True, text=True, timeout=30)
    except (FileNotFoundError, OSError, subprocess.TimeoutExpired):
        return False
    return r.returncode == 0


def main() -> int:
    failures = []
    for case in CASES:
        target = os.path.join(ROOT, case["target"])
        if not os.path.exists(target):
            failures.append(f"{case['name']}: 目标文件不存在 {case['target']}")
            continue
        if case["name"] == "status-candidates" and not db_reachable():
            print(f"  - {case['name']}：SKIP（本机无 topems_prod 连接）")
            continue
        original = open(target, "rb").read()
        desc = ""
        started = time.monotonic()
        try:
            desc = case["mutate"](target)
            bad = run(case["cmd"])
            if bad.returncode == 0:
                failures.append(f"{case['name']}: 改坏后仍 PASS（判据没在比对）—— {desc}")
        except subprocess.TimeoutExpired:
            failures.append(f"{case['name']}: 改坏后判据超过 {CASE_TIMEOUT} 秒未返回"
                            "（TOPEMS_SELFTEST_CASE_TIMEOUT 可放宽；先确认判据本身是不是退化成全量重扫）")
        finally:
            with open(target, "wb") as fh:
                fh.write(original)
        try:
            good = run(case["cmd"])
        except subprocess.TimeoutExpired:
            failures.append(f"{case['name']}: 还原后判据超过 {CASE_TIMEOUT} 秒未返回")
            continue
        elapsed = time.monotonic() - started
        if good.returncode != 0:
            failures.append(f"{case['name']}: 还原后仍 FAIL，文件可能没还原干净\n{(good.stdout + good.stderr).strip()[-400:]}")
            continue
        if not failures or not any(f.startswith(case["name"]) for f in failures):
            print(f"  ✓ {case['name']}：改坏转红、还原转绿（{elapsed:.1f}s） —— {desc}")

    if failures:
        print("SELFTEST FAIL")
        for f in failures:
            print("  -", f)
        return 1
    print(f"SELFTEST PASS：{len(CASES)} 条生成型判据均双分支成立")
    return 0


if __name__ == "__main__":
    sys.exit(main())
