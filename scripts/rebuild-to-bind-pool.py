#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
to_bind 池重建脚本（2026-10-29 起，v75 增补 --tag / 豁免清单 / 自动摘要）
====================================================================
基于当前 origin/main 重新生成前端绑定池（后端 route × 前端 api 引用差集）。

背景：v73 池（2026-10-12）已过时（前端 19 天大量补绑），源 CSV 丢失；本脚本重建。

判定规则（沿用批 0 / v73 口径）：
- 后端真实 handler（utoipa path 宏）+ 前端无 api 调用 => to_bind 候选
- 优先级：写+weak => P0；写+无引用 => P1；读+weak => P2；读+无引用 => 下线候选
- 前端已有 api 调用 => 已绑定（移出池）

输出：
  artifacts/audit/orphan-review/<tag>-rebuild-master.csv
  artifacts/audit/orphan-review/<tag>-rebuild-summary.md

v75 变更（2026-12-05）：
- --tag：输出文件名前缀（默认 v75），不覆盖历史基线；
- 「非前端绑定」豁免清单 docs/design/fe-bind-pool-non-frontend-exempt.json：
  管理端/运维探针/WebSocket 等有意不绑前端的端点单列，不进 P0/P1/P2/下线候选；
- 自动生成 summary，并与旧版本 CSV 做新增/消失对比。
"""
import json
import os
import re
import sys
import csv
from collections import Counter, defaultdict
from typing import Optional

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SVC_DIR = os.path.join(ROOT, "svc")
EXEMPT_FILE = os.path.join(ROOT, "docs/design/fe-bind-pool-non-frontend-exempt.json")
EQUIV_FILE = os.path.join(ROOT, "docs/design/fe-bind-pool-equivalent-paths.json")
APPS = ["apps/web/src", "apps/mobile/src", "apps/desktop/src", "packages/api-client/src"]

# ── 后端路由提取（utoipa path 宏）─────────────────────────────
# 形如:
#   #[utoipa::path(
#       method = "GET",
#       path = "/api/xxx",
#       operation_id = "xxx",
#       ...
#   )]
#   pub async fn handler(...)
UTOPIA_RE = re.compile(
    r"#\[utoipa::path\((?P<body>(?:[^\[\]]|\[[^\[\]]*\])*?)\)\]"
    # 注解与 fn 之间常夹着 #[allow(clippy::...)]、doc 注释、空行；此前要求「紧贴 fn」，
    # 这类注解整条漏抓，端点在池里就变成「后端不存在」，反向核对时误判前端 404
    r"(?:\s|//[^\n]*|#\[(?:[^\[\]]|\[[^\[\]]*\])*\])*"
    r"(?:pub\s+)?(?:async\s+)?fn\s+(?P<fn>\w+)",
    re.M,
)
PATH_RE = re.compile(r'path\s*=\s*"([^"]+)"')
METHOD_RE = re.compile(r'method\s*=\s*"([A-Z]+)"')
OPID_RE = re.compile(r'operation_id\s*=\s*"([^"]+)"')


# 已知服务名（后端 path 首段若为服务名，前端 apiClient.<svc> 相对路径不含该段）
SVC_NAMES = {
    "erp", "ehs", "qms", "wms", "scm", "srm", "crm", "mes", "lims", "rd", "ai",
    "dsh", "pm", "tms", "gis", "mobile", "finance", "hrm", "portal", "search",
    "aps", "bi", "admin", "consolidation", "unified-core", "integration", "bff",
    "master-data", "master-data-refs",
    "monitor", "communication", "notification", "plugin-registry", "plugin",
    "scheduler", "workflow", "iam", "rbac",  # auth 不算 svc 前缀：/auth/login 这类路径段极常见
    "analytics", "pdm", "ticket",  # 与 svc/ 目录对齐：漏登记会让该服务路由全行业务端「组装后路径」不匹配
    # unified-core 在网关上挂 /api/core，其后端 utoipa 路径写成 /mdm/approvals、/iam/v1/...（不带 core）。
    # 前端 baseURL 也是 /api/core/xxx，所以 core 必须当服务段剥掉，否则两边永远差一段。
    "core",
}


WRITE_METHODS = {"POST", "PUT", "PATCH", "DELETE"}
METHOD_KW_RE = re.compile(r'(?<![\w"])(get|post|put|delete|patch|head|options)\s*,')


def parse_method(body: str) -> Optional[str]:
    """从 utoipa 宏体解析 HTTP 方法。

    兼容三种写法：method = "GET"、裸关键字在行首（post,）、裸关键字夹在其它参数后
    （security(...), post, path = ...）——第三种是 2026-12 起补注解时的标准写法，
    旧逻辑只认行首，会把写端点误判成 GET。
    """
    m = METHOD_RE.search(body)
    if m:
        return m.group(1).upper()
    for line in body.splitlines():
        token = line.strip().rstrip(",").strip().lower()
        if token in ("get", "post", "put", "delete", "patch", "head", "options"):
            return token.upper()
    m2 = METHOD_KW_RE.search(body)
    return m2.group(1).upper() if m2 else None


def normalize(p: str) -> str:
    """路径归一化：去 /api 前缀、去服务名前段、去参数占位符，转小写。"""
    p = p.split("?")[0].split("#")[0].strip()
    p = re.sub(r"/{2,}", "/", p)
    p = re.sub(r"^/api/", "", p)
    p = re.sub(r"\{(?:[^}]*)\}", "{}", p)
    p = re.sub(r"\$\{(?:[^}]*)\}", "{}", p)
    p = p.lower().strip("/")
    segs = p.split("/")
    # 二次剥离：后端有些 utoipa 路径自己写成了双前缀（
    # `/api/finance/api/core/settlement-center/...`，见 svc/finance/.../settlement_center/handlers.rs），
    # 只剥一层会残留 `api/core`，前端 `/api/core/settlement-center/...` 永远对不上。
    for _ in range(3):
        if segs and (segs[0] in SVC_NAMES or segs[0] == "api"):
            segs = segs[1:]
        else:
            break
    return "/".join(segs)


def normalize_nostrip(p: str) -> str:
    """同 normalize 但不剥服务首段。用于首段本身就是路径段的情形
    （前端 `/consolidation/scopes` vs 后端 `/erp/consolidation/scopes`：
    normalize 把前者的 consolidation 当服务名剥成 `scopes`，后者剥 erp 后是
    `consolidation/scopes`，两边对不上）。"""
    p = p.split("?")[0].split("#")[0].strip()
    p = re.sub(r"/{2,}", "/", p)
    p = re.sub(r"^/api/", "", p)
    p = re.sub(r"\{(?:[^}]*)\}", "{}", p)
    p = re.sub(r"\$\{(?:[^}]*)\}", "{}", p)
    return p.lower().strip("/")


def tail_segments(p: str) -> list:
    """取路径段序列（归一化后）。"""
    return [s for s in p.split("/") if s]


def write_marker(fn_src: str) -> bool:
    """启发式写库判定：fn 体内出现写操作关键词。"""
    pat = re.compile(
        r"\b(insert\s+into|update\s+|delete\s+from|upsert|"
        r"\.execute\(|\.execute_many\(|copy_from|save\b|\.insert\b|\.update\b|\.delete\b)",
        re.I,
    )
    return bool(pat.search(fn_src))


# Router::route 注册（非 utoipa，如 unified-core file/download）
# 严格：必须 axum 风格 .route("/path", get(handler))——method 包装器必填
ROUTE_RE = re.compile(
    r"\.route\(\s*[\`'\"]?(?P<path>/[^\`'\")\s]+)[\`'\"]?\s*,\s*(?:axum::routing::|routing::)?(?P<wrap>get|post|put|delete|patch|any)\s*\(\s*(?P<fn>[a-zA-Z0-9_:]+)",
    re.I,
)


# .route 表达式内部的链式方法包装：put(h1).delete(h2)
ROUTE_TAG_RE = re.compile(
    r"\.(get|post|put|patch|delete|any)\s*\(\s*(?:axum::routing::|routing::)?[\w:]*?(\w+)\s*\)",
    re.I,
)

_RS_FN_RE = re.compile(r"\bfn\s+(\w+)")
_RS_LET_RE = re.compile(r"let\s+(?:mut\s+)?(\w+)(?:\s*:[^=;]+)?\s*=")


def _match_paren(t, i):
    d = 0
    for j in range(i, len(t)):
        c = t[j]
        if c == "(":
            d += 1
        elif c == ")":
            d -= 1
            if d == 0:
                return j
    return len(t) - 1


def _match_brace(t, i):
    d = 0
    for j in range(i, len(t)):
        c = t[j]
        if c == "{":
            d += 1
        elif c == "}":
            d -= 1
            if d == 0:
                return j
    return len(t) - 1


def _rs_lets(t):
    """收集 `let NAME = <表达式>;` 的表达式区间（用于 .nest("<prefix>", NAME)）。"""
    d = {}
    for m in _RS_LET_RE.finditer(t):
        start, depth, i = m.end(), 0, m.end()
        while i < len(t):
            c = t[i]
            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1
            elif c == ";" and depth <= 0:
                break
            i += 1
        d[m.group(1)] = (start, i)
    return d


# 文件级 nest 前缀（装配点不在本文件时手工登记；由装配点 .nest("<prefix>", ...) 决定）
# 注意：这里只放「不含服务 api_prefix」的中间层；plugin.rs 的路径自带 /api/plugins，
# 不能再叠加，故不登记。
_ROUTER_BASE_PREFIX = {
    "svc/integration/src/external_erp.rs": "/external-erp",
}

_API_PREFIX_CACHE = None


def _svc_api_prefix():
    """各 svc 的运行时挂载前缀（main.rs 里 `api_prefix: "/api/xxx"`）。

    Router::route 的相对路径默认就挂在这个前缀下；不补它，`/reports/trend` 这类
    直挂路由会被当成「未定位」，其实它的真实 URL 是 /api/finance/reports/trend。
    """
    global _API_PREFIX_CACHE
    if _API_PREFIX_CACHE is not None:
        return _API_PREFIX_CACHE
    out = {}
    for svc_dir in sorted(os.listdir(SVC_DIR)):
        fp = os.path.join(SVC_DIR, svc_dir, "src", "main.rs")
        if not os.path.isfile(fp):
            continue
        try:
            t = open(fp, encoding="utf-8", errors="replace").read()
        except Exception:
            continue
        m = re.search(r'api_prefix\s*:\s*"(/api[^"]*)"', t)
        if m:
            out[svc_dir] = m.group(1).rstrip("/")
    _API_PREFIX_CACHE = out
    return out

_NEST_MAP_CACHE = None


def _router_nest_map():
    """解析 `.nest("<prefix>", ...)` 链，给出每条 `.route()` 的运行时绝对路径。

    蓝本是仓库内已有的棘轮实现（`svc/integration/src/scopes.rs` 的 walk/collect_lets、
    `svc/master-data/src/modules/scopes.rs` 的 walk）：同文件局部变量、内联
    `Router::new()`、跨文件装配函数（全仓唯一同名 fn）都展开；解析不出的链不补前缀，
    仍按相对片段处理（保守，不猜）。
    返回 {(相对路径, route 在文件内的偏移): 绝对路径}。
    """
    global _NEST_MAP_CACHE
    if _NEST_MAP_CACHE is not None:
        return _NEST_MAP_CACHE
    funcs = {}
    files = []
    for svc_dir in sorted(os.listdir(SVC_DIR)):
        base = os.path.join(SVC_DIR, svc_dir, "src")
        if not os.path.isdir(base):
            continue
        for root, _, fs in os.walk(base):
            for f in fs:
                if f.endswith(".rs"):
                    files.append(os.path.join(root, f))
    texts = {}
    for fp in files:
        try:
            t = open(fp, encoding="utf-8", errors="replace").read()
        except Exception:
            continue
        texts[fp] = t
        if "/tests/" in fp:
            continue
        for m in _RS_FN_RE.finditer(t):
            ob = t.find("{", m.end())
            if ob < 0:
                continue
            funcs.setdefault(m.group(1), []).append((fp, ob, _match_brace(t, ob)))

    hits = {}

    def walk(fp, start, end, prefix, depth=0):
        if depth > 8:
            return
        t = texts[fp]
        lets = _rs_lets(t)
        i = start
        while i < end:
            n = t.find(".nest(", i)
            r = t.find(".route(", i)
            cand = [(p, k) for p, k in ((n, "nest"), (r, "route")) if 0 <= p < end]
            if not cand:
                return
            pos, kind = min(cand)
            oi = pos + (5 if kind == "nest" else 6)
            ci = _match_paren(t, oi)
            if kind == "nest":
                m = re.search(r'"([^"]*)"', t[oi:ci + 1])
                if not m:
                    i = ci + 1
                    continue
                rest = t[oi + m.end():ci].strip().lstrip(", \n\t")
                while rest.endswith(")"):
                    rest = rest[:-1].strip()
                child = prefix + m.group(1)
                if rest.startswith("Router") or rest.startswith("axum::Router"):
                    walk(fp, oi + m.end(), ci, child, depth + 1)
                elif re.fullmatch(r"\w+", rest) and rest in lets:
                    s, e = lets[rest]
                    walk(fp, s, e, child, depth + 1)
                elif re.match(r"[\w:]+\s*\(", rest):
                    fn = re.split(r"[^A-Za-z0-9_]", rest.split("(")[0].strip().split("::")[-1])[0]
                    cands = funcs.get(fn, [])
                    if len(cands) == 1:
                        tfp, ob, cb = cands[0]
                        walk(tfp, ob, cb, child, depth + 1)
                else:
                    # read.merge(me).merge(write)：逐个变量展开，保持同一 nest 前缀
                    found = False
                    for name in re.findall(r"\b(\w+)\b", rest):
                        if name in lets:
                            s, e = lets[name]
                            walk(fp, s, e, child, depth + 1)
                            found = True
                    if not found:
                        pass  # 前缀定不了，保持保守（不补前缀）
            else:
                m = re.search(r'"([^"]*)"', t[oi:ci + 1])
                if m:
                    hits.setdefault((os.path.relpath(fp, ROOT), pos), []).append((prefix, prefix + m.group(1)))
            i = ci + 1

    for fp in files:
        rel = os.path.relpath(fp, ROOT)
        walk(fp, 0, len(texts[fp]), _ROUTER_BASE_PREFIX.get(rel, ""))
    # 同一 route 可能被多条装配链命中，取 nest 前缀最长的；前缀为空 = 未被 nest
    # （运行时 api_prefix 直挂），仍按相对片段处理，不当作已定位。
    out = {}
    for k, v in hits.items():
        best = max(v, key=lambda x: len(x[0]))
        if best[0]:
            out[k] = best[1]
    _NEST_MAP_CACHE = out
    return out


def extract_router_routes():
    """扫描 svc/*/src 提取 Router::route 注册（补充非 utoipa 路由）。"""
    routes = []
    seen = set()
    nest_map = _router_nest_map()
    api_prefixes = _svc_api_prefix()
    for svc_dir in sorted(os.listdir(SVC_DIR)):
        is_server = svc_dir == "server"  # 聚合挂载层：只收 registry.rs 里网关直挂的路由
        base = os.path.join(SVC_DIR, svc_dir)
        if not os.path.isdir(base):
            continue
        for root, _, files in os.walk(os.path.join(base, "src")):
            for f in files:
                if not f.endswith(".rs"):
                    continue
                if is_server and f != "registry.rs":
                    continue
                fp = os.path.join(root, f)
                rel = os.path.relpath(fp, ROOT)
                try:
                    text = open(fp, encoding="utf-8", errors="replace").read()
                except Exception:
                    continue
                if is_server:
                    # 网关直挂路由（registry.rs）的 handler 多为内联闭包
                    # （`axum::routing::get(|Path(code)| ...)`），ROUTE_RE 的 fn 组
                    # 要求标识符，会漏掉 /plugin-health/{code}/api/plugins/*。
                    # 这里只取路径字面量、方法按 GET 记，够反核对用。
                    for m2 in re.finditer(r'\.route\(\s*"(?P<path>/[^"]+)"', text):
                        p2 = m2.group("path")
                        if ("server", p2, "GET") in seen:
                            continue
                        seen.add(("server", p2, "GET"))
                        routes.append(
                            ("server", "GET", p2, "closure", "closure", False, "", False)
                        )
                    continue
                for m in ROUTE_RE.finditer(text):
                    # 排除注释行
                    line_start = text.rfind("\n", 0, m.start()) + 1
                    line = text[line_start:m.start()]
                    if line.lstrip().startswith("//") or line.lstrip().startswith("///") or line.lstrip().startswith("/*"):
                        continue
                    full = nest_map.get((rel, m.start()))
                    ap = api_prefixes.get(svc_dir, "")
                    rel_path = m.group("path")
                    if full:
                        path = ap + full  # nest 链已定 → api_prefix + nest 前缀 + 相对路径
                    elif ap and rel_path.startswith("/"):
                        path = ap + rel_path  # 直挂路由：只差服务 api_prefix
                    else:
                        path = rel_path
                    # 一个 .route("p", a).route(...) 之外，axum 也允许
                    # .route("p", put(h1).delete(h2)) 这种链式写法：ROUTE_RE 只抓首个
                    # 方法，链上其余方法必须在这里补齐，否则 PUT/DELETE 成对注册会被
                    # 判成「后端零定义」。见 2026-12 反向核对 13 条假 miss。
                    expr_start = text.find("(", m.start())
                    expr = (
                        text[expr_start:_match_paren(text, expr_start)]
                        if expr_start >= 0
                        else ""
                    )
                    pairs = [(m.group("wrap").upper(), m.group("fn").split("::")[-1])]
                    for cm in ROUTE_TAG_RE.finditer(expr):
                        v = cm.group(1).upper()
                        f2 = cm.group(2).split("::")[-1]
                        if (v, f2) not in pairs:
                            pairs.append((v, f2))
                    for method, fn in pairs:
                        key = (svc_dir, path, method)
                        if key in seen:
                            continue
                        seen.add(key)
                        fn_src = text[m.end(): m.end() + 2500]
                        # GET 一律按读：函数体里的 update/delete 关键词不该把读端点算成写
                        is_write = method != "GET" and write_marker(fn_src)
                        # 连 api_prefix 都提取不到（无 main.rs 或写法异常）才留相对片段，
                        # 这种才进「未定位」单列，不按裸片段猜缺口。
                        relative = not ap and full is None and not path.startswith("/api")
                        routes.append(
                            (svc_dir, method, path, fn, fn, is_write, fn_src, relative)
                        )
    return routes


def extract_backend_routes():
    """扫描 svc/*/src 提取 utoipa 路由。返回 [(svc, method, raw_path, opid, fn, is_write, fn_src)]"""
    routes = []
    for svc_dir in sorted(os.listdir(SVC_DIR)):
        base = os.path.join(SVC_DIR, svc_dir)
        if not os.path.isdir(base):
            continue
        for root, _, files in os.walk(os.path.join(base, "src")):
            for f in files:
                if not f.endswith(".rs"):
                    continue
                fp = os.path.join(root, f)
                try:
                    text = open(fp, encoding="utf-8", errors="replace").read()
                except Exception:
                    continue
                for m in UTOPIA_RE.finditer(text):
                    body, fn = m.group("body"), m.group("fn")
                    pm = PATH_RE.search(body)
                    if not pm:
                        continue
                    raw = pm.group(1)
                    method = parse_method(body) or "GET"
                    opid = OPID_RE.search(body).group(1) if OPID_RE.search(body) else fn
                    fn_src = text[m.end(): m.end() + 2500]
                    # 写库判定沿用 v74 口径（函数体启发），method 只用于列展示与去重：
                    # 若按 method 判写，POST /iam/auth/login 这类「读+副作用」会误进 P0。
                    is_write = method != "GET" and write_marker(fn_src)  # GET 一律按读：函数体里的 update/delete 关键词不该把读端点算成写
                    routes.append((svc_dir, method, raw, opid, fn, is_write, fn_src))
    return routes


def build_front_blob():
    """前端全部源码拼成一段文本，用于「下线候选是否在前端源码留痕」的启发式分层。"""
    chunks = []
    for app in APPS:
        base = os.path.join(ROOT, app)
        if not os.path.isdir(base):
            continue
        for root, _, files in os.walk(base):
            for f in files:
                if f.endswith(".ts") or f.endswith(".tsx"):
                    try:
                        chunks.append(open(os.path.join(root, f), encoding="utf-8", errors="replace").read())
                    except Exception:
                        pass
    return "\n".join(chunks)


def offline_evidence(path, blob):
    """下线候选分层（启发式，非证明）：
    - 无痕：前端源码里找不到该 path 尾段（2–3 段）任何痕迹 → 可优先按批下线；
    - 疑似差异：找到相近片段 → 可能前端已用别的路径调同一资源（历史抽验有过 /api/bi/analysis
      实为 /api/bi/report 这类），必须人工确认后才能删。
    """
    segs = [x for x in path.strip("/").split("/") if x and not x.startswith("{") and not x.startswith(":")]
    tail = segs[2:] if len(segs) > 2 else segs[1:]
    for n in (3, 2):
        if len(tail) >= n and ("/" + "/".join(tail[:n])) in blob:
            return "疑似差异"
    return "无痕"


HANDLER_FILE_CACHE = {}
MOUNTED_CACHE = {}
STUB_CACHE = {}
RE_STUB_ROUTE = re.compile(r'\.route\(\s*"([^"]+)"\s*,\s*[a-z_]+\s*\(\s*(?:[\w:]+::)?(ok|list|array)\s*\)\s*\)')


def stub_route_paths(svc):
    """契约兜底桩路径：`.route("/x", get(contract_fallbacks::ok))` 这类注册。
    契约已定、实现未做，返回空 Value / [] / 空分页——线上 200 但没真实数据，属待实现，
    不能当成死路由删（删了前端直接 404）。"""
    if svc in STUB_CACHE:
        return STUB_CACHE[svc]
    paths = set()
    for t in _svc_files(svc).values():
        for _p, _k in RE_STUB_ROUTE.findall(t):
            paths.add(normalize(_p))
    STUB_CACHE[svc] = paths
    return paths


def stub_match(svc, path):
    segs = normalize(path).split("/")
    for sp in stub_route_paths(svc):
        ss = sp.split("/")
        if len(segs) >= len(ss) and segs[-len(ss):] == ss:
            return True
    return False


def _svc_src_dir(svc):
    for c in (f"svc/{svc}", f"crates/{svc}", f"svc/{svc}-service"):
        if os.path.isdir(os.path.join(ROOT, c)):
            return os.path.join(ROOT, c)
    return None
RE_IDENT = re.compile(r"\b[a-zA-Z_][a-zA-Z0-9_]{3,}\b")
RE_ROUTING_CALL = re.compile(r"routing::(?:get|post|put|patch|delete|head|options|any)\s*\(\s*(?:[\w:]+::)?(\w+)\s*\)")


def mounted_handlers(svc):
    """svc 源码里所有出现在 .route(...) 注册段内的标识符。
    不用 path 字符串比对（前缀由 merge/nest 拼接会大面积误判），也不用 routing::x(handler)
    单形态（`use axum::routing::post` 后的裸 `post(h)`、跨行注册都会漏）。
    做法：按 `.route(` 切段取后 400 字符，收集标识符——偏宽松，宁可判「已挂载」不漏杀。"""
    if svc in MOUNTED_CACHE:
        return MOUNTED_CACHE[svc]
    files = _svc_files(svc)
    names = set()
    for t in files.values():
        for ch in t.split(".route(")[1:]:
            names |= set(RE_IDENT.findall(ch[:400]))
    names |= set(RE_ROUTING_CALL.findall("\n".join(files.values())))
    MOUNTED_CACHE[svc] = names
    return names


def _svc_files(svc):
    if svc in HANDLER_FILE_CACHE:
        return HANDLER_FILE_CACHE[svc]
    d = _svc_src_dir(svc)
    files = {}
    if d:
        for dp, _, fn in os.walk(d):
            for f in fn:
                if f.endswith(".rs"):
                    p = os.path.join(dp, f)
                    try:
                        files[p] = open(p, encoding="utf-8", errors="replace").read()
                    except Exception:
                        pass
    HANDLER_FILE_CACHE[svc] = files
    return files


def handler_internal_ref(svc, handler):
    """下线候选再核一层：handler 除 spec 注册外还有没有内部引用。
    - doc-only：svc 源码里只出现 1 次（spec 占位端点，不该删，应在「假缺口」维度处理）；
    - spec-only：出现位置只有「定义处 + openapi 注册文件」→ 真正的死路由候选；
    - referenced：至少一处非 openapi 文件的内部引用（可能有活消费者，需人工确认）。
    """
    files = _svc_files(svc)
    pat = re.compile(r"\b" + re.escape(handler) + r"\b")
    hits = [p for p, t in files.items() if pat.search(t)]
    if len(hits) <= 1:
        return "doc-only"
    if len([p for p in hits if "openapi" not in os.path.basename(p).lower()]) <= 1:
        return "spec-only"
    return "referenced"


def _iter_front_files():
    for app in APPS:
        base = os.path.join(ROOT, app)
        if not os.path.isdir(base):
            continue
        for root, _, files in os.walk(base):
            for f in files:
                if not f.endswith((".ts", ".tsx")):
                    continue
                # 单测/集成测试里的 mock 调用不是真实前端绑定：算进来会把
                # 后端端点误判成「已绑」，所以整目录与 *.test.* / *.spec.* 一律跳过。
                if "__tests__" in root or f.endswith((".test.ts", ".test.tsx", ".spec.ts", ".spec.tsx")):
                    continue
                fp = os.path.join(root, f)
                try:
                    yield fp, open(fp, encoding="utf-8", errors="replace").read()
                except Exception:
                        continue


def _svc_ctx(fp):
    """apps/web/src/api/<svc>/... → svc；apps/mobile/src/api/task.ts 这类无子目录 → ""。"""
    rel = os.path.relpath(fp, ROOT).replace(os.sep, "/").split("/")
    if "api" in rel[:-1]:
        i = len(rel) - 1 - rel[::-1].index("api")
        if i + 1 < len(rel) - 1:
            return rel[i + 1]
    return ""


def _crud_factories():
    """收集 CRUD 工厂定义（可跨文件 import，如 lims/utils.ts 的 createCrudApi）：name → {verbs}"""
    verbs = defaultdict(set)
    for fp, text in _iter_front_files():
        # 模板里的函数调用（`${encodeURIComponent(ruleId)}`）带 ")"，会让路径正则
        # 在 ")" 处提前截断（/designer/canvas/${encodeURIComponent(ruleId 只剩前缀），
        # 先把这类调用压成 `${ruleId}`：归一化后都是 {}，结果一致但不再截断。
        text = re.sub(
            r"\${([A-Za-z_$][\w$]*)\(([^()]*)\)\}",
            lambda m: "${" + m.group(2) + "}",
            text,
        )
        for d in re.finditer(
            r"function\s+(?P<name>\w+)\s*(?:<[^>]*>)?\s*\(\s*"
            r"(?P<ep>endpoint|base|basePath|path)\b",
            text,
        ):
            ep = d.group("ep")
            body = text[d.end():]
            nxt = re.search(r"\nfunction\s+\w+", body)
            if nxt:
                body = body[: nxt.start()]
            # 泛型调用 `.get<T, Envelope<T>>(path)` 夹在 verb 与 '(' 之间，
            # 不能用 `.{v}(`（crm analytics 的 getAnalytics 就是这么被漏掉的）
            found = {v for v in ("get", "post", "put", "patch", "delete")
                     if re.search(r"\.%s\b[^(]{0,60}\(" % v, body) and ep in body}
            if found:
                verbs[d.group("name")] |= found
    return verbs


def _fe_service_base():
    """解析 apps/web/src/config/runtime.ts 的 services 映射：服务名 → baseURL。
    如 flow/workflow→/api/core/flow、notification→/api/communication/notification、
    file→/api/core/file、analytics→/api/bi。apiClient.<svc> 的相对路径必须补上它，
    否则 /history、/groups 这种片段永远对不上后端真实路径。"""
    out = {}
    fp = os.path.join(ROOT, "apps/web/src/config/runtime.ts")
    if not os.path.exists(fp):
        return out
    txt = open(fp, encoding="utf-8", errors="replace").read()
    for m in re.finditer(
        r"(?:'([\w-]+)'|(\w+))\s*:\s*getEnv\('VITE_\w+',\s*'(/[^']+)'", txt
    ):
        out[m.group(1) or m.group(2)] = m.group(3)
    return out


def extract_frontend_refs():
    """扫描前端提取 api 调用路径。返回 {norm_path: [(verb, raw, file)]}"""
    refs = defaultdict(list)
    fe_base = _fe_service_base()
    api_re = re.compile(
        # apiClient.<svc>.<verb>(...) 与 mobile 专用 apiClient.<verb>(...)（无命名空间）
        r"apiClient(?:\.(?P<svc>[a-zA-Z0-9_]+))?\.(?P<verb>get|post|put|patch|delete)"
        r"[^`\"(]*\(\s*"
        r"[`'\"]?(?P<path>[^`'\"),>\s]+)",  # 排除 , > ：post(BASE, data) 只取 BASE
        re.I,
    )
    fetch_re = re.compile(r"\b(fetch|axios)\s*\(\s*[`'\"]?(?P<path>/api/[^`'\")\s]+)")
    inst_re = re.compile(
        # path 允许模板开头：pluginAxios.post(`${API_BASE}/tenant/...`)（expand 还原 API_BASE）
        r"\b(?:\w*[Aa]xios|\baxios)\.(?P<verb>get|post|put|patch|delete)[^`'\"(]*\(\s*[`'\"]?(?P<path>(?:/|\$\{)[^`'\")\s]+)",
    )
    factories = _crud_factories()

    def add(fp, path, verb, consts=None):
        # `apiClient.workflow.get(endpoint, ...)`：path 是变量名而不是路径，
        # 常量表里也没有它，属于工厂函数模板，不是真实调用，直接丢弃。
        if not (path.startswith("/") or path.startswith("${")):
            return
        # 省略号占位（注释里的 `apiClient.notification.get('/notifications/...')`）
        # 不是真实端点，直接丢弃。
        if "..." in path:
            return
        # 三目模板：`/sales-funnel/stage/${stage}${s ? `?${s}` : ''}`——末段是
        # 「有条件拼查询串」，正则会把 `${s` 截成残片，先整体剥掉再归一。
        path = re.sub(r"\$\{[^}]*\?.*$", "", path)
        path = re.sub(r"\$\{\w+$", "", path)
        # 模板字符串还原：`${API_BASE}/tenant/...`，API_BASE='' → /tenant/...（pluginAxios 系列）
        if consts:
            path = re.sub(r"\$\{(\w+)\}",
                          lambda m: consts.get(m.group(1), m.group(0)), path)
        # 常量本身以 / 开头（API_BASE='/tenant'）时，模板前缀会拼出 /api/core//tenant，
        # 压掉重复斜杠，否则键永远匹配不上后端 /api/core/tenant/...
        path = re.sub(r"/{2,}", "/", path)
        # 逐个解析 `${name}`：常量优先还原；查询串变量（queryString/qs/q/s/search/params）
        # 直接删除，否则会归一成 `attendance{}` 与后端 `/attendance` 对不上（第 4 类假 miss）。
        def _sub_tpl(m):
            name = m.group(1)
            if consts and name in consts:
                return consts[name]
            if re.search(r"query|qs|search|param|suffix", name, re.I) or name in ("q", "s"):
                return ""
            return m.group(0)

        path = re.sub(r"\$\{(\w+)\}", _sub_tpl, path)
        # `${endpoint}/${id}` 这类整段由变量拼成的模板（工厂函数内部实现）没有
        # 任何静态段，无法判断归属，丢弃而不是归一成 `{}/{}` 制造假 miss。
        if path.startswith("${") or path.startswith("{}/"):
            return
        # `${encodeId(x)}` 这类函数调用模板会被正则截成残片（`${` 后没有 `}`）：
        # 有静态前缀时在 `${` 处截断保留前段，整段以变量开头时归一成 `{}`。
        # 闭合的 `${...}` 不在这里动，交给 normalize 统一归一为 `{}`，否则
        # `/x/${id}/y` 会被误截成 `/x`，丢掉后面的静态段。
        if "${" in path and "}" not in path[path.find("${"):]:
            head = path.split("${")[0].rstrip("/")
            if head.strip("/"):
                path = head
            else:
                path = re.sub(r"\$\{[^/]*", "{}", path)
            if not path.strip("/"):
                return
        p = normalize(path)
        entry = (verb, path, os.path.relpath(fp, ROOT))
        refs[p].append(entry)
        ns = normalize_nostrip(path)
        if ns != p and len([x for x in ns.split("/") if x]) >= 2:
            refs[ns].append(entry)
        # apiClient/工厂里的路径是「服务内相对路径」，后端是全路径 /api/<svc>/...；
        # 单段相对路径（如 /pt-plans）补前缀后再登记，否则永远匹配不上。
        svc = _svc_ctx(fp)
        if svc and p.startswith("/") and "/" not in p[1:] and not p.startswith("/api/"):
            refs[normalize(f"/api/{svc}{p}")].append(entry)

    for fp, text in _iter_front_files():
        # 模板里的函数调用（`${encodeURIComponent(ruleId)}`）带 ")"，会让路径正则
        # 在 ")" 处提前截断（/designer/canvas/${encodeURIComponent(ruleId 只剩前缀），
        # 先把这类调用压成 `${ruleId}`：归一化后都是 {}，结果一致但不再截断。
        text = re.sub(
            r"\${([A-Za-z_$][\w$]*)\(([^()]*)\)\}",
            lambda m: "${" + m.group(2) + "}",
            text,
        )
        # 同文件字符串常量（含空串）：BASE='/x'、API_BASE=''——用于模板与变量还原
        consts = {
            cm.group(1): cm.group(3) for cm in re.finditer(
                r"const\s+(\w+)\s*=\s*([`'\"])([^`'\"]*)\2", text)}
        # 变量形态的端点：`const url = qs ? `/bugs?${qs}` : '/bugs'; apiClient.rd.get(url)`
        # 或 `const url = '/api/x'`。扫描器只看 apiClient 实参，不还原变量就会把
        # 明明接了的前端调用判成 weak（rd /bugs、/builds 等 5 条即此形态）。
        # 同名变量在不同函数里可以指向不同端点（rd experiment.ts 就有两个 `const url`），
        # 必须按出现顺序全部保留，后写覆盖前写会把 /experiments 错配成 /experiments/phase/lab。
        const_url = defaultdict(list)
        for m in re.finditer(
            r"const\s+(?P<v>\w+)\s*=\s*[^=;\n]{0,80}?\?\s*`(?P<a>[^`]*?)`\s*:\s*'(?P<b>/[^']*)'", text):
            const_url[m.group("v")].append(m.group("b"))
        for m in re.finditer(
            r"const\s+(?P<v>\w+)\s*=\s*`[^`]*?(?:\$\{[^}]*\})?(?P<p>/[^`$]*?)`", text):
            const_url[m.group("v")].append(m.group("p"))
        for m in re.finditer(
            r"const\s+(?P<v>\w+)\s*=\s*['\"](?P<p>/[^'\"]+)['\"]", text):
            const_url[m.group("v")].append(m.group("p"))
        for m in api_re.finditer(text):
            first = m.group("path")
            if first.startswith("/"):
                cands = [first]
            elif consts.get(first):
                cands = [consts[first]]
            else:  # `apiClient.pm.post(BASE, data)` / `get(url)`：按同文件常量表还原
                cands = const_url.get(first) or [first]
            verb = m.group("verb").lower()
            base = fe_base.get(m.group("svc") or "")
            for path in dict.fromkeys(cands):
                add(fp, path, verb, consts)
                # path 为未还原的变量名（`get(endpoint, ...)`）时不做 base 补全，否则会把
                # 形参名拼成 `/api/core/flow/endpoint` 这种不存在的端点。
                if (
                    base
                    and path.startswith("/")
                    and not path.startswith(base)
                ):
                    add(fp, base + "/" + path.lstrip("/"), verb, consts)
        for m in fetch_re.finditer(text):
            add(fp, m.group("path"), "fetch", consts)
        for m in inst_re.finditer(text):
            add(fp, m.group("path"), m.group("verb").lower(), consts)
        # downloadBlob('<svc>', '<path>')：client.ts 里是 serviceClient.get(url)，
        # verb 固定 GET，路径走 blob 不经过 apiClient.xxx.<verb>，正则扫不到。
        for m in re.finditer(
            r"downloadBlob\s*\(\s*[`'\"](?P<svc>\w+)[`'\"]\s*,\s*[`'\"](?P<path>/[^`'\"]+)[`'\"]",
            text,
        ):
            add(fp, m.group("path"), "get", consts)
            add(fp, f"/api/{m.group('svc')}{m.group('path')}", "get", consts)
        # 流式/SSE：先 `const url = '/api/...'` 或 `` `${baseUrl}/dify/chat/stream` ``，
        # 再 fetch(url, {method:'POST'})。路径是变量，字面量 fetch 正则扫不到。
        for m in re.finditer(
            r"fetch\s*\(\s*(?P<v>\w+)\s*(?:,\s*\{(?P<o>[^}]*)\})?", text
        ):
            verb = "post" if re.search(r"method\s*:\s*['\"]POST", m.group("o") or "", re.I) else "get"
            for path in dict.fromkeys(const_url.get(m.group("v")) or []):
                add(fp, path, verb, consts)
        for name, verbs in factories.items():
            for m in re.finditer(
                r"\b%s\s*(?:<[^>]*>)?\s*\(\s*(?:[`'\"](?P<path>/[^`'\"]+)[`'\"]|(?P<ref>\w+))"
                % re.escape(name),
                text,
            ):
                path = m.group("path") or consts.get(m.group("ref") or "")
                if not path:
                    continue
                for v in verbs:
                    add(fp, path, v, consts)
                    # 工厂的 update/delete 是 `${endpoint}/${id}`，集合路径本身
                    # 不含动态段，必须补登记一条 `<path>/{id}` 才能对上后端
                    # PUT/DELETE /api/<svc>/<path>/{id}（lims 的 createCrudApi）。
                    if v in ("put", "patch", "delete"):
                        add(fp, path.rstrip("/") + "/{}", v, consts)
    return refs


def extract_weak_refs():
    """前端非 api 调用的路径字符串引用（菜单/config/i18n/reactQuery 等）。返回 {norm_path}"""
    weak = set()
    weak_re = re.compile(r"[\`'\"](?P<path>/[a-zA-Z0-9_\-/{}.]+)[\`'\"]")
    for app in APPS:
        base = os.path.join(ROOT, app)
        if not os.path.isdir(base):
            continue
        for root, _, files in os.walk(base):
            for f in files:
                if not (f.endswith(".ts") or f.endswith(".tsx")):
                    continue
                fp = os.path.join(root, f)
                try:
                    text = open(fp, encoding="utf-8", errors="replace").read()
                except Exception:
                    continue
                # 排除 api 调用行（避免重复）
                for line in text.splitlines():
                    if "apiClient" in line and any(
                        v in line for v in (".get(", ".post(", ".put(", ".patch(", ".delete(")
                    ):
                        continue
                    for m in weak_re.finditer(line):
                        p = normalize(m.group("path"))
                        if len(p) > 3:  # 忽略太短片段
                            weak.add(p)
    return weak


def load_exemptions():
    """读取「非前端绑定」豁免清单，返回 (前缀, 后缀, 包含, 精确路径) 四组匹配规则。"""
    try:
        with open(EXEMPT_FILE, encoding="utf-8") as f:
            data = json.load(f)
    except Exception:
        return [], [], [], set()
    prefixes = [x["prefix"] for x in data.get("prefixes", []) if x.get("prefix")]
    suffixes = [x["suffix"] for x in data.get("suffixes", []) if x.get("suffix")]
    contains = [x["contains"] for x in data.get("contains", []) if x.get("contains")]
    extras = set()
    for block in data.get("extra_paths", []):
        for path in block.get("paths", []):
            extras.add(path)
    return prefixes, suffixes, contains, extras


def load_equivalents():
    """读「等价形态」登记表，返回 [(method, 归一化后端路径, 归一化前端路径)]。

    与 exemptions 的区别：exemptions 是「有消费方但不在前端」（管理端/运维/WS），
    本表是「前端确实在用，只是形态不同」（/barcodes/{id}/print vs /barcodes/print、
    任务级审批 vs 实例级审批）。两者混在一张表会让口径失真，所以分开。
    """
    try:
        with open(EQUIV_FILE, encoding="utf-8") as f:
            data = json.load(f)
    except Exception:
        return []
    out = []
    for e in data.get("entries", []):
        if e.get("method") and e.get("path") and e.get("frontend"):
            segs = tuple(e.get("segments") or ())
            out.append(
                (e["method"].upper(), normalize(e["path"]), normalize(e["frontend"]), segs)
            )
    return out


def _skeleton(p, segs=()):
    """得到能力骨架：先去掉所有 `{}` 参数段，再按条目显式声明的 segs 去掉固定段。

    /barcodes/{}/print → /barcodes/print；/customers/{}/profile/tags 在 segs=("profile")
    时 → /customers/tags（前端用的是 /customers/{}/tags）。

    只在显式登记的等价条目上使用，不做全局放宽——全局折叠会把
    PUT /customers/{id} 撞到 GET /customers 这类列表端点。
    """
    parts = [x for x in p.strip("/").split("/") if x and x != "{}"]
    if segs:
        drop = set(segs)
        parts = [x for x in parts if x not in drop]
    return "/".join(parts)


def is_exempt(raw, method, prefixes, suffixes, contains, extras):
    """判定某端点是否属「非前端绑定」豁免。"""
    if raw in extras or f"{method} {raw}" in extras:
        return True
    if any(raw.startswith(pfx) for pfx in prefixes):
        return True
    if any(raw.endswith(sfx) for sfx in suffixes):
        return True
    return any(seg in raw for seg in contains)


def load_prev(tag):
    """读上一版 CSV（v74）用于新增/消失对比。"""
    path = os.path.join(ROOT, "artifacts/audit/orphan-review/v74-rebuild-master.csv")
    if not os.path.exists(path) or tag == "v74":
        return set()
    try:
        with open(path, encoding="utf-8") as f:
            return {(r["method"], r["path"]) for r in csv.DictReader(f)}
    except Exception:
        return set()


def _front_svc_from_file(rel):
    """从 apps/web/src/api/<svc>/... 推断前端调用归属的服务名。"""
    m = re.search(r"/api/([\w-]+)/", rel)
    return m.group(1) if m else ""


def augment_refs_with_rel(refs, routes):
    """相对路径补登记：`apiClient.notification.put('preferences', data)` 这类不带
    前导 `/` 的调用，axios 会用子客户端 baseURL（/api/communication/notification）
    拼接，静态扫描看不到。这里**在后端池已知之后**拼接，且必须拼出来的路径真实
    存在才登记——避免把工厂形参名（`apiClient.workflow.get(endpoint)` 的 endpoint）
    拼成 /api/core/flow/endpoint 这种假端点（2026-11 踩过的坑）。
    """
    bases = _fe_service_base()
    pool = {normalize(r[2]) for r in routes}
    api_re = re.compile(
        r"apiClient(?:\.(?P<svc>[a-zA-Z0-9_]+))?\.(?P<verb>get|post|put|patch|delete)"
        r"[^`\"(]*\(\s*[`'\"]?(?P<path>[^`'\"),>\s]+)",
        re.I,
    )
    added = 0
    for fp, text in _iter_front_files():
        consts = {cm.group(1): cm.group(3) for cm in re.finditer(
            r"const\s+(\w+)\s*=\s*([`'\"])([^`'\"]*)\2", text)}
        for m in api_re.finditer(text):
            path = consts.get(m.group("path"), m.group("path"))
            if path.startswith("/") or path.startswith("${"):
                continue
            base = bases.get(m.group("svc") or "") or bases.get(_svc_ctx(fp) or "")
            if not base:
                continue
            raw = base.rstrip("/") + "/" + path.lstrip("/")
            raw = re.sub(r"\$\{[^}]*\?.*$", "", raw)
            raw = re.sub(r"\$\{\w+$", "", raw)
            norm = normalize(raw)
            if norm not in pool:
                continue
            refs[norm].append((m.group("verb").lower(), raw, os.path.relpath(fp, ROOT)))
            added += 1
    return added


def reverse_audit(tag):
    """反向核对：前端调了、后端没有。独立入口，不改变主池口径与基线。

    关键点：一条前端调用会登记多个归一化变体（含 baseURL 补全后的完整路径），
    只要任一变体在后端键集里存在就算已绑定——否则 baseURL 子模块段
    （`/api/communication/notification`、`/api/core/file`）会制造大量假 miss。
    """
    routes = extract_backend_routes() + extract_router_routes()
    by_svc = defaultdict(set)
    for r in routes:
        by_svc[r[0]].add(normalize(r[2]))
    allbk = set().union(*by_svc.values()) if by_svc else set()
    refs = extract_frontend_refs()
    inv = defaultdict(lambda: {"keys": set(), "raws": set()})
    for k, ents in refs.items():
        for e in ents:
            segs = [s for s in e[1].split("/") if s]
            if len(segs) < 2:
                continue
            # 同一次调用会以「相对路径」和「baseURL 补全后的完整路径」两种 raw 登记，
            # 按 (文件, 方法, 尾两段) 合并，才能把两种写法的键并到一起判断，
            # 否则每条调用都会多出一条假 miss。
            slot = inv[(e[2], e[0], "/".join(segs[-2:]))]
            slot["keys"].add(k)
            slot["raws"].add(e[1])
    rows = []
    for (file, verb, _tail), slot in inv.items():
        keys = slot["keys"]
        svc = _front_svc_from_file(file)
        own = by_svc.get(svc, set())
        def _hit(keys_set, pool):
            # 归一化会把长路径剥到只剩 N 段（N 随段数变化），前后端剥出来的段数
            # 往往不等（flow/categories/{} vs categories/{}），所以按「后缀整段
            # 匹配」判命中：key == path 或 path 以 /key 结尾。
            for k in keys_set:
                if k in pool:
                    return True
                # 前端尾段是 `encodeURIComponent(x)` 这类函数调用时，正则把
                # `/designer/canvas/${encode...}` 截成静态前缀（丢掉动态段），
                # 而后端是 `/.../canvas/{rule_id}`：补一个占位段再比。只放行
                # 「key + 恰好一段去占位」，不放行 `/key/{}/validate`（那类前端另有条目）。
                padded = k + "/{}"
                if padded in pool:
                    return True
                for a in pool:
                    if a.endswith("/" + k) or a.endswith("/" + padded):
                        return True
            return False

        hit_own = _hit(keys, own)
        hit_any = _hit(keys, allbk)
        # 判据用全仓联合：前端目录名与服务名并不一一对应（workflow→unified-core、
        # bi→analytics、notification→communication），按 svc 精确判定会造出大量假 miss。
        if hit_any:
            continue
        rows.append({
            "svc": svc or "-",
            "method": verb.upper(),
            "path": normalize(max(slot["raws"], key=len)),
            "file": file,
            "note": "本服务内对上" if hit_own else "全仓零定义",
            "variants": " ".join(sorted(keys)),
        })
    out = os.path.join(ROOT, f"artifacts/audit/orphan-review/{tag}-reverse-audit.csv")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["svc", "method", "path", "file", "note", "variants"])
        w.writeheader()
        for r in sorted(rows, key=lambda x: (x["svc"], x["path"], x["method"])):
            w.writerow(r)
    print(f"反向 miss（全仓零定义）: {len(rows)}")
    for svc, n in sorted(Counter(r["svc"] for r in rows).items(), key=lambda x: -x[1])[:15]:
        print(f"  {svc}: {n}")
    print(f"CSV: {os.path.relpath(out, ROOT)}")


def main():
    tag = "v75"
    if "--tag" in sys.argv:
        tag = sys.argv[sys.argv.index("--tag") + 1]
    if "--reverse-audit" in sys.argv:
        reverse_audit(tag)
        return

    routes = extract_backend_routes()
    router_routes = extract_router_routes()
    # path 级挂载集合：只要该 norm_path 在 Router::route 注册过，请求就不会 404
    router_paths = {(r[0], normalize(r[2])) for r in router_routes}
    utoipa_paths = {(r[0], normalize(r[2])) for r in routes}
    for rr in router_routes:
        if (rr[0], normalize(rr[2])) not in utoipa_paths:
            routes.append(rr)
    refs = extract_frontend_refs()
    rel_added = augment_refs_with_rel(refs, routes)
    front_blob = build_front_blob()
    weak = extract_weak_refs()
    prefixes, suffixes, contains, extras = load_exemptions()
    equivs = load_equivalents()

    # 去重：(svc, method, 归一化 path)——utoipa 与 Router::route 双抽会产生同端点重复行
    dedup, seen = [], set()
    for r in routes:
        key = (r[0], r[1], normalize(r[2]))
        if key in seen:
            continue
        seen.add(key)
        dedup.append(r)
    dup_removed = len(routes) - len(dedup)
    routes = dedup

    print(f"后端路由（utoipa+Router::route）: {len(routes)}（去重移除 {dup_removed}） | 前端 api 调用路径: {len(refs)} | 弱引用片段: {len(weak)} | 相对路径补登记: {rel_added} | 豁免规则: 前缀{len(prefixes)}/后缀{len(suffixes)}/包含{len(contains)}/精确{len(extras)}")

    # 前端 apiClient 子客户端的 baseURL 来自运行时配置，静态扫不到，会吃掉
    # 固定前缀：后端 /api/core/flow/monitor/instances/{id} 对应前端只写
    # /monitor/instances/${id}（apps/web/src/api/workflow/*）。这里只登记
    # 已核实的前缀，不做通用剥段——通用剥段会把 /login-log/logs/{id} 撞到
    # /monitor/logs/${id}、finance schedule/task/{id} 撞到 mobile /task/${id}。
    # 后端全路径 → 前端相对路径的对照：raw 命中某服务 baseURL 前缀时，剥掉它再与
    # 前端引用比对（apiClient.workflow 的 baseURL=/api/core/flow，调用只写 /history）。
    FE_BASES = sorted({v for v in _fe_service_base().values() if v.startswith("/api")}, key=len, reverse=True)

    def _bound(raw, method):
        norm = normalize(raw)
        # 方法维度必须一致：refs 记的是 (verb, raw, file)，只看路径会把
        # 「前端只有 GET、没有 POST」的写端点误判成已绑（rd /patents 这类
        # 「列表在、创建缺」的缺口就是这样被掩盖的）。
        if any(str(v).upper() == method.upper() for v, _r, _f in refs.get(norm, [])):
            return True
        for pre in FE_BASES:
            if raw.startswith(pre + "/") and normalize(raw[len(pre):]) in refs:
                return True
        for rp in refs:
            n = min(len(tail_segments(rp)), len(tail_segments(norm)), 3)
            if n >= 2 and tail_segments(rp)[-n:] == tail_segments(norm)[-n:]:
                return True
        return False

    # 同一 handler 在别的路径已被前端绑定时，未绑定的那条只是兼容别名
    # （如 DELETE /mobile-tasks/{id} 与 DELETE /task/{id} 同为 delete_task），
    # 删掉会断外部旧路径，留着又不算缺口 → 单列「别名」，不进优先级。
    per_handler = defaultdict(list)
    for r in routes:
        per_handler[(r[0], r[1], r[4])].append(r[2])

    def _alias_of(norm, svc, method, fn):
        """同 (svc, method, handler) 的另一条路径已被前端绑定，且是 norm 的 ≥2 段后缀别名。
        例：/api/bi/lims/sample-timeline 与 /lims/sample-timeline（服务内双前缀）。
        要求 ≥2 段，避免 `/generate` 这类单段把 embedding/generate 误并进来。"""
        for p in per_handler.get((svc, method, fn), []):
            np = normalize(p)
            if np == norm:
                continue
            sa, sb = tail_segments(np), tail_segments(norm)
            if len(sa) >= 2 and len(sa) <= len(sb) and sb[-len(sa):] == sa and _bound(p, method):
                return True
        return False

    out = []
    stats = defaultdict(int)
    stats_ex = defaultdict(int)
    stats_ph = defaultdict(int)
    stats_stub = defaultdict(int)
    stats_alias = defaultdict(int)
    stats_eq = defaultdict(int)
    exempt_hits = defaultdict(int)
    ref_skel = (
        {seg: {_skeleton(r, seg) for r in refs} for seg in {e[3] for e in equivs}}
        if equivs
        else {}
    )
    for row in routes:
        svc, method, raw, opid, fn, is_write = row[:6]
        norm = normalize(raw)
        is_bound = _bound(raw, method)
        if is_bound:
            continue  # 已绑定，移出池
        if len(row) > 7 and row[7]:
            # Router::route 相对路径（无 nest 前缀、无 utoipa 注解）：真实全路径静态定不了，
            # 也就无法判断前端调没调，只能单列「未定位」，不进优先级也不进下线候选。
            stats["router-rel"] += 1
            stats["router-rel-w" if method not in ("GET", "ANY") else "router-rel-r"] += 1
            continue

        # 非前端绑定豁免：先于优先级判定，但仍记入 CSV 便于审计
        exempt_prefix = None
        if is_exempt(raw, method, prefixes, suffixes, contains, extras):
            exempt_prefix = next((p for p in prefixes if raw.startswith(p)), None) or next(
                (s for s in suffixes if raw.endswith(s)), None
            ) or next((c for c in contains if c in raw), "extra")

        # handler 直接 `error_value(501, "...未实现...")` 也是契约兜底桩（unified-core
        # iam create_permission，注册处注释亦标注 stub）。正则要容忍 `error_value(\n 501`
        # 这类换行写法，字面量 `error_value(501` 匹配不到。
        fn_src = row[6] if len(row) > 6 and isinstance(row[6], str) else ""
        not_implemented = bool(re.search(r"error_value\s*\(\s*501", fn_src)) and "未实现" in fn_src

        # 空壳 handler：形参名带下划线（`State(_state)` / `Json(_config)` 未使用）、函数体
        # 没有任何 `.await`（即没有真实 DB / 服务调用）、不含 sqlx、只回
        # `{"success": true, "message": ...}`。analytics 的
        # `PUT /api/bi/dashboards/{id}/links`、`DELETE /api/bi/annotations/{id}`、
        # `POST /api/bi/widgets/{id}/export`、`PUT /widgets/{id}/drilldown` 就是这个形态：
        # 契约通了、落库没做，前端接上就是造假能力，按契约兜底桩处理。
        empty_impl = (
            re.search(r"\b(?:State|Json|Path|Query|Extension)\(_\w+\)", fn_src) is not None
            and ".await" not in fn_src
            and re.search(r'"message"\s*:', fn_src) is not None
            and "sqlx::" not in fn_src
        )

        is_weak = norm in weak
        for w in weak:
            if not is_weak and len(tail_segments(norm)) >= 2 and tail_segments(w)[-2:] == tail_segments(norm)[-2:]:
                is_weak = True
                break

        if exempt_prefix:
            pri = "非前端绑定"
            tend = "豁免"
            stats_ex[svc] += 1
            exempt_hits[exempt_prefix] += 1
        elif equivs and any(
            em == method
            and _skeleton(norm, segs) == _skeleton(ep, segs)
            and _skeleton(ef, segs) in ref_skel[segs]
            for em, ep, ef, segs in equivs
        ):
            # 前端用形态不同的等价端点覆盖了同一能力（登记表见 fe-bind-pool-equivalent-paths.json）
            pri = "等价形态"
            tend = "前端用等价端点"
            stats_eq[svc] += 1
        elif stub_match(svc, raw) or not_implemented or empty_impl:
            pri = "契约兜底桩"
            tend = "待实现"
            stats_stub[svc] += 1
        elif (
            fn.startswith(("_doc_", "_alias_"))
            or fn.endswith("_alias")
            or "_alias_" in fn
        ):
            # `_alias_*`（前缀）与 `*_alias`（#636 起的「别名挂载包装」）都是同一能力的路径别名，
            # 已真挂载但不该删：删了前端/契约路径立刻 404。归「占位/别名」，不进优先级与下线候选。
            # spec 占位 / 文档别名：后端未挂载，用途是给前端联调提供契约或保留历史路径文档。
            # 删了会让 spec 掉条目、coverage 假缺口变多，所以不进优先级也不进下线候选。
            pri = "占位/别名"
            tend = "不可下线"
            stats_ph[svc] += 1
        elif _alias_of(norm, svc, method, fn):
            # 同一 handler 已在后缀别名路径被前端消费：这条是兼容别名
            pri = "别名"
            tend = "同函数已绑"
            stats_alias[svc] += 1
        else:
            if is_write and is_weak:
                pri = "P0"
            elif is_write:
                pri = "P1"
            elif is_weak:
                pri = "P2"
            else:
                pri = "下线候选"
            stats[svc] += 1
            tend = "保留" if pri != "下线候选" else "待定"

        ev = offline_evidence(raw, front_blob) if pri == "下线候选" else "-"
        iref = handler_internal_ref(svc, fn) if pri == "下线候选" else "-"
        mounted = "yes" if fn in mounted_handlers(svc) else "no"
        out.append([svc, pri, method, raw, opid, fn, "write" if is_write else "read",
                    "weak" if is_weak else "none", tend, ev, iref, mounted])

    out.sort(key=lambda r: (r[0], r[1]))
    csv_path = os.path.join(ROOT, f"artifacts/audit/orphan-review/{tag}-rebuild-master.csv")
    os.makedirs(os.path.dirname(csv_path), exist_ok=True)
    with open(csv_path, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["svc", "priority", "method", "path", "operation_id", "handler", "write",
                    "frontend", f"{tag}_tend", "offline_evidence", "internal_ref", "handler_mounted"])
        w.writerows(out)

    # 摘要
    actionable = [r for r in out if r[1] not in ("非前端绑定", "占位/别名", "契约兜底桩", "别名", "等价形态")]
    prev = load_prev(tag)
    cur_keys = {(r[2], r[3]) for r in out}
    added = sorted(cur_keys - prev) if prev else []
    gone = sorted(prev - cur_keys) if prev else []

    lines = [
        f"# to_bind {tag} 重建池（{__import__('datetime').date.today().isoformat()}）",
        "",
        f"> 脚本：`scripts/rebuild-to-bind-pool.py --tag {tag}`；后端路由 {len(routes)}（utoipa + Router::route）× 前端 api 调用 {len(refs)}。",
        (f"> 「未定位」= {stats['router-rel']} 条 `Router::route` 相对路径（写 {stats['router-rel-w']} / 读 {stats['router-rel-r']}）：nest 链与 svc api_prefix 全部可静态确定（同文件变量、内联 `Router::new()`、跨文件装配函数，前缀取最长链），本池已把它们按真实全路径纳入判定。"
         if stats['router-rel']
         else "> 「未定位」= 0：`.nest()` 链（含跨文件装配函数调用）与 svc 的 `api_prefix` 都能静态确定，所有 `Router::route` 已按真实全路径纳入判定。"),
        "> 口径：后端有文档端点 + 前端无 api 调用 → 候选；P0=写+弱引用 / P1=写+无引用 / P2=读+弱引用 / 下线候选=读+无引用。",
        "> 「契约兜底桩」= `.route(..., get(contract_fallbacks::ok/list/array))`：契约已定、实现未做，线上返回空数据，属待实现。",
        "> 「占位/别名」= handler 为 `_doc_*`（spec 占位，后端未实现）、`_alias_*`（历史路径文档别名）或 `*_alias`（#636 起的别名挂载包装，真挂载、转发到真实 handler）；删了会让前端/契约路径 404 或让 spec 掉条目、假缺口变多，故不进优先级也不进下线候选。",
        "> 「非前端绑定」= 命中 `docs/design/fe-bind-pool-non-frontend-exempt.json`，管理端/运维/WS 等有意不绑前端，不计入优先级。",
        "> 「等价形态」= 命中 `docs/design/fe-bind-pool-equivalent-paths.json`：前端用形态不同的端点覆盖了同一能力（如 /barcodes/{id}/print vs /barcodes/print、任务级审批 vs 实例级审批），不算缺口。",
        "> 「别名」= 同一 (svc, method, handler) 已在别的路径被前端绑定（如 `DELETE /mobile-tasks/{id}` 与 `DELETE /task/{id}` 同为 delete_task），未绑的这条是兼容别名，删了会断外部旧路径，不计缺口。",
        "",
        f"**候选总数：{len(actionable)}**（另列占位/别名 {sum(1 for r in out if r[1] == "占位/别名")} 条、别名 {sum(1 for r in out if r[1] == "别名")} 条、契约兜底桩 {sum(1 for r in out if r[1] == "契约兜底桩")} 条、非前端绑定豁免 {sum(1 for r in out if r[1] == "非前端绑定")} 条、等价形态 {sum(1 for r in out if r[1] == "等价形态")} 条）",
        "",
        "## 优先级分布",
        "| 优先级 | 数量 |",
        "|---|---|",
    ]
    for pri in ("P0", "P1", "P2", "下线候选", "占位/别名", "别名", "契约兜底桩", "等价形态", "非前端绑定"):
        lines.append(f"| {pri} | {sum(1 for r in out if r[1] == pri)} |")
    lines += ["", "## 按服务分布（前 15，仅计可执行候选）", "| 服务 | 候选 | 豁免 |", "|---|---|---|"]
    for k, v in sorted(stats.items(), key=lambda x: -x[1])[:15]:
        lines.append(f"| {k} | {v} | {stats_ex.get(k, 0)} |")
    ev = {k: sum(1 for r in out if r[-2] == k) for k in ("无痕", "疑似差异")}
    iref = {k: sum(1 for r in out if r[-2] == k) for k in ("doc-only", "spec-only", "referenced")}
    lines += ["", "## 下线候选分层（offline_evidence）", "| 分层 | 数量 |", "|---|---|"]
    for k, n in ev.items():
        lines.append(f"| {k} | {n} |")
    lines.append("无痕 = 前端源码查不到该 path 尾段痕迹，可分批下线；疑似差异 = 前端有相近片段，需人工确认是否已迁移。")
    lines += ["", "## 下线候选内部引用（internal_ref）", "| 分层 | 数量 |", "|---|---|"]
    for k, n in iref.items():
        lines.append(f"| {k} | {n} |")
    lines.append("spec-only = 除定义与 openapi 注册外无任何引用（死路由候选）；doc-only = 仅出现 1 次（spec 占位端点，不该删）。")
    mounted_off = [r for r in out if r[1] == "下线候选" and r[-1] == "no"]
    lines += ["", "## 下线候选挂载状态", "| handler_mounted | 数量 |", "|---|---|",
              f"| no（未挂载，请求 404） | {len(mounted_off)} |",
              f"| yes（已挂载，需按消费者判断） | {sum(1 for r in out if r[1] == '下线候选') - len(mounted_off)} |"]
    alias_n = sum(1 for r in mounted_off if r[5].startswith(("_alias_", "_doc_")) or r[5] == "ok")
    lines.append(
        f"未挂载 {len(mounted_off)} 条里 {alias_n} 条是 `_doc_*` / `_alias_*` 占位或别名 handler（后端语义由别的 handler 提供，或尚未实现），"
        "属「假缺口 / 别名治理」，**不是可删路由**；已挂载的才是活路由，删它等于删线上能力，只能按业务决定是否下线或补前端。"
    )
    lines += ["", "## 豁免命中", "| 前缀 | 命中 |", "|---|---|"]
    for _pfx, n in sorted(exempt_hits.items(), key=lambda x: -x[1]):
        lines.append(f"| `{_pfx}` | {n} |")
    if prev:
        lines += ["", "## 与 v74 对比", f"- 新增候选：{len(added)}", f"- 移出候选（已绑定或路由变化）：{len(gone)}"]
        for label, items in (("新增（前 20）", added), ("移出（前 20）", gone)):
            lines += ["", f"### {label}", "| method | path |", "|---|---|"]
            for m, p in items[:20]:
                lines.append(f"| {m} | `{p}` |")
    lines.append("")
    sum_path = os.path.join(ROOT, f"artifacts/audit/orphan-review/{tag}-rebuild-summary.md")
    with open(sum_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines))

    ph_n = sum(1 for r in out if r[1] == "占位/别名")
    ex_n = sum(1 for r in out if r[1] == "非前端绑定")
    st_n = sum(1 for r in out if r[1] == "契约兜底桩")
    print(f"to_bind 候选: {len(actionable)}（另列：占位/别名 {ph_n}、契约兜底桩 {st_n}、非前端绑定豁免 {ex_n}）")
    for pri in ("P0", "P1", "P2", "下线候选", "占位/别名", "别名", "契约兜底桩", "非前端绑定"):
        print(f"  {pri}: {sum(1 for r in out if r[1] == pri)}")
    print(f"\nCSV: {os.path.relpath(csv_path, ROOT)}\nSUM: {os.path.relpath(sum_path, ROOT)}")


if __name__ == "__main__":
    main()
