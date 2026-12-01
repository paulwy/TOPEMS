#!/usr/bin/env python3
"""迁移账本 ↔ 磁盘对账（比 manifest anchor 更细的一层）。

为什么要单独做
--------------
`gen-manifest.sh --check` 判断「已应用」用的是一条 `anchor` 版本线：未登记且
`version <= anchor` 一律视为隐式已应用。这在正常情况下足够，但它表达不了
**磁盘上的迁移版本比生产水位更早、却从没应用过**的情形（几个人各自在本地加迁移、
编号撞在中间）。这类迁移会被 anchor 模型当成"已应用"吞掉。

本脚本直接拿 `_sqlx_migrations` 的实际版本集合对账，输出五类：

  A  applied        磁盘有、账本成功记录也有              —— 正常
  B  forward        磁盘有、账本没有、版本 > 账本水位       —— 真正的待应用
  C  out_of_order   磁盘有、账本没有、版本 <= 账本水位      —— 顺序漂移（刷新 anchor 会掩盖它）
  D  lost_file      账本有、磁盘没有（14 位时间戳编号）      —— 缺文件
  L  legacy         账本有、磁盘没有（非 14 位编号）        —— 早期编号遗留，不算丢文件
  F  failed         账本里 success=false                  —— 必须为 0

`--check` 在 failed > 0、C、D 非空时失败；B 是提示（待应用是正常状态）。

用法
----
  python3 scripts/audit-migration-ledger-vs-disk.py
  python3 scripts/audit-migration-ledger-vs-disk.py --dsn "dbname=topems_prod" --check
  python3 scripts/audit-migration-ledger-vs-disk.py --json
  python3 scripts/audit-migration-ledger-vs-disk.py --selftest
退出码：0 通过 / 1 --check 未通过 / 2 连接或参数错误
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIG_DIR = os.path.join(ROOT, "database", "migrations")
VER_RE = re.compile(r"^(\d{14})_.+\.sql$")


def disk_versions(directory: str = MIG_DIR) -> dict[str, str]:
    """14 位版本号 → 文件名。排除 .down.sql / .backup。"""
    out: dict[str, str] = {}
    if not os.path.isdir(directory):
        return out
    for name in sorted(os.listdir(directory)):
        if not name.endswith(".sql") or name.endswith(".down.sql") or ".backup" in name:
            continue
        m = VER_RE.match(name)
        if m:
            out[m.group(1)] = name
    return out


def ledger(dsn: str) -> tuple[set[str], set[str]]:
    """返回 (成功版本集合, 失败版本集合)，版本统一为字符串。"""
    sql = "select version, success from _sqlx_migrations"
    try:
        proc = subprocess.run(
            ["psql", "-d", dsn, "-tAc", sql],
            capture_output=True, text=True, timeout=30,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise SystemExit(f"[LEDGER] 无法连接：{exc}")
    if proc.returncode != 0:
        raise SystemExit(f"[LEDGER] psql 失败：{proc.stderr.strip()[:300]}")
    ok, bad = set(), set()
    for line in proc.stdout.splitlines():
        if not line.strip():
            continue
        version, _, success = line.partition("|")
        (ok if success.strip().lower() in {"t", "true"} else bad).add(version.strip())
    return ok, bad


def _num(v: str) -> int:
    try:
        return int(v)
    except ValueError:
        return -1


def classify(disk: dict[str, str], ok: set[str], bad: set[str]) -> dict:
    """六分类。纯函数，便于自证。"""
    max_ok = max(ok, key=_num) if ok else ""
    buckets: dict[str, list[str]] = {k: [] for k in ("B", "C", "D", "L", "F")}
    for v in sorted(disk, key=_num):
        if v in ok:
            continue
        if v in bad:
            buckets["F"].append(v)
        elif not max_ok or _num(v) > _num(max_ok):
            buckets["B"].append(v)
        else:
            buckets["C"].append(v)
    for v in sorted(ok, key=_num):
        if v not in disk:
            (buckets["D"] if re.fullmatch(r"\d{14}", v) else buckets["L"]).append(v)
    return {
        "max_ledger": max_ok,
        "ledger_ok": len(ok),
        "ledger_failed": len(bad),
        "disk": len(disk),
        "A": len(disk) - len(buckets["B"]) - len(buckets["C"]) - len(buckets["F"]),
        **buckets,
    }


def selftest() -> int:
    """反证分类，重点是 C：版本更早却没应用，不能算已应用。"""
    bad: list[str] = []

    disk = {f"2026010100000{i}": f"2026010100000{i}_x.sql" for i in range(1, 5)}
    r = classify(disk, {"20260101000001", "20260101000003"}, set())
    if r["A"] != 2:
        bad.append(f"A 应为 2，实际 {r['A']}")
    if r["B"] != ["20260101000004"]:
        bad.append(f"B（版本大于水位且未应用）判定错误：{r['B']}")
    if r["C"] != ["20260101000002"]:
        bad.append(f"C（版本更早却未应用）判定错误：{r['C']}")

    r2 = classify(disk, {"20260101000001", "20260101000099"}, set())
    if r2["D"] != ["20260101000099"]:
        bad.append(f"D（14 位编号缺文件）判定错误：{r2['D']}")
    r2b = classify(disk, set(), set())
    if r2b["B"] != ["20260101000001", "20260101000002", "20260101000003", "20260101000004"]:
        bad.append(f"空账本时应全部落到 B：{r2b['B']}")

    # 早期编号：账本有、磁盘无，但版本不是 14 位时间戳 → legacy，不算丢文件
    r3 = classify(disk, {"20260101000001", "7"}, set())
    if r3["L"] != ["7"]:
        bad.append(f"早期编号未归入 legacy：{r3['L']}")
    if r3["D"]:
        bad.append(f"早期编号被当成缺文件：{r3['D']}")

    # 水位必须按数值比较：'9' 不能压过 '2026...' 的字典序
    r4 = classify({}, {"9", "20260101000001"}, set())
    if r4["max_ledger"] != "20260101000001":
        bad.append(f"水位按字典序比较了：{r4['max_ledger']}")

    r5 = classify({"20260101000005": "x"}, set(), {"20260101000005"})
    if r5["F"] != ["20260101000005"]:
        bad.append(f"失败记录未归入 F：{r5['F']}")

    okv = disk_versions()
    if any(not re.fullmatch(r"\d{14}", v) for v in okv):
        bad.append("磁盘扫描混入了非 14 位版本号")
    if any(v.endswith(".down.sql") for v in okv.values()):
        bad.append(".down.sql 被当成正向迁移")

    if bad:
        print("[LEDGER] SELFTEST FAIL", file=sys.stderr)
        for b in bad:
            print(f"  - {b}", file=sys.stderr)
        return 1
    print("[LEDGER] SELFTEST PASS：A/B/C/D/L/F 六分类 + 数值水位 + 磁盘扫描边界")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dsn", default=os.environ.get("TOPEMS_AUDIT_DSN", "dbname=topems_prod"))
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    disk = disk_versions()
    ok, bad = ledger(args.dsn)
    r = classify(disk, ok, bad)

    if args.json:
        print(json.dumps(r, ensure_ascii=False, indent=2))
    else:
        print(
            f"[LEDGER] 账本 {r['ledger_ok']} 条成功 / {r['ledger_failed']} 条失败"
            f"（水位 {r['max_ledger']}）；磁盘 {r['disk']} 条"
        )
        print(f"  A 已应用且文件在                 {r['A']} 条")
        print(f"  B 待应用（版本 > 水位）           {len(r['B'])} 条")
        print(f"  C 顺序漂移（版本 ≤ 水位且未应用）  {len(r['C'])} 条")
        print(f"  D 缺文件（14 位编号，账本有磁盘无）{len(r['D'])} 条")
        print(f"  L 早期编号遗留（非 14 位）         {len(r['L'])} 条")
        for tag, label in (("C", "顺序漂移"), ("D", "缺文件"), ("F", "失败记录")):
            for v in r[tag][:10]:
                print(f"  - {label} {v} {disk.get(v, '')}")
            if len(r[tag]) > 10:
                print(f"  - … 其余 {len(r[tag]) - 10} 条见 --json")
        if r["B"]:
            print("  待应用（前 10 条）：" + "、".join(r["B"][:10]))

    if args.check and (r["ledger_failed"] or r["C"] or r["D"]):
        print("[LEDGER] FAILED：存在失败记录 / 顺序漂移 / 缺文件", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
