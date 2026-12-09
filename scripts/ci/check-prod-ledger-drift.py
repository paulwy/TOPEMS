#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""迁移账本 ↔ 仓库字节 漂移核对（只读）。

背景
----
sqlx / apply-forward 用 sha384(SQL 字节) 作为已应用迁移的 checksum。迁移一旦在生产
success，再改文件字节（哪怕只是剥掉 BEGIN/COMMIT、改中文注释）都会让下一次发布出现
`previously applied but has been modified` 而中止启动。20261208470000、20261208480000
都踩过这个坑，靠逐条撞见才发现。

本脚本把「生产账本 checksum」与「仓库 database/migrations/*.sql 的实际字节」全量比一遍，
把漂移提前暴露在合入 / 发布之前。

安全边界（必须保持）
------------------
- 只执行 SELECT（_sqlx_migrations 一行一版本），不 CREATE / ALTER / DROP / INSERT /
  UPDATE / DELETE，不碰业务表。
- 每次连接都设 PGOPTIONS='-c default_transaction_read_only=on'，写语句会被库直接拒绝。
- 不新增生产权限，复用既有只读通道（ssh + psql，见 scripts/ci/refresh-prod-cols.sh）。
- 只写本地输出文件（--emit-ledger / --json 指定的路径），不写生产。

用法
----
    # 1) 现场直连生产（只读），当前窗口内的漂移直接判失败
    python3 scripts/ci/check-prod-ledger-drift.py --ssh-host topems-prod

    # 2) 先导出账本快照，再离线比对（CI / 评审 / 无网络时）
    python3 scripts/ci/check-prod-ledger-drift.py --ssh-host topems-prod \
        --emit-ledger scripts/ci/data/prod_ledger.json
    python3 scripts/ci/check-prod-ledger-drift.py \
        --ledger-json scripts/ci/data/prod_ledger.json

    # 3) 只看不拦（把历史漂移也列出来）
    python3 scripts/ci/check-prod-ledger-drift.py --ledger-json ... --since 0

    # 4) 无生产环境自测
    python3 scripts/ci/check-prod-ledger-drift.py --selftest

判定口径
--------
- 先看登记表 scripts/ci/migration-checksum-drift-allow.json（与 check-migration-immutability.py
  同一份 I3 登记）：版本已登记且 expires 未过 → 归「已登记漂移」，只 WARN；expires 过期 → 重新判红。
- version >= --since（默认 20261208070000，即 12-08 之后进入发布窗口的迁移）：
  任何 DRIFT / 账本 success=false / 文件缺失 → 退出码 1。
- version < --since：历史漂移只 WARN 列出，不阻断（当年逐条改过字节，数量可能不小）。
- 账本里有、磁盘没有（本轮版本被 retired/excluded 归档）→ 提示 skip，不算失败。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from datetime import date, datetime, timezone
from typing import Dict, List, Optional, Tuple

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MIG_DIR = os.path.join(ROOT, "database", "migrations")
DEFAULT_SINCE = "20261208070000"
DEFAULT_ALLOW = os.path.join(ROOT, "scripts", "ci", "migration-checksum-drift-allow.json")
DEFAULT_DB = "topems_prod"

# 退出码契约（2026-12-09 起区分「漂移」与「读不到」）：
#   0 = 无未登记漂移（可放行）
#   1 = 存在未登记漂移（阻断；--since 之上且未在 I3 登记表里）
#   2 = 用法/仓库侧错误（迁移目录空、同版本多文件、快照文件坏）—— 也按阻断处理，
#       因为这几种都是「核对本身不可信」，不能当放行
#   3 = 读不到生产账本（DB-UNREACHABLE，ssh/psql 失败或读到 0 行）—— 不能记成漂移，
#       调度侧应记 ERROR 而不是 RED（与 patrol-migration-drift.sh 同口径）
_ERR_READ = "[ledger-drift][ERROR] DB-UNREACHABLE: "
DEFAULT_PSQL = "/opt/homebrew/bin/psql"

LEDGER_SQL = """
SET default_transaction_read_only = on;
SELECT version::TEXT, encode(checksum, 'hex'), success::TEXT, description
FROM _sqlx_migrations
ORDER BY version;
"""


@dataclass
class LedgerRow:
    version: str
    checksum: str
    success: bool
    description: str


@dataclass
class FileRow:
    version: str
    path: str
    sha384: str


def sha384_of(path: str) -> str:
    h = hashlib.sha384()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def load_migrations(mig_dir: str) -> Dict[str, FileRow]:
    """按版本号索引仓库迁移文件；同一版本出现多个文件时报错（避免悄悄比错）。"""
    rows: Dict[str, FileRow] = {}
    dup: Dict[str, List[str]] = {}
    if not os.path.isdir(mig_dir):
        return rows
    for name in sorted(os.listdir(mig_dir)):
        if not name.endswith(".sql"):
            continue
        m = re.match(r"^(\d{14})_", name)
        if not m:
            continue
        version = m.group(1)
        path = os.path.join(mig_dir, name)
        rel = os.path.relpath(path, ROOT)
        if version in rows:
            dup.setdefault(version, [rows[version].path]).append(rel)
            continue
        rows[version] = FileRow(version, rel, sha384_of(path))
    if dup:
        print(
            "[ledger-drift] 同一版本存在多个文件，无法判定口径："
            + "; ".join(f"{v} -> {', '.join(ps)}" for v, ps in sorted(dup.items())),
            file=sys.stderr,
        )
        raise SystemExit(2)
    return rows


def parse_psql_output(text: str) -> List[LedgerRow]:
    out: List[LedgerRow] = []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("SET "):
            continue
        parts = line.split("|")
        if len(parts) < 4:
            continue
        version, checksum, success, description = parts[0], parts[1], parts[2], "|".join(parts[3:])
        if not version.isdigit() or len(checksum) != 96:
            continue
        out.append(LedgerRow(version, checksum.lower(), success.lower() in ("t", "true", "1"), description))
    return out


def read_ledger_live(args: argparse.Namespace) -> List[LedgerRow]:
    env_prefix = "PGOPTIONS='-c default_transaction_read_only=on'"
    if args.db_url:
        cmd = ["bash", "-lc", f"{env_prefix} {args.psql} {args.db_url} -tA -F'|'"]
        stdin_sql = LEDGER_SQL
    elif args.ssh_host:
        remote = (
            f"{env_prefix} {args.psql} -d {args.db} -tA -F'|' -f -"
        )
        cmd = ["ssh", args.ssh_host, remote]
        stdin_sql = LEDGER_SQL
    else:
        cmd = ["bash", "-lc", f"{env_prefix} {args.psql} -h /tmp -U xingzhai -d {args.db} -tA -F'|' -f -"]
        stdin_sql = LEDGER_SQL
    proc = subprocess.run(cmd, input=stdin_sql, capture_output=True, text=True)
    if proc.returncode != 0:
        print(_ERR_READ + f"读取生产账本失败：{proc.stderr.strip()[:400]}", file=sys.stderr)
        raise SystemExit(3)
    rows = parse_psql_output(proc.stdout)
    if not rows:
        print(_ERR_READ + "读到 0 行账本（检查只读通道 / 库名），已中止以免误判全绿", file=sys.stderr)
        raise SystemExit(3)
    return rows


def make_snapshot(rows: List[LedgerRow], source: str, database: str) -> dict:
    return {
        "_doc": "只读账本快照：version / checksum(sha384 hex) / success / description。由 check-prod-ledger-drift.py --emit-ledger 生成。",
        # generated_at 供消费方判断快照新鲜度（tag 发布前置入的 attestation 过期即拒）。
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "database": database,
        "source": source,
        "rows": [
            {"version": r.version, "checksum": r.checksum, "success": r.success, "description": r.description}
            for r in rows
        ],
    }


def load_snapshot(path: str) -> List[LedgerRow]:
    # 快照读不到 / 不是 JSON / 行结构缺字段 —— 三种都是「核对本身不可信」，按 rc=2 阻断，
    # 不能落到 Python 默认的 traceback(rc=1)，否则调度侧会把「读不到」误报成「有漂移」。
    try:
        with open(path, "r", encoding="utf-8") as f:
            d = json.load(f)
    except OSError as e:
        print(f"[ledger-drift] 快照不可读：{path}（{e}）", file=sys.stderr)
        raise SystemExit(2)
    except (json.JSONDecodeError, UnicodeDecodeError) as e:
        print(f"[ledger-drift] 快照不是合法 JSON：{path}（{e}）", file=sys.stderr)
        raise SystemExit(2)
    if not isinstance(d, dict) or not isinstance(d.get("rows"), list):
        print(f"[ledger-drift] 快照结构不对（缺 rows 数组）：{path}", file=sys.stderr)
        raise SystemExit(2)
    out = []
    for r in d["rows"]:
        try:
            out.append(LedgerRow(str(r["version"]), str(r["checksum"]).lower(), bool(r["success"]), str(r.get("description", ""))))
        except (KeyError, TypeError, AttributeError) as e:
            print(f"[ledger-drift] 快照行结构不对（{e}）：{path}", file=sys.stderr)
            raise SystemExit(2)
    if not out:
        print(f"[ledger-drift] 快照 {path} 里没有 rows", file=sys.stderr)
        raise SystemExit(2)
    return out


def load_allow(path: str) -> Dict[str, dict]:
    """读 I3 漂移登记表（与 check-migration-immutability.py 共用）。"""
    if not path or not os.path.exists(path):
        return {}
    try:
        with open(path, "r", encoding="utf-8") as f:
            d = json.load(f)
    except (json.JSONDecodeError, OSError):
        return {}
    entries = d.get("entries") or {}
    return {str(k): v for k, v in entries.items() if isinstance(v, dict)}


def compare(ledger: List[LedgerRow], files: Dict[str, FileRow], since: str, allow: Optional[Dict[str, dict]] = None, today: Optional[str] = None):
    """返回 (blocking, registered, historical, skipped)。"""
    allow = allow or {}
    today = today or date.today().isoformat()
    blocking, registered, historical, skipped = [], [], [], []
    for row in ledger:
        vin = row.version
        if len(vin) != 14:
            skipped.append({"version": vin, "reason": "旧 3 位版本号，无对应文件"})
            continue
        f = files.get(vin)
        if f is None:
            if not row.success:
                blocking.append({"version": vin, "file": None, "ledger_checksum": row.checksum, "repo_checksum": None, "description": row.description, "reason": "账本 success=false 且磁盘无文件"})
            else:
                skipped.append({"version": vin, "reason": "磁盘无该版本文件（retired/excluded 或归档）"})
            continue
        item = {
            "version": vin,
            "file": f.path,
            "ledger_checksum": row.checksum,
            "repo_checksum": f.sha384,
            "description": row.description,
        }
        if not row.success:
            item["reason"] = "账本 success=false"
        elif row.checksum != f.sha384:
            item["reason"] = "checksum 漂移（已应用后被改字节）"
        else:
            continue
        reg = allow.get(vin)
        if vin < since:
            historical.append(item)
        elif reg and str(reg.get("expires", "")) >= today:
            item["ticket"] = reg.get("ticket", "")
            item["expires"] = reg.get("expires", "")
            registered.append(item)
        elif reg:
            item["reason"] += f"；I3 登记已过期（{reg.get('expires')}，ticket {reg.get('ticket','')}）"
            blocking.append(item)
        else:
            blocking.append(item)
    return blocking, registered, historical, skipped


def print_report(blocking: list, registered: list, historical: list, skipped: list, ledger_n: int, file_n: int, since: str, as_json: bool) -> None:
    if as_json:
        json.dump(
            {
                "since": since,
                "ledger_rows": ledger_n,
                "migration_files": file_n,
                "blocking": blocking,
                "registered": registered,
                "historical": historical,
                "skipped": skipped,
            },
            sys.stdout,
            ensure_ascii=False,
            indent=2,
        )
        sys.stdout.write("\n")
        return
    print(f"账本 {ledger_n} 行 / 仓库迁移 {file_n} 个 / 阻断线 since={since}")
    if blocking:
        print(f"\n✗ 阻断性漂移 {len(blocking)} 条（>= {since}，下一次发布会中止）：")
        for it in blocking:
            print(f"  - {it['version']} {it['description'][:40]}")
            print(f"    {it['file']}")
            print(f"    账本 sha384={it['ledger_checksum'][:16]}… 仓库 sha384={it['repo_checksum'][:16]}…  ({it['reason']})")
    else:
        print(f"\n✓ {since} 之后无未登记漂移（账本 checksum 与仓库字节一致）")
    if registered:
        print(f"\n⚠️  已登记漂移 {len(registered)} 条（I3 登记未过期，不阻断；到期重新判红）：")
        for it in registered:
            print(f"  - {it['version']} ticket={it.get('ticket') or '-'} expires={it.get('expires') or '-'}  {it['file']}")
    if historical:
        print(f"\n⚠️  历史漂移 {len(historical)} 条（< {since}，仅提示，不阻断）：")
        for it in historical[: args_hist_limit]:
            print(f"  - {it['version']} 账本 {it['ledger_checksum'][:12]}… / 仓库 {it['repo_checksum'][:12]}…  {it['file']}")
        if len(historical) > args_hist_limit:
            print(f"  … 其余 {len(historical) - args_hist_limit} 条见 --json")
    if skipped:
        print(f"\nℹ️  跳过 {len(skipped)} 条（账本有、磁盘无 / 旧版本号），不计失败")


def selftest() -> int:
    """不碰生产：用临时目录与合成账本验证匹配 / 漂移 / 缺失 / 低版本四类判定。"""
    import shutil

    tmp = tempfile.mkdtemp(prefix="ledger-drift-selftest-")
    try:
        mig = os.path.join(tmp, "migrations")
        os.mkdir(mig)
        good = b"-- good migration\nSELECT 1;\n"
        drift = b"-- drifted migration\nSELECT 1;\n"
        for name, body in (
            ("20261201000000_good.sql", good),
            ("20261202000000_drift.sql", drift),
            ("20260901000000_old.sql", good),
        ):
            with open(os.path.join(mig, name), "wb") as f:
                f.write(body)
        files = load_migrations(mig)
        assert len(files) == 3, files

        ledger = [
            LedgerRow("20260901000000", sha384_of(os.path.join(mig, "20260901000000_old.sql")), True, "old"),
            LedgerRow("20261201000000", sha384_of(os.path.join(mig, "20261201000000_good.sql")), True, "good"),
            LedgerRow("20261202000000", "0" * 96, True, "drift"),
            LedgerRow("20261203000000", "1" * 96, True, "missing file"),
            LedgerRow("20261204000000", "2" * 96, False, "failed"),
            LedgerRow("123", "3" * 96, True, "legacy 3-digit"),
        ]
        since = "20261202000000"
        blocking, registered, historical, skipped = compare(ledger, files, since)
        got = {it["version"] for it in blocking}
        assert got == {"20261202000000", "20261204000000"}, got
        assert not historical, historical
        assert {s["version"] for s in skipped} >= {"20261203000000", "123"}, skipped

        # 低版本的漂移应落到 historical，不阻断
        ledger2 = [LedgerRow("20261201000000", "9" * 96, True, "old drift")]
        b2, r2, h2, _ = compare(ledger2, files, since)
        assert not b2 and h2 and h2[0]["version"] == "20261201000000", (b2, h2)

        # I3 登记未过期 → 不阻断；过期 → 重新判红
        allow_ok = {"20261202000000": {"ticket": "#1", "expires": "2099-12-31"}}
        bb, rr, hh, _ = compare(ledger, files, since, allow_ok, "2026-12-09")
        assert "20261202000000" in {i["version"] for i in rr} and "20261202000000" not in {i["version"] for i in bb}, (bb, rr)
        allow_expired = {"20261202000000": {"ticket": "#1", "expires": "2026-01-01"}}
        bb2, rr2, _, _ = compare(ledger, files, since, allow_expired, "2026-12-09")
        assert "20261202000000" in {i["version"] for i in bb2} and not rr2, (bb2, rr2)

        # 同版本两个文件必须报错，不能悄悄比错
        with open(os.path.join(mig, "20261201000000_good_dup.sql"), "wb") as f:
            f.write(good)
        try:
            load_migrations(mig)
        except SystemExit:
            pass
        else:
            raise AssertionError("同版本多文件未报错")

        print("✓ selftest 通过（匹配 / 漂移 / 缺文件 / success=false / 低版本 / 同版本多文件）")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main(argv: Optional[List[str]] = None) -> int:
    ap = argparse.ArgumentParser(description="只读核对生产迁移账本 checksum 与仓库字节是否漂移")
    src = ap.add_mutually_exclusive_group()
    src.add_argument("--ledger-json", help="离线账本快照（--emit-ledger 生成）")
    src.add_argument("--live", action="store_true", help="现场只读读取生产账本（默认即此模式）")
    ap.add_argument("--ssh-host", help="只读 SSH 通道主机，如 topems-prod")
    ap.add_argument("--db", default=DEFAULT_DB, help=f"库名（默认 {DEFAULT_DB}）")
    ap.add_argument("--psql", default=DEFAULT_PSQL, help=f"psql 路径（默认 {DEFAULT_PSQL}）")
    ap.add_argument("--db-url", help="本地直连只读 URL（设置后不走 ssh）")
    ap.add_argument("--emit-ledger", help="把本次读到的账本写成快照 JSON")
    ap.add_argument("--since", default=DEFAULT_SINCE, help=f"阻断线版本号（默认 {DEFAULT_SINCE}）")
    ap.add_argument("--migrations-dir", default=MIG_DIR, help="迁移目录（默认 database/migrations）")
    ap.add_argument("--allow-json", default=DEFAULT_ALLOW, help="I3 漂移登记表（默认 scripts/ci/migration-checksum-drift-allow.json）")
    ap.add_argument("--today", help="判定 expires 用的日期 YYYY-MM-DD（默认今天，自测用）")
    ap.add_argument("--json", action="store_true", help="输出 JSON 报告")
    ap.add_argument("--selftest", action="store_true", help="不碰生产，跑合成用例")
    ap.add_argument("--hist-limit", type=int, default=20, help="历史漂移最多列几条（默认 20）")
    args = ap.parse_args(argv)

    global args_hist_limit
    args_hist_limit = args.hist_limit

    if args.selftest:
        return selftest()

    files = load_migrations(args.migrations_dir)
    if not files:
        print(f"[ledger-drift] 迁移目录 {args.migrations_dir} 里没有可解析的迁移", file=sys.stderr)
        return 2

    if args.ledger_json:
        ledger = load_snapshot(args.ledger_json)
        source = f"snapshot:{args.ledger_json}"
    else:
        ledger = read_ledger_live(args)
        source = args.db_url or (f"ssh:{args.ssh_host}" if args.ssh_host else f"local:/tmp/{args.db}")

    if args.emit_ledger:
        os.makedirs(os.path.dirname(os.path.abspath(args.emit_ledger)), exist_ok=True)
        with open(args.emit_ledger, "w", encoding="utf-8") as f:
            json.dump(make_snapshot(ledger, source, args.db), f, ensure_ascii=False, indent=2)
            f.write("\n")
        print(f"[ledger-drift] 账本快照已写入 {args.emit_ledger}（{len(ledger)} 行）", file=sys.stderr)

    allow = load_allow(args.allow_json)
    blocking, registered, historical, skipped = compare(ledger, files, args.since, allow, args.today)
    print_report(blocking, registered, historical, skipped, len(ledger), len(files), args.since, args.json)
    return 1 if blocking else 0


args_hist_limit = 20

if __name__ == "__main__":
    sys.exit(main())
