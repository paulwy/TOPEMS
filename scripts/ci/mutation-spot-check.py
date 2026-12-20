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

当前覆盖见下方 CASE_GATES（case → 被测门禁）；覆盖面由
scripts/ci/gate-selftest-coverage.py 入账（mutation_covered / mutation_missing 只降不增）。
"""

import argparse
import json
import os
import re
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
    "nav-route": "scripts/ci/check-nav-route.cjs",
    "icons": "scripts/ci/check-icons.cjs",
    "migration-txn-blocks": "scripts/ci/check-migration-txn-blocks.py",
    "route-annotation-paths": "scripts/ci/check-route-annotation-paths.py",
    "api-boundary": "scripts/ci/check-api-boundary.cjs",
    "schema-boundary": "scripts/ci/check-schema-boundary.cjs",
    "error-handling": "scripts/ci/check-error-handling.cjs",
    "nullable-mapping": "scripts/ci/check-nullable-mapping.mjs",
    "axum-layer-order": "scripts/ci/check-axum-layer-order.cjs",
    "config-sources": "scripts/ci/check-config-sources.cjs",
    "baseline-integrity": "scripts/ci/check-baseline-integrity.mjs",
    "repo-tenant-nil-bind": "scripts/ci/check-repo-tenant-nil-bind.cjs",
    "pool-direct-system-scope": "scripts/ci/check-pool-direct-system-scope.py",
    "a11y": "scripts/ci/check-a11y.cjs",
    "dependency-audit": "scripts/ci/check-dependency-audit.cjs",
    "group2-services": "scripts/ci/check-group2-services.cjs",
    "glossary": "scripts/ci/verify-glossary.cjs",
    "spec-doc-placeholder": "scripts/ci/spec-doc-placeholder-check.mjs",
    "cargo-pkg-names": "scripts/ci/check-cargo-pkg-names.py",
    "annotation-gate-consistency": "scripts/ci/check-annotation-gate-consistency.py",
}

def case_route_annotation_paths():
    """路由注解↔真实挂载：注解写成别的路径 → 必须红（[FIX]/[DRIFT]）。"""
    d = tempfile.mkdtemp(prefix="mut-routeann-")
    try:
        svc = os.path.join(d, "svc", "demo", "src")
        os.makedirs(svc, exist_ok=True)
        rs = os.path.join(svc, "routes.rs")
        live = os.path.join(d, "live.csv")
        _write(live, "method,full_path,handler\nGET,/api/demo/orders,list_orders\n")
        cmd = [sys.executable, "scripts/ci/check-route-annotation-paths.py",
               "--live-csv", live,
               "--allowlist", os.path.join(d, "none-allow.json"),
               "--placeholders", os.path.join(d, "none-ph.json")]
        env = {"GATE_ROUTE_REPO": d}

        def ann(path_expr):
            _write(rs, '#[utoipa::path(\n    path = "%s",\n    get,\n'
                       '    responses((status = 200))\n)]\n'
                       'pub async fn list_orders() {}\n' % path_expr)

        ann("/wrong/orders")
        rd = run(cmd, env)
        ann("/demo/orders")
        rc = run(cmd, env)
        return (
            "路由注解↔真实挂载：注解路径写错必须红",
            rd.returncode != 0 and "[FIX]" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_cargo_pkg_names():
    """cargo -p 包名：拿目录名当包名必须红；写真实包名放行。"""
    d = tempfile.mkdtemp(prefix="mut-cpn-")
    try:
        os.makedirs(os.path.join(d, "svc", "demo"), exist_ok=True)
        _write(os.path.join(d, "svc", "demo", "Cargo.toml"),
               '[package]\nname = "topems-demo"\n')
        os.makedirs(os.path.join(d, "scripts"), exist_ok=True)
        script = os.path.join(d, "scripts", "probe.sh")
        cmd = [sys.executable, "scripts/ci/check-cargo-pkg-names.py"]
        env = {"GATE_CPN_REPO": d}

        _write(script, "#!/usr/bin/env bash\ncargo check -p demo\n")
        rd = run(cmd, env)
        _write(script, "#!/usr/bin/env bash\ncargo check -p topems-demo\n")
        rc = run(cmd, env)
        return (
            "cargo -p 包名：目录名当包名必须红",
            rd.returncode != 0 and "demo" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_annotation_gate_consistency():
    """注解权限码 vs 真实门：注解码与 live perm 不一致 → 必须红；一致 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-annogate-")
    try:
        svc = os.path.join(d, "svc", "demo", "src")
        os.makedirs(svc, exist_ok=True)
        rs = os.path.join(svc, "routes.rs")
        live = os.path.join(d, "live.csv")
        _write(live, "method,full_path,path,handler,crate,file,line,perm\n"
                     "GET,/api/demo/orders,/orders,list_orders,demo,x.rs,1,demo:read\n")
        cmd = [sys.executable, "scripts/ci/check-annotation-gate-consistency.py",
               "--live-csv", live,
               "--baseline", os.path.join(d, "none-baseline.json"),
               "--strict"]
        env = {"GATE_ROUTE_REPO": d}

        def ann(code):
            _write(rs, '#[utoipa::path(\n    path = "/demo/orders",\n    get,\n'
                       '    security(("BearerAuth" = ["%s"])),\n'
                       '    responses((status = 200))\n)]\n'
                       'pub async fn list_orders() {}\n' % code)

        ann("demo:write")
        rd = run(cmd, env)
        ann("demo:read")
        rc = run(cmd, env)
        return (
            "注解权限码↔真实门：码不一致必须红",
            rd.returncode != 0 and "code_mismatch" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_api_boundary():
    """API 边界：前端调用路径在后端无路由 → 必须红；后端有路由 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-apib-")
    try:
        web = os.path.join(d, "apps", "web", "src")
        api = os.path.join(web, "api")
        pages = os.path.join(web, "pages")
        mes = os.path.join(d, "svc", "mes", "src")
        for x in (api, pages, mes):
            os.makedirs(x, exist_ok=True)
        allow = os.path.join(d, "allowlist.json")
        _write(allow, json.dumps({"entries": []}))
        _write(os.path.join(api, "mes.ts"),
               "export const getWidgets = () => apiClient.mes.get('/widgets');\n")
        _write(os.path.join(pages, "useWidgets.ts"),
               "import { getWidgets } from '../api/mes';\n")
        main_rs = os.path.join(mes, "main.rs")
        cmd = [NODE, "scripts/ci/check-api-boundary.cjs"]
        env = {"GATE_WEB_SRC": web, "GATE_SVC_DIR": os.path.join(d, "svc"),
               "GATE_API_BOUNDARY_ALLOWLIST": allow}

        _write(main_rs, 'let app = Router::new().route("/other", get(list));\n'
                        'let cfg = Config { api_prefix: "/api/mes" };\n')
        rd = run(cmd, env)
        _write(main_rs, 'let app = Router::new().route("/widgets", get(list));\n'
                        'let cfg = Config { api_prefix: "/api/mes" };\n')
        rc = run(cmd, env)
        return (
            "API 边界：悬空前端调用必须红",
            rd.returncode != 0 and "widgets" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_schema_boundary():
    """schema 边界：裸 sqlx 引用别的 schema → 必须红；自有 schema → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-schemab-")
    try:
        src = os.path.join(d, "svc", "demo", "src")
        os.makedirs(src, exist_ok=True)
        allow = os.path.join(d, "allowlist.json")
        _write(allow, json.dumps({"entries": {}}))
        f = os.path.join(src, "demo.rs")
        cmd = [NODE, "scripts/ci/check-schema-boundary.cjs"]
        env = {"GATE_SVC_DIR": os.path.join(d, "svc"),
               "GATE_SCHEMA_BOUNDARY_ALLOWLIST": allow}

        _write(f, 'pub fn f() { sqlx::query("SELECT id FROM other_schema.t_demo").execute(); }\n')
        rd = run(cmd, env)
        _write(f, 'pub fn f() { sqlx::query("SELECT id FROM demo.t_demo").execute(); }\n')
        rc = run(cmd, env)
        return (
            "schema 边界：跨 schema 裸引用必须红",
            rd.returncode != 0 and "other_schema" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_error_handling():
    """错误处理：format! 把原始错误拼进响应 → 必须红；TopemsError::internal → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-errh-")
    try:
        mods = os.path.join(d, "svc", "demo", "src", "modules")
        lib = os.path.join(d, "lib")
        os.makedirs(mods, exist_ok=True)
        os.makedirs(lib, exist_ok=True)
        baseline = os.path.join(d, "baseline.json")
        _write(baseline, "{}")
        f = os.path.join(mods, "mod.rs")
        cmd = [NODE, "scripts/ci/check-error-handling.cjs", "--strict"]
        env = {"GATE_SVC_DIR": os.path.join(d, "svc"), "GATE_LIB_DIR": lib,
               "GATE_ERROR_BASELINE": baseline, "GATE_REPO_ROOT": d}

        _write(f, 'pub async fn h(e: Error) -> Response { ApiResponse::error(format!("查询失败: {}", e)) }\n')
        rd = run(cmd, env)
        _write(f, 'pub async fn h(e: Error) -> Response { ApiResponse::from(TopemsError::internal("查询失败", e)) }\n')
        rc = run(cmd, env)
        return (
            "错误处理：format! 拼原始错误必须红",
            rd.returncode != 0 and "leak-internal-error" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_nullable_mapping():
    """可空映射棘轮：可空列 × 非 Option 字段 → --gate 必须红；无命中 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-nullable-")
    try:
        scanner = os.path.join(d, "fake-scanner.mjs")
        catalog = os.path.join(d, "prod_cols.psv")
        _write(catalog, "demo|t|order_date|date|t|r\n")
        cmd = [NODE, "scripts/ci/check-nullable-mapping.mjs", "--gate"]
        env = {"GATE_NULLABLE_SCANNER": scanner, "GATE_NULLABLE_CATALOG": catalog,
               "GATE_REPO_ROOT": d}

        _write(scanner,
               'console.log("medium|svc/demo/src/mut_probe.rs:42|DemoRow:order_date|'
               'demo.t.order_date|DB 列可空 × Rust 字段非 Option");\n')
        rd = run(cmd, env)
        _write(scanner, "// 无命中\n")
        rc = run(cmd, env)
        return (
            "可空映射：可空列 × 非 Option 必须红",
            rd.returncode != 0 and "new|svc/demo/src/mut_probe.rs:42" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_axum_layer_order():
    """axum 层序：tenant 写在 auth 之后（Missing Claims）→ 必须红；顺序正确 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-axum-")
    try:
        src = os.path.join(d, "svc", "demo", "src")
        os.makedirs(src, exist_ok=True)
        f = os.path.join(src, "routes.rs")
        cmd = [NODE, "scripts/ci/check-axum-layer-order.cjs", "--fail-fast", "--scan", "svc/**/*.rs"]
        env = {"GATE_REPO_ROOT": d}
        head = ('pub fn build() {\n    let router = axum::Router::new()\n'
                '        .route("/x", axum::routing::get(handler))\n')

        _write(f, head + '        .layer(axum::middleware::from_fn_with_state(state, auth_middleware))\n'
                    '        .layer(axum::middleware::from_fn_with_state(state, tenant_middleware));\n}\n')
        rd = run(cmd, env)
        _write(f, head + '        .layer(axum::middleware::from_fn_with_state(state, tenant_middleware))\n'
                    '        .layer(axum::middleware::from_fn_with_state(state, auth_middleware));\n}\n')
        rc = run(cmd, env)
        return (
            "axum 层序：tenant 在 auth 之后必须红",
            rd.returncode != 0 and "R1" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_config_sources():
    """配置真相源：ports.env 端口漂移 → 必须红（A 类）；六向一致 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-configsrc-")
    try:
        files = ["config/services.yaml", "config/ports.env", "Cargo.toml",
                 "apps/web/src/config/ports.ts", "apps/web/vite.config.ts", "apps/web/nginx.conf"]
        for rel in files:
            dst = os.path.join(d, rel)
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            shutil.copyfile(os.path.join(ROOT, rel), dst)
        cmd = [NODE, "scripts/ci/check-config-sources.cjs", "--check", "--quiet"]
        env = {"GATE_REPO_ROOT": d}
        rc = run(cmd, env)

        ports = os.path.join(d, "config", "ports.env")
        raw = open(ports, encoding="utf-8").read()
        m = re.search(r"([A-Z0-9_]+_PORT)=([0-9]+)", raw)
        if not m:
            return ("配置真相源：端口漂移必须红", False, rc.returncode == 0, "夹具里没有 *_PORT 条目")
        _write(ports, raw.replace(m.group(0), f"{m.group(1)}={int(m.group(2)) + 7}"))
        rd = run(cmd, env)
        return (
            "配置真相源：ports.env 端口漂移必须红",
            rd.returncode != 0 and "A:" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_baseline_integrity():
    """基线完整性：回填版本号 ≤ 锚点的迁移 → 必须红；现状 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-baseline-")
    try:
        bdir = os.path.join(d, "database", "baseline")
        mdir = os.path.join(d, "database", "migrations")
        os.makedirs(bdir, exist_ok=True)
        os.makedirs(mdir, exist_ok=True)
        for name in os.listdir(os.path.join(ROOT, "database", "baseline")):
            shutil.copyfile(os.path.join(ROOT, "database", "baseline", name),
                            os.path.join(bdir, name))
        for name in os.listdir(os.path.join(ROOT, "database", "migrations")):
            if name.endswith(".sql"):
                _write(os.path.join(mdir, name), "")
        run(["git", "-C", d, "init", "-q"])
        run(["git", "-C", d, "add", "-A"])
        cmd = [NODE, "scripts/ci/check-baseline-integrity.mjs", "--json"]
        env = {"GATE_REPO_ROOT": d}
        rc = run(cmd, env)

        _write(os.path.join(mdir, "20250101000000_mut_backdate.sql"), "")
        run(["git", "-C", d, "add", "-A"])
        rd = run(cmd, env)
        return (
            "基线完整性：回填版本号迁移必须红",
            rd.returncode != 0 and "新增迁移版本必须 > 锚点" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_repo_tenant_nil_bind():
    """仓库层 nil 租户绑定：bind(Uuid::nil()) → 必须红；bind(tenant_id) → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-nilbind-")
    try:
        repo = os.path.join(d, "svc", "rd", "src", "repositories")
        os.makedirs(repo, exist_ok=True)
        f = os.path.join(repo, "project_repository.rs")
        cmd = [NODE, "scripts/ci/check-repo-tenant-nil-bind.cjs"]
        env = {"GATE_REPO_ROOT": d}
        _write(f, 'let q = sqlx::query("INSERT INTO x").bind(Uuid::nil());\n')
        rd = run(cmd, env)
        _write(f, 'let q = sqlx::query("INSERT INTO x").bind(tenant_id);\n')
        rc = run(cmd, env)
        return (
            "仓库层 nil 租户绑定必须红",
            rd.returncode != 0 and "nil 租户绑定" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_pool_direct_system_scope():
    """池直连 + 系统身份：sqlx 直打 state.pool 且 TenantScope::system() → 必须红；scope_system → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-pool-")
    try:
        src = os.path.join(d, "svc", "demo", "src")
        os.makedirs(src, exist_ok=True)
        f = os.path.join(src, "q.rs")
        cmd = [sys.executable, "scripts/ci/check-pool-direct-system-scope.py"]
        env = {"GATE_REPO_ROOT": d}
        _write(f, 'async fn q(state: AppState) -> Result<(), sqlx::Error> {\n'
                 '    let s = TenantScope::system();\n'
                 '    sqlx::query("SELECT 1").fetch_all(&state.pool).await?;\n'
                 '    Ok(())\n}\n')
        rd = run(cmd, env)
        _write(f, 'async fn q(state: AppState) -> Result<(), sqlx::Error> {\n'
                 '    let mut scope = state.db.scope_system();\n'
                 '    sqlx::query("SELECT 1").fetch_all(&mut scope).await?;\n'
                 '    Ok(())\n}\n')
        rc = run(cmd, env)
        return (
            "池直连 + 系统身份必须红",
            rd.returncode != 0 and "POOL-SYSTEM" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_a11y():
    """无障碍：IconButton 缺 aria-label → --strict 必须红；带 aria-label → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-a11y-")
    try:
        pages = os.path.join(d, "pages")
        os.makedirs(pages, exist_ok=True)
        baseline = os.path.join(d, "baseline.json")
        _write(baseline, json.dumps({"total": 0, "files": {}}))
        cmd = [NODE, "scripts/ci/check-a11y.cjs", "--strict", "--json", "--baseline", baseline]
        env = {"GATE_WEB_ROOT": d}
        page = os.path.join(pages, "page.tsx")

        _write(page, "export const Page = () => (\n  <IconButton onClick={() => go()}>\n"
                     "    <Icon name=\"x\" />\n  </IconButton>\n);\n")
        rd = run(cmd, env)
        _write(page, "export const Page = () => (\n  <IconButton aria-label=\"刷新\" onClick={() => go()}>\n"
                     "    <Icon name=\"x\" />\n  </IconButton>\n);\n")
        rc = run(cmd, env)
        return (
            "无障碍：IconButton 缺 aria-label 必须红",
            rd.returncode != 0 and "page.tsx" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode} / out={(rd.stdout + rd.stderr)[:80].strip()}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_dependency_audit():
    """依赖审计：新 critical 不在 allowlist → 必须红；仅 high → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-depaudit-")
    try:
        audit = os.path.join(d, "audit.json")
        allow = os.path.join(d, "allow.json")
        _write(allow, json.dumps({"advisories": []}))
        cmd = [NODE, "scripts/ci/check-dependency-audit.cjs"]
        env = {"GATE_AUDIT_JSON": audit, "GATE_AUDIT_ALLOWLIST": allow}

        _write(audit, json.dumps({"advisories": {"2222": {"severity": "critical",
                                                          "module_name": "decompress"}},
                                  "metadata": {"vulnerabilities": {"critical": 1, "total": 1}}}))
        rd = run(cmd, env)
        _write(audit, json.dumps({"advisories": {"3333": {"severity": "high", "module_name": "x"}},
                                  "metadata": {"vulnerabilities": {"high": 1, "total": 1}}}))
        rc = run(cmd, env)
        return (
            "依赖审计：新 critical 必须红",
            rd.returncode != 0 and "BLOCKS" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_group2_services():
    """group2 服务：plugin.yaml 端口与 service_port.rs 常量漂移 → 必须红；三等一致 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-g2-")
    try:
        lib = os.path.join(d, "lib", "shared-core", "src")
        svc = os.path.join(d, "svc", "demo")
        os.makedirs(lib, exist_ok=True)
        os.makedirs(svc, exist_ok=True)
        rs = os.path.join(lib, "service_port.rs")
        _write(rs, "pub const DEMO_PORT: u16 = 9101;\n"
                   "pub const GROUP2_SERVICES: &[(&str, u16)] = &[\n    (\"demo\", DEMO_PORT),\n];\n")
        yaml = os.path.join(svc, "plugin.yaml")
        cmd = [NODE, "scripts/ci/check-group2-services.cjs"]
        env = {"GATE_REPO_ROOT": d}

        _write(yaml, "code: demo\nname: 示例\nport: 9102\n")
        rd = run(cmd, env)
        _write(yaml, "code: demo\nname: 示例\nport: 9101\n")
        rc = run(cmd, env)
        return (
            "group2 服务：端口漂移必须红",
            rd.returncode != 0 and "不一致" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_glossary():
    """术语表：把标准译法改成走样的大小写（非白名单别名）→ 必须红；标准译法 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-gloss-")
    try:
        en = os.path.join(d, "en")
        zh = os.path.join(d, "zh")
        csv_path = os.path.join(d, "glossary.csv")
        os.makedirs(en, exist_ok=True)
        os.makedirs(zh, exist_ok=True)
        _write(csv_path, "zh,en,category,notes,allowed_aliases\n待审批,Pending Approval,status,,\n")
        _write(os.path.join(zh, "demo.json"), json.dumps({"t": {"a": "待审批"}}))
        cmd = [NODE, "scripts/ci/verify-glossary.cjs", "--strict", "--json"]
        env = {"GATE_GLOSSARY_EN_DIR": en, "GATE_GLOSSARY_ZH_DIR": zh,
               "GATE_GLOSSARY_CSV": csv_path}

        _write(os.path.join(en, "demo.json"), json.dumps({"t": {"a": "Pending approval"}}))
        rd = run(cmd, env)
        _write(os.path.join(en, "demo.json"), json.dumps({"t": {"a": "Pending Approval"}}))
        rc = run(cmd, env)
        return (
            "术语表：走样译法必须红",
            rd.returncode == 1 and "total_violations" in rd.stdout,
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


def case_spec_doc_placeholder():
    """spec 文档占位：spec 里删掉占位声明的 path → 死占位必须红；path 齐全 → 放行。"""
    d = tempfile.mkdtemp(prefix="mut-specdoc-")
    try:
        svc = os.path.join(d, "svc", "demo", "src")
        api = os.path.join(d, "docs", "api")
        os.makedirs(svc, exist_ok=True)
        os.makedirs(api, exist_ok=True)
        _write(os.path.join(svc, "doc.rs"),
               '\n#[utoipa::path(get, path = "/demo/orders", responses((status = 200)))]\n'
               "fn _doc_demo_orders() {}\n")
        _write(os.path.join(api, "doc-placeholders.json"), json.dumps({
            "note": "x",
            "count": 1,
            "by_crate": {"demo": 1},
            "placeholders": [{
                "symbol": "_doc_demo_orders", "method": "GET", "path": "/demo/orders",
                "domain": "demo", "file": "svc/demo/src/doc.rs",
            }],
        }, ensure_ascii=False))
        cmd = [NODE, "scripts/ci/spec-doc-placeholder-check.mjs"]
        env = {"GATE_SPEC_REPO": d}

        _write(os.path.join(api, "openapi.json"), json.dumps({"paths": {}}))
        rd = run(cmd, env)
        _write(os.path.join(api, "openapi.json"),
               json.dumps({"paths": {"/api/demo/orders": {"get": {}}}}))
        rc = run(cmd, env)
        return (
            "spec 文档占位：死占位必须红",
            rd.returncode == 1 and "死占位" in (rd.stdout + rd.stderr),
            rc.returncode == 0,
            f"dirty rc={rd.returncode} / clean rc={rc.returncode}",
        )
    finally:
        shutil.rmtree(d, ignore_errors=True)


CASES = {
    "destructive-sql": case_destructive_sql,
    "hardcoded-passwords": case_hardcoded_passwords,
    "menu-consistency": case_menu_consistency,
    "design-tokens": case_design_tokens,
    "nav-route": case_nav_route,
    "icons": case_icons,
    "migration-txn-blocks": case_migration_txn_blocks,
    "route-annotation-paths": case_route_annotation_paths,
    "annotation-gate-consistency": case_annotation_gate_consistency,
    "api-boundary": case_api_boundary,
    "schema-boundary": case_schema_boundary,
    "error-handling": case_error_handling,
    "nullable-mapping": case_nullable_mapping,
    "axum-layer-order": case_axum_layer_order,
    "config-sources": case_config_sources,
    "baseline-integrity": case_baseline_integrity,
    "repo-tenant-nil-bind": case_repo_tenant_nil_bind,
    "pool-direct-system-scope": case_pool_direct_system_scope,
    "a11y": case_a11y,
    "dependency-audit": case_dependency_audit,
    "group2-services": case_group2_services,
    "glossary": case_glossary,
    "spec-doc-placeholder": case_spec_doc_placeholder,
    "cargo-pkg-names": case_cargo_pkg_names,
}


# ---------------------------------------------------------------- env 抽查
# 需要真实 DB 的门禁（账本里的 ENV 型）没法进 CI runner：runner 起不了库。
# 这里给一条「只在本地跑」的通道：python3 scripts/ci/mutation-spot-check.py --env
# 三个断言缺一不可：
#   1) 注入违规后 gate 必红（probe 双分支）
#   2) 干净库 gate 必绿
#   3) 显式给了不存在的 DSN，gate 必红（fail-closed：库挂了不许静默绿）

def env_case_rls_coverage(dsn):
    script = "scripts/audit-rls-coverage.py"
    probe = run([sys.executable, script, "--probe", "--dsn", dsn], timeout=240)
    gate = run([sys.executable, script, "--gate", "--no-report", "--dsn", dsn], timeout=240)
    absent = run([sys.executable, script, "--gate", "--no-report",
                  "--dsn", "dbname=topems_mut_absent"], timeout=120)
    return (
        "RLS 覆盖：注入裸奔表必红 / 干净库绿 / 无库 fail-closed",
        probe.returncode == 0 and "双分支正确" in (probe.stdout + probe.stderr),
        gate.returncode == 0 and absent.returncode != 0,
        f"probe rc={probe.returncode} / gate rc={gate.returncode} / absent rc={absent.returncode}",
    )


def env_case_legacy_schema(dsn):
    script = "scripts/audit-legacy-schema.py"
    probe = run([sys.executable, script, "--probe", "--dsn", dsn], timeout=240)
    check = run([sys.executable, script, "--check", "--dsn", dsn], timeout=240)
    absent = run([sys.executable, script, "--check",
                  "--dsn", "dbname=topems_mut_absent"], timeout=120)
    return (
        "遗留 schema：注入废弃表必红 / 干净库绿 / 无库 fail-closed",
        probe.returncode == 0 and "命中=True" in probe.stdout + probe.stderr
        and absent.returncode != 0,
        check.returncode == 0,
        f"probe rc={probe.returncode} / check rc={check.returncode} / absent rc={absent.returncode}",
    )


def env_case_status_default_conflict(dsn):
    script = "scripts/audit-status-default-conflict.py"
    probe = run([sys.executable, script, "--probe", "--dsn", dsn], timeout=240)
    check = run([sys.executable, script, "--check", "--dsn", dsn], timeout=240)
    absent = run([sys.executable, script, "--check",
                  "--dsn", "dbname=topems_mut_absent"], timeout=120)
    return (
        "状态默认值冲突：注入 DEFAULT 'zzz' 必红 / 真库绿 / 无库 fail-closed",
        probe.returncode == 0 and "命中=True" in probe.stdout + probe.stderr
        and absent.returncode != 0,
        check.returncode == 0,
        f"probe rc={probe.returncode} / check rc={check.returncode} / absent rc={absent.returncode}",
    )


def env_case_resource_read_gaps(dsn):
    script = "scripts/audit-resource-read-gaps.py"
    probe = run([sys.executable, script, "--probe", "--dsn", dsn], timeout=240)
    gate = run([sys.executable, script, "--gate", "--dsn", dsn], timeout=240)
    absent = run([sys.executable, script, "--gate",
                  "--dsn", "dbname=topems_mut_absent"], timeout=120)
    return (
        "资源读缺口：注入缺 create 的资源必红 / 干净库绿 / 无库 fail-closed",
        probe.returncode == 0 and "双分支正确" in probe.stdout + probe.stderr
        and absent.returncode != 0,
        gate.returncode == 0,
        f"probe rc={probe.returncode} / gate rc={gate.returncode} / absent rc={absent.returncode}",
    )


def env_case_migration_state(dsn):
    script = "scripts/audit_migration_state.py"
    gate = run([sys.executable, script, "--gate", "--dsn", dsn], timeout=300)
    absent = run([sys.executable, script, "--gate",
                  "--dsn", "dbname=topems_mut_absent"], timeout=120)
    # 注入：临时目录里放「同版本号但内容被改过」的一条迁移 → 未登记 checksum 漂移必红。
    # （空库注入不可用：rc=2 与「DSN 不存在」同码，构不成独立断言。）
    tmpdir = tempfile.mkdtemp(prefix="mig-mut-")
    name = "20261207190000_drop_legacy_erp_repair_tables.sql"
    try:
        with open(os.path.join(ROOT, "database", "migrations", name),
                  encoding="utf-8") as fh:
            body = fh.read()
        with open(os.path.join(tmpdir, name), "w", encoding="utf-8") as fh:
            fh.write(body + "\n-- mutation probe\n")
        injected = run([sys.executable, script, "--gate", "--dsn", dsn,
                        "--migrations-dir", tmpdir], timeout=120)
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)
    return (
        "迁移基线：注入未登记漂移必红 / 真库绿 / 无库 fail-closed",
        injected.returncode == 1 and "checksum_drift=1" in injected.stdout + injected.stderr,
        gate.returncode == 0 and absent.returncode == 2,
        f"injected rc={injected.returncode}（漂移 1） / gate rc={gate.returncode}"
        f" / absent rc={absent.returncode}",
    )


def env_case_status_dead_columns(dsn):
    del dsn  # 该脚本 DSN 固定 topems_prod
    script = "scripts/gen-status-dead-column-report.py"
    probe = run([sys.executable, script, "--probe"], timeout=300)
    check = run([sys.executable, script, "--check"], timeout=240)
    # PATH 里去掉 psql → 必须 ERROR + rc=2，不许在“没有库”时假装通过
    naked = run([sys.executable, script, "--check"], timeout=120,
                env_extra={"PATH": "/usr/bin:/bin"})
    return (
        "死列报告：改坏判定必红 / 报告与库一致必绿 / 无 psql fail-closed 必红",
        probe.returncode == 0 and "命中=True" in probe.stdout + probe.stderr
        and naked.returncode == 2 and "ERROR" in naked.stdout + naked.stderr,
        check.returncode == 0,
        f"probe rc={probe.returncode} / check rc={check.returncode} / no-psql rc={naked.returncode}",
    )


def env_case_plugin_token_enforce(dsn):
    del dsn  # 离线结构性检查，不连库
    script = "scripts/audit-plugin-token-enforce.py"
    probe = run([sys.executable, script, "--probe"], timeout=240)
    readiness = run([sys.executable, script, "--readiness"], timeout=240)
    return (
        "插件 token 强制：漏发请求头被识别 / 结构就绪必绿",
        probe.returncode == 0 and "扫描器有效" in probe.stdout + probe.stderr,
        readiness.returncode == 0,
        f"probe rc={probe.returncode} / readiness rc={readiness.returncode}",
    )


ENV_CASES = {
    "rls-coverage": (env_case_rls_coverage, "scripts/audit-rls-coverage.py"),
    "migration-state": (env_case_migration_state, "scripts/audit_migration_state.py"),
    "status-dead-columns": (env_case_status_dead_columns,
                            "scripts/gen-status-dead-column-report.py"),
    "status-legacy-schema": (env_case_legacy_schema, "scripts/audit-legacy-schema.py"),
    "status-default-conflict": (env_case_status_default_conflict,
                                "scripts/audit-status-default-conflict.py"),
    "resource-read-gaps": (env_case_resource_read_gaps,
                           "scripts/audit-resource-read-gaps.py"),
    "plugin-token-enforce": (env_case_plugin_token_enforce,
                             "scripts/audit-plugin-token-enforce.py"),
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default="", help="逗号分隔的 case 名")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--env", action="store_true",
                    help="跑需要真实 DB 的 env 抽查（默认 DSN=dbname=topems_prod）")
    ap.add_argument("--dsn", default=os.environ.get("TOPEMS_DSN", "dbname=topems_prod"))
    ap.add_argument("--env-covers-json", action="store_true",
                    help="只打印 env 抽查覆盖的门禁（供账本判定）")
    ap.add_argument("--covers-json", action="store_true",
                    help="只打印 case→门禁映射（供账本判定覆盖面）")
    a = ap.parse_args()
    if a.env_covers_json:
        print(json.dumps({"cases": sorted(ENV_CASES),
                          "gates": sorted(v[1] for v in ENV_CASES.values())},
                         ensure_ascii=False, indent=2))
        return 0
    if a.env:
        if not a.dsn:
            print("[mut] SKIP：--env 需要 --dsn 或 TOPEMS_DSN")
            return 0
        results = []
        env_names = [x for x in a.only.split(",") if x] or list(ENV_CASES)
        for n in env_names:
            if n not in ENV_CASES:
                print(f"[mut] 未知 env case：{n}", file=sys.stderr)
                return 2
            fn, _gate2 = ENV_CASES[n]
            try:
                name, red_ok, green_ok, detail = fn(a.dsn)
            except Exception as exc:  # noqa: BLE001
                name, red_ok, green_ok, detail = n, False, False, f"ERROR: {exc}"
            results.append({"case": n, "name": name, "red_ok": red_ok,
                            "green_ok": green_ok, "detail": detail})
            print(f'  {"✓" if red_ok and green_ok else "✗"} {name} —— {detail}')
        bad = [r for r in results if not (r["red_ok"] and r["green_ok"])]
        if bad:
            print(f"[mut] ENV SPOT-CHECK FAIL：{len(bad)}/{len(results)} 条未成立", file=sys.stderr)
            return 1
        print(f"[mut] ENV SPOT-CHECK PASS：{len(results)} 条 env 抽查均成立（DSN={a.dsn}）")
        return 0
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
    if not a.json:  # --json 必须是纯 JSON（供下游解析），PASS 文案只在人读模式打
        print(f"[mut] SPOT-CHECK PASS：{len(results)} 条外部坏输入均被判红、干净输入放行")
    return 0


if __name__ == "__main__":
    sys.exit(main())
