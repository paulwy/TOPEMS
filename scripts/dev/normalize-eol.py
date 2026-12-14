#!/usr/bin/env python3
"""把字节敏感资产的行尾统一为 LF。

为什么需要它
------------
`database/checksums.txt` 记录的是迁移文件的 SHA-256。Windows 上 `core.autocrlf=true`
会把工作区写成 CRLF，同一个提交在两台机器上算出两个哈希：本机门禁红、Linux CI 绿。
2026-12-14 实测：账本 1159 行全是 CRLF，按 CRLF 解析时 565 条登记全部匹配失败。

哪些文件算"字节敏感"
--------------------
* `database/`：迁移 SQL、checksums、manifest —— 被 sqlx / 门禁按字节校验
* `scripts/ci/**/*.json`：棘轮与白名单基线 —— 被脚本按内容比对
* `docs/database/**`：状态词表等派生基线
* `.github/workflows/*.yml`：CI 定义，CRLF 会被 check-eol 判红，一次归一到 LF

用法::

    python3 scripts/dev/normalize-eol.py           # 只报告，不改文件
    python3 scripts/dev/normalize-eol.py --apply   # 转成 LF 并打印改动清单
    python3 scripts/dev/normalize-eol.py --apply --check-only  # 有 CRLF 时退出码 1

退出码：0 无 CRLF / 1 存在 CRLF（--check-only）/ 2 参数错误
"""

from __future__ import annotations

import argparse
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

# (相对目录, 后缀集合, 是否递归)
TARGETS = [
    ("database", {".sql", ".txt", ".yaml", ".yml", ".json"}, True),
    ("scripts/ci", {".json"}, False),
    ("docs/database", {".json", ".md"}, False),
    (".github/workflows", {".yml", ".yaml"}, False),
]

SKIP_DIRS = {"node_modules", "target", ".git", "dist", "build", "vendor"}


def iter_files() -> list[str]:
    out: list[str] = []
    for rel_dir, exts, recursive in TARGETS:
        base = os.path.join(ROOT, rel_dir)
        if not os.path.isdir(base):
            continue
        if recursive:
            for dirpath, dirnames, filenames in os.walk(base):
                dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
                for fn in filenames:
                    if os.path.splitext(fn)[1].lower() in exts:
                        out.append(os.path.join(dirpath, fn))
        else:
            for fn in os.listdir(base):
                p = os.path.join(base, fn)
                if os.path.isfile(p) and os.path.splitext(fn)[1].lower() in exts:
                    out.append(p)
    return out


def main() -> int:
    ap = argparse.ArgumentParser(add_help=True)
    ap.add_argument("--apply", action="store_true", help="实际写入（默认只检查）")
    ap.add_argument("--check-only", action="store_true", help="存在 CRLF 时返回 1")
    args = ap.parse_args()

    hits: list[tuple[str, int]] = []
    for path in iter_files():
        try:
            with open(path, "rb") as fh:
                data = fh.read()
        except OSError:
            continue
        n = data.count(b"\r\n")
        if not n:
            continue
        rel = os.path.relpath(path, ROOT).replace(os.sep, "/")
        hits.append((rel, n))
        if args.apply:
            with open(path, "wb") as fh:
                fh.write(data.replace(b"\r\n", b"\n"))

    noun = "已转换" if args.apply else "待转换"
    print(f"[eol] 扫描 {len(iter_files())} 个文件，{noun} {len(hits)} 个含 CRLF 的文件")
    for rel, n in sorted(hits)[:60]:
        print(f"  {n:>6}  {rel}")
    if len(hits) > 60:
        print(f"  ... 其余 {len(hits) - 60} 个略")

    if hits and args.check_only:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())