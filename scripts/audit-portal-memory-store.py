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

2026-12-01 状态
---------------
16 个内存态模块（28,639 行）已按方案 A 整目录删除，编译器双判据证明零使用者
（见 docs/architecture/portal-memory-store-writer-chains-2026-12-01.md）。基线因此
拆成两段：`modules` = 现存 6 个 `graphql_*`（仍冻结行数），`deleted` = 已删 16 个
（保留原行数/锁数，作为回流判据的指纹）。gate 的三条判据：
  1. 现存模块出现未登记新增 → FAIL
  2. `deleted` 里的模块文件重新出现 → FAIL（回流，需显式评估并改基线）
  3. 现存模块行数/锁数超基线 → 由 --json 观察，不阻断

用法
----
  python3 scripts/audit-portal-memory-store.py             # 打印摘要
  python3 scripts/audit-portal-memory-store.py --json      # 机读
  python3 scripts/audit-portal-memory-store.py --write-baseline
  python3 scripts/audit-portal-memory-store.py --gate      # 新增模块 / 已删模块回流即 FAIL
  python3 scripts/audit-portal-memory-store.py --selftest  # 六态自证（含 gate 三态）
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
        # gate 三态：正常 / 已删模块回流 / 新增未登记
        base = {"modules": {"graphql_x": {"lines": 1, "locks": 1}}, "deleted": {"ghost": {"deleted_on": "2026-12-01"}}}
        g_ok = gate_verdict({"graphql_x": {"lines": 1, "locks": 1}}, base)
        g_back = gate_verdict({"graphql_x": {"lines": 1, "locks": 1}, "ghost": {"lines": 2, "locks": 2}}, base)
        g_add = gate_verdict({"graphql_x": {"lines": 1, "locks": 1}, "newbie": {"lines": 2, "locks": 2}}, base)
        checks += [
            ("gate 放行已登记模块", g_ok[0] and g_ok[1] == "pass", g_ok),
            ("gate 判出已删模块回流", (not g_back[0]) and g_back[1] == "backflow", g_back),
            ("gate 判出新增未登记模块", (not g_add[0]) and g_add[1] == "added", g_add),
        ]
        bad = [c for c in checks if not c[1]]
        for name, ok, detail in checks[len(checks) - 3:]:
            print(("  ok   " if ok else "  FAIL ") + name + ("" if ok else f"  实际={detail}"))
        if bad:
            print("SELFTEST FAIL")
            return 1
        print("SELFTEST PASS（6 态：内存态 / 有 SQL / 无锁 / gate 放行 / 回流 / 新增）")
        return 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def gate_verdict(found, base):
    """返回 (ok, kind, detail)。kind: pass / backflow / added。"""
    known = set((base.get("modules") or {}).keys())
    deleted = set((base.get("deleted") or {}).keys())
    back = sorted(deleted & set(found))
    added = sorted(set(found) - known - deleted)
    if back:
        return False, "backflow", back
    if added:
        return False, "added", added
    return True, "pass", sorted(known - set(found))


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
        deleted = {}
        if os.path.exists(BASELINE):
            with open(BASELINE, encoding="utf-8") as f:
                deleted = (json.load(f).get("deleted") or {})
        payload = dict(summary)
        if deleted:
            payload["deleted"] = deleted
            payload["deleted_count"] = len(deleted)
        with open(BASELINE, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False, indent=2, sort_keys=True)
            f.write("\n")
        print(f"[C2] 基线已写入 {os.path.relpath(BASELINE, args.root)}")

    if args.gate:
        if not os.path.exists(BASELINE):
            print("[C2][Gate] 缺基线，先跑 --write-baseline")
            return 1
        with open(BASELINE, encoding="utf-8") as f:
            base = json.load(f)
        known = set((base.get("modules") or {}).keys())
        ok, kind, detail = gate_verdict(found, base)
        if kind == "backflow":
            print(f"[C2][Gate] FAIL：{len(detail)} 个已删模块回流")
            for name in detail:
                v = found[name]
                print(f"  + {name}  {v['lines']} 行 / {v['locks']} 处锁")
            print("  这 16 个模块已于 2026-12-01 删除（编译器证明零使用者）。确要重新启用：")
            print("  从 git 历史取回文件、恢复 pub mod 与 graphql 导入、把该模块从基线 deleted 段移回 modules 段，")
            print("  并在 docs/architecture/portal-memory-store-writer-chains-2026-12-01.md 说明为什么它现在有调用方。")
            return 1
        if kind == "added":
            print(f"[C2][Gate] FAIL：新增 {len(detail)} 个内存态模块")
            for a in detail:
                print(f"  + {a}  {found[a]['lines']} 行 / {found[a]['locks']} 处锁")
            print("  接数据库再接路由；确属缓存则改名并在此登记")
            return 1
        note = f"，较基线减少 {len(detail)} 个" if detail else ""
        print(
            f"[C2][Gate] PASS：内存态模块 {summary['module_count']} 个"
            f"（基线 {len(known)}）{note}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
