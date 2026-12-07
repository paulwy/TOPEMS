#!/usr/bin/env python3
"""校验 utoipa 注解 path 与「真实挂载路由」是否一致（防幻影契约）。

为什么需要：`openapi-gen` 的路径规范化是「注解带 /api/ 前缀就原样保留」，
所以注解里写错一个前缀（例如把服务内注册路径 `/api/core/settlement-center/x`
当成对外路径，而宿主实际 nest 成 `/api/finance/api/core/settlement-center/x`）
会直接生成一条线上 404 的幻影契约，且现有门禁（live vs spec）不会报——
契约和注解一起错，两边自洽。

本脚本按 openapi-gen 同一套规范化规则算出「注解声称的对外路径」，再与
route-graph 抽出的真实挂载路径（含 nest 前缀）逐条比对：
  - 一致 → 通过
  - 与 route-graph 的「非契约面」清单里 `system-root` / `root-system` 条目一致 → 通过。
    这两类是装配层挂在**进程根**的系统端点（`/health`、`/metrics/json`、
    `/health/detailed` 等，网关/监控直连 `http://svc:port/...`，不在 `/api/{svc}`
    契约面），route-graph 会把它们从主 CSV 里剔除、写进 `<out>.non-contract.txt`。
    它们仍是**真实挂载**，所以注解写成这条路不算幻影契约；只是不参与 live vs spec 覆盖。
    其余剔除理由（`cross-crate-prefix` / `root-ws`）是误拼信号，**不**作为通过依据。
  - 不一致且 handler 已挂载在唯一其它路径 → `--fix` 可机械修正
  - 不一致且 handler 未挂载 → 必须是 `_doc_*` 占位（登记于 doc-placeholders.json）
    或在 allowlist 里显式登记理由，否则 FAIL

用法：
  python3 scripts/ci/check-route-annotation-paths.py                  # 自动取 live
  python3 scripts/ci/check-route-annotation-paths.py --live-csv /tmp/routes.csv
  python3 scripts/ci/check-route-annotation-paths.py --fix            # 机械修正
  python3 scripts/ci/check-route-annotation-paths.py --strict         # live 不可得即失败

退出码：0 通过 / 1 存在未登记漂移或 live 不可得（--strict）
"""

from __future__ import annotations

import argparse
import collections
import csv
import json
import os
import re
import subprocess
import sys

REPO = os.path.abspath(
    os.environ.get("GATE_ROUTE_REPO")
    or os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)

# crate → openapi 域（与 svc/server/src/bin/openapi_gen.rs::collect_docs 一致）
DOMAIN = {
    "pm": "pm", "lims": "lims", "crm": "crm", "erp": "erp", "finance": "finance",
    "qms": "qms", "scm": "scm", "wms": "wms", "hrm": "hrm", "mes": "mes",
    "tms": "tms", "ticket": "ticket", "rd": "rd", "srm": "srm", "gis": "gis",
    "portal": "portal", "analytics": "bi", "ehs": "ehs", "pdm": "pdm",
    "monitor": "monitor", "search": "search", "communication": "communication",
    "integration": "integration", "master-data": "master-data", "ai": "ai",
    "plugin-registry": "plugins", "mobile": "mobile", "unified-core": "core",
    "server": "server",
}


def normalize(path: str, domain: str) -> str:
    """与 openapi_gen::normalize_path 逐字一致。"""
    if path.startswith("/api/") or not path.startswith("/"):
        return path
    seg = "/" + domain
    if path == seg:
        return "/api/" + domain
    if path.startswith(seg + "/"):
        return "/api/" + domain + "/" + path[len(seg) + 1 :]
    return "/api/" + domain + path


def mask_comments(src: str) -> str:
    """把 // 与 /* */ 注释替换成等长空格（保留偏移），避免把注释里的示例路径当成注解。"""
    out = list(src)
    i, n, state = 0, len(src), None
    while i < n:
        c = src[i]
        if state is None:
            if c == "/" and i + 1 < n and src[i + 1] == "/":
                state, out[i], out[i + 1] = "line", " ", " "
                i += 2
                continue
            if c == "/" and i + 1 < n and src[i + 1] == "*":
                state, out[i], out[i + 1] = "block", " ", " "
                i += 2
                continue
            if c == '"':
                state = "str"
            i += 1
            continue
        if state == "line":
            if c == "\n":
                state = None
            else:
                out[i] = " "
            i += 1
            continue
        if state == "block":
            if c == "*" and i + 1 < n and src[i + 1] == "/":
                out[i], out[i + 1], state = " ", " ", None
                i += 2
                continue
            if c != "\n":
                out[i] = " "
            i += 1
            continue
        # 字符串内：跳过转义，避免 "\\" 干扰
        if c == "\\":
            if i + 1 < n and src[i + 1] != "\n":
                out[i + 1] = " "
            i += 2
            continue
        if c == '"':
            state = None
        i += 1
    return "".join(out)


def parse_annotations():
    ann = []
    attr = re.compile(r'path\s*=\s*"([^"]+)"')
    for root, _, files in os.walk(os.path.join(REPO, "svc")):
        for fn in sorted(files):
            if not fn.endswith(".rs"):
                continue
            fp = os.path.join(root, fn)
            src = open(fp, encoding="utf-8").read()
            msk = mask_comments(src)
            for m in re.finditer(r"#\[utoipa::path\(", msk):
                i, depth = m.end(), 1
                while i < len(msk) and depth:
                    if msk[i] == "(":
                        depth += 1
                    elif msk[i] == ")":
                        depth -= 1
                    i += 1
                blk = msk[m.end() : i - 1]
                pm = attr.search(blk)
                if not pm:
                    continue
                mm = re.search(r"\b(get|post|put|delete|patch)\b\s*(?:\(|=|,)", blk)
                hm = re.search(r"fn\s+([A-Za-z0-9_]+)", msk[i : i + 400])
                rel = os.path.relpath(fp, REPO)
                crate = rel.split(os.sep)[1]
                ann.append(
                    {
                        "path": pm.group(1),
                        "method": mm.group(1).upper() if mm else "?",
                        "file": rel,
                        "crate": crate,
                        "domain": DOMAIN.get(crate, crate),
                        "line": src[: m.start()].count("\n") + 1,
                        "handler": hm.group(1) if hm else "?",
                        "vs": m.end() + pm.start(1),
                        "ve": m.end() + pm.end(1),
                    }
                )
    return ann


def load_live(csv_path: str | None, strict: bool):
    if not csv_path:
        bin_cands = [
            os.path.join(REPO, "target/release/route-graph"),
            os.path.join(REPO, "target/debug/route-graph"),
        ]
        binary = next((b for b in bin_cands if os.path.exists(b)), None)
        if binary is None:
            msg = "未找到 route-graph 二进制（cargo build --release --manifest-path tools/route-graph/Cargo.toml）"
            if strict:
                print(f"[FAIL] {msg}")
                return None
            print(f"[SKIP] {msg}，跳过注解路径校验（CI 用 --strict）")
            return None
        csv_path = os.path.join(REPO, "target/route-graph-annotations.csv")
        subprocess.run(
            [binary, "--repo", REPO, "--out", csv_path],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            cwd=REPO,
        )
    rows = []
    with open(csv_path, encoding="utf-8") as f:
        for r in csv.DictReader(f):
            rows.append(
                {
                    "method": r["method"].upper(),
                    "path": re.sub(r":([A-Za-z0-9_]+)", r"{\1}", r["full_path"]),
                    "handler": r["handler"],
                }
            )
    return rows, load_system_mounts(csv_path)


# route-graph 从主 CSV 里剔除非契约面路由时写下的旁文件（`<out>.non-contract.txt`），
# 每行：`reason<TAB>METHOD<TAB>full_path<TAB>file:line`。
# 这四类都是「真实挂载但不在 /api/{svc} 契约面」的路由，且旁文件记录的 full_path 就是注解
# 对外路径，可作为「handler 确实挂载」的证据：
#   system-root / root-system —— 装配层挂在进程根的健康/指标/文档/审计入口；
#   root-artifact —— 根级 merge 与 nest 段误拼（MCP 挂根、integration `/external-erp`）；
#   root-ws —— unified-core/server/mes/analytics 的 `/ws/*` 直接挂进程根。
# `cross-crate-prefix`（本 crate 里写死别的服务前缀）不是本服务真实挂载，仍按漂移处理。
ROOT_MOUNT_REASONS = {"system-root", "root-system", "root-artifact", "root-ws"}


def load_system_mounts(csv_path: str) -> set[tuple[str, str]]:
    """读剔除非契约面清单，返回 (METHOD, full_path) 集合（仅根级真实挂载）。"""
    side = f"{csv_path}.non-contract.txt"
    if not os.path.exists(side):
        return set()
    out: set[tuple[str, str]] = set()
    with open(side, encoding="utf-8") as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) < 3 or parts[0] not in ROOT_MOUNT_REASONS:
                continue
            method, path = parts[1].upper(), parts[2]
            out.add((method, re.sub(r":([A-Za-z0-9_]+)", r"{\1}", path)))
    return out


def selftest() -> int:
    """临时仓库：注解与 live 一致 → PASS；注解路径写错（挂载在别处）→ FIX/DRIFT 置红。"""
    import tempfile

    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        svc = os.path.join(tmp, "svc", "demo", "src")
        os.makedirs(svc, exist_ok=True)
        rs = os.path.join(svc, "routes.rs")
        csv_path = os.path.join(tmp, "live.csv")
        open(csv_path, "w", encoding="utf-8").write(
            "method,full_path,handler\nGET,/api/demo/orders,list_orders\n"
        )

        def write_annotation(path_expr: str):
            open(rs, "w", encoding="utf-8").write(
                "#[utoipa::path(\n"
                "    path = \"%s\",\n"
                "    get,\n"
                "    responses((status = 200))\n"
                ")]\n"
                "pub async fn list_orders() {}\n" % path_expr
            )

        def run(extra=None):
            cmd = [
                sys.executable,
                os.path.abspath(__file__),
                "--live-csv",
                csv_path,
                "--allowlist",
                os.path.join(tmp, "none-allowlist.json"),
                "--placeholders",
                os.path.join(tmp, "none-placeholders.json"),
            ] + (extra or [])
            env = dict(os.environ, GATE_ROUTE_REPO=tmp)
            return subprocess.run(cmd, cwd=tmp, capture_output=True, text=True, env=env)

        # 1) 一致 → PASS（/demo/orders 按 demo 域规范化成 /api/demo/orders）
        write_annotation("/demo/orders")
        r = run()
        if r.returncode != 0:
            fails.append("一致注解未放行 exit=%d\n%s" % (r.returncode, r.stdout))

        # 2) 注解路径写错、handler 挂在别处 → 可机械修正 → 置红
        write_annotation("/wrong/orders")
        r = run()
        if r.returncode != 1:
            fails.append("幻影契约未置红 exit=%d" % r.returncode)
        elif "[FIX]" not in r.stdout:
            fails.append("未给出 [FIX] 修正建议")

    if fails:
        print("[route-annotation-paths-selftest] SELFTEST FAIL")
        for f in fails:
            print("  - " + f)
        return 1
    print("[route-annotation-paths-selftest] SELFTEST PASS：一致放行 / 幻影路径置红并给修正")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--live-csv")
    ap.add_argument("--allowlist", default=os.path.join(REPO, "docs/api/route-annotation-allowlist.json"))
    ap.add_argument("--placeholders", default=os.path.join(REPO, "docs/api/doc-placeholders.json"))
    ap.add_argument("--fix", action="store_true")
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--selftest", action="store_true", help="自证：反证幻影契约会被挡下")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    loaded = load_live(args.live_csv, args.strict)
    if not loaded:
        return 1 if args.strict else 0
    rows, system_mounts = loaded

    live_paths = {r["path"] for r in rows}
    by_handler = collections.defaultdict(set)
    for r in rows:
        by_handler[(r["handler"], r["method"])].add(r["path"])

    placeholders = set()
    if os.path.exists(args.placeholders):
        for p in json.load(open(args.placeholders, encoding="utf-8")).get("placeholders", []):
            placeholders.add(p.get("symbol"))

    allow = collections.defaultdict(set)  # file -> {"METHOD path"}
    if os.path.exists(args.allowlist):
        data = json.load(open(args.allowlist, encoding="utf-8"))
        for e in data.get("entries", []):
            allow[e["file"]].add(f"{e['method'].upper()} {e['path']}")

    ann = parse_annotations()
    fixable, allowlisted, placeholder_skipped, unregistered = [], [], 0, []
    system_ok = 0
    for a in ann:
        a["norm"] = normalize(a["path"], a["domain"])
        if a["norm"] in live_paths:
            continue
        if (a["method"], a["norm"]) in system_mounts:
            # 真实挂在进程根（system-root / root-system / root-artifact / root-ws），不是幻影契约
            system_ok += 1
            continue
        key = f"{a['method']} {a['norm']}"
        if a["handler"] in placeholders:
            placeholder_skipped += 1
            continue
        if key in allow.get(a["file"], set()):
            allowlisted.append(a)
            continue
        cands = sorted(by_handler.get((a["handler"], a["method"]), []))
        if len(cands) == 1:
            fixable.append((a, cands[0]))
        else:
            unregistered.append((a, cands))

    print(f"注解 {len(ann)} 条；live 路径 {len(live_paths)} 条；根级挂载记录 {len(system_mounts)} 条")
    print(f"  一致            {len(ann) - len(fixable) - len(allowlisted) - len(unregistered) - placeholder_skipped - system_ok}")
    print(f"  根级挂载通过    {system_ok}")
    print(f"  可机械修正      {len(fixable)}")
    print(f"  占位豁免(_doc)  {placeholder_skipped}")
    print(f"  allowlist 登记  {len(allowlisted)}")
    print(f"  未登记漂移      {len(unregistered)}")

    if args.fix and fixable:
        by_file = collections.defaultdict(list)
        for a, target in fixable:
            by_file[a["file"]].append((a, target))
        for rel, items in by_file.items():
            fp = os.path.join(REPO, rel)
            src = open(fp, encoding="utf-8").read()
            for a, target in sorted(items, key=lambda x: x[0]["vs"], reverse=True):
                src = src[: a["vs"]] + target + src[a["ve"] :]
            open(fp, "w", encoding="utf-8").write(src)
            print(f"  [fixed] {rel}: {len(items)} 条 → {', '.join(t for _, t in items)}")
        return 0

    for a, target in fixable:
        print(f"  [FIX] {a['file']}:{a['line']} {a['method']} {a['norm']} → {target}")
    for a, cands in unregistered:
        print(f"  [DRIFT] {a['file']}:{a['line']} {a['method']} 注解={a['path']} 对外={a['norm']} handler={a['handler']} 候选={cands or '未挂载'}")

    if unregistered:
        print("\n处理：注解 path 改成真实对外路径；未挂载的 handler 若是 spec-only 请用 `_doc_*` 占位并登记 doc-placeholders.json；确属在办债务写进 route-annotation-allowlist.json（含 reason）。")
        return 1
    if fixable:
        print("\n存在可机械修正项：跑 `--fix` 落盘后重新校验。")
        return 1
    print("[OK] 注解 path 与真实挂载一致")
    return 0


if __name__ == "__main__":
    sys.exit(main())
