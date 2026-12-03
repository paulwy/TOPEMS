#!/usr/bin/env python3
"""门禁：迁移版本顺序（不许把新迁移插进已应用序列中间）。

为什么需要
----------
`apply-forward.sh` 正常模式要求 `--anchor` 等于账本 max、扫描只收 `version > anchor`；
`migration_manifest.yaml` 的不变量也写着「ToApply 必须是 `version >` 实时账本 max，
旧版本不得 in-place 重放」。

也就是说：**一个版本号小于账本 max 的未应用迁移，正常模式下永远扫不到**，
只能靠 `--apply-deferred --ticket` 单版本补投，而且它一旦应用，账本的版本序就不再
等于实际执行序 —— 这类错误在「写迁移时随手用当天日期」的场景下极易发生，
事后只能改版本号，越晚越贵。

这条门禁把它拦在提交前：**未应用的版本必须严格领先账本 max**。

判据
----
R1 版本唯一（磁盘上同一版本号出现两次，含 `000_` 这类短版本与 14 位混写的冲突）
R2 未应用集合 = 磁盘版本 − 账本版本；其中任何 `version < 账本 max` → FAIL
   （`version > 账本 max` 是正常前向待应用，允许）
R3 账本有、磁盘无 → 已登记（scripts/ci/migration-ledger-only-allow.json，须写去向）
   只 WARN；未登记 → FAIL（已应用但文件消失，要么误删，要么忘了登记）

口径注意
--------
账本里同时存在两类版本：早期 sqlx 的短版本（`0`..`13`，对应磁盘 `000_`..`013_` 文件）
与本轮 14 位版本。**只按 14 位比较会凭空造出 14 条假差集**，所以这里统一按整数比较。

用法
----
  python3 scripts/ci/check-migration-order.py            # 有 DSN 才真跑，否则 SKIP
  python3 scripts/ci/check-migration-order.py --probe    # 反向探针：注入一个插队版本，断言判红
  python3 scripts/ci/check-migration-order.py --selftest # 正向自检：四组 fixture 断言 PASS/FAIL 分支都对
  python3 scripts/ci/check-migration-order.py --json

DSN 取值顺序：`TOPEMS_AUDIT_DSN`（如 `dbname=topems_prod`）→ `DATABASE_URL` → `.env` 的 `DATABASE_URL`。
退出码：0 通过/跳过，1 违规，2 参数或连接错误。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MIG_DIR = ROOT / "database" / "migrations"
ALLOW_PATH = ROOT / "scripts" / "ci" / "migration-ledger-only-allow.json"
FROZEN_PATH = ROOT / "database" / "baseline" / "post-anchor-frozen.json"
VER_RE = re.compile(r"^(\d+)_")


def load_allow() -> dict[int, str]:
    """账本独有版本的登记表：版本 → 去向说明。缺 reason 直接抛错（防止空登记）。"""
    if not ALLOW_PATH.exists():
        return {}
    data = json.loads(ALLOW_PATH.read_text(encoding="utf-8"))
    out: dict[int, str] = {}
    for k, v in (data.get("versions") or {}).items():
        reason = v.get("reason", "") if isinstance(v, dict) else str(v)
        if not str(reason).strip():
            raise RuntimeError(f"{ALLOW_PATH.name} 中 {k} 缺 reason")
        out[int(k)] = str(reason).strip()
    return out


def load_frozen() -> dict[int, str]:
    """冻结版本登记表：版本 → reason。

    冻结 = 锚点之后合入、但版本号必须早于锚点，才能复现「空库重放顺序」的迁移
    （见 database/baseline/post-anchor-frozen.json 的 _doc）。它们在账本 max 之前
    且永不前向应用是**设计如此**，只 WARN 不判红；缺 reason 直接抛错。
    """
    if not FROZEN_PATH.exists():
        return {}
    data = json.loads(FROZEN_PATH.read_text(encoding="utf-8"))
    out: dict[int, str] = {}
    for item in data.get("frozen") or []:
        name = str(item.get("file", ""))
        m = VER_RE.match(name)
        reason = str(item.get("reason", "")).strip()
        if not m:
            raise RuntimeError(f"{FROZEN_PATH.name} 中 {name!r} 文件名无版本前缀")
        if not reason:
            raise RuntimeError(f"{FROZEN_PATH.name} 中 {name} 缺 reason")
        out[int(m.group(1))] = reason
    return out


def disk_versions() -> dict[int, list[str]]:
    out: dict[int, list[str]] = {}
    for p in sorted(MIG_DIR.glob("*.sql")):
        m = VER_RE.match(p.name)
        if not m:
            continue
        out.setdefault(int(m.group(1)), []).append(p.name)
    return out


def resolve_dsn() -> str:
    for key in ("TOPEMS_AUDIT_DSN", "DATABASE_URL"):
        v = os.environ.get(key, "").strip()
        if v:
            return v
    env = ROOT / ".env"
    if env.exists():
        for line in env.read_text(encoding="utf-8", errors="ignore").splitlines():
            if line.startswith("DATABASE_URL="):
                return line.split("=", 1)[1].strip().strip('"').strip("'")
    return ""


def ledger_versions(dsn: str) -> tuple[set[int], str]:
    sql = "select version from _sqlx_migrations where success order by version"
    proc = subprocess.run(
        ["psql", dsn, "-tAc", sql], capture_output=True, text=True, timeout=120
    )
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip() or "psql 失败")
    rows = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    return {int(r) for r in rows}, sql


def evaluate(
    disk: dict[int, list[str]],
    ledger: set[int],
    allow: dict[int, str] | None = None,
    frozen: dict[int, str] | None = None,
) -> dict:
    dups = {v: fs for v, fs in disk.items() if len(fs) > 1}
    ledger_max = max(ledger) if ledger else 0
    pending = {v: fs for v, fs in disk.items() if v not in ledger}
    inserted = {v: fs for v, fs in pending.items() if v < ledger_max}
    ahead = {v: fs for v, fs in pending.items() if v > ledger_max}
    orphan = sorted(ledger - set(disk))
    allow = allow or {}
    frozen = frozen or {}
    # 冻结版本（design-intentionally 早于锚点）从 R2 失败集里摘出来，只 WARN
    frozen_pending = {v: fs for v, fs in inserted.items() if v in frozen}
    inserted = {v: fs for v, fs in inserted.items() if v not in frozen}
    orphan_unexplained = [v for v in orphan if v not in allow]
    return {
        "ledger_max": ledger_max,
        "disk_count": sum(len(fs) for fs in disk.values()),
        "ledger_count": len(ledger),
        "duplicates": dups,
        "pending": pending,
        "inserted": inserted,
        "frozen_pending": frozen_pending,
        "ahead": ahead,
        "ledger_only": orphan,
        "ledger_only_unexplained": orphan_unexplained,
        "ledger_only_registered": [v for v in orphan if v in allow],
    }


def report(r: dict, as_json: bool) -> int:
    fails: list[str] = []
    for v, fs in sorted(r["duplicates"].items()):
        fails.append(f"R1 版本重复：{v} 对应 {'、'.join(fs)}")
    for v, fs in sorted(r["inserted"].items()):
        fails.append(
            f"R2 版本插队：{v}（{fs[0]}）< 账本 max {r['ledger_max']}，"
            f"apply-forward 正常模式永不扫描"
        )

    for v in r["ledger_only_unexplained"]:
        fails.append(
            f"R3 账本有、磁盘无且未登记：{v}（已应用但文件消失了）。"
            f"要么误删，要么在 scripts/ci/migration-ledger-only-allow.json 登记去向"
        )

    if as_json:
        print(
            json.dumps(
                {
                    "ledger_max": r["ledger_max"],
                    "disk_count": r["disk_count"],
                    "ledger_count": r["ledger_count"],
                    "fail": fails,
                    "warn_ledger_only": r["ledger_only"],
                    "warn_frozen": sorted(r["frozen_pending"]),
                    "ledger_only_registered": r["ledger_only_registered"],
                    "ledger_only_unexplained": r["ledger_only_unexplained"],
                    "pending_ahead": sorted(r["ahead"]),
                },
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        if fails:
            print("❌ [Gate MIG-ORDER] 迁移版本顺序违规：")
            for f in fails:
                print("   -", f)
            if any(f.startswith("R3") for f in fails):
                print(
                    "\n修法（R3）：先 git 历史确认该文件是「有意移除（归档 drills / 基线归零）」"
                    "还是「误删」。有意移除 → 在 scripts/ci/migration-ledger-only-allow.json "
                    "写清版本、原因、去向；误删 → git checkout 恢复文件。禁止直接删账本行。"
                )
            if any(f.startswith(("R1", "R2")) for f in fails):
                print(
                    "\n修法（R1/R2）：把新迁移的版本号改到 > 账本 max"
                    f"（当前 {r['ledger_max']}），内容不用改——幂等的补登记同样适用。"
                    "\n说明：插在账本 max 之前的版本，apply-forward 正常模式（anchor=账本 max、"
                    "只收 version > anchor）永远扫不到；manifest 不变量也禁止旧版本 in-place 重放。"
                )
        if r["frozen_pending"]:
            print(
                f"[Gate MIG-ORDER] WARN 冻结版本 {len(r['frozen_pending'])} 条"
                f"（{'、'.join(str(v) for v in sorted(r['frozen_pending']))}）："
                "版本号必须早于锚点才能复现空库重放顺序，见 database/baseline/post-anchor-frozen.json"
            )
        if r["ledger_only_registered"]:
            print(
                f"[Gate MIG-ORDER] WARN 账本有、磁盘无 {len(r['ledger_only_registered'])} 条"
                f"（{'、'.join(str(v) for v in r['ledger_only_registered'][:8])}"
                f"{' …' if len(r['ledger_only_registered']) > 8 else ''}）："
                "已登记一次性治理/演示数据，见 scripts/ci/migration-ledger-only-allow.json"
            )
        if not fails:
            print(
                f"[Gate MIG-ORDER] PASS：磁盘 {r['disk_count']} 个版本 / 账本 {r['ledger_count']} 条，"
                f"待应用 {len(r['ahead'])} 条且全部 > 账本 max {r['ledger_max']}"
            )
    return 1 if fails else 0


SELFTEST_CASES = [
    # (说明, disk, ledger, 期望是否 FAIL, allow)
    ("全部已应用", {1: ["001_a.sql"], 2: ["002_b.sql"]}, {1, 2}, False, {}),
    ("前向待应用（> max）", {1: ["001_a.sql"], 2: ["002_b.sql"], 3: ["003_c.sql"]}, {1, 2}, False, {}),
    # 5 在磁盘上、不在账本里（未应用），且账本 max=7 → 插队；注意 5 不能同时出现在 ledger
    ("插队（< max）", {1: ["001_a.sql"], 5: ["005_e.sql"]}, {1, 7}, True, {}),
    ("版本重复", {1: ["001_a.sql", "001_a_copy.sql"]}, {1}, True, {}),
    # 账本有磁盘无：登记了 → 绿；没登记 → 红
    ("账本独有已登记", {1: ["001_a.sql"]}, {1, 9}, False, {9: "一次性治理，已归档 drills"}),
    ("账本独有未登记", {1: ["001_a.sql"]}, {1, 9}, True, {}),
]


def selftest() -> int:
    bad = 0
    for desc, disk, ledger, expect_fail, allow in SELFTEST_CASES:
        r = evaluate(disk, ledger, allow)
        fails = (
            bool(r["duplicates"])
            or bool(r["inserted"])
            or bool(r["ledger_only_unexplained"])
        )
        ok = fails == expect_fail
        print(f"[selftest] {'PASS' if ok else 'FAIL'} {desc}：期望{'红' if expect_fail else '绿'}，实际{'红' if fails else '绿'}")
        if not ok:
            bad += 1
    print(f"[selftest] {len(SELFTEST_CASES) - bad}/{len(SELFTEST_CASES)} 组通过")
    return 0 if bad == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--probe", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    disk = disk_versions()

    if args.probe:
        # 反向探针：不连库、不写盘，注入「一个插在账本 max 之前的未应用版本」，
        # 断言 R2 能把它判红；再注入重复版本断言 R1。
        base = max(disk) if disk else 1
        fake_disk = dict(disk)
        injected = base - 1
        fake_disk[injected] = ["99999999999999_probe_inserted.sql"]
        fake_disk[base] = list(fake_disk[base]) + ["probe_duplicate.sql"]
        # 把注入的版本从「账本」里摘掉，制造「未应用且插在 max 之前」的形态
        fake_ledger = set(disk) - {injected}
        r = evaluate(fake_disk, fake_ledger)
        print("[probe] 注入：插队版本 + 重复版本 → 期望判红")
        code = report(r, False)
        print(f"[probe] exit={code}（期望 1）")
        return 0 if code == 1 else 1

    dsn = resolve_dsn()
    if not dsn:
        print("[Gate MIG-ORDER] SKIP 未配置 DSN（TOPEMS_AUDIT_DSN / DATABASE_URL / .env），跳过连库对账")
        return 0

    try:
        ledger, _ = ledger_versions(dsn)
    except Exception as exc:  # noqa: BLE001
        print(f"❌ [Gate MIG-ORDER] 账本查询失败：{exc}", file=sys.stderr)
        return 2

    try:
        allow = load_allow()
    except Exception as exc:  # noqa: BLE001
        print(f"❌ [Gate MIG-ORDER] 登记表读取失败：{exc}", file=sys.stderr)
        return 2

    try:
        frozen = load_frozen()
    except Exception as exc:  # noqa: BLE001
        print(f"❌ [Gate MIG-ORDER] 冻结表读取失败：{exc}", file=sys.stderr)
        return 2

    return report(evaluate(disk, ledger, allow, frozen), args.json)


if __name__ == "__main__":
    sys.exit(main())
