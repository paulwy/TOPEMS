#!/usr/bin/env python3
"""把字节敏感资产的行尾统一为 LF。

为什么需要它
------------
`database/checksums.txt` 记录的是迁移文件的 SHA-256。Windows 上 `core.autocrlf=true`
会把工作区写成 CRLF，同一个提交在两台机器上算出两个哈希：本机门禁红、Linux CI 绿。
2026-12-14 实测：账本 1159 行全是 CRLF，按 CRLF 解析时 565 条登记全部匹配失败。

哪些文件算"字节敏感"
--------------------
不在本文件里写死：读 `scripts/ci/eol-policy.json`，与 `scripts/ci/check-eol.mjs`
共用同一份清单。两边各写一份清单是上一版的教训——三处清单漂移过。

用法::

    python scripts/dev/normalize-eol.py                    # 只报告，不改文件
    python scripts/dev/normalize-eol.py --apply            # 转成 LF 并打印改动清单
    python scripts/dev/normalize-eol.py --apply --check-only  # 存在 CRLF 时退出码 1

Windows 上通常没有 `python3`，提示里两种写法都给。

退出码：0 无 CRLF / 1 存在 CRLF（--check-only）/ 2 参数或策略错误
"""

from __future__ import annotations

import argparse
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
POLICY_REL = "scripts/ci/eol-policy.json"
SKIP_DIRS = {"node_modules", "target", ".git", "dist", "build", "vendor"}


def load_policy() -> dict:
    with open(os.path.join(ROOT, POLICY_REL), encoding="utf-8") as fh:
        raw = json.load(fh)
    if not raw.get("rules"):
        raise SystemExit(f"{POLICY_REL}: rules 不能为空")
    return raw


def is_excluded(rel: str, exclude_dirs: list[str]) -> bool:
    return any(rel == d or rel.startswith(d + "/") for d in exclude_dirs)


def is_protected(rel: str, policy: dict) -> bool:
    if is_excluded(rel, policy.get("exclude_dirs", [])):
        return False
    ext = os.path.splitext(rel)[1].lower()
    for rule in policy["rules"]:
        if ext not in rule["exts"]:
            continue
        d = rule["dir"]
        if d == ".":
            return True
        if rel == d or rel.startswith(d + "/"):
            if rule.get("recursive"):
                return True
            rest = rel[len(d) + 1:]
            if rest and "/" not in rest:
                return True
    return False


def iter_files(policy: dict) -> list[str]:
    """只走策略里点名的目录，且只保留受保护的后缀。结果缓存给统计用，不再二次遍历。"""
    seen: set[str] = set()
    out: list[str] = []
    for rule in policy["rules"]:
        base = os.path.join(ROOT, rule["dir"])
        if not os.path.isdir(base):
            continue
        if rule.get("recursive"):
            for dirpath, dirnames, filenames in os.walk(base):
                dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
                for fn in filenames:
                    abs_path = os.path.join(dirpath, fn)
                    rel = os.path.relpath(abs_path, ROOT).replace(os.sep, "/")
                    if rel in seen or not is_protected(rel, policy):
                        continue
                    seen.add(rel)
                    out.append(rel)
        else:
            for fn in os.listdir(base):
                abs_path = os.path.join(base, fn)
                if not os.path.isfile(abs_path):
                    continue
                rel = os.path.relpath(abs_path, ROOT).replace(os.sep, "/")
                if rel in seen or not is_protected(rel, policy):
                    continue
                seen.add(rel)
                out.append(rel)
    return sorted(out)


def count_breaks(data: bytes) -> tuple[int, int]:
    """返回 (CRLF 数, 裸 CR 数)。裸 CR 也判命中：check-eol.mjs 的判据与此一致。"""
    crlf = data.count(b"\r\n")
    lone = data.count(b"\r") - crlf
    return crlf, lone


def main() -> int:
    ap = argparse.ArgumentParser(add_help=True)
    ap.add_argument("--apply", action="store_true", help="实际写入（默认只检查）")
    ap.add_argument("--check-only", action="store_true", help="存在 CRLF 时返回 1")
    args = ap.parse_args()

    policy = load_policy()
    files = iter_files(policy)
    hits: list[tuple[str, int, int]] = []

    for rel in files:
        abs_path = os.path.join(ROOT, rel)
        try:
            with open(abs_path, "rb") as fh:
                data = fh.read()
        except OSError:
            continue
        crlf, lone = count_breaks(data)
        if not crlf and not lone:
            continue
        hits.append((rel, crlf, lone))
        if args.apply:
            fixed = data.replace(b"\r\n", b"\n").replace(b"\r", b"\n")
            with open(abs_path, "wb") as fh:
                fh.write(fixed)

    noun = "已转换" if args.apply else "待转换"
    print(f"[eol] 扫描 {len(files)} 个字节敏感文件，{noun} {len(hits)} 个含异常行尾")
    for rel, crlf, lone in hits[:60]:
        detail = " ".join(filter(None, [f"CRLF={crlf}" if crlf else "", f"裸CR={lone}" if lone else ""]))
        print(f"  {detail:>22}  {rel}")
    if len(hits) > 60:
        print(f"  ... 其余 {len(hits) - 60} 个略")

    if hits and args.check_only:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
