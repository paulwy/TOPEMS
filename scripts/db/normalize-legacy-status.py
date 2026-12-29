#!/usr/bin/env python3
"""按登记表归一状态词表外的历史残留值。

已合入的 fail-closed 迁移（例如 20261228230453_pm_projects_status_vocabulary.sql）
在遇到词表外状态值时直接 RAISE EXCEPTION 停链，而该版本一旦在任一环境应用成功，
再改它的字节就会触发 sqlx checksum VersionMismatch（生产会因此发布失败）。
所以「补映射」这件事不能做在迁移里，只能做成前置的一次性归一：

    python3 scripts/db/normalize-legacy-status.py --dsn postgresql:///topems --dry-run
    python3 scripts/db/normalize-legacy-status.py --dsn postgresql:///topems

登记表：database/status-legacy-normalization.json
  entries[].table / column     目标表与列（schema.table 形式）
  entries[].allowed            目标词表，归一后必须落在这里面
  entries[].map                允许的旧值 → 新值映射
  entries[].touch_updated_at   表上有 updated_at 时是否随归一刷新（默认 true）

行为约定：
  * 幂等：只改 map 里列出的旧值，重复执行无副作用；
  * fail-closed：出现既不在 allowed 也不在 map 里的值，报错退出且不改动该表；
  * 可预演：--dry-run 只打印将要改的行数，不写库；
  * 拒绝生产：DSN 命中 *_prod 直接退出，避免把归一脚本当生产变更通道。
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_REGISTRY = ROOT / "database" / "status-legacy-normalization.json"
IDENT = re.compile(r"^[a-z_][a-z0-9_]*$")


class NormalizeError(RuntimeError):
    pass


def psql(dsn: str, sql: str, *, tuples_only: bool = True) -> str:
    cmd = ["psql", "-v", "ON_ERROR_STOP=1", "-X", "-q", "-d", dsn]
    if tuples_only:
        cmd.append("-tA")
    cmd += ["-c", sql]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise NormalizeError(f"psql 失败（{proc.returncode}）：{proc.stderr.strip() or proc.stdout.strip()}")
    return proc.stdout.strip()


def ident_part(raw: str, what: str) -> str:
    if not IDENT.fullmatch(raw):
        raise NormalizeError(f"{what} 不是合法标识符：{raw!r}（只允许 [a-z_][a-z0-9_]*）")
    return raw


def split_table(table: str) -> tuple[str, str]:
    if table.count(".") != 1:
        raise NormalizeError(f"table 必须是 schema.table：{table!r}")
    schema, name = table.split(".", 1)
    return ident_part(schema, "schema"), ident_part(name, "table")


def lit(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"


def load_registry(path: Path) -> list[dict]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        raise NormalizeError(f"找不到登记表：{path}")
    except json.JSONDecodeError as exc:
        raise NormalizeError(f"登记表不是合法 JSON：{path}（{exc}）")
    entries = data.get("entries")
    if not isinstance(entries, list) or not entries:
        raise NormalizeError(f"登记表没有 entries：{path}")
    return entries


def column_exists(dsn: str, schema: str, table: str, column: str) -> bool:
    sql = (
        "select count(*) from information_schema.columns "
        f"where table_schema = {lit(schema)} and table_name = {lit(table)} "
        f"and column_name = {lit(column)}"
    )
    return psql(dsn, sql) not in ("", "0")


def table_exists(dsn: str, schema: str, table: str) -> bool:
    return psql(dsn, f"select to_regclass({lit(f'{schema}.{table}')}) is not null") == "t"


def value_counts(dsn: str, schema: str, table: str, column: str) -> dict[str, int]:
    sql = (
        f"select {column}, count(*) from {schema}.{table} "
        f"where {column} is not null group by 1 order by 1"
    )
    counts: dict[str, int] = {}
    out = psql(dsn, sql)
    if not out:
        return counts
    for line in out.splitlines():
        if not line:
            continue
        value, _, n = line.rpartition("|")
        counts[value] = int(n)
    return counts


def normalize_entry(dsn: str, entry: dict, *, dry_run: bool, has_updated_at: bool) -> int:
    entry_id = entry.get("id") or "<unnamed>"
    schema, table = split_table(entry["table"])
    column = ident_part(entry["column"], "column")
    allowed = [str(v) for v in entry.get("allowed", [])]
    mapping = {str(k): str(v) for k, v in (entry.get("map") or {}).items()}
    if not allowed:
        raise NormalizeError(f"[{entry_id}] allowed 不能为空")

    for old, new in mapping.items():
        if new not in allowed:
            raise NormalizeError(f"[{entry_id}] 映射目标 {new!r} 不在 allowed 里")

    if not table_exists(dsn, schema, table):
        print(f"[{entry_id}] 跳过：{schema}.{table} 不存在")
        return 0
    if not column_exists(dsn, schema, table, column):
        print(f"[{entry_id}] 跳过：{schema}.{table}.{column} 不存在")
        return 0

    counts = value_counts(dsn, schema, table, column)
    unknown = {v: n for v, n in counts.items() if v not in allowed and v not in mapping}
    if unknown:
        detail = "，".join(f"{v}={n}" for v, n in sorted(unknown.items()))
        raise NormalizeError(
            f"[{entry_id}] {schema}.{table}.{column} 存在未登记的词表外值（{detail}）；"
            f"先补 database/status-legacy-normalization.json 的 map，不要手工猜"
        )

    pending = {old: counts[old] for old in mapping if counts.get(old)}
    if not pending:
        print(f"[{entry_id}] 已一致：{schema}.{table}.{column} 无词表外残留")
        return 0

    detail = "，".join(f"{old}→{mapping[old]} {n} 行" for old, n in sorted(pending.items()))
    if dry_run:
        print(f"[{entry_id}] 预演（未写库）：{schema}.{table}.{column} 将归一 {detail}")
        return sum(pending.values())

    set_clause = f"{column} = case {column} " + " ".join(
        f"when {lit(old)} then {lit(new)}" for old, new in mapping.items()
    ) + f" else {column} end"
    if has_updated_at:
        set_clause += ", updated_at = now()"
    in_list = ", ".join(lit(old) for old in pending)
    sql = (
        f"update {schema}.{table} set {set_clause} "
        f"where {column} in ({in_list})"
    )
    psql(dsn, sql, tuples_only=False)
    print(f"[{entry_id}] 已归一：{schema}.{table}.{column} {detail}")

    after = value_counts(dsn, schema, table, column)
    left = {v: n for v, n in after.items() if v not in allowed}
    if left:
        detail = "，".join(f"{v}={n}" for v, n in sorted(left.items()))
        raise NormalizeError(f"[{entry_id}] 归一后仍有词表外值（{detail}）")
    return sum(pending.values())


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="按登记表归一状态词表外的历史残留值")
    ap.add_argument("--dsn", help="目标库 DSN；默认取环境变量 DATABASE_URL")
    ap.add_argument("--registry", default=str(DEFAULT_REGISTRY), help="登记表路径")
    ap.add_argument("--only", help="只处理指定 entry id")
    ap.add_argument("--dry-run", action="store_true", help="只打印将改动的行数，不写库")
    args = ap.parse_args(argv)

    dsn = args.dsn or ""
    if not dsn:
        print("缺少 DSN：用 --dsn 或设置 DATABASE_URL", file=sys.stderr)
        return 2
    if "_prod" in dsn:
        print(f"拒绝：DSN 指向生产库（{dsn}）；归一脚本不走生产变更通道", file=sys.stderr)
        return 3

    try:
        entries = load_registry(Path(args.registry))
        if args.only:
            entries = [e for e in entries if e.get("id") == args.only]
            if not entries:
                raise NormalizeError(f"登记表里没有 entry id = {args.only!r}")

        total = 0
        for entry in entries:
            schema, table = split_table(entry["table"])
            has_updated_at = (
                bool(entry.get("touch_updated_at", True))
                and table_exists(dsn, schema, table)
                and column_exists(dsn, schema, table, "updated_at")
            )
            total += normalize_entry(dsn, entry, dry_run=args.dry_run, has_updated_at=has_updated_at)
    except NormalizeError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1

    verb = "预演" if args.dry_run else "归一"
    print(f"PASS: {verb}完成，共 {total} 行")
    return 0


if __name__ == "__main__":
    sys.exit(main())
