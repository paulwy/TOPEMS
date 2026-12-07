#!/usr/bin/env python3
"""门禁：已应用迁移的内容不可变（注释改动也不行）。

为什么需要
----------
sqlx 在 `migrate run` 前会校验「账本里已应用版本的 checksum == 磁盘文件 sha384」。
任何一次改写——哪怕只加几行 `-- destructive-*` 注释——都会让账本与磁盘对不上，
sqlx 直接整库中止：`migration 20260831191000 was previously applied but has been modified`。
而本仓的正规前进通道 `scripts/db/apply-pending.sh` 恰好**不看 checksum**（它就是为了
绕开历史漂移而写的），于是「改写已应用迁移」在本地毫无痛感，直到某台库（尤其 prod）
重新走 sqlx 才炸，而 prod 是只读、只能由 xingzhai 生成迁移后前进。

2026-12-07 实测：`#394` 为让破坏性 SQL 门禁变绿，给两条**已应用**迁移补了豁免标记
（纯注释），当下 build/CI 全绿，dev 与 prod 账本的 checksum 却双双漂移。这就是本条门禁
要拦的场景：**豁免标记属于基线文件（scripts/ci/destructive-sql-baseline.json），
不属于迁移文件本体。**

判据
----
I1 已应用版本（`_sqlx_migrations.success`）的磁盘文件 sha384 必须等于账本 checksum
I2 账本 checksum 不是 48 字节 sha384（历史手工记账 `manual-via-migrate-sh` 等）
   → 内容未绑定，只 INFO 不判红（无法证明漂移，也不该凭空造红）
I3 登记在 `scripts/ci/migration-checksum-drift-allow.json` 的漂移只 WARN；
   登记项必须有 `ticket` 与 `expires`，过期即重新判红（不给永久免死金牌）
I4 账本有、磁盘无 → 归 `check-migration-order.py` 的 R3 管，这里只 INFO

用法
----
  python3 scripts/ci/check-migration-immutability.py             # 有 DSN 才真跑，否则 SKIP
  python3 scripts/ci/check-migration-immutability.py --json
  python3 scripts/ci/check-migration-immutability.py --selftest  # 四组 fixture，逐条断言 PASS/FAIL
  python3 scripts/ci/check-migration-immutability.py --ledger-json /tmp/ledger.json  # 离线对账（离线/自检用）

修法（判红时）
------------
1. 首选：把磁盘文件改回账本里的内容（`git log -p -- <file>` 找回原字节）。
   prod 与其它已应用该版本的库都按原字节记账，任何「只加注释」的修补都是新的漂移。
2. 豁免/说明类信息写进 `scripts/ci/destructive-sql-baseline.json`（`--write-baseline` 重生成）。
3. 确认是历史漂移且短期无法回滚，才在 allow.json 登记 ticket + 到期日。

DSN 取值顺序：`TOPEMS_AUDIT_DSN` → `DATABASE_URL` → `.env` 的 `DATABASE_URL`。
退出码：0 通过/跳过，1 违规，2 参数或连接错误。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MIG_DIR = ROOT / "database" / "migrations"
ALLOW_PATH = ROOT / "scripts" / "ci" / "migration-checksum-drift-allow.json"
SHA384_HEX_LEN = 96


def sha384(path: Path) -> str:
    return hashlib.sha384(path.read_bytes()).hexdigest()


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


def load_ledger_from_db(dsn: str) -> dict[int, str]:
    sql = "select version, encode(checksum,'hex') from _sqlx_migrations where success order by version"
    proc = subprocess.run(["psql", dsn, "-tAc", sql], capture_output=True, text=True, timeout=120)
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip() or "psql 失败")
    out: dict[int, str] = {}
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line or "|" not in line:
            continue
        ver, checksum = line.split("|", 1)
        out[int(ver)] = checksum.strip()
    return out


def load_ledger_from_json(path: Path) -> dict[int, str]:
    data = json.loads(path.read_text(encoding="utf-8"))
    rows = data.get("ledger", data) if isinstance(data, dict) else data
    out: dict[int, str] = {}
    for item in rows:
        out[int(item["version"])] = str(item["checksum"]).strip()
    return out


def load_allow(path: Path = ALLOW_PATH) -> dict[int, dict]:
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    out: dict[int, dict] = {}
    for k, v in (data.get("entries") or {}).items():
        if not isinstance(v, dict):
            raise RuntimeError(f"{path.name} 中 {k} 必须是对象（ticket/reason/expires）")
        for field in ("ticket", "reason", "expires"):
            if not str(v.get(field, "")).strip():
                raise RuntimeError(f"{path.name} 中 {k} 缺 {field}")
        out[int(k)] = v
    return out


def disk_files(mig_dir: Path = MIG_DIR) -> dict[int, Path]:
    out: dict[int, Path] = {}
    for p in sorted(mig_dir.glob("*.sql")):
        ver = p.name.split("_")[0]
        if len(ver) != 14 or not ver.isdigit():
            continue
        out[int(ver)] = p
    return out


def evaluate(
    files: dict[int, Path],
    ledger: dict[int, str],
    allow: dict[int, dict] | None = None,
    today: date | None = None,
) -> dict:
    allow = allow or {}
    today = today or date.today()
    drift: list[tuple[int, str]] = []
    bound: list[int] = []
    unbound: list[int] = []
    ledger_only: list[int] = []
    for ver, path in files.items():
        if ver not in ledger:
            continue
        checksum = ledger[ver]
        bound.append(ver)
        if len(checksum) != SHA384_HEX_LEN:
            unbound.append(ver)
            continue
        if sha384(path) != checksum:
            drift.append((ver, path.name))
    ledger_only = sorted(set(ledger) - set(files))

    allowed: list[tuple[int, str]] = []
    expired: list[tuple[int, str, str]] = []
    blocking: list[tuple[int, str]] = []
    for ver, name in drift:
        entry = allow.get(ver)
        if entry is None:
            blocking.append((ver, name))
            continue
        try:
            exp = date.fromisoformat(str(entry["expires"]))
        except ValueError:
            expired.append((ver, name, f"expires 非法：{entry['expires']}"))
            continue
        if exp < today:
            expired.append((ver, name, str(entry["expires"])))
        else:
            allowed.append((ver, name))
    unregistered_allow = sorted(v for v in allow if v not in {d[0] for d in drift})

    return {
        "checked": len(bound),
        "ledger_count": len(ledger),
        "drift": drift,
        "allowed": allowed,
        "expired": expired,
        "blocking": blocking,
        "unbound": unbound,
        "ledger_only": ledger_only,
        "unregistered_allow": unregistered_allow,
    }


def report(r: dict, as_json: bool) -> int:
    fails: list[str] = []
    for ver, name in r["blocking"]:
        fails.append(
            f"I1 已应用迁移被改写：{ver}（{name}）与账本 checksum 不一致。"
            f"sqlx 会把整库迁移中止（previously applied but has been modified）；"
            f"首选改回账本里的原字节（注释改动也算改写）"
        )
    for ver, name, exp in r["expired"]:
        fails.append(f"I3 漂移登记已过期：{ver}（{name}）expires={exp}，请回滚内容或续期并写明原因")

    warns = [f"I3 已登记漂移（不阻断）：{ver}（{name}）" for ver, name in r["allowed"]]
    if r["unbound"]:
        warns.append(f"I2 账本 checksum 非 sha384（手工记账，内容未绑定）{len(r['unbound'])} 条")
    if r["unregistered_allow"]:
        warns.append(f"I3 allow 名单里 {len(r['unregistered_allow'])} 条已不再漂移，建议核销")
    if r["ledger_only"]:
        warns.append(f"I4 账本有、磁盘无 {len(r['ledger_only'])} 条（归 check-migration-order 的 R3 管）")

    if as_json:
        print(
            json.dumps(
                {
                    "checked": r["checked"],
                    "ledger_count": r["ledger_count"],
                    "fail": fails,
                    "warn": warns,
                    "drift": [{"version": v, "file": n} for v, n in r["drift"]],
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 1 if fails else 0

    if fails:
        print("\033[31m❌ [Gate MIG-IMMUTABLE] 已应用迁移内容被改写：\033[0m")
        for f in fails:
            print(f"   - {f}")
        print(
            "\n说明：豁免标记请写进 scripts/ci/destructive-sql-baseline.json（--write-baseline），"
            "不要改迁移文件本体；正向前进用 scripts/db/apply-pending.sh，它不校验 checksum，"
            "所以这类改写不会在本地报错，只会在别的库重新走 sqlx 时炸。"
        )
        return 1

    for w in warns:
        print(f"\033[33m[Gate MIG-IMMUTABLE] WARN {w}\033[0m")
    print(
        f"[Gate MIG-IMMUTABLE] PASS：已应用 {r['checked']} 条 / 账本 {r['ledger_count']} 条，"
        f"漂移 0 条"
    )
    return 0


FIXTURES = {
    "match": ("20260101000000_ok.sql", "select 1;"),
    "drift": ("20260102000000_drift.sql", "-- edited comment\nselect 1;"),
    "unbound": ("20260103000000_unbound.sql", "select 1;"),
}


def selftest() -> int:
    failures = 0

    def check(name: str, cond: bool, detail: str = "") -> None:
        nonlocal failures
        if cond:
            print(f"  ok   {name}")
        else:
            failures += 1
            print(f"  FAIL {name} {detail}")

    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        files: dict[int, Path] = {}
        ledger: dict[int, str] = {}
        for key, (name, body) in FIXTURES.items():
            p = tmp / name
            p.write_text(body, encoding="utf-8")
            files[int(name.split("_")[0])] = p
            ledger[int(name.split("_")[0])] = sha384(p)
        # unbound：账本换成历史手工记账占位
        ledger[20260103000000] = "manual-via-migrate-sh"

        print("[1] 全一致 → PASS")
        r = evaluate(files, ledger, {})
        check("无阻断", not r["blocking"], str(r["blocking"]))
        check("手工记账只报不判", r["unbound"] == [20260103000000], str(r["unbound"]))
        check("退出码 0", report(r, as_json=True) == 0)

        print("[2] 一条注释改写、无登记 → FAIL")
        files[20260102000000].write_text("-- edited comment v2\nselect 1;", encoding="utf-8")
        r = evaluate(files, ledger, {})
        check("判红 1 条", len(r["blocking"]) == 1 and r["blocking"][0][0] == 20260102000000, str(r["blocking"]))
        check("退出码 1", report(r, as_json=True) == 1)

        print("[3] 同一条登记且未过期 → 只 WARN，退出码 0")
        allow = {20260102000000: {"ticket": "T-SELFTEST", "reason": "自检", "expires": "2099-12-31"}}
        r = evaluate(files, ledger, allow)
        check("不阻断", not r["blocking"], str(r["blocking"]))
        check("计入已登记", r["allowed"] and r["allowed"][0][0] == 20260102000000, str(r["allowed"]))
        check("退出码 0", report(r, as_json=True) == 0)

        print("[4] 登记过期 → FAIL")
        allow = {20260102000000: {"ticket": "T-SELFTEST", "reason": "自检", "expires": "2000-01-01"}}
        r = evaluate(files, ledger, allow)
        check("判过期", len(r["expired"]) == 1, str(r["expired"]))
        check("退出码 1", report(r, as_json=True) == 1)

        print("[5] allow 缺字段 → 抛错（不给空登记）")
        bad = tmp / "bad-allow.json"
        bad.write_text(json.dumps({"entries": {"20260102000000": {"reason": "x"}}}), encoding="utf-8")
        try:
            load_allow(bad)
            check("缺 ticket/expires 应抛错", False)
        except RuntimeError:
            check("缺 ticket/expires 抛错", True)

    print(f"\nSELFTEST {'OK' if failures == 0 else f'FAILED({failures})'}")
    return 0 if failures == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="已应用迁移内容不可变")
    ap.add_argument("--dsn", default="")
    ap.add_argument("--ledger-json", default="")
    ap.add_argument("--migrations-dir", default="")
    ap.add_argument("--allow", default="")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    files = disk_files(Path(args.migrations_dir) if args.migrations_dir else MIG_DIR)
    allow = load_allow(Path(args.allow) if args.allow else ALLOW_PATH)

    if args.ledger_json:
        ledger = load_ledger_from_json(Path(args.ledger_json))
    else:
        dsn = args.dsn.strip() or resolve_dsn()
        if not dsn:
            print("\033[33m[Gate MIG-IMMUTABLE] SKIP\033[0m 未配置 DSN，跳过已应用迁移不可变校验")
            return 0
        try:
            ledger = load_ledger_from_db(dsn)
        except Exception as exc:  # noqa: BLE001
            print(f"\033[31m[Gate MIG-IMMUTABLE] ERR\033[0m 读取账本失败：{exc}")
            return 2

    return report(evaluate(files, ledger, allow), args.json)


if __name__ == "__main__":
    sys.exit(main())
