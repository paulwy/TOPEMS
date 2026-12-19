#!/usr/bin/env python3
"""基线锚点完整性检查（只读，不连库）。

背景：database/baseline/ 的锚点是「按版本号」取的最大已应用版本，但生产是按时间顺序
推进的。只要生产补跑过一次版本号更小的迁移，就会同时避开两条路径：

  - 快照数据是锚点时刻的，没有它的产物；
  - 前向重放按「版本号 > 锚点」筛 pending，它版本号更小，不会被执行。

结果是任何用这个锚点重建的库都缺这几段结构/种子，且不会报错。2026-12-11 实测：
生产在 2026-11-30 14:51 补跑过 26 个版本（含 10 个域经理角色），锚点 20261117235500
之后的每一次重建都静默缺掉它们。

判据：账本里 installed_on（+08）换算成 UTC 后晚于元数据 generated_at_utc 的行。
不按版本号判断——那正是失真的来源。

用法：
  python3 scripts/baseline/check-anchor-integrity.py            # 检查最新锚点
  python3 scripts/baseline/check-anchor-integrity.py --anchor 20261117235500
  python3 scripts/baseline/check-anchor-integrity.py --json      # 机器可读

退出码：0 干净；1 存在锚点后补跑的迁移；2 产物缺失或元数据不可解析。
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from datetime import datetime, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASE = ROOT / "database" / "baseline"
ROW = re.compile(
    r"\((\d+),\s*'([^']*)',\s*'([0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:.]+)\+08'"
)


def latest_meta() -> Path:
    metas = sorted(p for p in BASE.glob("baseline_*.json") if not p.name.endswith("_data.json"))
    if not metas:
        raise SystemExit("找不到基线元数据 database/baseline/baseline_*.json")
    return metas[-1]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--anchor", help="锚点版本号，默认取最新元数据")
    ap.add_argument("--json", action="store_true", help="输出 JSON")
    args = ap.parse_args()

    meta_path = BASE / f"baseline_{args.anchor}.json" if args.anchor else latest_meta()
    if not meta_path.is_file():
        print(f"FAIL：找不到元数据 {meta_path}", file=sys.stderr)
        return 2
    meta = json.loads(meta_path.read_text(encoding="utf-8"))

    anchor = str(meta.get("anchor_version", ""))
    generated = str(meta.get("generated_at_utc", ""))
    ledger_file = meta.get("ledger_file")
    if not anchor or not generated or not ledger_file:
        print(f"FAIL：元数据缺字段（anchor_version/generated_at_utc/ledger_file）：{meta_path}", file=sys.stderr)
        return 2

    ledger_path = BASE / ledger_file
    if not ledger_path.is_file():
        print(f"FAIL：找不到账本 {ledger_path}", file=sys.stderr)
        return 2

    cutoff = generated.replace("T", " ").replace("Z", "")[:19]
    src = ledger_path.read_text(encoding="utf-8")

    late: list[dict[str, str]] = []
    total = 0
    for m in ROW.finditer(src):
        total += 1
        version, desc, ts = m.group(1), m.group(2), m.group(3)
        local = datetime.strptime(ts.split(".")[0], "%Y-%m-%d %H:%M:%S")
        if (local - timedelta(hours=8)).strftime("%Y-%m-%d %H:%M:%S") > cutoff:
            late.append({"version": version, "installed_on_cst": ts, "description": desc})

    late.sort(key=lambda r: (len(r["version"]), r["version"]))

    if args.json:
        print(json.dumps(
            {"anchor": anchor, "generated_at_utc": generated, "ledger_rows": total, "late_applied": late},
            ensure_ascii=False, indent=2))
    else:
        print(f"锚点 {anchor}  快照时间 {generated}（UTC）  账本 {total} 行")
        if not late:
            print("PASS：账本里没有「快照之后才应用」的迁移，锚点与账本自洽")
        else:
            print(f"FAIL：{len(late)} 个迁移在快照之后才应用，但版本号 <= 锚点")
            print("      它们既不在快照产物里，也不会被前向重放执行；用此锚点重建的库会静默缺掉这些结构/种子。")
            for r in late:
                print(f"      {r['version']}  {r['installed_on_cst'][:19]}  {r['description']}")
            print("      处理：重新生成基线快照（scripts/migration/gen-baseline.sh，需生产只读）")

    return 1 if late else 0


if __name__ == "__main__":
    sys.exit(main())