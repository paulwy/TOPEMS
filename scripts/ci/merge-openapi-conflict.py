#!/usr/bin/env python3
"""解 docs/api/openapi.json 的合并冲突：按三方语义合并，而不是文本合并。

为什么需要它：docs/api/openapi.json 是 openapi-gen 生成的**单行 JSON**，
两个 PR 各自加了端点，文本层面就是「整文件冲突」，git 只会给你一个 2.5MB 的
`<<<<<<<` 块，手工无解；而重新生成要跑 `cargo run -p topems-server --bin
openapi-gen`，本机得整套编译（十几个 G 的 target），只为解个冲突很贵。

做法：以 `git merge-base` 的版本为基准，对 paths / components 逐节点判定
「只有一侧改过 → 取改的那侧」。生成物是注解的函数，两侧的改动落在不同
path/operation 上时，这种合并的结果与重新生成等价；真冲突点（两侧改同一处）
会打印出来并以退出码 2 结束，此时必须重新生成，不能硬合并。

用法（在冲突的 worktree 里）：
    python3 scripts/ci/merge-openapi-conflict.py            # 解析并覆写文件
    python3 scripts/ci/merge-openapi-conflict.py --check    # 只看统计，不写

退出码：
    0  合并完成，真冲突点 0（可以继续 `git add`）
    2  存在真冲突点，需要重新生成 spec
    1  参数/仓库状态错误
之后务必跑一次本地覆盖门禁复验（纯静态，秒级）：
    node scripts/ci/check-openapi-coverage.cjs
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys

PATH = "docs/api/openapi.json"
MAIN_REF = "origin/main"
MISSING = object()


def git(*args: str) -> str:
    res = subprocess.run(["git", *args], capture_output=True, text=True)
    if res.returncode != 0:
        raise SystemExit(f"git {' '.join(args)} 失败：{res.stderr.strip()}")
    return res.stdout


def load(rev: str) -> dict:
    return json.loads(git("show", f"{rev}:{PATH}"))


def merge3(base, ours, theirs, path="$", conflicts=None):
    """三方语义合并：返回合并结果，真冲突记到 conflicts。"""
    if ours == theirs:
        return ours
    if ours == base:
        return theirs
    if theirs == base:
        return ours
    if isinstance(base, dict) and isinstance(ours, dict) and isinstance(theirs, dict):
        out = {}
        for key in set(base) | set(ours) | set(theirs):
            bv = base.get(key, MISSING)
            ov = ours.get(key, MISSING)
            tv = theirs.get(key, MISSING)
            if ov == tv:
                out[key] = ov
            elif ov == bv:
                out[key] = tv
            elif tv == bv:
                out[key] = ov
            else:
                out[key] = merge3(
                    bv if bv is not MISSING else {},
                    ov if ov is not MISSING else {},
                    tv if tv is not MISSING else {},
                    f"{path}/{key}",
                    conflicts,
                )
        return {k: v for k, v in out.items() if v is not MISSING}
    # 两侧改了同一个叶子节点：生成物里这不应该发生，交给重新生成
    if conflicts is not None:
        conflicts.append(path)
    return ours


def main() -> int:
    ap = argparse.ArgumentParser(description="三方语义合并 docs/api/openapi.json")
    ap.add_argument("--check", action="store_true", help="只统计，不写文件")
    args = ap.parse_args()

    try:
        base_rev = git("merge-base", MAIN_REF, "HEAD").strip()
    except SystemExit as exc:
        print(exc, file=sys.stderr)
        return 1

    base, ours, theirs = load(base_rev), load("HEAD"), load(MAIN_REF)
    conflicts: list[str] = []
    merged = merge3(base, ours, theirs, conflicts=conflicts)

    ours_paths = set(ours.get("paths", {}))
    theirs_paths = set(theirs.get("paths", {}))
    print(f"base      = {base_rev[:9]}")
    print(f"ours      = {len(ours_paths)} paths / theirs = {len(theirs_paths)} paths")
    print(f"ours-only = {len(ours_paths - theirs_paths)} / theirs-only = {len(theirs_paths - ours_paths)}")
    print(f"真冲突点  = {len(conflicts)}")
    for c in conflicts[:20]:
        print(f"  ! {c}")

    if args.check:
        return 0 if not conflicts else 2

    with open(PATH, "w", encoding="utf-8") as fh:
        json.dump(merged, fh, ensure_ascii=False, separators=(",", ":"))
        fh.write("\n")

    if conflicts:
        print("\n存在真冲突点：不要硬合并，按下面重新生成 spec 再比较：")
        print("  bash scripts/ci/regen-derived.sh --with-openapi")
        return 2

    print(f"\n已写入 {PATH}；请复验：node scripts/ci/check-openapi-coverage.cjs")
    return 0


if __name__ == "__main__":
    sys.exit(main())