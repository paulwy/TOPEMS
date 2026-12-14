#!/usr/bin/env python3
"""bootstrap 覆盖检查：anchor 基线里的 schema 必须由 bootstrap_schemas.sql 创建。

为什么需要
----------
CI 的「baseline + forward」建库路径把基线 dump 里的 ``CREATE SCHEMA`` 行整行过滤掉
（``grep -v 'CREATE SCHEMA '``），schema 的唯一创建入口是
``database/scripts/bootstrap_schemas.sql``。因此，只要某个 schema 还在锚点基线快照里、
却被提前从 bootstrap 清单里删掉，灌快照时就会在该 schema 的第一条 CREATE TABLE 上报
``schema "<x>" does not exist``——而 pre-push / 本地 drill 都看不出来（drill 恢复快照时
不剥 ``CREATE SCHEMA`` 行，dump 自己会把 schema 建回去）。

这就是 2026-12-12 的真实事故形状：迁移 ``20261212051240`` 决定下线 ``plugin_finance``，
PR 同步从 bootstrap_schemas.sql 删掉该行，但当前锚点 ``20261117235500`` 的基线仍含
``plugin_finance.accounting_subjects``：main 的 ``Gate · DB integration tests`` 在
``Initialize shared test schema`` 上直接红。

正确时序（本脚本把规则固化下来）
--------------------------------
1. 下线迁移带着 bootstrap 里的 schema 一起留着 → 基线照常可灌，前向迁移之后 schema 才消失；
2. 该迁移在生产 apply、锚点快照前移过它之后，**基线不再包含该 schema**，这时才允许
   从 bootstrap_schemas.sql 删掉对应行。

判据
----
对 ``database/baseline/anchors.json`` 里每个 anchor：
  dump 的 ``CREATE SCHEMA <name>``（prod pg_dump 产出，含 IF NOT EXISTS 形态）
  必须 ⊆ bootstrap_schemas.sql 的 ``CREATE SCHEMA IF NOT EXISTS <name>``。
缺一条即 FAIL，并打印「该 schema 出现在哪个 anchor」供定位。

用法
----
  python3 scripts/db/check-bootstrap-schema-coverage.py            # 校验（默认）
  python3 scripts/db/check-bootstrap-schema-coverage.py --json     # 机器可读
  python3 scripts/db/check-bootstrap-schema-coverage.py --selftest # 自证判据本身
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOOTSTRAP = ROOT / "database/scripts/bootstrap_schemas.sql"
ANCHORS = ROOT / "database/baseline/anchors.json"

# bootstrap 清单里的形态（大小写、多余空格都容忍）
BOOTSTRAP_RE = re.compile(
    r"^\s*CREATE\s+SCHEMA\s+IF\s+NOT\s+EXISTS\s+[\"']?([A-Za-z0-9_]+)[\"']?",
    re.IGNORECASE | re.MULTILINE,
)
# pg_dump 的形态：CREATE SCHEMA <name>; 或 CREATE SCHEMA IF NOT EXISTS <name>;
DUMP_RE = re.compile(
    r"^\s*CREATE\s+SCHEMA\s+(?:IF\s+NOT\s+EXISTS\s+)?[\"']?([A-Za-z0-9_]+)[\"']?\s*;",
    re.IGNORECASE | re.MULTILINE,
)
# 系统 schema 永远不由 dump 负责
SYSTEM_SCHEMAS = {"pg_catalog", "information_schema", "public"}


def bootstrap_schemas(text: str) -> set[str]:
    return {m.group(1).lower() for m in BOOTSTRAP_RE.finditer(text)}


def dump_schemas(text: str) -> set[str]:
    return {m.group(1).lower() for m in DUMP_RE.finditer(text)} - SYSTEM_SCHEMAS


def read_schema_dump(anchor: str) -> str | None:
    path = ROOT / f"database/baseline/prod_schema_{anchor}.sql.gz"
    if not path.exists():
        return None
    with gzip.open(path, "rt", encoding="utf-8", errors="replace") as fh:
        return fh.read()


def collect() -> dict:
    if not BOOTSTRAP.exists():
        raise SystemExit(f"FAIL: 缺少 {BOOTSTRAP.relative_to(ROOT)}")
    if not ANCHORS.exists():
        raise SystemExit(f"FAIL: 缺少 {ANCHORS.relative_to(ROOT)}")

    base = bootstrap_schemas(BOOTSTRAP.read_text(encoding="utf-8"))
    anchors = json.loads(ANCHORS.read_text(encoding="utf-8")).get("anchors", [])
    missing: dict[str, list[str]] = {}
    checked: list[str] = []
    skipped: list[str] = []

    for entry in anchors:
        version = str(entry.get("anchor_version", "")).strip()
        if not version:
            continue
        dump = read_schema_dump(version)
        if dump is None:
            skipped.append(version)
            continue
        checked.append(version)
        for schema in sorted(dump_schemas(dump) - base):
            missing.setdefault(schema, []).append(version)

    return {
        "bootstrap_schema_count": len(base),
        "anchors_checked": checked,
        "anchors_without_dump": skipped,
        "missing": missing,
    }


def report(result: dict, as_json: bool) -> int:
    missing = result["missing"]
    if as_json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(
            "[Gate BOOTSTRAP-SCHEMA] bootstrap 清单 %d 个 schema；核对 anchor %d 个（无 dump 跳过 %d 个）"
            % (
                result["bootstrap_schema_count"],
                len(result["anchors_checked"]),
                len(result["anchors_without_dump"]),
            )
        )
        if result["anchors_without_dump"] and not missing:
            print(
                "  NOTE 以下 anchor 缺 prod_schema_*.sql.gz，未参与比对：%s"
                % ", ".join(result["anchors_without_dump"])
            )
        for schema, versions in sorted(missing.items()):
            print(
                "  FAIL schema %r 出现在基线 %s，但 bootstrap_schemas.sql 未创建它"
                % (schema, ", ".join(versions))
            )
        if missing:
            print(
                "  提示：CI 会剥掉基线 dump 里的 CREATE SCHEMA 行，schema 只能由 bootstrap 创建。\n"
                "        下线某个 schema 时，先保留 bootstrap 行直到锚点快照前移过下线迁移；\n"
                "        顺序颠倒会让「baseline + forward」建库在该 schema 的第一条 DDL 上失败。"
            )
            return 1
    return 1 if missing else 0


def selftest() -> int:
    """反证判据：能认出 IF NOT EXISTS 形态、能忽略系统 schema、顺序颠倒必须被抓到。"""
    failures: list[str] = []

    boot = "CREATE SCHEMA IF NOT EXISTS finance AUTHORIZATION topems_owner;\n"
    boot += 'CREATE SCHEMA IF NOT EXISTS "plugin_finance" AUTHORIZATION topems_owner;\n'
    got = bootstrap_schemas(boot)
    if got != {"finance", "plugin_finance"}:
        failures.append(f"bootstrap 解析错误：{sorted(got)}")

    # bootstrap 里的注释行不得算数
    if bootstrap_schemas("-- CREATE SCHEMA IF NOT EXISTS ghost;\n") != set():
        failures.append("注释被当成清单：bootstrap 解析应忽略 -- 行前缀")

    dump = (
        "CREATE SCHEMA finance;\n"
        "CREATE SCHEMA IF NOT EXISTS plugin_finance;\n"
        "CREATE SCHEMA public;\n"
        "CREATE SCHEMA pg_catalog;\n"
    )
    if dump_schemas(dump) != {"finance", "plugin_finance"}:
        failures.append(f"dump 解析错误（系统 schema 应剔除）：{sorted(dump_schemas(dump))}")

    # 顺序颠倒的正例：dump 有 plugin_finance、bootstrap 没有 → 必须报缺失
    if not ({"plugin_finance"} - bootstrap_schemas("CREATE SCHEMA IF NOT EXISTS finance;\n")):
        failures.append("反证失败：bootstrap 删行后未判定为缺失")

    # 正常态：dump ⊆ bootstrap → 不得误报
    if dump_schemas(dump) - bootstrap_schemas(boot):
        failures.append("反证失败：覆盖到位时仍报缺失")

    if failures:
        for f in failures:
            print(f"  SELFTEST FAIL: {f}")
        return 1
    print("[Gate BOOTSTRAP-SCHEMA] SELFTEST PASS（解析 / 系统 schema 剔除 / 缺失检出 / 无假阳性）")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(add_help=True)
    parser.add_argument("--json", action="store_true", help="输出机器可读结果")
    parser.add_argument("--selftest", action="store_true", help="自证判据本身")
    args = parser.parse_args()
    if args.selftest:
        return selftest()
    return report(collect(), args.json)


if __name__ == "__main__":
    sys.exit(main())
