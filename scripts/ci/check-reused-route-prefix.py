#!/usr/bin/env python3
"""模块路由多形态复用检查：被别的 crate merge 的路由，不得自带 `/api` 前缀。

背景（2026-12-01）
------------------
`plugin-registry` 的 `modules::plugin::create_routes()` 同时被两种形态挂载：

  1) 独立进程 —— `build_application` 会对 protected_routes 做 `nest("/api", …)`；
  2) BFF(:8099) —— `registry.rs` 直接 `router.merge(module.routes())`，**不加任何前缀**。

路由若硬编码 `/api/plugin/...`，形态 1 会变成 `/api/api/plugin/*`（打不到），
形态 2 则刚好正确。两种装配对前缀的期望相反，所以被复用的路由必须写成相对路径，
由各自的装配方补前缀（`create_routes_with_prefix(prefix)`）。

判据
----
对每个「被其他 crate 调用 `::modules::…::create_routes`」的 crate，
其 `create_routes` / `create_routes_with_prefix` 函数体内的 `.route(…)` / `.nest(…)`
不得使用 `"/api/…"` 字面量。

两点边界：
  * `#[utoipa::path(path = "/api/…")]` 是 OpenAPI 文档里的**对外**路径，不算路由注册；
  * 模块函数体之外的 router（如 main.rs 里 `build_application` 之后 merge 的
    `stateful_public`）本来就不经 nest，自带 `/api` 是对的。

只对「被复用」的 crate 生效：单形态服务自己拥有完整路径是合理设计，不在本门禁范围。

用法
----
  python3 scripts/ci/check-reused-route-prefix.py            # 门禁
  python3 scripts/ci/check-reused-route-prefix.py --json
  python3 scripts/ci/check-reused-route-prefix.py --selftest
退出码：0 通过 / 1 有违规 / 2 参数错误
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

REUSE_RE = re.compile(r'\b(topems_[a-z0-9_]+)::modules::[a-z0-9_]+::create_routes\b')
ROUTE_PREFIXED_RE = re.compile(r'\.(?:route|nest)\(\s*(?:&)?(?:format!\(\s*)?"/api/', re.S)
FN_DEF_RE = re.compile(r'\bfn\s+(create_routes(?:_with_prefix)?)\s*\(')
COMMENT_LINE_RE = re.compile(r'^\s*(//|/\*|\*|#!)')


def _read(path: str) -> str:
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            return fh.read()
    except OSError:
        return ""


def _walk(root: str):
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in {"target", "node_modules", ".git"}]
        for name in filenames:
            if name.endswith(".rs"):
                yield os.path.join(dirpath, name)


def _strip_comments(src: str) -> str:
    """去掉行注释与块注释，避免文档里的 `/api/...` 示例被当成真实路由。"""
    src = re.sub(r'/\*.*?\*/', '', src, flags=re.S)
    out = []
    for line in src.splitlines():
        if COMMENT_LINE_RE.match(line):
            continue
        out.append(line)
    return "\n".join(out)


def _fn_bodies(src: str) -> list[str]:
    """取出 create_routes / create_routes_with_prefix 的函数体（按花括号配平）。"""
    bodies = []
    for m in FN_DEF_RE.finditer(src):
        i = src.find("{", m.end())
        if i < 0:
            continue
        depth, j = 1, i + 1
        while j < len(src) and depth > 0:
            ch = src[j]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            j += 1
        bodies.append(src[i:j])
    return bodies


def _crate_dirs(root: str) -> dict[str, str]:
    """crate ident（topems_xxx）→ 目录名（xxx）。"""
    mapping: dict[str, str] = {}
    svc = os.path.join(root, "svc")
    if not os.path.isdir(svc):
        return mapping
    for name in sorted(os.listdir(svc)):
        cargo = os.path.join(svc, name, "Cargo.toml")
        if not os.path.isfile(cargo):
            continue
        m = re.search(r'^\s*name\s*=\s*"([^"]+)"', _read(cargo), re.M)
        if not m:
            continue
        mapping[m.group(1).replace("-", "_")] = name
    return mapping


def scan(root: str) -> list[str]:
    crates = _crate_dirs(root)
    reused: dict[str, set[str]] = {}
    for path in _walk(os.path.join(root, "svc")):
        rel = os.path.relpath(path, os.path.join(root, "svc"))
        owner = rel.split(os.sep)[0]
        code = _strip_comments(_read(path))
        for ident in REUSE_RE.findall(code):
            target = crates.get(ident)
            if target and target != owner:
                reused.setdefault(target, set()).add(os.path.relpath(path, root))

    problems: list[str] = []
    for target, referrers in sorted(reused.items()):
        base = os.path.join(root, "svc", target, "src")
        for path in _walk(base):
            code = _strip_comments(_read(path))
            for body in _fn_bodies(code):
                if ROUTE_PREFIXED_RE.search(body):
                    problems.append(
                        f"{os.path.relpath(path, root)}: 被 {sorted(referrers)[0]} 等多处 merge 的 crate "
                        f"在 create_routes 内硬编码了 /api 前缀 —— 独立进程会 nest 成 /api/api/*"
                    )
                    break
    return problems


def selftest() -> int:
    """反证判据：只该对「被复用」的 crate 报，且注释不算。"""
    tmp = tempfile.mkdtemp(prefix="reused-route-")
    bad: list[str] = []

    def mk(crate: str, files: dict[str, str]):
        base = os.path.join(tmp, "svc", crate)
        os.makedirs(os.path.join(base, "src"), exist_ok=True)
        with open(os.path.join(base, "Cargo.toml"), "w", encoding="utf-8") as fh:
            fh.write(f'[package]\nname = "topems-{crate}"\n')
        for name, body in files.items():
            p = os.path.join(base, "src", name)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w", encoding="utf-8") as fh:
                fh.write(body)

    try:
        # A：被复用 + 硬编码 /api → 必须红
        mk("bad", {"main.rs": "// 定义方\n", "modules/m.rs": 'fn create_routes() { Router::new().route("/api/x/y", get(h)) }\n'})
        # B：被复用 + 相对路径 → 绿
        mk("good", {"modules/m.rs": 'fn create_routes(p: &str) { Router::new().route(&(p.to_string() + "/x/y"), get(h)) }\n'})
        # C：不被复用 + 硬编码 → 绿（单形态服务自带完整路径是合理设计）
        mk("solo", {"modules/m.rs": 'fn create_routes() { Router::new().route("/api/solo/y", get(h)) }\n'})
        # 引用方：把 bad / good 的 create_routes 各调一次
        mk("server", {"main.rs": (
            "fn a() { topems_bad::modules::m::create_routes(); }\n"
            "fn b() { topems_good::modules::m::create_routes(); }\n")})

        problems = scan(tmp)
        joined = "\n".join(problems)
        if "svc/bad/src/modules/m.rs" not in joined:
            bad.append("被复用 crate 的 /api 硬编码未被命中")
        if "svc/good/" in joined:
            bad.append("相对路径写法被误报")
        if "svc/solo/" in joined:
            bad.append("未被复用的 crate 被误报")

        # 注释里的 /api 示例不算
        mk("commented", {"modules/m.rs": "//! 旧路径 /api/commented/x\nfn create_routes(p: &str) { route(&(p.to_string() + \"/x\")) }\n"})
        with open(os.path.join(tmp, "svc", "server", "src", "main.rs"), "a", encoding="utf-8") as fh:
            fh.write("fn c() { topems_commented::modules::m::create_routes(); }\n")
        if "svc/commented/" in "\n".join(scan(tmp)):
            bad.append("注释里的 /api 被算成真实路由")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    if bad:
        print("[Gate ROUTE-PREFIX] SELFTEST FAIL", file=sys.stderr)
        for b in bad:
            print(f"  - {b}", file=sys.stderr)
        return 1
    print("[Gate ROUTE-PREFIX] SELFTEST PASS：复用方硬编码命中 / 相对写法放行 / 单形态不误报 / 注释不算")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    problems = scan(ROOT)
    if args.json:
        print(json.dumps({"problems": problems, "count": len(problems)}, ensure_ascii=False, indent=2))
    else:
        if problems:
            for p in problems:
                print(f"[Gate ROUTE-PREFIX] ERR {p}")
            print(f"[Gate ROUTE-PREFIX] FAILED {len(problems)} 处")
        else:
            print("[Gate ROUTE-PREFIX] PASS 被复用的路由 crate 均未硬编码 /api 前缀")
    return 1 if problems else 0


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
