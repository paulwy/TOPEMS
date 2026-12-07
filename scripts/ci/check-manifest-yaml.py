#!/usr/bin/env python3
"""scripts/ci/check-manifest-yaml.py

[Gate MY] 迁移台账 YAML 语法与结构门禁

背景（2026-12-06 实测）：database/migration_manifest.yaml 里曾出现三处标准 YAML 解析器
会直接失败、而 scripts/migration/validate.sh（自有宽松解析）照常通过、CI 全绿的写法：
  1) 双引号标量已闭合后，紧跟一条缩进 8 空格的孤立续行 —— 续行悬空，上一段文本丢失；
  2) 双引号标量内联未转义的双引号（permissions={"permission":"monitor:threshold:read"}），
     标量提前闭合，后面内容被当成新结构；
  3) 同一映射里两条同名 key（两条 note），后者静默覆盖前者。
任何按标准 YAML 读台账的工具（清单生成、审计脚本、外部 CI）都会直接失败。

判定口径（fail-closed）：
  - 解析失败 → FAIL，指出行/列；
  - 同名 key 重复 → FAIL（列出重复键与行号）；
  - 顶层必备键缺失 → FAIL：ledger_evidence / pending_forward_patches / backfilled_legacy_versions；
  - ledger_evidence.current_prod.anchor 必须是 14 位版本号，ledger_rows 必须是非负整数；
  - pending_forward_patches 每条必须有 version / file / status；version 为 14 位数字，
    status 在允许集合内；file 必须在 database/migrations 下（占位说明以括号开头，仅 WARN）；
  - file 指向磁盘已不存在的文件 → WARN（历史条目允许，便于发现腐化但不阻断）。

说明：pending_forward_patches 的追加式写法不按版本升序（新补丁总是追加在末尾），
故不强制排序；插队判定由 scripts/ci/check-migration-order.py 对照生产账本负责。

用法：
  python3 scripts/ci/check-manifest-yaml.py
  python3 scripts/ci/check-manifest-yaml.py --path database/migration_manifest.yaml
退出码：0 通过；1 违规。
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

ALLOWED_STATUS = {
    "to_apply",
    "applied",
    "deferred",
    "excluded",
    "superseded",
    "obsolete",
    "hold",
    "prepared",
}
REQUIRED_TOP = ("ledger_evidence", "pending_forward_patches", "backfilled_legacy_versions")


class StrictLoader(getattr(__import__("yaml"), "SafeLoader")):
    """SafeLoader + 同名 key 视为错误（默认是后者静默覆盖前者）。"""

    def construct_mapping(self, node, deep=False):  # type: ignore[override]
        seen = {}
        for key_node, _value_node in node.value:
            if key_node.tag == "tag:yaml.org,2002:merge":
                continue
            key = self.construct_object(key_node, deep=deep)
            if not isinstance(key, (str, int, float, bool, type(None))):
                continue
            if key in seen:
                raise DuplicateKeyError(key, key_node.start_mark.line + 1, seen[key])
            seen[key] = key_node.start_mark.line + 1
        return super().construct_mapping(node, deep=deep)


class DuplicateKeyError(Exception):
    def __init__(self, key, line, first_line):
        super().__init__(f"duplicated key {key!r} at line {line} (first defined at line {first_line})")


def selftest() -> int:
    """反证台账结构门禁：合规放行 / 状态越界红 / 同名 key 红 / 文件不存在红。

    fixture 必须落在仓库内（--path 按 ROOT 相对解析），用完即删。
    """
    import tempfile
    from pathlib import Path as _Path

    ok_yaml = (
        "ledger_evidence:\n"
        "  current_prod:\n"
        "    anchor: '20261117235500'\n"
        "    ledger_rows: 5\n"
        "pending_forward_patches:\n"
        "  - version: '20261201000001'\n"
        "    status: hold\n"
        "    file: (待补)\n"
        "backfilled_legacy_versions:\n"
        "  - version: '20260101000001'\n"
    )
    bad_status = ok_yaml.replace("status: hold", "status: whatever")
    dup_key = ok_yaml + "pending_forward_patches:\n  - version: '20261202000001'\n    status: hold\n    file: (待补)\n"
    bad_anchor = ok_yaml.replace("anchor: '20261117235500'", "anchor: '2026-11-17'")

    cases = [
        ("合规台账应放行", ok_yaml, 0, ""),
        ("status 越界应置红", bad_status, 1, "不在允许集合"),
        ("anchor 非 14 位应置红", bad_anchor, 1, "14 位版本号"),
        ("同名 key 应置红", dup_key, 1, "同名 key"),
    ]

    fails = 0
    d = tempfile.mkdtemp(dir=ROOT, prefix="manifest-selftest-")
    try:
        for label, body, want_rc, want_msg in cases:
            f = _Path(d) / "manifest.yaml"
            f.write_text(body, encoding="utf-8")
            argv = ["--path", str(f.relative_to(ROOT))]
            rc = main(argv=argv, _from_selftest=True)
            if rc != want_rc:
                print(f"[manifest-selftest] FAIL {label}：exit={rc}（应 {want_rc}）", file=sys.stderr)
                fails += 1
        rc = main(argv=["--path", str(_Path(d) / 'nope.yaml').replace(str(ROOT) + '/', '')], _from_selftest=True)
        if rc != 1:
            print("[manifest-selftest] FAIL 文件不存在未置红", file=sys.stderr)
            fails += 1
    finally:
        import shutil

        shutil.rmtree(d, ignore_errors=True)

    if fails:
        print(f"[manifest-selftest] SELFTEST FAIL（{fails} 项）", file=sys.stderr)
        return 1
    print("[manifest-selftest] SELFTEST PASS：合规放行 / status 越界红 / anchor 格式红 / 同名 key 红 / 缺文件红")
    return 0


def main(argv: list[str] | None = None, _from_selftest: bool = False) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--path", default="database/migration_manifest.yaml")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args(argv)

    if getattr(args, "selftest", False) and not _from_selftest:
        return selftest()

    try:
        import yaml
    except Exception as exc:  # pragma: no cover
        print(f"[Gate MY] SKIP：PyYAML 不可用（{exc}）", file=sys.stderr)
        return 0

    path = (ROOT / args.path).resolve()
    if not path.exists():
        print(f"[Gate MY] FAIL：台账文件不存在 {args.path}", file=sys.stderr)
        return 1

    text = path.read_text(encoding="utf-8")
    try:
        doc = yaml.load(text, Loader=StrictLoader)  # noqa: S506 - StrictLoader 继承 SafeLoader
    except DuplicateKeyError as exc:
        print(f"[Gate MY] FAIL：YAML 同名 key 重复 {exc}", file=sys.stderr)
        print("修法：把重复的那条并入已有 key 的标量里，不要并列两条同名 key。", file=sys.stderr)
        return 1
    except yaml.YAMLError as exc:
        mark = getattr(exc, "problem_mark", None)
        where = f"（第 {mark.line + 1} 行，第 {mark.column + 1} 列）" if mark else ""
        print(f"[Gate MY] FAIL：YAML 解析失败{where}", file=sys.stderr)
        for line in str(exc).splitlines()[:6]:
            print(line, file=sys.stderr)
        print(
            '修法：孤立续行并入上一条标量；双引号标量内的引号写成 \\" 转义；'
            "或用单引号标量（内部单引号写成 ''）。",
            file=sys.stderr,
        )
        return 1

    violations: list[str] = []
    warnings: list[str] = []

    if not isinstance(doc, dict):
        print("[Gate MY] FAIL：顶层不是映射（mapping）", file=sys.stderr)
        return 1

    for key in REQUIRED_TOP:
        if key not in doc:
            violations.append(f"顶层缺少必备键 {key}")

    current = (doc.get("ledger_evidence") or {}).get("current_prod")
    if not isinstance(current, dict):
        violations.append("ledger_evidence.current_prod 缺失")
        current = {}
    if not re.fullmatch(r"\d{14}", str(current.get("anchor", ""))):
        violations.append(f"ledger_evidence.current_prod.anchor 不是 14 位版本号：{current.get('anchor')}")
    rows = current.get("ledger_rows")
    if not isinstance(rows, int) or isinstance(rows, bool) or rows < 0:
        violations.append(f"ledger_evidence.current_prod.ledger_rows 不是非负整数：{rows}")

    pending = doc.get("pending_forward_patches")
    if not isinstance(pending, list):
        violations.append("pending_forward_patches 不是列表")
        pending = []

    for idx, item in enumerate(pending):
        where = f"pending_forward_patches[{idx}]"
        if not isinstance(item, dict):
            violations.append(f"{where} 不是映射")
            continue
        version = str(item.get("version", ""))
        if not re.fullmatch(r"\d{14}", version):
            violations.append(f"{where}.version 不是 14 位版本号：{item.get('version')}")
        status = str(item.get("status", ""))
        if status not in ALLOWED_STATUS:
            violations.append(f"{where}.status 不在允许集合内：{item.get('status')}")
        file_field = item.get("file")
        if not file_field:
            violations.append(f"{where}.file 缺失")
        elif re.match(r"^[(（]", str(file_field)):
            warnings.append(f"{where}.file 为占位说明而非文件路径：{str(file_field)[:40]}…")
        elif not str(file_field).startswith("database/migrations/"):
            violations.append(f"{where}.file 不在 database/migrations 下：{file_field}")
        elif not (ROOT / str(file_field)).exists():
            warnings.append(f"{where}.file 指向磁盘已不存在的文件：{file_field}")

    if warnings:
        print(f"[Gate MY] WARN：{len(warnings)} 项提示（不阻断）", file=sys.stderr)
        for w in warnings[:10]:
            print(f"  - {w}", file=sys.stderr)
        if len(warnings) > 10:
            print(f"  - … 其余 {len(warnings) - 10} 项省略", file=sys.stderr)

    if violations:
        print(f"[Gate MY] FAIL：台账结构 {len(violations)} 项违规", file=sys.stderr)
        for v in violations:
            print(f"  - {v}", file=sys.stderr)
        return 1

    print(
        f"[Gate MY] PASS：{args.path} 解析通过（anchor {current.get('anchor')} / "
        f"ledger_rows {rows} / pending {len(pending)} 条 / "
        f"entries {len(doc.get('entries') or [])} 条）"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
