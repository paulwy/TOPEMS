#!/usr/bin/env python3
"""禁止 Rust 代码引用 iam schema 下的遗留 RBAC 空壳表。

背景（2026-12-05 拍板，见 docs/data/三议题拍板-2026-12-05.md）：
  身份域口径是「用户/岗位/租户插件属 iam，RBAC 属 public」。
  用户身份权威 = iam.users；角色权限权威 = public.core_roles / core_permissions /
  core_role_permissions / core_user_roles。
  iam.core_roles / iam.core_permissions / iam.core_role_permissions 是早期 iam 基表残留：
  0 引用、0 行，已冻结为 deprecated。再引用它们 = 权限面读空表，鉴权静默放行/拒绝。

判定：
  svc/ lib/ tools/ 下的 .rs 文件里出现 iam.core_roles / iam.core_permissions /
  iam.core_role_permissions（表限定形式）即报错。
  - 不误伤 iam.resource_permissions / iam.tenant_permissions / iam.tool_permissions：
    这三张是在用的业务工具权限存储。
  - 注释行（// /* *）跳过；同行的 `allow-iam-legacy-rbac` 为 review 豁免标记。

用法：
  python3 scripts/ci/check-iam-legacy-rbac.py                # 全量扫描
  python3 scripts/ci/check-iam-legacy-rbac.py --changed-only # 只扫暂存区
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCAN_DIRS = ("svc", "lib", "tools")
SUFFIXES = {".rs"}
ALLOW_MARK = "allow-iam-legacy-rbac"

LEGACY = re.compile(r"(?<![\w.])iam\.(core_roles|core_permissions|core_role_permissions)(?![\w])")
COMMENT_PREFIX = ("//", "/*", "*")


def git_staged_files() -> list[Path]:
    out = subprocess.run(
        ["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    files = []
    for line in out.splitlines():
        p = ROOT / line.strip()
        if p.suffix in SUFFIXES and p.parts[0] in SCAN_DIRS and p.is_file():
            files.append(p)
    return files


def walk_files() -> list[Path]:
    files: list[Path] = []
    for d in SCAN_DIRS:
        base = ROOT / d
        if not base.is_dir():
            continue
        for p in base.rglob("*.rs"):
            if p.is_file():
                files.append(p)
    return files


def is_comment(line: str) -> bool:
    return line.strip().startswith(COMMENT_PREFIX)


def scan(path: Path) -> list[tuple[int, str]]:
    hits: list[tuple[int, str]] = []
    if path.resolve() == Path(__file__).resolve():
        return hits
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return hits
    for no, line in enumerate(text.splitlines(), 1):
        if ALLOW_MARK in line or is_comment(line):
            continue
        if LEGACY.search(line):
            hits.append((no, line.strip()))
    return hits


def main() -> int:
    changed_only = "--changed-only" in sys.argv[1:]
    files = git_staged_files() if changed_only else walk_files()
    if not files:
        print(f"[iam-legacy-rbac] PASS（扫描 0 个文件{'，暂存区无变更' if changed_only else ''}）")
        return 0

    total = 0
    for p in files:
        for no, line in scan(p):
            total += 1
            print(f"❌ {p.relative_to(ROOT)}:{no}: 引用遗留 iam RBAC 空壳表 → {line[:120]}")

    if total:
        print(f"\n[iam-legacy-rbac] FAILED：{total} 处引用 iam.core_roles / iam.core_permissions / iam.core_role_permissions。")
        print("  口径：用户与岗位属 iam.users，角色权限属 public.core_roles/core_permissions/core_role_permissions。")
        print("  修法：改查 public.core_*；确需临时引用请在行内加 allow-iam-legacy-rbac 并说明理由。")
        return 1

    print(f"[iam-legacy-rbac] PASS（扫描 {len(files)} 个文件，0 命中）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
