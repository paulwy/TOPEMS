#!/usr/bin/env python3
"""
extract-live-routes.py — 静态抽取 TOPEMS 实际挂载路由

从 svc/*/src 与 lib/*/src 下的 Rust 源码中，通过正则匹配 `.route()` 调用，
抽取 (method, full_path, path, handler, crate, file, line) 三元组集合。

口径与 artifacts/audit/topems_routes_inventory.csv 一致：
  - 若 .route() 的路径参数已以 /api/ 开头 → full_path = path 本身（硬编码全路径）
  - 否则 → full_path = crate_prefix + path（crate 级前缀拼接）

输出：默认打印 CSV 到 stdout；可用 --out 写入文件。

用法：
  python3 scripts/dev/extract-live-routes.py            # stdout
  python3 scripts/dev/extract-live-routes.py --out /tmp/routes.csv
"""

from __future__ import annotations

import argparse
import csv
import os
import re
import sys
from pathlib import Path

# ─── crate → API 前缀映射（与审计 CSV 同口径） ────────────────────────────
# 规则：
#   - 路径参数以 /api/ 开头的，不拼前缀（full_path = path）
#   - 否则拼 crate_prefix + path
CRATE_PREFIX: dict[str, str] = {
    "ai": "/api/ai",
    "analytics": "/api/bi",          # analytics 对外走 /api/bi
    "communication": "/api/communication",
    "crm": "/api/crm",
    "ehs": "/api/ehs",
    "erp": "/api/erp",
    "finance": "/api/finance",
    "gis": "/api/gis",
    "hrm": "/api/hrm",
    "integration": "/api/integration",
    "lims": "/api/lims",
    "master-data": "/api/master-data",
    "mes": "/api/mes",
    "mobile": "/api/mobile",
    "monitor": "/api/monitor",
    "pdm": "/api/pdm",
    # plugin-registry：crate 内路由一律写死 `/plugin/...` 或 `/plugins/...`，
    # BFF 用 create_routes_with_prefix("/api") 统一 nest → 实际是 /api/plugin/* 与 /api/plugins/*。
    # 旧口径写成 /api/plugins 会把每条路径拼成 /api/plugins/plugin/...（双重前缀，线上不存在）。
    "plugin-registry": "/api",
    "pm": "/api/pm",
    "portal": "/api/portal",
    "qms": "/api/qms",
    "rd": "/api/rd",
    "scm": "/api/scm",
    "search": "/api/search",
    "server": "/api",
    "srm": "/api/srm",
    "ticket": "/api/ticket",
    "tms": "/api/tms",
    "unified-core": "/api/core",
    "wms": "/api/wms",
    # lib crates — 无前缀（路径本身即全路径或测试用）
    "shared-auth": "",
    "shared-bootstrap": "",
    "shared-core": "",
}

# ─── crate → 模块 nest 段（源码目录特征 → 实际挂载子前缀） ─────────────────
# 只登记「模块 router 内部写短路径、父 router 用 .nest() 挂子段」的 crate。
# 未登记 crate 或未命中文件特征时，仍按 CRATE_PREFIX 直拼。
NEST_SEGMENTS: dict[str, list[tuple[str, str]]] = {
    "unified-core": [
        ("/modules/doc/", "/doc"),
        ("/routes/doc.rs", "/doc"),
        ("/modules/flow/", "/flow"),
        ("/routes/flow.rs", "/flow"),
        ("/modules/file/", "/file"),
        ("/routes/file.rs", "/file"),
    ],
}

# ─── 正则：匹配 .route( ... ) 调用 ──────────────────────────────────────
# 捕获组：
#   1 = 路径字符串字面量内容
#   2 = HTTP 方法 (get/post/put/delete/patch)
#   3 = handler 表达式（括号内内容）
#
# 支持多行：.route(\n  "/path",\n  get(handler),\n)
# 路径字符串：支持普通 "..." 与原始 r"..." / r#"..."#
ROUTE_RE = re.compile(
    r'\.route\(\s*'
    # 路径前可能夹单行注释（多行 .route( 里解释"为什么必须是两段参数"之类），
    # 不跳过会把整条路由漏抽 → 覆盖率门禁误报「文档有 / live 无」。
    r'(?://[^\n]*\n\s*)*'
    # 路径字符串字面量（支持 r#"..."# 原始字符串与普通 "..."）
    r'(?:"(?P<path>[^"\\]*(?:\\.[^"\\]*)*)"'
    r'|r#"(?P<path_raw>[^"]*)"#)'
    r'\s*,\s*'
    # 方法调用：get(...) / post(...) / put(...) / delete(...) / patch(...)
    # 方法可能带模块前缀：`axum::routing::get(...)`、`routing::post(...)`
    r'(?:[A-Za-z_]\w*::)*(?P<method>get|post|put|delete|patch)\s*\(\s*'
    # handler 表达式（非贪婪，到第一个未转义右括号前停止）
    r'(?P<handler>[^)]*?)'
    r'\s*\)'
    r'[\s,)]*',
    re.MULTILINE,
)


def resolve_crate(file_path: str, repo_root: str) -> str | None:
    """从文件路径推断 crate 名称。

    约定：
      svc/{crate}/src/...   → crate = {crate}
      lib/{crate}/src/...   → crate = {crate}
    """
    rel = os.path.relpath(file_path, repo_root)
    parts = rel.split(os.sep)
    if len(parts) >= 3 and parts[0] in ("svc", "lib"):
        return parts[1]
    return None


def compute_full_path(path: str, crate: str, rel_file: str = "") -> str:
    """根据 crate 前缀规则计算 full_path。"""
    if path.startswith("/api/") or path.startswith("/api-docs"):
        # 硬编码全路径，不拼前缀
        return path
    prefix = CRATE_PREFIX.get(crate, "")
    if not prefix:
        return path
    # plugin-registry 同时带独立进程的内部路由（/health、/metrics、/），BFF 并不挂载，
    # 只保留真正对外暴露的 /plugin/* 与 /plugins/*。
    if crate == "plugin-registry" and not (
        path.startswith("/plugin/") or path.startswith("/plugins/")
    ):
        return ""
    # server crate 里 communication 子路由是在 real_module 内 nest("/notification", …) 挂的，
    # 静态抽取看不到这层 nest，会把 /push-config/* 记成 /api/push-config/*（线上不存在）。
    if crate == "server" and path.startswith("/push-config"):
        return "/api/communication/notification" + path
    # lims 独立入口 `svc/lims/src/main.rs` 的路由全部写死 `/lims/...`，BFF 以 `/api` 前缀
    # nest 出去；再拼 crate 前缀 /api/lims 会得到 `/api/lims/lims/...`（线上 404，
    # 实测 `/api/lims/lims/samples/lifecycle` 404，而 `/api/lims/samples/lifecycle` 405 存活）。
    if crate == "lims" and path.startswith("/lims/"):
        return "/api" + path
    # 部分 crate 的模块 router 由父 router nest 到子段，`.route()` 里写的是短路径，
    # 静态抽取看不到 nest 层 → 少一层前缀（如 /documents 实为 /api/core/doc/documents）。
    # 按源文件目录还原 nest 段；未命中的文件仍按 crate 前缀直拼。
    for marker, segment in NEST_SEGMENTS.get(crate, ()):
        if marker in rel_file:
            return prefix.rstrip("/") + segment + path
    # 拼接：prefix + path（注意 path 以 / 开头）
    return prefix.rstrip("/") + path


CHAIN_VERB_RE = re.compile(r"\s*\.\s*(?P<method>get|post|put|delete|patch)\s*\(", re.MULTILINE)


def _skip_balanced_call(text: str, open_paren_index: int) -> int:
    """从 `(` 位置开始找到与之配对的 `)`，返回右括号后的下标。"""
    depth = 0
    quote = ""
    escaped = False
    i = open_paren_index
    while i < len(text):
        ch = text[i]
        if quote:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == quote:
                quote = ""
        elif ch in ("\"", "'"):
            quote = ch
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return len(text)


def _iter_route_methods(match, content: str):
    """产出该 .route(...) 上的所有方法：首个方法 + 后续链式 `.verb(...)`。"""
    yield match.group("method").upper(), match.group("handler").strip()

    pos = match.end()
    while True:
        tail = CHAIN_VERB_RE.match(content, pos)
        if not tail:
            break
        open_paren = tail.end() - 1
        close_after = _skip_balanced_call(content, open_paren)
        handler = content[open_paren + 1 : close_after - 1].strip()
        yield tail.group("method").upper(), handler
        pos = close_after


NEST_RE = re.compile(r'\.nest\(\s*"(?P<seg>[^"]+)"\s*,', re.MULTILINE)


def _collect_nest_blocks(content: str) -> list[tuple[int, int, str]]:
    """收集同文件内 `.nest("seg", <router>)` 的作用域：返回 (open_paren, end, seg)。

    模块 router 常在同一文件里先 `.nest("/mdm-v66", Router::new()...route(...))` 再被 merge，
    静态抽取只看 `.route()` 会丢掉 nest 层，产出 `/api/master-data/assets/{id}/tags 这种
    线上 404 的假路径（真实是 `/api/master-data/mdm-v66/assets/{id}/tags`）。
    """
    blocks = []
    for m in NEST_RE.finditer(content):
        op = content.index("(", m.start())
        end = _skip_balanced_call(content, op)
        blocks.append((op, end, m.group("seg")))
    return blocks


def _nest_prefix_at(pos: int, blocks: list[tuple[int, int, str]]) -> str:
    """返回包含 pos 的 nest 链拼接前缀，外层在前。"""
    inside = [(op, seg) for op, end, seg in blocks if op < pos < end]
    inside.sort(key=lambda x: x[0])
    return "".join(seg.rstrip("/") for _, seg in inside)


LET_BLOCK_RE = re.compile(
    r'let\s+(?P<ident>[A-Za-z_]\w*)\s*=\s*\{', re.MULTILINE
)
NEST_IDENT_RE = re.compile(
    r'\.nest\(\s*"(?P<seg>[^"]+)"\s*,\s*(?P<ident>[A-Za-z_]\w*)\s*\)', re.MULTILINE
)


def _collect_ident_nests(content: str) -> tuple[list[tuple[int, int, str]], dict[str, str]]:
    """跟踪 `let r = { ... }` + `.nest("/seg", r)` 这种跨语句挂载。

    communication_real_module 里每个子路由先 `let im_router = { Router::new().route(...) };`
    再 `.nest("/im", im_router)`，两句之间没有语法嵌套关系，正则看不到 →
    抽取器产出 `/api/communication/notifications`，线上真实是
    `/api/communication/notification/notifications`，整批 52 条被判 404。
    """
    blocks = []
    for m in LET_BLOCK_RE.finditer(content):
        brace = content.index("{", m.start())
        end = _skip_balanced_call(content, brace - 1) if False else _skip_brace(content, brace)
        blocks.append((brace, end, m.group("ident")))
    ident_seg = {}
    for m in NEST_IDENT_RE.finditer(content):
        ident_seg[m.group("ident")] = m.group("seg")
    return blocks, ident_seg


def _skip_brace(text: str, open_index: int) -> int:
    """从 `{` 位置找到配对 `}`，返回右括号后的下标。"""
    depth = 0
    quote = ""
    escaped = False
    i = open_index
    while i < len(text):
        ch = text[i]
        if quote:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == quote:
                quote = ""
        elif ch in ("\"", "'"):
            quote = ch
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return len(text)


def _ident_nest_prefix_at(pos: int, blocks, ident_seg) -> str:
    inside = [(start, ident) for start, end, ident in blocks if start < pos < end]
    inside.sort(key=lambda x: x[0])
    out = []
    for _, ident in inside:
        seg = ident_seg.get(ident)
        if seg:
            out.append(seg.rstrip("/"))
    return "".join(out)


def extract_from_file(filepath: str, repo_root: str) -> list[dict]:
    """从单个 Rust 文件抽取路由。"""
    crate = resolve_crate(filepath, repo_root)
    if crate is None:
        return []

    try:
        content = Path(filepath).read_text(encoding="utf-8")
    except (UnicodeDecodeError, PermissionError):
        return []

    # 跳过 #[cfg(test)] 模块内的路由（审计是否包含？审计 CSV 含 shared-auth tests）
    # 审计 CSV 确实包含 tests 目录下的路由，所以不跳过

    results = []
    nest_blocks = _collect_nest_blocks(content)
    ident_blocks, ident_seg = _collect_ident_nests(content)
    for m in ROUTE_RE.finditer(content):
        path = m.group("path") if m.group("path") is not None else m.group("path_raw")

        # 计算行号：从文件开头到匹配位置的换行符数 + 1
        start = m.start()
        line = content.count("\n", 0, start) + 1

        # 链式方法：.route("/x", get(a).post(b).put(c).delete(d))
        # ROUTE_RE 只匹配到第一个方法调用；其后紧跟的 `.<verb>(...)` 属于同一路由，
        # 必须逐个补抽，否则这些方法在 live 集合里凭空消失（openapi 侧会被判“文档多出”）。
        nest_prefix = _nest_prefix_at(m.start(), nest_blocks) + _ident_nest_prefix_at(
            m.start(), ident_blocks, ident_seg
        )
        full_path = compute_full_path(
            nest_prefix + path, crate, os.path.relpath(filepath, repo_root)
        )
        if not full_path:
            continue
        for method, handler in _iter_route_methods(m, content):
            rel_file = os.path.relpath(filepath, repo_root)

            results.append({
                "method": method,
                "full_path": full_path,
                "path": path,
                "handler": handler,
                "crate": crate,
                "file": rel_file,
                "line": line,
            })

    return results


def find_rust_files(repo_root: str) -> list[str]:
    """找到所有需要扫描的 .rs 文件。"""
    targets = []
    # svc/*/src/**/*.rs
    svc_dir = Path(repo_root) / "svc"
    if svc_dir.is_dir():
        for crate_dir in sorted(svc_dir.iterdir()):
            src_dir = crate_dir / "src"
            if src_dir.is_dir():
                for rs_file in src_dir.rglob("*.rs"):
                    targets.append(str(rs_file))

    # lib/*/src/**/*.rs
    lib_dir = Path(repo_root) / "lib"
    if lib_dir.is_dir():
        for crate_dir in sorted(lib_dir.iterdir()):
            src_dir = crate_dir / "src"
            if src_dir.is_dir():
                for rs_file in src_dir.rglob("*.rs"):
                    targets.append(str(rs_file))

    return targets


def main():
    parser = argparse.ArgumentParser(description="静态抽取 TOPEMS 实际挂载路由")
    parser.add_argument(
        "--repo-root",
        default=os.getcwd(),
        help="仓库根目录（默认当前目录）",
    )
    parser.add_argument(
        "--out",
        default=None,
        help="输出 CSV 文件路径（默认 stdout）",
    )
    args = parser.parse_args()

    repo_root = os.path.abspath(args.repo_root)

    # 收集所有路由
    all_routes: list[dict] = []
    rust_files = find_rust_files(repo_root)

    for filepath in rust_files:
        routes = extract_from_file(filepath, repo_root)
        all_routes.extend(routes)

    # 去重：按 (method, full_path, file, line) 去重
    seen = set()
    unique = []
    for r in all_routes:
        key = (r["method"], r["full_path"], r["file"], r["line"])
        if key not in seen:
            seen.add(key)
            unique.append(r)

    # 输出
    fieldnames = ["method", "full_path", "path", "handler", "crate", "file", "line"]

    if args.out:
        with open(args.out, "w", newline="", encoding="utf-8") as f:
            writer = csv.DictWriter(f, fieldnames=fieldnames)
            writer.writeheader()
            writer.writerows(unique)
        print(f"抽取完成：{len(unique)} 条路由 → {args.out}", file=sys.stderr)
    else:
        writer = csv.DictWriter(sys.stdout, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(unique)
        print(f"\n# 抽取完成：{len(unique)} 条路由", file=sys.stderr)

    return 0


if __name__ == "__main__":
    sys.exit(main())
