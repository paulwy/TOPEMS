#!/usr/bin/env python3
"""为 manifest 补齐「磁盘有、未登记、版本 > 锚点」的前向补丁条目。

背景：`database/migration_manifest.yaml` 是「异常登记台账」，条目含人工证据
（effect / destructive_scan / note）。整份重写会把这些说明洗成机械字段，所以
`gen-manifest.sh --write` 对含人工字段的文件是拒绝的（需 --force）。

本脚本只做一件事：找出漏登记的前向补丁，按现有条目格式**追加**最小条目，
既有内容一字不动。目的是让并行线各自补登时不再产生「同一 version 两份条目」
的冲突——先到者写入，后到者由 --check 判为已登记。

用法：
    python3 scripts/ci/regen-manifest-append.py --check
    python3 scripts/ci/regen-manifest-append.py --write
退出码：--check 有缺失返回 1，无缺失返回 0；--write 成功返回 0。
"""

from __future__ import annotations

import argparse
import datetime as _dt
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "database" / "migration_manifest.yaml"
MIGRATIONS = REPO / "database" / "migrations"

VERSION_RE = re.compile(r'"(\d{14})"')
FILE_RE = re.compile(r"^\d{14}_(.+)\.sql$")
ANCHOR_RE = re.compile(r"^\s{2,}anchor:\s*\"(\d{14})\"\s*$", re.M)

TEMPLATE = """  - version: "{version}"
    file: "database/migrations/{fname}"
    status: to_apply
    ledger_evidence: "自动补登：账本无 success 行（version > 锚点 {anchor}）"
    effect: "待人工补写：说明本迁移建/改了什么"
    destructive_scan: "待人工补写：确认无 DELETE/UPDATE/TRUNCATE/DROP TABLE"
    note: "regen-assets 自动补登 {today}；effect/destructive_scan 需人工补齐后再 apply-forward"
"""


def load_anchor(text: str) -> str | None:
    m = ANCHOR_RE.search(text)
    return m.group(1) if m else None


def registered_versions(text: str) -> set[str]:
    return set(VERSION_RE.findall(text))


def pending_files() -> list[tuple[str, str]]:
    out = []
    if not MIGRATIONS.is_dir():
        return out
    for p in sorted(MIGRATIONS.glob("*.sql")):
        m = FILE_RE.match(p.name)
        if m:
            out.append((p.name.split("_", 1)[0], p.name))
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--write", action="store_true")
    args = ap.parse_args()
    if args.check == args.write:
        print("用法: regen-manifest-append.py [--check|--write]", file=sys.stderr)
        return 2

    text = MANIFEST.read_text(encoding="utf-8")
    anchor = load_anchor(text)
    if not anchor:
        print("[manifest-append] FAILED 未解析到 ledger_evidence.current_prod.anchor", file=sys.stderr)
        return 2

    have = registered_versions(text)
    missing = [(v, f) for v, f in pending_files() if v > anchor and v not in have]

    if not missing:
        print(f"[manifest-append] OK 无漏登记（锚点 {anchor}）")
        return 0

    print(f"[manifest-append] 漏登记 {len(missing)} 条（锚点 {anchor}）：")
    for v, f in missing:
        print(f"  - {v}  {f}")

    if args.check:
        print("[manifest-append] 处置：python3 scripts/ci/regen-manifest-append.py --write")
        return 1

    if "pending_forward_patches:" not in text:
        print("[manifest-append] FAILED manifest 缺少 pending_forward_patches 段", file=sys.stderr)
        return 2

    today = _dt.date.today().isoformat()
    block = "".join(
        TEMPLATE.format(version=v, fname=f, anchor=anchor, today=today) for v, f in missing
    )
    if not text.endswith("\n"):
        text += "\n"
    MANIFEST.write_text(text + block, encoding="utf-8")
    print(f"[manifest-append] 已追加 {len(missing)} 条到 {MANIFEST.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
