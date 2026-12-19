#!/usr/bin/env python3
"""Gate AG：utoipa 注解声明的权限码 vs 路由真实挂载的权限门是否一致。

为什么需要：`check-route-annotation-paths.py` 只验注解 path 是否存在，
`check-openapi-security-ratchet.py` 只数空 scope 的数量，两者都发现不了
「码合法、路径合法，但不是这条 handler 实际经过的门」——2026-12-12 #1553
唯一的人工发现（`doc/handlers.rs::list_templates` 写成 `workflow:read`，
真实挂在 `doc:read` 组）正是这一类，且只能靠一次性脚本核出来。

判据来自 `tools/route-graph` 的 AST 输出：它现在额外产出 `perm` 列，记录每条
路由被哪些权限层包裹——`.layer(require_permission("x"))`、
`.layer(middleware::from_fn_with_state(_, require_permission("y")))`、
`.layer(require_any_permission([..] / &CONST))`、`guarded(&state, "code", ..)`、
`admin_only()`、`require_module_access/write("crate")`（记为 `module:<crate>` /
`module-write:<crate>`）。`perm` 为空表示该路由只经认证中间件或无鉴权。

比对规则（逐条注解）：
  注解 security 声明分三类：
    - `scoped`     带细码（`security(("BearerAuth" = ["a","b"]))`）
    - `anonymous`  `security(())` / `security([])`：完全匿名
    - `jwt_only`   `security(("BearerAuth" = []))`：仅登录、无 scope 码
  真实门集合 P（CSV perm 列，按 method+full_path 取并集）
  - anonymous、P 空      → 一致（公开）
  - jwt_only、P 空       → info `jwt_only_no_perm`（声明仅登录、无细码门；有无 JWT
                           认证层尚不在 perm 列抽取范围，待 route-graph auth 列识别）
  - C 非空、P 空        → MISMATCH：声明码但真实无权限门
  - anonymous、P 非空    → MISMATCH：声明公开但真实有门
  - jwt_only、P 非空    → info `jwt_only_with_gate`（声明仅登录，真实有门）
  - 都非空                → C 中任一码 c 满足其一即通过：
      c ∈ P；或 P 含 `module:<m>` / `module-write:<m>` 且 c 以 `<m>:` 开头；
      或 P 含 `admin-only`（该层表达「仅管理员」，与细码不可直接比较，记为 info）
  - 找不到对应 live 行     → SKIP（路径存在性由 check-route-annotation-paths.py 负责）

模式：
  默认          只报告，exit 0（收集读数阶段用）
  --strict      未登记的 MISMATCH → exit 1；基线内已消失的条目提示可下调
  --selftest    临时仓库反证：一致放行 / 三类不一致置红

基线：docs/api/annotation-gate-baseline.json（存量登记，只减不增）

用法：
  python3 scripts/ci/check-annotation-gate-consistency.py [--strict]
  python3 scripts/ci/check-annotation-gate-consistency.py --live-csv /tmp/routes.csv
  python3 scripts/ci/check-annotation-gate-consistency.py --selftest
"""

from __future__ import annotations

import argparse
import collections
import csv
import datetime
import json
import os
import re
import subprocess
import sys

REPO = os.path.abspath(
    os.environ.get("GATE_ROUTE_REPO")
    or os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)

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

AUTH_SCHEMES = {"BearerAuth", "ApiKeyAuth", "bearer", "oauth2"}
# 注解比真实门更细（同族）或公开但仅有模块粗门：既有债，先计 info 不阻塞
SOFT_KINDS = {
    "gate_loose", "public_with_module_gate", "handler_gate", "admin_only_annotation",
    "jwt_only_no_perm", "jwt_only_with_gate",
}
METHOD_RE = re.compile(r"[(\s](get|post|put|delete|patch|head|options|trace)\s*[,)]")
PATH_RE = re.compile(r'path\s*=\s*"([^"]+)"')
FN_RE = re.compile(r"\bfn\s+([A-Za-z0-9_]+)")
# handler 体内的权限校验（非 layer 门）：check_permission(&db, &claims, ..) 这类
# DB 校验与 require_* 层语义等价，AST 的层抽取看不到，这里按源码事实降级为 info。
HANDLER_GATE_RE = re.compile(
    r"\b(check_permission|check_module_permission|require_permission|require_any_permission"
    r"|require_module_access|require_module_write|require_scope_write|ensure_permission"
    r"|require_role|require_admin)\s*\("
)
STR_RE = re.compile(r'"([^"]*)"')
# 注解开头：容忍 `#[utoipa::path (` 这类方括号/调用名/左括号之间的空格变体。
ANN_RE = re.compile(r"#\[\s*utoipa::path\s*\(")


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
    """把 // 与 /* */ 注释替换成等长空格（保留偏移），字符串内容保留。"""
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
        if c == "\\":
            i += 2
            continue
        if c == '"':
            state = None
        i += 1
    return "".join(out)


def security_codes(block: str) -> tuple[list[str], bool, str]:
    """从 utoipa 块里抽 security 声明。

    返回 (权限码集合, 是否声明了 security, 声明类型)。声明类型：
      - `none`      没有 security 属性，不参与比对；
      - `anonymous` `security(())` / `security([])`：完全匿名（无鉴权声明）；
      - `jwt_only`  `security(("BearerAuth" = []))`：声明仅登录、无 scope 码；
      - `scoped`    `security(("BearerAuth" = ["a","b"]))`：声明细码。

    `anonymous` 与 `jwt_only` 的 codes 都为空，但语义不同：前者宣称公开，后者宣称
    需要登录。旧实现把两者都返回空集并判「一致公开」，会把「声称登录、实际装配层
    无认证」的路由静默放进公开声明统计（评审阻断 3）。
    """
    m = re.search(r"security\s*\(", block)
    if not m:
        return [], False, "none"
    i, depth = m.end() - 1, 0
    while i < len(block):
        if block[i] == "(":
            depth += 1
        elif block[i] == ")":
            depth -= 1
            if depth == 0:
                break
        i += 1
    inner = block[m.end() : i]
    literals = STR_RE.findall(inner)
    schemes = [s for s in literals if s in AUTH_SCHEMES]
    codes = [s for s in literals if s not in AUTH_SCHEMES]
    if codes:
        return codes, True, "scoped"
    if schemes:
        return [], True, "jwt_only"
    return [], True, "anonymous"


def parse_annotations(root: str):
    ann = []
    for dirpath, _, files in os.walk(os.path.join(root, "svc")):
        for fn in sorted(files):
            if not fn.endswith(".rs"):
                continue
            fp = os.path.join(dirpath, fn)
            src = open(fp, encoding="utf-8").read()
            # 预筛：绝大多数 .rs 不含 utoipa 注解，先做一次便宜的子串包含判断，
            # 跳过逐字符注释/字符串状态机（评审建议 3）；粗筛命中后再 mask 精扫，不漏。
            # 兜底用子串 `utoipa::path`：写成 `#[utoipa::path (` 空格变体时，字面量
            # 不命中也不能整文件静默跳过，交给 ANN_RE 精扫兜底。
            if "utoipa::path" not in src:
                continue
            msk = mask_comments(src)
            for m in ANN_RE.finditer(msk):
                i, depth = m.end(), 1
                while i < len(msk) and depth:
                    if msk[i] == "(":
                        depth += 1
                    elif msk[i] == ")":
                        depth -= 1
                    i += 1
                blk = msk[m.end() : i - 1]
                pm = PATH_RE.search(blk)
                if not pm:
                    continue
                mm = METHOD_RE.search(blk)
                hm = FN_RE.search(msk[i : i + 400])
                codes, has_sec, sec_kind = security_codes(blk)
                rel = os.path.relpath(fp, root)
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
                        "codes": codes,
                        "has_security": has_sec,
                        "security_kind": sec_kind,
                    }
                )
    return ann


WRITE_METHODS = {"POST", "PUT", "PATCH", "DELETE"}


def crate_assembly_floor(root: str):
    """装配层模块门：`svc/<crate>/src/main.rs` 里出现
    `.layer(from_fn(require_module_access("<crate>")))` / `require_scope_write("<crate>", ..)`
    时，该 crate 的业务路由整组被模块门包住。AST 追不到「router 作为参数传入装配函数」的
    流动（route-graph 的已知边界），这里按源码事实兜底补 `module:<crate>`。

    返回 crate → (has_access, has_scope_write)。
    """
    out = {}
    for dirpath, _, files in os.walk(os.path.join(root, "svc")):
        for fn in files:
            if fn != "main.rs":
                continue
            fp = os.path.join(dirpath, fn)
            crate = os.path.relpath(fp, root).split(os.sep)[1]
            try:
                src = open(fp, encoding="utf-8", errors="ignore").read()
            except OSError:
                continue
            access = re.search(rf'require_module_access\(\s*"{re.escape(crate)}"', src)
            scope = re.search(rf'require_scope_write\(\s*"{re.escape(crate)}"', src)
            if access or scope:
                out[crate] = (bool(access), bool(scope))
    return out


def load_live(csv_path: str | None, strict: bool):
    if not csv_path:
        bin_cands = [
            os.path.join(REPO, "target/release/route-graph"),
            os.path.join(REPO, "target/debug/route-graph"),
        ]
        binary = next((b for b in bin_cands if os.path.exists(b)), None)
        if binary is None:
            msg = "未找到 route-graph 二进制（cargo build --release --manifest-path tools/route-graph/Cargo.toml）"
            print(f"[{'FAIL' if strict else 'SKIP'}] {msg}")
            return None
        csv_path = os.path.join(REPO, "target/route-graph-live.csv")
        subprocess.run(
            [binary, "--repo", REPO, "--out", csv_path],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            cwd=REPO,
        )
    floor = crate_assembly_floor(REPO)
    by_key = collections.defaultdict(list)
    with open(csv_path, encoding="utf-8") as f:
        for r in csv.DictReader(f):
            key = (
                r["method"].upper(),
                re.sub(r":([A-Za-z0-9_]+)", r"{\1}", r["full_path"]),
            )
            perm = r.get("perm", "")
            # 装配层兜底：只补 AST 追不到的模块级门，且不覆盖已有细码；
            # main.rs 自己的公开/系统路由不补（它们不在 protected_routes 里）。
            stem = os.path.splitext(os.path.basename(r["file"]))[0]
            if not perm and stem != "main":
                fl = floor.get(r["crate"])
                if fl:
                    has_access, has_scope = fl
                    if has_access:
                        perm = f"module:{r['crate']}"
                    elif has_scope and r["method"].upper() in WRITE_METHODS:
                        perm = f"module-write:{r['crate']}"
            by_key[key].append(perm)
    return by_key


def code_prefixes(crate: str) -> set[str]:
    """crate 名与权限码命名空间不一定一致（master-data→master_data、analytics→bi）。"""
    out = {crate, crate.replace("-", "_")}
    d = DOMAIN.get(crate)
    if d:
        out.add(d)
        out.add(d.replace("-", "_"))
    return out


def family(code: str) -> tuple[str, int]:
    """码的族：首段 + 段数。`iam:read` 与 `iam:user:read` 同族（前者是后者的粗门）。"""
    segs = code.split(":")
    return segs[0], len(segs)


_SRC_CACHE: dict[str, str] = {}


def handler_body_has_gate(rel_file: str, handler: str) -> bool:
    """handler 函数体内是否自带权限校验（check_permission 等）。

    只看真调用、不看注释（mask 后匹配）。定位方式：`fn <handler>` 后第一个
    `{`，按括号配平取到匹配的 `}`，避免用正则跨函数误判。
    """
    if not handler or handler == "?":
        return False
    path = os.path.join(REPO, rel_file)
    if not os.path.isfile(path):
        return False
    src = _SRC_CACHE.get(rel_file)
    if src is None:
        try:
            src = mask_comments(open(path, encoding="utf-8", errors="ignore").read())
        except OSError:
            return False
        _SRC_CACHE[rel_file] = src
    m = re.search(rf"\bfn\s+{re.escape(handler)}\s*[(<]", src)
    if not m:
        return False
    i, n = m.end(), len(src)
    depth = 0
    started = False
    while i < n:
        c = src[i]
        if c == "{":
            depth += 1
            started = True
        elif c == "}":
            depth -= 1
            if started and depth == 0:
                return bool(HANDLER_GATE_RE.search(src[m.end(): i]))
        elif c == ";" and not started:
            # 无函数体的签名（trait 声明）→ 不是我们要找的
            return False
        i += 1
    return False


def judge(codes: list[str], real: set[str], crate: str, sec_kind: str = "anonymous"):
    """返回 None（一致）或 (类别, 说明)。

    类别：
      annotated_no_gate        注解声明码但真实无门（硬错）
      public_with_gate         声明公开但真实有具体码门（硬错）
      code_mismatch            注解码与真实门不同族（硬错）
      gate_loose               注解比真实门更细、同族（既有债，info）
      public_with_module_gate  声明公开但仅有模块级粗门（info）
      jwt_only_no_perm         声明仅登录（BearerAuth 空 scope），真实无细码门（info）
      jwt_only_with_gate       声明仅登录，真实有码/模块门（info）
    """
    if not codes and not real:
        if sec_kind == "jwt_only":
            # 声明「需要登录」但 perm 为空：perm 列只记权限层，认证中间件（JWT 层）
            # 尚不在 route-graph 抽取范围内，故先计 info 不置红；待 auth 列落地后，
            # 「声称登录、实际无认证」应升级为硬错。不计入公开声明统计。
            return ("jwt_only_no_perm",
                    "声明仅登录（BearerAuth 空 scope），真实路由无细码门；有无 JWT 认证层待 auth 列识别")
        return None
    if codes and not real:
        return ("annotated_no_gate", "注解声明了码，但真实路由无权限门")
    if real and not codes:
        fine = {p for p in real if not p.startswith("module") and p != "admin-only"}
        if sec_kind == "jwt_only":
            if fine:
                return ("jwt_only_with_gate", f"声明仅登录，真实门有具体码 {sorted(fine)}")
            return ("jwt_only_with_gate", f"声明仅登录，真实仅有模块级门 {sorted(real)}")
        if fine:
            return ("public_with_gate", f"声明公开，但真实门有具体码 {sorted(fine)}")
        return ("public_with_module_gate", f"声明公开，仅有模块级门 {sorted(real)}")
    prefixes = code_prefixes(crate)
    mods = [p.split(":", 1)[1] for p in real if p.startswith("module:") or p.startswith("module-write:")]
    loose = []
    for c in codes:
        if c in real:
            return None
        head = c.split(":", 1)[0]
        if mods and head in prefixes and any(head in code_prefixes(m) for m in mods):
            return None  # 模块级粗门：模块内任一码成立
        # 已知边界（2026-12-13 评审建议3，刻意保留）：admin-only 是 handler 体内强制的
        # 超管门，语义上已覆盖该端点；命中第一个注解码即返回 info，不再对同一条注解里
        # 的其余码做 gate_loose/code_mismatch 细分。若将来要统计「admin-only + 细码」
        # 混合注解，须先逐条核实这些端点并按只降不升原则更新基线，不能直接调整返回顺序，
        # 否则 gate_loose 等计数会上升并触发基线超支。
        if "admin-only" in real:
            return ("admin_only_annotation",
                    "真实门为 admin-only（仅管理员），注解码不参与细码比对；单列 info 供收紧")
        cf, cn = family(c)
        for r in real:
            rf, rn = family(r)
            if cf == rf and rn < cn:
                loose.append(f"{c}⊂{r}")
    if loose:
        return ("gate_loose", f"注解比真实门更细/同族：{', '.join(loose)}")
    return ("code_mismatch", f"注解码 {codes} 均不在真实门 {sorted(real)}")


def per_file_counts(items) -> dict[str, int]:
    out = collections.Counter()
    for a, _ in items:
        out[a["file"]] += 1
    return dict(sorted(out.items()))


def load_baseline(path: str):
    if not os.path.exists(path):
        return {"per_file": {}, "total": 0}
    return json.load(open(path, encoding="utf-8"))


def run(csv_path, baseline_path, strict, update_baseline) -> int:
    if update_baseline and (os.environ.get("CI") or os.environ.get("GITHUB_ACTIONS")):
        print("[Gate AG] FAIL: CI 环境禁止 --update-baseline；基线只能在本地按真实修复下调，"
              "并手写 updated_at（只允许下降）。")
        return 1
    live = load_live(csv_path, strict)
    if live is None:
        return 1 if strict else 0
    ann = parse_annotations(REPO)

    baseline = load_baseline(baseline_path)
    base_per_file = baseline.get("per_file", {})
    base_total = int(baseline.get("total", 0))

    counts = collections.Counter()
    hard, soft, skips = [], [], 0
    public_ann = 0
    jwt_ann = 0
    for a in ann:
        a["norm"] = normalize(a["path"], a["domain"])
        rows = live.get((a["method"], a["norm"]))
        if rows is None:
            skips += 1
            continue
        if not a["has_security"]:
            counts["no_security"] += 1
            continue
        if not a["codes"]:
            if a["security_kind"] == "jwt_only":
                jwt_ann += 1
            else:
                public_ann += 1
        real = {p for r in rows for p in r.split(",") if p}
        verdict = judge(a["codes"], real, a["crate"], a["security_kind"])
        if (
            verdict is not None
            and verdict[0] == "annotated_no_gate"
            and handler_body_has_gate(a["file"], a["handler"])
        ):
            verdict = ("handler_gate", "handler 体内 check_permission（非 layer 门，info）")
        if verdict is None:
            counts["ok"] += 1
            continue
        counts[verdict[0]] += 1
        if verdict[0] in SOFT_KINDS:
            soft.append((a, verdict))
        else:
            hard.append((a, verdict))

    print(
        f"注解 {len(ann)} 条；匹配 live {len(ann) - skips}；无 security 属性 {counts['no_security']}；"
        f"公开声明 {public_ann}；仅登录声明 {jwt_ann}；未匹配 live {skips}"
    )
    print(f"  一致 {counts['ok']}；硬错 {len(hard)}；宽松（既有债）{len(soft)}")
    if hard:
        print("  [MISMATCH] file:line  METHOD path  handler | codes vs real")
        for a, (kind, msg) in hard:
            print(
                f"    {a['file']}:{a['line']} {a['method']} {a['norm']} {a['handler']}"
                f" | {kind}: {msg}"
            )
    if soft:
        print(
            f"  [INFO] gate_loose {counts['gate_loose']} / public_with_module_gate "
            f"{counts['public_with_module_gate']} / handler_gate {counts['handler_gate']} "
            f"/ admin_only_annotation {counts['admin_only_annotation']} / jwt_only_no_perm "
            f"{counts['jwt_only_no_perm']} / jwt_only_with_gate {counts['jwt_only_with_gate']}"
            "（不阻塞；单独计数供后续收紧）"
        )

    now_per_file = per_file_counts(hard)
    over = {f: (n, base_per_file.get(f, 0)) for f, n in now_per_file.items() if n > base_per_file.get(f, 0)}
    reduced = {f: (base_per_file[f], n) for f, n in base_per_file.items() if n > now_per_file.get(f, n) }
    print(f"  基线 {baseline.get('updated_at', 'n/a')}：total={base_total}（当前 {len(hard)}）；"
          f"超基线文件 {len(over)}；可下调文件 {len(reduced)}")
    for f, (n, b) in sorted(over.items()):
        print(f"    [NEW] {f}: {b} → {n}")
    for f, (b, n) in sorted(reduced.items())[:20]:
        print(f"    [可下调] {f}: {b} → {n}")

    if update_baseline:
        if len(hard) > base_total or over:
            print(f"[Gate AG] FAIL: --update-baseline 拒绝：棘轮只允许下降。")
            if len(hard) > base_total:
                print(f"  当前硬错 {len(hard)} 超出基线 total {base_total}，不得写大基线。")
            # 逐文件比对：防止「A 文件修掉 3 条、B 文件新增 3 条」总量持平却漏棘轮
            # （评审建议 4）。任一文件当前数超过基线即拒绝写盘。
            for f, (n, b) in sorted(over.items()):
                print(f"  文件超基线：{f}：{b} → {n}")
            return 1
        data = {
            "_comment": "注解 security 码 vs 路由真实权限门（route-graph perm），按文件计数的存量棘轮；"
                        "只允许下降：修掉一条即下调该文件计数并手写 updated_at。",
            "authority": "db",
            "updated_at": datetime.date.today().isoformat(),
            "total": len(hard),
            "per_file": now_per_file,
        }
        os.makedirs(os.path.dirname(baseline_path), exist_ok=True)
        with open(baseline_path, "w", encoding="utf-8") as fh:
            json.dump(data, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        print(f"  基线已写入 {os.path.relpath(baseline_path, REPO)}（total={len(hard)}）")
        return 0

    if strict and over:
        print("\n[Gate AG] FAIL：以下文件的注解/权限门不一致超出基线（只允许下降）")
        print("处理：按路由挂载块的真实 require_permission 改注解；确为设计例外时在 PR 说明后下调基线。")
        return 1
    print("[Gate AG] PASS" + ("（strict）" if strict else "（只报告模式）"))
    return 0


def selftest() -> int:
    import tempfile

    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        svc = os.path.join(tmp, "svc", "demo", "src")
        os.makedirs(svc, exist_ok=True)
        rs = os.path.join(svc, "routes.rs")
        csv_path = os.path.join(tmp, "live.csv")
        # 真实门：/api/demo/orders GET 挂 demo:read；/api/demo/orders POST 挂 demo:write；/api/demo/ping 无门
        open(csv_path, "w", encoding="utf-8").write(
            "method,full_path,path,handler,crate,file,line,perm\n"
            "GET,/api/demo/orders,/orders,list_orders,demo,svc/demo/src/routes.rs,1,demo:read\n"
            "POST,/api/demo/orders,/orders,create_order,demo,svc/demo/src/routes.rs,1,demo:write\n"
            "GET,/api/demo/ping,/ping,ping,demo,svc/demo/src/routes.rs,1,\n"
            "GET,/api/demo/admin,/admin,admin_route,demo,svc/demo/src/routes.rs,1,admin-only\n"
        )

        def write(sec: str, method: str, path: str, handler: str):
            open(rs, "w", encoding="utf-8").write(
                "#[utoipa::path(\n"
                f"    path = \"{path}\",\n"
                f"    {method},\n"
                f"    security(({sec})),\n"
                "    responses((status = 200))\n"
                ")]\n"
                f"pub async fn {handler}() {{}}\n"
            )

        def write_body(sec: str, method: str, path: str, handler: str, body: str):
            open(rs, "w", encoding="utf-8").write(
                "#[utoipa::path(\n"
                f"    path = \"{path}\",\n"
                f"    {method},\n"
                f"    security(({sec})),\n"
                "    responses((status = 200))\n"
                ")]\n"
                f"pub async fn {handler}() {{\n"
                f"{body}\n"
                "}\n"
            )

        def run_script(extra=None, clear_ci=False, env_extra=None):
            cmd = [
                sys.executable,
                os.path.abspath(__file__),
                "--live-csv",
                csv_path,
                "--baseline",
                os.path.join(tmp, "none.json"),
                "--strict",
            ] + (extra or [])
            env = dict(os.environ, GATE_ROUTE_REPO=tmp)
            # selftest 跑在临时目录自证：默认剥离 CI 写基线禁令，避免它短路
            # 下方要测的越界断言；需要复现 CI 前置拦截时再用 env_extra 注入。
            if clear_ci:
                env.pop("CI", None)
                env.pop("GITHUB_ACTIONS", None)
            if env_extra:
                env.update(env_extra)
            return subprocess.run(cmd, cwd=tmp, capture_output=True, text=True, env=env)

        # 1) 一致：码与真实门相同 → PASS
        write('"BearerAuth" = ["demo:read"]', "get", "/demo/orders", "list_orders")
        r = run_script()
        if r.returncode != 0:
            fails.append(f"一致未放行 exit={r.returncode}\n{r.stdout}")
        # 2) 码错但合法（demo:write 声明在 GET）→ 置红
        write('"BearerAuth" = ["demo:write"]', "get", "/demo/orders", "list_orders")
        r = run_script()
        if r.returncode != 1 or "code_mismatch" not in r.stdout:
            fails.append(f"码错未置红 exit={r.returncode}\n{r.stdout}")
        # 3) 无门路由声明码 → 置红
        write('"BearerAuth" = ["demo:read"]', "get", "/demo/ping", "ping")
        r = run_script()
        if r.returncode != 1 or "annotated_no_gate" not in r.stdout:
            fails.append(f"无门声明码未置红 exit={r.returncode}\n{r.stdout}")
        # 4) 有门路由声明公开 → 置红
        write("", "get", "/demo/orders", "list_orders")
        r = run_script()
        if r.returncode != 1 or "public_with_gate" not in r.stdout:
            fails.append(f"有门声明公开未置红 exit={r.returncode}\n{r.stdout}")
        # 5) 无门路由声明公开 → PASS
        write("", "get", "/demo/ping", "ping")
        r = run_script()
        if r.returncode != 0:
            fails.append(f"公开对公开未放行 exit={r.returncode}\n{r.stdout}")
        # 6) 无门路由声明码，但 handler 体内有 check_permission → info 降级、PASS
        write_body(
            '"BearerAuth" = ["demo:read"]', "get", "/demo/ping", "ping",
            "    check_permission(&db, &claims, &DemoPermission::Read).await?;",
        )
        r = run_script()
        if r.returncode != 0 or "handler_gate" not in r.stdout:
            fails.append(f"handler 内校验未降级 info exit={r.returncode}\n{r.stdout}")
        # 7) 反证：check_permission 只出现在注释里 → 仍按无门置红
        write_body(
            '"BearerAuth" = ["demo:read"]', "get", "/demo/ping", "ping",
            "    // TODO: check_permission(&db, &claims, &DemoPermission::Read)",
        )
        r = run_script()
        if r.returncode != 1 or "annotated_no_gate" not in r.stdout:
            fails.append(f"注释里的 check_permission 被误放行 exit={r.returncode}\n{r.stdout}")
        # 8) admin-only 真实门：注解码不参与细码比对，计 info（不阻塞）但必须可见
        write('"BearerAuth" = ["demo:read"]', "get", "/demo/admin", "admin_route")
        r = run_script()
        if r.returncode != 0 or "admin_only_annotation" not in r.stdout:
            fails.append(f"admin-only 未单列 info exit={r.returncode}\n{r.stdout}")
        # 9) 反证：硬错超出基线 total 时 --update-baseline 必须拒绝写大（只降不升）。
        #    剥离 CI 写基线禁令，测的是越界棘轮本身（不是被 CI 前置短路）。
        write('"BearerAuth" = ["demo:write"]', "get", "/demo/orders", "list_orders")
        baseline = os.path.join(tmp, "none.json")
        json.dump({"total": 0, "per_file": {}}, open(baseline, "w", encoding="utf-8"))
        r = run_script(["--update-baseline"], clear_ci=True)
        if r.returncode != 1 or "超出基线" not in r.stdout:
            fails.append(f"越界基线未拒绝 exit={r.returncode}\n{r.stdout}")
        base_after = json.load(open(baseline, encoding="utf-8"))
        if int(base_after.get("total", -1)) != 0:
            fails.append("越界时基线被写大")
        # 10) 反证：CI 环境（CI/GITHUB_ACTIONS）一律禁止 --update-baseline，前置拦截且不写基线
        json.dump({"total": 0, "per_file": {}}, open(baseline, "w", encoding="utf-8"))
        r = run_script(["--update-baseline"], env_extra={"CI": "1"})
        if r.returncode != 1 or "CI 环境禁止" not in r.stdout:
            fails.append(f"CI 环境未拦截 --update-baseline exit={r.returncode}\n{r.stdout}")
        base_after = json.load(open(baseline, encoding="utf-8"))
        if int(base_after.get("total", -1)) != 0:
            fails.append("CI 禁止路径下基线被写大")

        # 11) 仅登录声明（BearerAuth=[]）+ 无细码门 → info jwt_only_no_perm，
        #     不计入公开声明（评审阻断 3：旧实现把「声称登录、实际无门」并进公开一致）。
        write('"BearerAuth" = []', "get", "/demo/ping", "ping")
        r = run_script()
        if r.returncode != 0 or "jwt_only_no_perm" not in r.stdout:
            fails.append(f"仅登录无门未降级 info exit={r.returncode}\n{r.stdout}")
        if "公开声明 0" not in r.stdout or "仅登录声明 1" not in r.stdout:
            fails.append(f"仅登录声明被并入公开声明统计\n{r.stdout}")

        # 12) 逐文件棘轮：total 持平但某文件新增，--update-baseline 仍须拒绝
        #     （评审建议 4：防止 A 修 B 增总量抵消漏棘轮）。
        write('"BearerAuth" = ["demo:write"]', "get", "/demo/orders", "list_orders")
        json.dump(
            {"total": 1, "per_file": {"svc/demo/src/routes.rs": 0}},
            open(baseline, "w", encoding="utf-8"),
        )
        r = run_script(["--update-baseline"], clear_ci=True)
        if r.returncode != 1 or "文件超基线" not in r.stdout:
            fails.append(f"逐文件超基线未拒绝 exit={r.returncode}\n{r.stdout}")
        if json.load(open(baseline, encoding="utf-8"))["per_file"]["svc/demo/src/routes.rs"] != 0:
            fails.append("逐文件超基线时基线被写盘")

        # 13) 反证：`#[utoipa::path (` 空格变体不被预筛跳过，仍 ANN_RE 精扫置红。
        #     若变体被整文件跳过，ping 无门声明码不会产出 annotated_no_gate。
        variant = os.path.join(svc, "variant.rs")
        open(variant, "w", encoding="utf-8").write(
            "#[utoipa::path (\n"
            '    path = "/demo/ping",\n'
            "    get,\n"
            '    security(("BearerAuth" = ["demo:read"])),\n'
            "    responses((status = 200))\n"
            "]\n"
            "pub async fn variant_ping() {}\n"
        )
        r = run_script()
        if r.returncode != 1 or "annotated_no_gate" not in r.stdout:
            fails.append(f"空格变体注解被预筛跳过 exit={r.returncode}\n{r.stdout}")

    if fails:
        print("[annotation-gate-consistency-selftest] SELFTEST FAIL")
        for f in fails:
            print("  - " + f)
        return 1
    print("[annotation-gate-consistency-selftest] SELFTEST PASS：一致放行 / 码错·无门声明·公开声明 三类置红 / handler 内校验与 admin-only 降级 info（注释不生效）")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--live-csv")
    ap.add_argument("--baseline", default=os.path.join(REPO, "docs/api/annotation-gate-baseline.json"))
    ap.add_argument("--strict", action="store_true")
    ap.add_argument("--update-baseline", action="store_true", help="按当前读数重写按文件计数的存量基线")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    return run(args.live_csv, args.baseline, args.strict, args.update_baseline)


if __name__ == "__main__":
    sys.exit(main())
