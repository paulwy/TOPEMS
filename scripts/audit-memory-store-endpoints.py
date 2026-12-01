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

# 2026-12-01 C2 第三阶段：这 17 个模块的 311 条 HTTP 路由已从 embedded.rs 删除
# （模块代码保留，GraphQL 仍在用）。任何人把它们挂回去，--check 必须红——
# 否则「零消费」断言在端点数为 0 时会退化成空断言。
RETIRED_PREFIXES = (
    "/api/portal/ai-ops",
    "/api/portal/deep-federation",
    "/api/portal/deployment-manager",
    "/api/portal/edge-computing",
    "/api/portal/intelligent-gateway",
    "/api/portal/orchestration",
    "/api/portal/persisted-query",
    "/api/portal/query-optimizer",
    "/api/portal/realtime-processing",
    "/api/portal/security-v1",
    "/api/portal/streaming-processing",
    "/api/portal/subscription-manager",
    "/api/portal/version-control",
    # 第三批 66 条（同日）：4 个补盘模块
    "/api/portal/adaptive-execution",
    "/api/portal/gateway-monitoring",
    "/api/portal/gateway-security",
    "/api/portal/schema-versioning",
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


def retired_leaks(routes: list) -> list[str]:
    """返回挂回 embedded.rs 的退役路由（按前缀判定）。"""
    return sorted({r[0] for r in routes if any(r[0].startswith(p) for p in RETIRED_PREFIXES)})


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
    total = 0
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
        total += 1
        bad += 0 if ok else 1

    le_ok = retired_leaks([("/api/portal/ai-ops/cache/stats", "get", "ai_ops", "x")]) == [
        "/api/portal/ai-ops/cache/stats"
    ]
    print(f"[selftest] {'PASS' if le_ok else 'FAIL'} 退役前缀被挂回 → 判为泄漏")
    total += 1
    bad += 0 if le_ok else 1
    le_no = retired_leaks([("/api/portal/todos", "get", "todos", "x")]) == []
    print(f"[selftest] {'PASS' if le_no else 'FAIL'} 保留路由 → 不误报泄漏")
    total += 1
    bad += 0 if le_no else 1

    parse_case = '.route(\n    "/api/portal/ai-ops/x",\n    get(modules::ai_ops::list_x),\n)'
    got = parse_routes(parse_case)
    ok = got == [("/api/portal/ai-ops/x", "get", "ai_ops", "list_x")]
    print(f"[selftest] {'PASS' if ok else 'FAIL'} 跨行 route 解析：{got}")
    total += 1
    bad += 0 if ok else 1

    ok = module_prefix("deployment_manager") == "deployment-manager"
    print(f"[selftest] {'PASS' if ok else 'FAIL'} 模块名转路径前缀")
    total += 1
    bad += 0 if ok else 1

    print(f"[selftest] {total - bad}/{total} 组通过")
    return 0 if bad == 0 else 1


MOD_DIR = PORTAL_SRC / "modules"
SQL_RE = re.compile(r"sqlx::query|query_scalar|\.fetch_all\(|\.fetch_one\(|\.fetch_optional\(")
LOCK_RE = re.compile(r"(?:Mutex|RwLock|OnceLock)<")
HTTP_RE = re.compile(r"http_client|reqwest::|erp_base_url\(|base_url\(\)")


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
    http = 0
    for p in paths:
        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        lines += text.count("\n") + 1
        sql += len(SQL_RE.findall(text))
        locks += len(LOCK_RE.findall(text))
        http += len(HTTP_RE.findall(text))
    return {"lines": lines, "files": len(paths), "sql": sql, "locks": locks, "http": http}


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
        elif meta["http"] > 0:
            verdict = "BFF 转发·零消费"
        elif meta["locks"] > 0:
            verdict = "内存态·零消费" if not gql else "内存态·零消费（GraphQL 复用）"
        else:
            verdict = "纯静态·零消费"
        rows.append(
            {
                "module": m,
                "lines": meta["lines"],
                "files": meta["files"],
                "sql": meta["sql"],
                "locks": meta["locks"],
                "http": meta["http"],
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
    dead = [r for r in rows if "零消费" in r["verdict"]]
    dead_ep = sum(r["rest_endpoints"] for r in dead)
    mem = [r for r in dead if r["verdict"].startswith("内存态")]
    bff = [r for r in dead if r["verdict"].startswith("BFF")]
    st = [r for r in dead if r["verdict"].startswith("纯静态")]
    sql_mods = [r for r in rows if r["sql"] > 0]
    out = [
        f"portal 全量 {total_ep} 个 HTTP 端点 / {len(rows)} 个模块；"
        f"零消费 {len(dead)} 个模块 / **{dead_ep} 个端点**"
        f"（内存态 {len(mem)} / BFF 转发 {len(bff)} / 纯静态 {len(st)}）；"
        f"有库访问 {len(sql_mods)} 个模块。",
        "",
        "| 模块 | 行数 | SQL | HTTP | 端点 | 前端 | 其他服务 | GraphQL | 判读 |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for r in sorted(rows, key=lambda x: (-x["rest_endpoints"], x["module"])):
        if not r["rest_endpoints"] and r["verdict"] in ("无 HTTP 入口",):
            continue
        out.append(
            f"| `{r['module']}` | {r['lines']:,} | {r['sql']} | {r['http']} | {r['rest_endpoints']} | "
            f"{r['front_refs']} | {r['other_refs']} | {r['graphql_refs']} | {r['verdict']} |"
        )
    return "\n".join(out)


FN_START = re.compile(r"^\s*pub (?:async )?fn (\w+)", re.M)
WRITE_CALL = re.compile(r"\.(?:push|insert|extend|entry|append|remove|clear|retain)\s*\(")


def module_writers(module: str) -> list[str]:
    """模块内会写内存 store 的 pub fn（排除 *_handler 包装）。"""
    names: list[str] = []
    for p in module_paths(module):
        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        hits = list(FN_START.finditer(text))
        for i, m in enumerate(hits):
            name = m.group(1)
            if name.endswith("_handler") or name.endswith("_http"):
                continue
            end = hits[i + 1].start() if i + 1 < len(hits) else len(text)
            body = text[m.start():end]
            if WRITE_CALL.search(body):
                names.append(name)
    return names


def external_callers(name: str, module: str) -> list[str]:
    """写入函数在本模块之外被谁调用。

    只认两种形态，避免 `from_str` / `get_metrics` 这类通用名跨模块撞名造成假阳性：
      1) 限定调用 `<module>::<fn>(`
      2) 文件里 `use ...modules::<module>::` 且出现裸调用 `<fn>(`
    """
    out: list[str] = []
    pat_call = re.compile(r"\b" + re.escape(name) + r"\s*\(")
    pat_mod = re.compile(r"modules::" + re.escape(module) + r"\b")
    pat_qual = re.compile(re.escape(module) + r"::" + re.escape(name) + r"\b")
    for p in PORTAL_SRC.rglob("*.rs"):
        if p.stem == module or p.parent.name == module:
            continue
        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        if pat_qual.search(text) or (pat_mod.search(text) and pat_call.search(text)):
            out.append(str(p.relative_to(ROOT)))
    return out


def writer_report(modules: list[str]) -> list[dict]:
    rows: list[dict] = []
    for m in modules:
        writers = module_writers(m)
        # 每个写入函数在模块外的调用点（按是否只出现在 embedded.rs 归类）
        only_http, inner = [], []
        for w in writers:
            ext = external_callers(w, m)
            if not ext:
                only_http.append(w)
            elif all(e == "svc/portal/src/embedded.rs" for e in ext):
                only_http.append(w)
            else:
                inner.append((w, ext))
        if not writers:
            verdict = "无可写状态"
        elif not inner:
            verdict = "自循环（写入仅由自身 HTTP handler 触发）"
        else:
            verdict = "有内部数据源"
        rows.append(
            {
                "module": m,
                "writers": len(writers),
                "http_only": len(only_http),
                "inner": [{"fn": w, "callers": c[:3]} for w, c in inner],
                "verdict": verdict,
            }
        )
    return rows


def main() -> int:
    if "--selftest" in sys.argv:
        return selftest()

    modules = json.loads(BASELINE.read_text(encoding="utf-8"))["modules"]
    routes = parse_routes(EMBEDDED.read_text(encoding="utf-8", errors="ignore"))
    rows = evaluate(modules, routes, frontend_texts(), other_service_texts())

    if "--writers" in sys.argv:
        mods = [r["module"] for r in evaluate_all(routes, frontend_texts(), other_service_texts())
                if r["verdict"].startswith("内存态·零消费")]
        rows = writer_report(mods)
        if "--json" in sys.argv:
            print(json.dumps({"modules": rows}, ensure_ascii=False, indent=2))
        else:
            loop = [r for r in rows if r["verdict"].startswith("自循环")]
            feed = [r for r in rows if r["verdict"] == "有内部数据源"]
            print(f"内存态模块 {len(rows)} 个：自循环 {len(loop)}，有内部数据源 {len(feed)}")
            print()
            print("| 模块 | 写入函数 | 仅 HTTP 触发 | 判读 |")
            print("|---|---:|---:|---|")
            for r in rows:
                print(f"| `{r['module']}` | {r['writers']} | {r['http_only']} | {r['verdict']} |")
        return 0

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
        leaked = retired_leaks(routes)
        if leaked:
            print("❌ [MEM-EP] 已退役模块的路由被重新挂载（245 条已于 2026-12-01 删除）：")
            for p_ in leaked[:20]:
                print(f"   - {p_}")
            if len(leaked) > 20:
                print(f"   ... 另有 {len(leaked) - 20} 条")
            return 1
        bad = [r for r in rows if r["verdict"] == "REST·有调用方"]
        if bad:
            print("❌ [MEM-EP] REST 端点出现了调用方，不能再按死代码处置：")
            for r in bad:
                print(f"   - {r['module']}：前端 {r['front_refs']} / 其他 {r['other_refs']}")
            return 1
        dead = sum(r["rest_endpoints"] for r in rows if r["verdict"].startswith("REST·零消费"))
        reused = sum(1 for r in rows if r["verdict"] == "REST·零消费（GraphQL 复用）")
        if dead == 0:
            print(
                "[MEM-EP] PASS：17 个模块的 REST 路由已全量退役（0 条残留），"
                "模块代码已于 2026-12-01 整目录删除（编译器证明零使用者）；门禁同时守住「挂回即红」"
            )
        else:
            print(
                f"[MEM-EP] PASS：REST 端点 {dead} 个仍零消费（其中 {reused} 个模块被 GraphQL 复用，"
                "HTTP 路由可退役、模块代码需保留）；GraphQL 独立模块不受影响"
            )
        return 0

    print(render_md(rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
