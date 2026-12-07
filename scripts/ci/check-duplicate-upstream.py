#!/usr/bin/env python3
"""门禁：重复提交（等价补丁已在 origin/main 存在）。

为什么需要
----------
2026-12-07 事故：`manifest-drift` 在 main 上红（`duplicate=2`），修复 `e6de273f9`
已于 10:58 直推进 main；同一补丁稍后又从旧 base 提交成 PR #325（03:20Z），
`git diff origin/main` 为空、合并只会得到空 diff。并行会话各自修复同一条债，
合并方还得逐笔判断“这笔是否已经进过 main”。

根因不是冲突（两笔改动没有文本冲突，GitHub 也不报 dirty），而是：
**分支 base 落后 main + 同一补丁被你重做了一遍**。这种情况下 `git cherry`
会把等价补丁标成 `-`（patch-id 命中），正好可以用机械判据拦在提交前。

判据
----
R1 base 必须存在（`origin/main` 或 `--base-ref`），`HEAD` 已包含 base → PASS。
R2 `git cherry base HEAD` 中带 `-` 的提交 = 等价补丁已在 base：
   命中且改动落在迁移/清单类文件 → FAIL（合并会得到空 diff 或静默回退 main 的修复）；
   命中但落在其它文件 → WARN（多为有意 backport，自行确认）。
R3 落后面板：`git rev-list --count HEAD..base` 一并报出，便于直接 `git rebase`。

为什么不用文本冲突判断
----------------------
清单类文件（manifest YAML、checksums）本身行数巨大、修改点分散，
grep / diff 视角的“有没有冲突”不可靠：实测 #325 与 main 的改动逐字节相同，
GitHub 却给出 `mergeable=true`，因为 base 里根本没有那段被删的行。

联网口径
--------
`--fetch` 会先 `git fetch --quiet origin <branch>`（20s 超时、禁交互），
失败只 WARN 并继续用本地 `origin/main`（离线/弱网不能把人卡死）；
钩子里只在暂存区涉及迁移面时才带 `--fetch`。

用法
----
  python3 scripts/ci/check-duplicate-upstream.py                 # pre-push 全量
  python3 scripts/ci/check-duplicate-upstream.py --fetch          # 先对齐远端再判
  python3 scripts/ci/check-duplicate-upstream.py --changed-only    # 暂存区无关则秒过
  python3 scripts/ci/check-duplicate-upstream.py --base-ref origin/main
  python3 scripts/ci/check-duplicate-upstream.py --selftest        # 临时库自检，不碰本仓

退出码：0 通过/跳过，1 命中重复提交，2 git 参数错误。
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# 迁移面：这些文件的“重复补丁”会造成真实后果（账本重复登记、校验和错位、
# 版本改号被回退），因此命中即阻断；其它文件只提醒。
GUARDED_PREFIXES = (
    "database/migration_manifest.yaml",
    "database/checksums.txt",
    "database/migrations/",
    "database/rollback/",
    "scripts/migration/",
)
# 钩子里做轻量预筛用（含 glob 语义之外的说明文档）
STAGED_HINT = (
    "database/migrations/",
    "database/rollback/",
    "database/migration_manifest.yaml",
    "database/checksums.txt",
)


def git(repo: Path, *args: str) -> str:
    out = subprocess.run(
        ["git", *args], cwd=repo, capture_output=True, text=True, check=False
    )
    if out.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} 失败: {out.stderr.strip()}")
    return out.stdout


def try_git(repo: Path, *args: str) -> str | None:
    out = subprocess.run(
        ["git", *args], cwd=repo, capture_output=True, text=True, check=False
    )
    return out.stdout if out.returncode == 0 else None


def guarded(path: str) -> bool:
    return any(path.startswith(p) for p in GUARDED_PREFIXES)


def fetch_base(repo: Path, base_ref: str) -> str | None:
    """最佳努力对齐远端；返回警告文本（成功则 None）。"""
    if "/" not in base_ref or base_ref.startswith("origin/"):
        pass
    remote, _, branch = base_ref.partition("/")
    if not branch:
        return None
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0", GIT_ASKPASS="echo")
    try:
        subprocess.run(
            ["git", "fetch", "--quiet", remote, branch],
            cwd=repo, capture_output=True, text=True, env=env, timeout=20, check=False,
        )
    except (subprocess.TimeoutExpired, OSError) as exc:
        return f"git fetch {remote} {branch} 未完成（{type(exc).__name__}），按本地 {base_ref} 判定"
    return None


def evaluate(repo: Path, base_ref: str, changed_only: bool, do_fetch: bool) -> tuple[str, list[str]]:
    """返回 (verdict, lines)；verdict ∈ ok|warn|fail|skip。"""
    lines: list[str] = []

    if changed_only:
        staged = try_git(repo, "diff", "--cached", "--name-only", "--diff-filter=ACM")
        if staged is not None and not any(guarded(p) for p in staged.split()):
            return "skip", ["[Gate DUP] SKIP 暂存区无迁移/清单类文件，跳过重复提交检查"]

    if try_git(repo, "rev-parse", "--verify", f"{base_ref}^{{commit}}") is None:
        return "skip", [f"[Gate DUP] SKIP 找不到基准分支 {base_ref}（先 git fetch origin main）"]

    if do_fetch:
        warn = fetch_base(repo, base_ref)
        if warn:
            lines.append(f"[Gate DUP] WARN {warn}")

    if try_git(repo, "merge-base", "--is-ancestor", base_ref, "HEAD") is not None:
        return "ok", lines + [f"[Gate DUP] OK 分支已包含 {base_ref}，不存在重复提交风险"]

    behind = (try_git(repo, "rev-list", "--count", f"HEAD..{base_ref}") or "?").strip()
    ahead = (try_git(repo, "rev-list", "--count", f"{base_ref}..HEAD") or "?").strip()

    cherry = try_git(repo, "cherry", "-v", base_ref, "HEAD")
    if cherry is None:
        return "skip", lines + [f"[Gate DUP] SKIP git cherry {base_ref} HEAD 失败（可能无共同祖先）"]

    dup_guarded: list[str] = []
    dup_other: list[str] = []
    for line in cherry.splitlines():
        line = line.strip()
        if len(line) < 42 or line[0] not in "+-":
            continue
        # `git cherry -v` 形如 `- <40 位 sha> <subject>`，标记位后紧跟一个空格，
        # 不能直接按字符偏移切 sha（会把空格算进去，导致 `git show <sha>` 失败、误降级为 WARN）。
        marker, rest = line[0], line[1:].strip()
        sha, _, subject_text = rest.partition(" ")
        sha = sha.strip()
        subject = subject_text.strip() or "(无标题)"
        if len(sha) < 7:
            continue
        if marker == "+":
            continue
        files = try_git(repo, "show", "--name-only", "--format=", sha) or ""
        touched = [f for f in files.splitlines() if f.strip()]
        if any(guarded(f) for f in touched):
            dup_guarded.append(f"{sha[:9]} {subject}")
        else:
            dup_other.append(f"{sha[:9]} {subject}")

    lines.append(
        f"[Gate DUP] 分支落后 {base_ref} {behind} 个提交、领先 {ahead} 个提交"
    )
    if dup_guarded:
        lines.append(
            f"❌ [Gate DUP] {len(dup_guarded)} 个提交的等价补丁已在 {base_ref} 存在，且落在迁移/清单类文件："
        )
        lines.extend(f"  - {d}" for d in dup_guarded)
        lines.append(
            "处置：`git fetch origin main && git rebase origin/main`，丢弃这些重复提交；"
            "确需保留时先确认 main 上那份改动是否真的缺（`git diff origin/main -- <file>` 为空就是重复）。"
        )
        return "fail", lines
    if dup_other:
        lines.append(
            f"⚠️  [Gate DUP] {len(dup_other)} 个提交的等价补丁已在 {base_ref}（非迁移面，仅提醒）："
        )
        lines.extend(f"  - {d}" for d in dup_other)
        return "warn", lines
    return "ok", lines + [f"[Gate DUP] OK 无等价补丁已在上游（落后 {behind} 提交可直接 rebase）"]


def selftest() -> int:
    """在临时仓库里造三种形态，断言判定正确；不触碰本仓库。"""
    fails = 0

    def expect(name: str, got: str, want: str) -> None:
        nonlocal fails
        bad = got != want
        print(f"[selftest] {name}: got={got} want={want} {'FAIL' if bad else 'OK'}")
        if bad:
            fails += 1

    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp)
        g = lambda *a: git(repo, *a)  # noqa: E731
        g("init", "-q", "-b", "main")
        g("config", "user.email", "selftest@example.com")
        g("config", "user.name", "selftest")
        (repo / "database").mkdir()
        manifest = repo / "database/migration_manifest.yaml"
        manifest.write_text("entries: []\nbackfilled_legacy_versions:\n  - version: '1'\n")
        g("add", ".")
        g("commit", "-qm", "base")
        g("branch", "base", "HEAD")

        # ① main 上删掉一条过期块
        manifest.write_text("entries: []\nbackfilled_legacy_versions:\n")
        g("commit", "-qam", "fix(db): 删掉过期块")
        main_sha = g("rev-parse", "HEAD").strip()

        # ② 从旧 base 起一支，做一模一样的删除 → 等价补丁
        g("checkout", "-q", "-b", "dup", "base")
        manifest.write_text("entries: []\nbackfilled_legacy_versions:\n")
        g("commit", "-qam", "fix(db): 删掉过期块（重复提交）")
        expect("重复补丁应判红", evaluate(repo, "main", False, False)[0], "fail")

        # ③ 另一支做真正新颖的改动 → 应放行
        g("checkout", "-q", "-b", "fresh", "base")
        (repo / "database/migrations").mkdir()
        (repo / "database/migrations/20261208000000_new.sql").write_text("select 1;\n")
        g("add", ".")
        g("commit", "-qm", "feat(db): 新迁移")
        expect("新颖改动应放行", evaluate(repo, "main", False, False)[0], "ok")

        # ④ 分支已包含 main → 直接 OK
        g("checkout", "-q", "fresh")
        g("checkout", "-q", "-b", "uptodate", main_sha)
        expect("已包含 main 应 OK", evaluate(repo, "main", False, False)[0], "ok")

        # ⑤ 暂存区无迁移面文件 → SKIP
        g("checkout", "-q", "fresh")
        (repo / "README.md").write_text("hi\n")
        g("add", "README.md")
        expect("暂存区无关应 SKIP", evaluate(repo, "main", True, False)[0], "skip")

    print(f"[selftest] {'全部通过' if fails == 0 else str(fails) + ' 项失败'}")
    return 0 if fails == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-ref", default="origin/main")
    ap.add_argument("--changed-only", action="store_true")
    ap.add_argument("--fetch", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    try:
        verdict, lines = evaluate(ROOT, args.base_ref, args.changed_only, args.fetch)
    except RuntimeError as exc:
        print(f"❌ [Gate DUP] {exc}", file=sys.stderr)
        return 2

    stream = sys.stderr if verdict == "fail" else sys.stdout
    for line in lines:
        print(line, file=stream)
    if verdict == "fail":
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
