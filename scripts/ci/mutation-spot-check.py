#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""mutation 抽查：用**外部独立构造**的坏输入，验证门禁的 red 支真的会红。

为什么还需要这一层：`--selftest` 验的是脚本自带夹具；夹具与实现同源、同时写错时，
selftest 依然绿（「自证自洽但门禁失灵」）。本脚本从外部再造一遍坏输入——不改真实仓、
不改门禁脚本——gate 必须变红，干净输入必须放行。

用法：
  python3 scripts/ci/mutation-spot-check.py                 # 跑全部 case
  python3 scripts/ci/mutation-spot-check.py --only=design-tokens
  python3 scripts/ci/mutation-spot-check.py --json

当前覆盖 4 类（每批补 4 项，按季度轮换，目标覆盖 96 项 runner 项）：
  1. destructive-sql      破坏性 SQL：未标记 DROP TABLE → --check-file --strict 红
  2. hardcoded-passwords  硬编码口令：弱口令字面量 → --paths 红
  3. menu-consistency     菜单对账：重复 navItems code + 基线缺条目 → --gate 红
  4. design-tokens        设计令牌：硬编码色值 → GATE_SCAN_ROOTS 红
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NODE = shutil.which("node") or "node"


def run(cmd, env_extra=None, timeout=120):
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    return subprocess.run(cmd, cwd=ROOT, env=env, capture_output=True, text=True, timeout=timeout)


def _write(path, text):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


def case_destructive_sql():
    d = tempfile.mkdtemp(prefix="mut-sql-")
    try:
        dirty = os.path.join(d, "dirty.sql")
        clean = os.path.join(d, "clean.sql")
        _write(dirty, "DROP TABLE public.core_menus;\n")
        _write(clean, "SELECT 1;\n")
        base = [NODE, "scripts/ci/check-destructive-sql.mjs", "--check-file"]
        rd = run(base + [dirty, "--strict"])
        rc = run(base + [clean, "--strict"])
        return (
            "破坏性 SQL：未标记 DROP TABLE 必须红",
            rd.returncode != 0 and "drop_table" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_hardcoded_passwords():
    # --paths 按 ROOT 相对解析，夹具必须落在 ROOT 下；跑完即删（不留 untracked）
    d = os.path.join(ROOT, "scripts", "ci", ".mutation-probe")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d, exist_ok=True)
    try:
        # 样本口令拼接构造：避免本脚本自身被 check-hardcoded-passwords 全仓扫描命中
        _write(os.path.join(d, "dirty.sh"), "PASSWORD=" + "admin" + "123" + "\n")
        _write(os.path.join(d, "clean.sh"), "echo ok\n")
        base = [NODE, "scripts/ci/check-hardcoded-passwords.mjs", "--paths"]
        rd = run(base + ["scripts/ci/.mutation-probe/dirty.sh"])
        rc = run(base + ["scripts/ci/.mutation-probe/clean.sh"])
        return (
            "硬编码口令：弱口令字面量必须红",
            rd.returncode != 0 and "weak-admin-default" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_menu_consistency():
    d = tempfile.mkdtemp(prefix="mut-menu-")
    try:
        mods = os.path.join(d, "apps", "web", "src", "module-configs", "demo")
        mig = os.path.join(d, "database", "migrations")
        os.makedirs(mods, exist_ok=True)
        os.makedirs(mig, exist_ok=True)
        cfg = os.path.join(mods, "config.ts")
        seed = os.path.join(mig, "20260724000005_seed_module_menus.sql")
        hdr = ("INSERT INTO public.core_menus (code,name,icon,sort,path,permission,group_code) VALUES\n")
        _write(cfg,
               "export const demoConfig = {\n  navItems: [\n"
               "    { code: 'demo_a', path: '/demo/a', labelKey: 'a' },\n"
               "    { code: 'demo_a', path: '/demo/a2', labelKey: 'b' },\n  ],\n};\n")
        _write(seed, hdr + "('demo_b','B','i',1,'/demo/b','d:read','demo_main');\n")
        cmd = [sys.executable, "scripts/audit_menu_consistency.py", "--gate"]
        rd = run(cmd, {"MENU_AUDIT_ROOT": d})
        _write(cfg,
               "export const demoConfig = {\n  navItems: [\n"
               "    { code: 'demo_a', path: '/demo/a', labelKey: 'a' },\n  ],\n};\n")
        _write(seed, hdr + "('demo_a','A','i',1,'/demo/a','d:read','demo_main');\n")
        rc = run(cmd, {"MENU_AUDIT_ROOT": d})
        return (
            "菜单对账：重复 code + 基线缺条目必须红",
            rd.returncode != 0 and "orphan_FE" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_design_tokens():
    d = tempfile.mkdtemp(prefix="mut-token-")
    e = tempfile.mkdtemp(prefix="mut-token-clean-")
    try:
        _write(os.path.join(d, "X.tsx"),
               "export default function X() { return <div style={{color: '#ff0000'}} />; }\n")
        cmd = [NODE, "scripts/ci/check-design-tokens.cjs", "--strict"]
        rd = run(cmd, {"GATE_SCAN_ROOTS": d})
        rc = run(cmd, {"GATE_SCAN_ROOTS": e})
        return (
            "设计令牌：硬编码色值必须红",
            rd.returncode != 0,
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)
        shutil.rmtree(e, ignore_errors=True)


def case_props_alignment():
    """Props 棘轮：声明了 Props 但页面零解构 → 必须红；页面全解构 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-props-")
    try:
        src = os.path.join(d, "apps", "web", "src")
        os.makedirs(os.path.join(src, "module-configs", "demo"), exist_ok=True)
        os.makedirs(os.path.join(src, "pages", "demo"), exist_ok=True)
        cfg = os.path.join(src, "module-configs", "demo", "config.ts")
        page = os.path.join(src, "pages", "demo", "DemoPage.tsx")
        _write(cfg,
               "interface DemoProps { used: string; dead: string; }\n"
               "export const demoRoute: RouteConfigV2<DemoProps> = {\n"
               "  element: lazyWithRetry(() => import('@/pages/demo/DemoPage'), 'demo'),\n};\n")
        env = {"GATE_REPO_ROOT": d, "GATE_WEB_SRC": "apps/web/src"}
        cmd = [NODE, "scripts/ci/check-props-alignment.cjs", "--threshold=90"]
        _write(page, "export default function DemoPage() {\n  return <div/>;\n}\n")
        rd = run(cmd, env)
        _write(page, "export default function DemoPage({ used, dead }: DemoProps) {\n"
                     "  return <div>{used}{dead}</div>;\n}\n")
        rc = run(cmd, env)
        return (
            "Props 棘轮：声明了 Props 但页面零解构必须红",
            rd.returncode != 0 and "realness" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_nav_route():
    """导航↔路由：导航注册了模块但路由/映射缺失 → 必须红；三处一致 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-nav-")
    try:
        nav = os.path.join(d, "lib", "navigation", "modules")
        routes = os.path.join(d, "routes", "v2")
        os.makedirs(nav, exist_ok=True)
        os.makedirs(routes, exist_ok=True)
        mapping = os.path.join(d, "lib", "navigation", "moduleMapping.ts")
        cmd = [NODE, "scripts/ci/check-nav-route.cjs", "--strict", "--json"]
        env = {"GATE_WEB_ROOT": d}

        def write(nav_c, route_c, map_c):
            _write(os.path.join(nav, "index.ts"),
                   "".join(f"import {{ {c}NavConfig }} from '@/module-configs/{c}/config';\n"
                           for c in nav_c))
            _write(os.path.join(routes, "index.ts"),
                   "".join(f"  {c}: () => import('./{c}'),\n" for c in route_c))
            _write(mapping, "".join(f"  {k}: {{\n    icon: 'x',\n  }},\n" for k in map_c))

        write(["ai", "finance", "billing"], ["ai", "finance"], ["ai", "finance"])
        rd = run(cmd, env)
        write(["ai", "finance"], ["ai", "finance"], ["ai", "finance"])
        rc = run(cmd, env)
        return (
            "导航↔路由：导航多出模块必须红",
            rd.returncode != 0 and "billing" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_icons():
    """图标完整性：引用未注册图标 → --strict 必须红；全部已注册 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-icons-")
    try:
        lib = os.path.join(d, "lib")
        demo = os.path.join(d, "module-configs", "demo")
        os.makedirs(lib, exist_ok=True)
        os.makedirs(demo, exist_ok=True)
        _write(os.path.join(lib, "iconMapping.tsx"),
               "import { House } from 'lucide-react';\n\nexport const lucideIcons = {\n  House,\n};\n")
        cfg = os.path.join(demo, "config.ts")
        cmd = [NODE, "scripts/ci/check-icons.cjs", "--strict"]
        env = {"GATE_WEB_ROOT": d}
        _write(cfg, "export const config = { nav: [{ key: 'demo', icon: 'IconThatDoesNotExistXyz' }] };\n")
        rd = run(cmd, env)
        _write(cfg, "export const config = { nav: [{ key: 'demo', icon: 'House' }] };\n")
        rc = run(cmd, env)
        return (
            "图标完整性：引用未注册图标必须红",
            rd.returncode != 0 and "缺失图标: 1" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_migration_txn_blocks():
    """迁移事务块：文件自带 BEGIN; → 必须红；纯 DDL → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-mig-")
    try:
        mig = os.path.join(d, "database", "migrations")
        os.makedirs(mig, exist_ok=True)
        f = os.path.join(mig, "29991231000000_demo.sql")
        cmd = [sys.executable, "scripts/ci/check-migration-txn-blocks.py",
               "--scope", "worktree", "--json"]
        env = {"MIG_TXN_ROOT": d}
        _write(f, "create table t (id int);\nBEGIN;\n")
        rd = run(cmd, env)
        _write(f, "create table t (id int);\n")
        rc = run(cmd, env)
        return (
            "迁移事务块：文件自带 BEGIN 必须红",
            rd.returncode != 0 and "29991231000000_demo.sql" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


# case → 被测门禁脚本。账本（gate-selftest-coverage.py）读这张表判断
# "哪些带外部注入钩子的门禁已被 mutation 抽查覆盖"，所以新增 case 必须同步登记。
CASE_GATES = {
    "destructive-sql": "scripts/ci/check-destructive-sql.mjs",
    "hardcoded-passwords": "scripts/ci/check-hardcoded-passwords.mjs",
    "menu-consistency": "scripts/audit_menu_consistency.py",
    "design-tokens": "scripts/ci/check-design-tokens.cjs",
    "props-alignment": "scripts/ci/check-props-alignment.cjs",
    "nav-route": "scripts/ci/check-nav-route.cjs",
    "icons": "scripts/ci/check-icons.cjs",
    "migration-txn-blocks": "scripts/ci/check-migration-txn-blocks.py",
}

CASES = {
    "destructive-sql": case_destructive_sql,
    "hardcoded-passwords": case_hardcoded_passwords,
    "menu-consistency": case_menu_consistency,
    "design-tokens": case_design_tokens,
    "props-alignment": case_props_alignment,
    "nav-route": case_nav_route,
    "icons": case_icons,
    "migration-txn-blocks": case_migration_txn_blocks,
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default="", help="逗号分隔的 case 名")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--covers-json", action="store_true",
                    help="只打印 case→门禁映射（供账本判定覆盖面）")
    a = ap.parse_args()
    if a.covers_json:
        print(json.dumps({"cases": CASE_GATES,
                          "gates": sorted(set(CASE_GATES.values()))},
                         ensure_ascii=False, indent=2))
        return 0
    if set(CASE_GATES) != set(CASES):
        print(f"[mut] 自检失败：CASE_GATES 与 CASES 不同步（"
              f"缺 {sorted(set(CASES) - set(CASE_GATES))} / 多 {sorted(set(CASE_GATES) - set(CASES))}）",
              file=sys.stderr)
        return 1
    names = [x for x in a.only.split(",") if x] or list(CASES)

    results = []
    for n in names:
        fn = CASES.get(n)
        if not fn:
            print(f"[mut] 未知 case：{n}", file=sys.stderr)
            return 2
        try:
            name, red_ok, green_ok, detail = fn()
        except Exception as exc:  # noqa: BLE001 - 抽查要报原文
            name, red_ok, green_ok, detail = n, False, False, f"ERROR: {exc}"
        results.append({"case": n, "name": name, "red_ok": red_ok,
                        "green_ok": green_ok, "detail": detail})

    if a.json:
        print(json.dumps(results, ensure_ascii=False, indent=2))
    else:
        for r in results:
            print(f'  {"✓" if r["red_ok"] and r["green_ok"] else "✗"} {r["name"]} —— {r["detail"]}')

    bad = [r for r in results if not (r["red_ok"] and r["green_ok"])]
    if bad:
        print(f"[mut] SPOT-CHECK FAIL：{len(bad)}/{len(results)} 条未双分支成立", file=sys.stderr)
        return 1
    print(f"[mut] SPOT-CHECK PASS：{len(results)} 条外部坏输入均被判红、干净输入放行")
    return 0


if __name__ == "__main__":
    sys.exit(main())
