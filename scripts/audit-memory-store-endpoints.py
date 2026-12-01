#!/usr/bin/env python3
"""内存态 portal 模块的端点盘点（C2 退役证据的第二步）。

第一步（scripts/audit-portal-memory-store.py）证明了 19 个模块、30,807 行、
72 把锁、**0 条 SQL**——它们不是「读了别处的表」，而是根本没读表。
本脚本回答下一个问题：这 19 个模块对外挂了什么端点、有没有人调。

判读分两类：

- **REST 模块**：在 `svc/portal/src/embedded.rs` 里注册 `.route("/api/portal/<模块>/...")`。
  这类端点的消费方只有三种可能：前端（apps/*/src）、其他服务（Rust/脚本）、
  OpenAPI 生成物（不算消费方）。三者都没有，就是死端点。
- **GraphQL 模块**（`graphql_*`）：不挂 REST 路由，而是被 `graphql_mutation_*.rs` /
  `graphql_schema_builder.rs` 引用，活在 `/api/portal/graphql` 这个 BFF 端点里。
  前端确实调它，所以这类模块**不能**按死代码处置。

用法：
  python3 scripts/audit-memory-store-endpoints.py            # markdown 表
  python3 scripts/audit-memory-store-endpoints.py --json     # 机器可读
  python3 scripts/audit-memory-store-endpoints.py --check    # 断言 REST 端点仍零消费
  python3 scripts/audit-memory-store-endpoints.py --selftest # 解析与判读的自证
  python3 scripts/audit-memory-store-endpoints.py --all      # portal 全部路由（含非内存态模块）
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "scripts/ci/portal-memory-store-baseline.json"
EMBEDDED = ROOT / "svc/portal/src/embedded.rs"
PORTAL_SRC = ROOT / "svc/portal/src"

ROUTE_RE = re.compile(
    r'\.route\(\s*"([^"]+)"\s*,\s*(get|post|put|delete|patch|options|head)'
    r'\(\s*(?:move\s*\|\||move\s*)?modules::(\w+)::(\w+)',
    re.S,
)

# 前端真源码；排除 node_modules 与生成物（openapi.d.ts 只是类型投影，不是消费）
FRONT_SKIP = ("node_modules", "/dist/", "/storybook-static/", "generated/")


def module_prefix(module: str) -> str:
    """ai_ops -> ai-ops（REST 路径用连字符）。"""
    return module.replace("_", "-")


def parse_routes(text: str) -> list[tuple[str, str, str, str]]:
    return ROUTE_RE.findall(text)


def frontend_texts() -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    for app in (ROOT / "apps").glob("*"):
        src = app / "src"
        if not src.is_dir():
            continue
        for p in src.rglob("*"):
            if p.suffix not in (".ts", ".tsx", ".vue", ".js"):
                continue
            sp = str(p)
            if any(s in sp for s in FRONT_SKIP):
                continue
            try:
                out.append((str(p.relative_to(ROOT)), p.read_text(encoding="utf-8", errors="ignore")))
            except OSError:
                continue
    return out


def other_service_texts() -> list[tuple[str, str]]:
    """非前端、非 portal 自身的 Rust/脚本/配置。"""
    out: list[tuple[str, str]] = []
    for base in ("svc", "lib", "scripts", "deploy", "ops"):
        d = ROOT / base
        if not d.is_dir():
            continue
        for p in d.rglob("*"):
            if p.suffix not in (".rs", ".sh", ".yml", ".yaml", ".toml", ".conf"):
                continue
            sp = str(p)
            if "/target/" in sp or "node_modules" in sp:
                continue
            if sp.startswith(str(PORTAL_SRC)):
                continue  # portal 自身（含 embedded.rs 注册点与模块内注释）
            try:
                out.append((str(p.relative_to(ROOT)), p.read_text(encoding="utf-8", errors="ignore")))
            except OSError:
                continue
    return out


def graphql_refs(module: str) -> list[str]:
    """被 graphql_*.rs 引用 = 活在 GraphQL schema 里。"""
    hits: list[str] = []
    for p in PORTAL_SRC.joinpath("modules").glob("graphql_*.rs"):
        if p.stem == module:
            continue
        try:
            if f"modules::{module}::" in p.read_text(encoding="utf-8", errors="ignore"):
                hits.append(str(p.relative_to(ROOT)))
        except OSError:
            continue
    return hits


def evaluate(modules: dict, routes: list, front: list, others: list) -> list[dict]:
    rows: list[dict] = []
    for m, meta in sorted(modules.items()):
        eps = [r for r in routes if r[2] == m]
        prefix = f"/portal/{module_prefix(m)}/"
        fhits = [f for f, t in front if prefix in t]
        ohits = [f for f, t in others if prefix in t]
        gql = graphql_refs(m)
        if eps and (fhits or ohits):
            verdict = "REST·有调用方"
        elif eps and gql:
            # HTTP 路由零消费，但模块函数被 GraphQL resolver 复用 —— 模块代码不能当死代码删
            verdict = "REST·零消费（GraphQL 复用）"
        elif eps:
            verdict = "REST·零消费"
        elif gql:
            verdict = "GraphQL·活"
        else:
            verdict = "无外部入口"
        rows.append(
            {
                "module": m,
                "lines": meta["lines"],
                "locks": meta["locks"],
                "rest_endpoints": len(eps),
                "front_refs": len(fhits),
                "other_refs": len(ohits),
                "graphql_refs": len(gql),
                "verdict": verdict,
                "paths": sorted({r[0] for r in eps}),
            }
        )
    return rows


def render_md(rows: list[dict]) -> str:
    total_ep = sum(r["rest_endpoints"] for r in rows)
    dead = [r for r in rows if r["verdict"].startswith("REST·零消费")]
    live_gql = [r for r in rows if r["verdict"] == "GraphQL·活"]
    lines = [
        f"19 个模块合计 **{sum(r['lines'] for r in rows):,} 行**、**{sum(r['locks'] for r in rows)} 把锁**、"
        f"**{total_ep} 个 REST 端点**；其中 REST·零消费 {len(dead)} 个模块 / "
        f"{sum(r['rest_endpoints'] for r in dead)} 个端点，GraphQL·活 {len(live_gql)} 个模块。",
        "",
        "| 模块 | 行数 | 锁 | REST 端点 | 前端引用 | 其他服务引用 | GraphQL 引用 | 判读 |",
        "|---|---:|---:|---:|---:|---:|---:|---|",
    ]
    for r in rows:
        lines.append(
            f"| `{r['module']}` | {r['lines']:,} | {r['locks']} | {r['rest_endpoints']} | "
            f"{r['front_refs']} | {r['other_refs']} | {r['graphql_refs']} | {r['verdict']} |"
        )
    return "\n".join(lines)


def selftest() -> int:
    bad = 0
    cases = [
        (
            "REST 端点有前端引用 → 不能按死代码处置",
            {"m": {"lines": 10, "locks": 1}},
            [("/api/portal/m/x", "get", "m", "x")],
            [("apps/web/src/a.ts", "fetch('/portal/m/x')")],
            [],
            "REST·有调用方",
        ),
        (
            "REST 端点无任何调用方 → 死端点",
            {"m": {"lines": 10, "locks": 1}},
            [("/api/portal/m/x", "get", "m", "x")],
            [],
            [],
            "REST·零消费",
        ),
        (
            "无 REST 路由且无 GraphQL 引用 → 无外部入口",
            {"graphql_x": {"lines": 10, "locks": 1}},
            [],
            [],
            [],
            "无外部入口",
        ),
    ]
    # 第三例的 graphql 引用无法在合成文件里造，改为直接断言「无 REST + 无 GraphQL = 无外部入口」
    for desc, mods, routes, front, others, expect in cases:
        got = evaluate(mods, routes, front, others)[0]["verdict"]
        ok = got == expect
        print(f"[selftest] {'PASS' if ok else 'FAIL'} {desc}：期望 {expect}，实际 {got}")
        bad += 0 if ok else 1

    parse_case = '.route(\n    "/api/portal/ai-ops/x",\n    get(modules::ai_ops::list_x),\n)'
    got = parse_routes(parse_case)
    ok = got == [("/api/portal/ai-ops/x", "get", "ai_ops", "list_x")]
    print(f"[selftest] {'PASS' if ok else 'FAIL'} 跨行 route 解析：{got}")
    bad += 0 if ok else 1

    ok = module_prefix("deployment_manager") == "deployment-manager"
    print(f"[selftest] {'PASS' if ok else 'FAIL'} 模块名转路径前缀")
    bad += 0 if ok else 1

    print(f"[selftest] {5 - bad}/5 组通过")
    return 0 if bad == 0 else 1


MOD_DIR = PORTAL_SRC / "modules"
SQL_RE = re.compile(r"sqlx::query|query_scalar|\.fetch_all\(|\.fetch_one\(|\.fetch_optional\(")
LOCK_RE = re.compile(r"(?:Mutex|RwLock)<")


def module_paths(module: str) -> list[Path]:
    f = MOD_DIR / f"{module}.rs"
    if f.is_file():
        return [f]
    d = MOD_DIR / module
    if d.is_dir():
        return sorted(d.rglob("*.rs"))
    return []


def module_metrics(module: str) -> dict:
    paths = module_paths(module)
    lines = 0
    sql = 0
    locks = 0
    for p in paths:
        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        lines += text.count("\n") + 1
        sql += len(SQL_RE.findall(text))
        locks += len(LOCK_RE.findall(text))
    return {"lines": lines, "files": len(paths), "sql": sql, "locks": locks}


def collect_all_modules(routes: list) -> list[str]:
    mods = {r[2] for r in routes}
    for f in MOD_DIR.glob("*.rs"):
        if f.stem not in ("mod",):
            mods.add(f.stem)
    for d in MOD_DIR.iterdir():
        if d.is_dir():
            mods.add(d.name)
    return sorted(mods)


def evaluate_all(routes: list, front: list, others: list) -> list[dict]:
    rows: list[dict] = []
    for m in collect_all_modules(routes):
        meta = module_metrics(m)
        eps = [r for r in routes if r[2] == m]
        prefix = f"/portal/{module_prefix(m)}/"
        fhits = [f for f, t in front if prefix in t]
        ohits = [f for f, t in others if prefix in t]
        gql = graphql_refs(m)
        if meta["sql"] > 0:
            verdict = "有库访问"
        elif not eps:
            verdict = "GraphQL·活" if gql else "无 HTTP 入口"
        elif fhits or ohits:
            verdict = "有调用方"
        else:
            verdict = "内存态·零消费" if not gql else "内存态·零消费（GraphQL 复用）"
        rows.append(
            {
                "module": m,
                "lines": meta["lines"],
                "files": meta["files"],
                "sql": meta["sql"],
                "locks": meta["locks"],
                "rest_endpoints": len(eps),
                "front_refs": len(fhits),
                "other_refs": len(ohits),
                "graphql_refs": len(gql),
                "verdict": verdict,
            }
        )
    return rows


def render_all_md(rows: list[dict]) -> str:
    total_ep = sum(r["rest_endpoints"] for r in rows)
    dead = [r for r in rows if r["verdict"].startswith("内存态·零消费")]
    dead_ep = sum(r["rest_endpoints"] for r in dead)
    sql_mods = [r for r in rows if r["sql"] > 0]
    out = [
        f"portal 全量 {total_ep} 个 HTTP 端点 / {len(rows)} 个模块；"
        f"内存态·零消费 {len(dead)} 个模块 / **{dead_ep} 个端点**；"
        f"有库访问 {len(sql_mods)} 个模块。",
        "",
        "| 模块 | 行数 | SQL | 端点 | 前端 | 其他服务 | GraphQL | 判读 |",
        "|---|---:|---:|---:|---:|---:|---:|---|",
    ]
    for r in sorted(rows, key=lambda x: (-x["rest_endpoints"], x["module"])):
        if not r["rest_endpoints"] and r["verdict"] in ("无 HTTP 入口",):
            continue
        out.append(
            f"| `{r['module']}` | {r['lines']:,} | {r['sql']} | {r['rest_endpoints']} | "
            f"{r['front_refs']} | {r['other_refs']} | {r['graphql_refs']} | {r['verdict']} |"
        )
    return "\n".join(out)


def main() -> int:
    if "--selftest" in sys.argv:
        return selftest()

    modules = json.loads(BASELINE.read_text(encoding="utf-8"))["modules"]
    routes = parse_routes(EMBEDDED.read_text(encoding="utf-8", errors="ignore"))
    rows = evaluate(modules, routes, frontend_texts(), other_service_texts())

    if "--all" in sys.argv:
        all_rows = evaluate_all(routes, frontend_texts(), other_service_texts())
        if "--json" in sys.argv:
            print(json.dumps({"modules": all_rows}, ensure_ascii=False, indent=2))
        else:
            print(render_all_md(all_rows))
        return 0

    if "--json" in sys.argv:
        print(json.dumps({"modules": rows}, ensure_ascii=False, indent=2))
        return 0

    if "--check" in sys.argv:
        bad = [r for r in rows if r["verdict"] == "REST·有调用方"]
        if bad:
            print("❌ [MEM-EP] REST 端点出现了调用方，不能再按死代码处置：")
            for r in bad:
                print(f"   - {r['module']}：前端 {r['front_refs']} / 其他 {r['other_refs']}")
            return 1
        dead = sum(r["rest_endpoints"] for r in rows if r["verdict"].startswith("REST·零消费"))
        reused = sum(1 for r in rows if r["verdict"] == "REST·零消费（GraphQL 复用）")
        print(
            f"[MEM-EP] PASS：REST 端点 {dead} 个仍零消费（其中 {reused} 个模块被 GraphQL 复用，"
            "HTTP 路由可退役、模块代码需保留）；GraphQL 独立模块不受影响"
        )
        return 0

    print(render_md(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
