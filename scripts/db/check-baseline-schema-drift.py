#!/usr/bin/env python3
"""基线 schema 与 bootstrap_schemas.sql 的清单漂移自检。

db-tests 的 schema 初始化会先跑 `database/scripts/bootstrap_schemas.sql`，再用
`prod_schema_<anchor>.sql.gz` 回放（回放时 `CREATE SCHEMA` 被过滤，schema 只认 bootstrap
这一个入口）。两者清单一旦漂移，回放会在 `CREATE TABLE <缺的 schema>.*` 上以 42P01 失败，
而报错点离真正原因很远——2026-12-12 的 plugin_finance 就是这么红的。

本脚本把这条不变式前置成一次毫秒级比对：dump 里出现的 schema 必须全部在 bootstrap 里预置。
bootstrap 多建（public/archive/file/im/monitor 等预留位）是允许的，只查「dump 有而 bootstrap 没有」。

用法：
    python3 scripts/db/check-baseline-schema-drift.py [--anchor 20261117235500] [--quiet]

退出码：0 一致；1 漂移（stderr 打印缺失清单）；2 输入缺失。
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
from pathlib import Path

SCHEMA_RE = re.compile(r'^CREATE SCHEMA (?:IF NOT EXISTS )?"?([A-Za-z0-9_]+)"?', re.M)
ROOT = Path(__file__).resolve().parents[2]


def latest_anchor() -> str:
    anchors = json.loads((ROOT / "database/baseline/anchors.json").read_text(encoding="utf-8"))
    return str(max(a["anchor_version"] for a in anchors["anchors"]))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="检查基线 dump 与 bootstrap_schemas.sql 的 schema 清单漂移")
    ap.add_argument("--anchor", help="基线锚点版本，默认取 anchors.json 中最大的 anchor_version")
    ap.add_argument("--quiet", action="store_true", help="一致时不打印统计")
    args = ap.parse_args(argv)

    anchor = args.anchor or latest_anchor()
    dump = ROOT / f"database/baseline/prod_schema_{anchor}.sql.gz"
    bootstrap = ROOT / "database/scripts/bootstrap_schemas.sql"
    for p in (dump, bootstrap):
        if not p.is_file():
            print(f"FAIL: 缺文件 {p}", file=sys.stderr)
            return 2

    with gzip.open(dump, "rt", errors="ignore") as fh:
        dump_text = fh.read()
    boot_text = bootstrap.read_text(encoding="utf-8")

    in_dump = set(SCHEMA_RE.findall(dump_text))
    in_boot = set(SCHEMA_RE.findall(boot_text))
    missing = sorted(in_dump - in_boot)

    if missing:
        print(
            f"FAIL: 基线 {anchor} 含但 bootstrap_schemas.sql 未预置的 schema：{missing}\n"
            f"      在 database/scripts/bootstrap_schemas.sql 补 `CREATE SCHEMA IF NOT EXISTS <name> "
            f"AUTHORIZATION topems_owner;`，否则 db-tests 基线回放会 42P01。",
            file=sys.stderr,
        )
        return 1

    if not args.quiet:
        print(f"OK: 基线 {anchor} 的 {len(in_dump)} 个 schema 均已在 bootstrap 中预置")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
