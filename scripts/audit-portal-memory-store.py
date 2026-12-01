#!/usr/bin/env python3
"""C2 补充：portal 内存态模块盘点
================================

背景
----
`svc/portal` 的运维面有大量模块，名字承接的是「持久化查询 / 流式处理 / 实时订阅 /
联邦编排 / 版本控制 / 部署管理」这类**本应落库或走外部存储**的能力。实际实现里
它们共用一个形态：进程内 `Mutex<HashMap>` / `RwLock<HashMap>`，零数据库访问。

后果有三条，都不是风格问题：

1. 语义造假——`persisted_query` 号称持久化，进程重启即丢，多实例不共享；
2. 表成孤儿——`portal.persisted_queries` / `portal.streams` 等 34 张表已于
   `20261202000025_archive_unimplemented_portal_tables.sql` 整体改名为
   `_deprecated_*_20261130`，代码从来没读过它们；
3. 退役决策失真——C2 把这批端点记成「未接前端、待排期」，真正原因是实现不可用于生产。

判定
----
单个模块文件同时满足两条即计入：
  A. 出现 `Mutex<HashMap` 或 `RwLock<HashMap`（含 `Mutex<HashMap<` 泛型嵌套）
  B. 全文 0 处 SQL 痕迹（sqlx::query / SELECT / INSERT INTO / UPDATE / DELETE FROM）

只判「形态」不判「对错」——内存缓存本身是合法设计，这里的用途是**冻结现状、
阻止继续新增**，不是要求存量改造。是否改造由 C2 的退役决策决定。

用法
----
  python3 scripts/audit-portal-memory-store.py             # 打印摘要
  python3 scripts/audit-portal-memory-store.py --json      # 机读
  python3 scripts/audit-portal-memory-store.py --write-baseline
  python3 scripts/audit-portal-memory-store.py --gate      # 新增模块即 FAIL
  python3 scripts/audit-portal-memory-store.py --selftest  # 三态自证
"""

import argparse
import json
import os
import re
import shutil
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MODULES_GLOB_DIR = os.path.join("svc", "portal", "src", "modules")
BASELINE = os.path.join(ROOT, "scripts", "ci", "portal-memory-store-baseline.json")

# 同时认 `Mutex<HashMap<`（use 导入）与 `Mutex<std::collections::HashMap<`（全限定）
RE_LOCK = re.compile(r"(?:Mutex|RwLock)<\s*(?:[\w:]+::)?HashMap")
RE_SQL = re.compile(
    r"sqlx::query|SELECT\s+[\w*]|INSERT\s+INTO|UPDATE\s+\w+\s+SET|DELETE\s+FROM|FROM\s+portal\.",
    re.I,
)


def scan(modules_dir):
    """返回 {module: {"lines": n, "locks": n}}，仅收录命中判定的模块。"""
    out = {}
    if not os.path.isdir(modules_dir):
        return out
    for name in sorted(os.listdir(modules_dir)):
        if not name.endswith(".rs"):
            continue
        path = os.path.join(modules_dir, name)
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read()
        locks = len(RE_LOCK.findall(text))
        if not locks:
            continue
        if RE_SQL.search(text):
            continue
        out[name[:-3]] = {"lines": text.count("\n") + 1, "locks": locks}
    return out


def summarize(found):
    return {
        "modules": found,
        "module_count": len(found),
        "total_lines": sum(v["lines"] for v in found.values()),
        "total_locks": sum(v["locks"] for v in found.values()),
    }


def selftest():
    tmp = tempfile.mkdtemp(prefix="pmem-")
    try:
        mods = os.path.join(tmp, "modules")
        os.makedirs(mods)
        with open(os.path.join(mods, "mem_only.rs"), "w", encoding="utf-8") as f:
            f.write(
                "struct S { q: Mutex<HashMap<String, i32>> }\n"
                "fn f() { let _ = RwLock<HashMap<String, String>>::new(); }\n"
                "struct Q { m: std::sync::Mutex<std::collections::HashMap<u8, u8>> }\n"
            )
        with open(os.path.join(mods, "with_sql.rs"), "w", encoding="utf-8") as f:
            f.write(
                "struct S { q: Mutex<HashMap<String, i32>> }\n"
                "async fn f() { sqlx::query(\"SELECT 1\").fetch_all().await; }\n"
            )
        with open(os.path.join(mods, "plain.rs"), "w", encoding="utf-8") as f:
            f.write("fn f() -> i32 { 1 }\n")

        got = scan(mods)
        checks = [
            ("命中内存态模块", "mem_only" in got, sorted(got)),
            ("内存态模块锁数=3（含全限定路径）", got.get("mem_only", {}).get("locks") == 3, got),
            ("有 SQL 的模块不得命中", "with_sql" not in got, sorted(got)),
            ("无锁模块不得命中", "plain" not in got, sorted(got)),
            ("命中数恰为 1", len(got) == 1, len(got)),
        ]
        bad = [c for c in checks if not c[1]]
        for name, ok, detail in checks:
            print(("  ok   " if ok else "  FAIL ") + name + ("" if ok else f"  实际={detail}"))
        if bad:
            print("SELFTEST FAIL")
            return 1
        print("SELFTEST PASS（3 态：内存态 / 有 SQL / 无锁）")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--gate", action="store_true")
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--root", default=ROOT)
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    modules_dir = os.path.join(args.root, MODULES_GLOB_DIR)
    summary = summarize(scan(modules_dir))
    found = summary["modules"]

    if args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        print(
            f"[C2] portal 内存态模块 {summary['module_count']} 个；"
            f"合计 {summary['total_lines']} 行、{summary['total_locks']} 处锁结构、0 处 SQL"
        )
        for name, v in sorted(found.items(), key=lambda kv: -kv[1]["lines"]):
            print(f"  {name:34s} {v['lines']:6d} 行  {v['locks']:3d} 处")

    if args.write_baseline:
        os.makedirs(os.path.dirname(BASELINE), exist_ok=True)
        with open(BASELINE, "w", encoding="utf-8") as f:
            json.dump(summary, f, ensure_ascii=False, indent=2, sort_keys=True)
            f.write("\n")
        print(f"[C2] 基线已写入 {os.path.relpath(BASELINE, args.root)}")

    if args.gate:
        if not os.path.exists(BASELINE):
            print("[C2][Gate] 缺基线，先跑 --write-baseline")
            return 1
        with open(BASELINE, encoding="utf-8") as f:
            base = json.load(f)
        known = set((base.get("modules") or {}).keys())
        added = sorted(set(found) - known)
        removed = sorted(known - set(found))
        if added:
            print(f"[C2][Gate] FAIL：新增 {len(added)} 个内存态模块")
            for a in added:
                print(f"  + {a}  {found[a]['lines']} 行 / {found[a]['locks']} 处锁")
            print("  接数据库再接路由；确属缓存则改名并在此登记")
            return 1
        note = f"，本次减少 {len(removed)} 个（{', '.join(removed[:5])}）" if removed else ""
        print(
            f"[C2][Gate] PASS：内存态模块 {summary['module_count']} 个"
            f"（基线 {len(known)}）{note}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
