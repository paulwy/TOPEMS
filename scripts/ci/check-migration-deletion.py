#!/usr/bin/env python3
"""禁止静默删除迁移/回滚/发布脚本（2026-11-29 事故防线）。

背景：
  提交 e87b7bbc9（fix(stubs)，55 文件批量回退）把另外两条并行分支刚合并的
  wave6/5900 迁移、同名 rollback、manifest/checksums 登记与
  scripts/migration/deploy-rls-failclosed-prod.sh 一起删掉了。生产因此一度
  无法按脚本投放：文件在 origin/main 上直接消失，而账本里已经记录为已应用，
  「迁移文件 = 历史事实」的对应关系被破坏。

判定：
  以下目录里的文件被删除（git 状态 D）即阻断：
    database/migrations/  database/rollback/  scripts/migration/
  database/* 下只认 .sql 迁移文件；同目录的说明/报告类文档（如
  docs/database/MISSING-ON-DISK.md 的旧位置）删除不阻断。
  - 纯重命名（git 识别为 R）不阻断，但 git 未能识别时会表现为 D+A。
  - 版本改号（本批 wave6/5900 从 2026112800xx 改到 2026120100xx）属于
    有意的删除 + 新增，必须在 allowlist 中逐条登记理由。
  - 回滚永远是执行 rollback 文件，不靠删迁移文件；确实要废弃迁移，也在
    allowlist 里写清原因与对应变更单。

用法：
  python3 scripts/ci/check-migration-deletion.py --changed-only        # 暂存区
  python3 scripts/ci/check-migration-deletion.py --range origin/main..HEAD
  python3 scripts/ci/check-migration-deletion.py --range <base>..<head> --strict
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GUARDED = ("database/migrations/", "database/rollback/", "scripts/migration/")
ALLOWLIST = ROOT / "scripts/ci/migration-deletion-allowlist.txt"


def git(*args: str) -> str:
    out = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if out.returncode != 0:
        print(f"[migration-deletion] git {' '.join(args)} 失败: {out.stderr.strip()}", file=sys.stderr)
        sys.exit(2)
    return out.stdout


def guarded(path: str) -> bool:
    for prefix in GUARDED:
        if not path.startswith(prefix):
            continue
        # database/migrations 与 database/rollback 只保护 .sql 迁移；
        # 目录里的 md 等说明文档不是「历史事实」，允许移出。
        if prefix.startswith("database/") and not path.endswith(".sql"):
            return False
        return True
    return False


def load_allowlist() -> set[str]:
    if not ALLOWLIST.exists():
        return set()
    allowed: set[str] = set()
    for line in ALLOWLIST.read_text(encoding="utf-8").splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            allowed.add(line)
    return allowed


def changed_entries(base: str | None) -> list[tuple[str, str]]:
    if base:
        raw = git("diff", "--name-status", "-M", base)
    else:
        raw = git("diff", "--cached", "--name-status", "-M")
    entries: list[tuple[str, str]] = []
    for line in raw.splitlines():
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        status = parts[0]
        if status.startswith("R") and len(parts) >= 3:
            entries.append(("R", parts[1]))
            continue
        entries.append((status[:1], parts[1]))
    return entries


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--changed-only", action="store_true", help="只看暂存区（pre-commit）")
    parser.add_argument("--range", dest="rev_range", help="git 范围，如 origin/main..HEAD")
    parser.add_argument("--strict", action="store_true", help="范围模式下也把非删除的异常计入退出码")
    args = parser.parse_args()

    base = args.rev_range
    if not base and not args.changed_only:
        parser.error("需要 --changed-only 或 --range <base>..<head>")

    deletions = [
        path for status, path in changed_entries(base)
        if status == "D" and guarded(path)
    ]
    if not deletions:
        print("[migration-deletion] OK：未删除迁移/回滚/发布脚本")
        return 0

    allowed = load_allowlist()
    blocked = [p for p in deletions if p not in allowed]
    for path in deletions:
        mark = "allowlisted" if path in allowed else "BLOCKED"
        print(f"  [{mark}] D  {path}")

    if blocked:
        print(
            "\n删除迁移/回滚/发布脚本会破坏「文件=历史事实」的对应关系，"
            "并可能让生产投放脚本找不到入口。\n"
            "  1) 要废弃迁移：先补前向迁移承接效果，再在 "
            "scripts/ci/migration-deletion-allowlist.txt 登记路径与理由；\n"
            "  2) 要改号：允许，但同样在 allowlist 登记（一并写清新旧版本号）；\n"
            "  3) 误删（如批量回退）：直接从历史提交恢复，不要提交删除。",
            file=sys.stderr,
        )
        return 1
    print(f"[migration-deletion] OK：{len(deletions)} 条删除均已登记在 allowlist")
    return 0


if __name__ == "__main__":
    sys.exit(main())
