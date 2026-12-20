#!/usr/bin/env python3
"""Gate OA: OpenAPI 空 security 占位棘轮（12-06-04，12-08 端点级台账化）。

`security(("BearerAuth" = []))` 在 OpenAPI 语义里是「需要 Bearer 认证但不要求 OAuth
scope」（JWT-only），并非匿名；它表达的是「该端点没有细粒度模块权限码」。

治理模型（2026-12-08 起）：
- 真实 `#[utoipa::path]` 属性内的空 scope 命中，按 method+path 与
  `config/openapi-security-exemptions.json` 匹配：
  * jwt_only：设计上仅需登录（个人资源/认证生命周期/审计自查/公开健康检查）；
  * blocked：暂不能补码的挂起项，分两类——① 完全匿名缺认证/权限门；
    ② 已 Bearer 认证（JWT-only）但缺对象级/成员归属授权（member-check-pending）；
    起因含缺种子码/运行时门/跨域/公开双通道，需先完成 required_action。
- 未登记的空 scope 一律 FAIL（新增漏标必须补真实权限码，或在台账显式登记理由）。
- `security(())` 完全匿名端点：public 为制度性公开；blocked 为运行时门暂缺的挂起项，
  必须带非空 required_action，否则 FAIL（防止把「实际匿名但应补门」悄悄合法化）。
- 注释、文档字符串、普通字符串里的示例文本由注释/字符串感知扫描自动排除（修复
  scm permission_contract_ratchet.rs 注释被朴素 count 误计的问题）。
- 台账为人工治理文件，`--update` 不会覆盖其中的 reason/source。

兼容：若 `config/openapi-security-exemptions.json` 不存在，则回退旧的数字基线模式
（`config/openapi-security-ratchet.json` 的 baseline/per_module），供历史环境与
selftest 使用。

用法：
  python3 scripts/ci/check-openapi-security-ratchet.py --check
  python3 scripts/ci/check-openapi-security-ratchet.py --selftest
  python3 scripts/ci/check-openapi-security-ratchet.py --update   # 仅旧数字模式
"""
import argparse
import glob
import json
import os
import re
import sys
from datetime import date

BASELINE = "config/openapi-security-ratchet.json"
EXEMPTIONS = "config/openapi-security-exemptions.json"
NEEDLE = 'security(("BearerAuth" = []))'
# 完全匿名声明：`security(())` / `security([])`。它等价于「无认证」，棘轮以前只认
# `("BearerAuth" = [])`（JWT-only），于是 `(())` 可以绕过计数——2026-12-12 #1553 评审指出。
# 现在单列 `public` 类别，按 method+path 登记台账，未登记即 FAIL。
PUBLIC_RE = re.compile(r"security\(\s*\(\s*\)\s*\)|security\(\s*\[\s*\]\s*\)")
# 兼容多行（method 独占一行）与单行（#[utoipa::path(get, ...)]）两种写法。
METHOD_RE = re.compile(r"[(\s](get|post|put|delete|patch|head|options|trace)\s*[,)]")
PATH_RE = re.compile(r'path\s*=\s*"([^"]+)"')
FN_RE = re.compile(r"\bfn\s+([A-Za-z0-9_]+)")
UTOIPA_START = "#[utoipa::path("


def mask_comments_and_strings(src: str) -> str:
    """把注释与双引号字符串内容替换为等长空格（保留换行与列号），避免误计示例文本。

    不处理 char literal（生命周期 `'a` 与字符字面量可能跨多行，且不可能包含本 NEEDLE），
    以免错误吞掉真实代码。
    """
    out = list(src)
    i, n = 0, len(src)
    state = "code"
    while i < n:
        c = src[i]
        if state == "code":
            if c == "/" and i + 1 < n and src[i + 1] == "/":
                out[i] = out[i + 1] = " "
                i += 2
                state = "line"
                continue
            if c == "/" and i + 1 < n and src[i + 1] == "*":
                out[i] = out[i + 1] = " "
                i += 2
                state = "block"
                continue
            if c == '"':
                # 保留开引号（NEEDLE 含字符串字面量），仅切换到 string 状态。
                i += 1
                state = "string"
                continue
            i += 1
        elif state == "line":
            if c == "\n":
                state = "code"
            else:
                out[i] = " "
            i += 1
        elif state == "block":
            if c == "*" and i + 1 < n and src[i + 1] == "/":
                out[i] = out[i + 1] = " "
                i += 2
                state = "code"
                continue
            if c != "\n":
                out[i] = " "
            i += 1
        elif state == "string":
            # 字符串内容必须保留：NEEDLE 本身含 "BearerAuth" 字面量；
            # 进入 string 状态仅为避免把字符串里的 // 误判为注释。
            if c == "\\" and i + 1 < n:
                i += 2
                continue
            if c == '"':
                state = "code"
            i += 1
    return "".join(out)


def locate(f: str, idx: int, masked_lines, raw_lines, root: str) -> dict:
    """把命中行定位回它所属的 utoipa 块（method/path/handler）。"""
    start = idx
    for j in range(idx, max(-1, idx - 80), -1):
        if UTOIPA_START in raw_lines[j]:
            start = j
            break
    fn_line, fn = None, ""
    for k in range(idx, min(len(raw_lines), idx + 40)):
        m = FN_RE.search(raw_lines[k])
        if m:
            fn_line, fn = k, m.group(1)
            break
    end = fn_line if fn_line is not None else idx + 15
    block = "\n".join(raw_lines[start:end + 1])
    mm = METHOD_RE.search(block)
    mp = PATH_RE.search(block)
    rel = os.path.relpath(f, root)
    return {
        "file": rel,
        "line": idx + 1,
        "module": rel.split(os.sep)[1] if rel.startswith("svc" + os.sep) else "?",
        "method": mm.group(1).upper() if mm else None,
        "path": mp.group(1) if mp else None,
        "handler": fn or None,
    }


def scan_public(root: str = "."):
    """完全匿名（`security(())`）端点，注释/字符串里的示例不计。

    必须在整个 masked 文本上做块级匹配：`security(` 与内层 `()`/`[]` 可能分属
    多行（utoipa 属性常见的逐行写法），若逐行 search，跨行的 `security(\\n ()\\n)`
    会被漏扫（2026-12-13 评审建议1）。命中行号取 match 起点所在行。
    """
    hits = []
    pattern = os.path.join(root, "svc/*/src/**/*.rs")
    for f in sorted(glob.glob(pattern, recursive=True)):
        try:
            raw = open(f, encoding="utf-8", errors="ignore").read()
        except OSError:
            continue
        masked = mask_comments_and_strings(raw)
        raw_lines = raw.splitlines()
        for m in PUBLIC_RE.finditer(masked):
            idx = masked.count("\n", 0, m.start())
            hits.append(locate(f, idx, masked.splitlines(), raw_lines, root))
    return hits


def scan_placeholders(root: str = "."):
    """返回真实 utoipa 属性内的空 scope 命中列表（注释/字符串已排除）。"""
    hits = []
    pattern = os.path.join(root, "svc/*/src/**/*.rs")
    for f in sorted(glob.glob(pattern, recursive=True)):
        try:
            raw = open(f, encoding="utf-8", errors="ignore").read()
        except OSError:
            continue
        masked = mask_comments_and_strings(raw)
        lines = raw.splitlines()
        for idx, line in enumerate(masked.splitlines()):
            if NEEDLE not in line:
                continue
            start = idx
            for j in range(idx, max(-1, idx - 80), -1):
                if UTOIPA_START in lines[j]:
                    start = j
                    break
            fn_line, fn = None, ""
            for k in range(idx, min(len(lines), idx + 40)):
                m = FN_RE.search(lines[k])
                if m:
                    fn_line, fn = k, m.group(1)
                    break
            end = fn_line if fn_line is not None else idx + 15
            block = "\n".join(lines[start:end + 1])
            mm = METHOD_RE.search(block)
            mp = PATH_RE.search(block)
            rel = os.path.relpath(f, root)
            hits.append({
                "file": rel,
                "line": idx + 1,
                "module": rel.split(os.sep)[1] if rel.startswith("svc" + os.sep) else "?",
                "method": mm.group(1).upper() if mm else None,
                "path": mp.group(1) if mp else None,
                "handler": fn or None,
            })
    return hits


def blocked_age(since: str) -> str:
    """挂起时长展示：YYYY-MM-DD → 'N 天前挂起'；缺省/非法 → '日期未登记'。仅展示，不改判据。"""
    since = (since or "").strip()
    if not since:
        return "日期未登记"
    try:
        d = date.fromisoformat(since)
    except ValueError:
        return "日期未登记"
    days = (date.today() - d).days
    if days < 0:
        return "挂起日期在未来"
    return f"{days} 天前挂起"


def load_exemptions(root: str = "."):
    path = os.path.join(root, EXEMPTIONS)
    if not os.path.exists(path):
        return None
    data = json.load(open(path, encoding="utf-8"))
    keys = {}
    for section in ("jwt_only", "blocked"):
        for e in data.get(section, []):
            keys[(e.get("method"), e.get("path"))] = section
    return data, keys


def check_ledger(root: str = ".") -> int:
    hits = scan_placeholders(root)
    loaded = load_exemptions(root)
    if loaded is None:
        return check_legacy(root, hits)

    data, keys = loaded
    unregistered, per_module, section_hits = [], {}, {"jwt_only": 0, "blocked": 0}
    blocked_entries = data.get("blocked", [])
    blocked_by_key = {
        (e.get("method"), e.get("path")): e for e in blocked_entries
    }
    # 空 scope（BearerAuth=[]）登记 blocked 的 member-check-pending 挂起：与匿名
    # blocked 同样须在 WARN 打明细，否则只贡献一句计数，合并前没人看到这条授权缺口。
    blocked_jwt_hits = []
    for h in hits:
        per_module[h["module"]] = per_module.get(h["module"], 0) + 1
        key = (h["method"], h["path"])
        section = keys.get(key)
        if section is None:
            unregistered.append(h)
        else:
            section_hits[section] += 1
            if section == "blocked":
                blocked_jwt_hits.append((h, blocked_by_key.get(key)))

    # 完全匿名 `security(())`：
    #   public  = 制度上确认无需认证的公开端点；
    #   blocked = 运行时认证/权限门暂缺、必须先完成 required_action 的挂起项
    #             （不得当作「合法匿名」长期放行）。
    public_hits = scan_public(root)
    public_entries = data.get("public", [])
    public_by_key = {
        (e.get("method"), e.get("path")): e for e in public_entries
    }
    public_keys = set(public_by_key)
    public_unregistered = []
    public_missing_reason = []
    blocked_missing_action = []
    blocked_anon_hits = []
    for h in public_hits:
        key = (h["method"], h["path"])
        pe = public_by_key.get(key)
        if pe is not None:
            # public 是「制度上确认匿名」的结论，必须留痕依据；与 blocked 的
            # required_action 对称，防止把「没补门」悄悄写成「本来就公开」。
            if not str(pe.get("reason", "")).strip():
                public_missing_reason.append(h)
            continue
        be = blocked_by_key.get(key)
        if be is not None:
            if not str(be.get("required_action", "")).strip():
                blocked_missing_action.append(h)
            else:
                blocked_anon_hits.append((h, be))
            continue
        public_unregistered.append(h)

    detail = " ".join(f"{k}={v}" for k, v in sorted(per_module.items(), key=lambda x: -x[1]))
    if unregistered:
        print(f"[Gate OA] FAIL: {len(unregistered)} 个空 scope 端点未登记到 {EXEMPTIONS}")
        for h in unregistered:
            print(f"  {h['file']}:{h['line']} {h['method'] or '?'} {h['path'] or '<unparsed>'} "
                  f"{h['handler'] or ''}".rstrip())
        print("  处理：补真实权限码；若确为 JWT-only/挂起，在台账 jwt_only/blocked 显式登记并写明理由。")
        return 1
    if blocked_missing_action:
        print(f"[Gate OA] FAIL: {len(blocked_missing_action)} 个 security(()) 端点登记为 blocked "
              f"但缺少非空 required_action")
        for h in blocked_missing_action:
            print(f"  {h['file']}:{h['line']} {h['method'] or '?'} {h['path'] or '<unparsed>'} "
                  f"{h['handler'] or ''}".rstrip())
        print("  处理：blocked 仅用于「运行时门暂缺」的挂起项，必须写明上线前要完成的认证/权限动作；"
              "若确为公开端点请改登记 public，否则补门并把注解改为 BearerAuth 空 scope/具体码。")
        return 1
    if public_missing_reason:
        print(f"[Gate OA] FAIL: {len(public_missing_reason)} 个 security(()) 端点登记为 public "
              f"但缺少非空 reason（制度性公开依据）")
        for h in public_missing_reason:
            print(f"  {h['file']}:{h['line']} {h['method'] or '?'} {h['path'] or '<unparsed>'} "
                  f"{h['handler'] or ''}".rstrip())
        print("  处理：public 仅用于制度上确认无需认证的端点，必须写明公开依据（认证生命周期/"
              "健康探活/静态信息/认证前实时通道等）；若运行时认证门暂缺，改登记 blocked 并写 "
              "required_action；否则补门并把注解改为 BearerAuth 空 scope/具体码。")
        return 1

    if public_unregistered:
        print(f"[Gate OA] FAIL: {len(public_unregistered)} 个 security(()) 完全匿名端点未登记到 "
              f"{EXEMPTIONS} 的 public/blocked 类")
        for h in public_unregistered:
            print(f"  {h['file']}:{h['line']} {h['method'] or '?'} {h['path'] or '<unparsed>'} "
                  f"{h['handler'] or ''}".rstrip())
        print("  处理：若确为公开端点（无认证），在台账 public 登记理由；若运行时门暂缺，登记 "
              "blocked 并写 required_action；否则改回具体权限码或 JWT-only。")
        return 1

    n_jwt = len(data.get("jwt_only", []))
    n_blocked = len(data.get("blocked", []))
    n_public = len(data.get("public", []))
    pu = {(h["method"], h["path"]) for h in public_hits}
    n_public_routes = len(pu & public_keys)
    n_blocked_anon = len({(h["method"], h["path"]) for h, _ in blocked_anon_hits})
    # 两类 blocked 挂起合并打明细：匿名缺认证（anonymous-pending-auth）与已认证缺归属
    # 授权（member-check-pending）。后者只出现在空 scope BearerAuth= 注解里，旧实现
    # 只计数不打印明细（评审阻断 2），合并前看不到这条授权缺口。
    blocked_all = (
        [("anonymous", h, be) for h, be in blocked_anon_hits]
        + [("member-check", h, be) for h, be in blocked_jwt_hits]
    )
    print(f"[Gate OA] PASS: 空 scope 命中 {len(hits)}（JWT-only {section_hits['jwt_only']} / "
          f"blocked {section_hits['blocked']}）；完全匿名 security(()) {len(public_hits)} 处"
          f"（{len(pu)} 条路由：public {n_public_routes} / blocked 匿名挂起 {n_blocked_anon}）；"
          f"未登记 0")
    print(f"  台账条目 jwt_only={n_jwt} blocked={n_blocked} public={n_public}")
    print(f"  明细：{detail}")
    if blocked_all:
        print(f"  [WARN] {len(blocked_all)} 处端点处于 blocked 挂起（须完成 "
              f"required_action 后迁移并删除条目）：")
        for tag, h, be in blocked_all:
            action = str(be.get("required_action", "")).replace("\n", " ") if be else ""
            cls = str(be.get("class", "")).strip() if be else ""
            label = cls or tag
            since = str(be.get("since", "")).strip() if be else ""
            print(f"    [{label}] {h['method'] or '?'} {h['path'] or '<unparsed>'} "
                  f"{h['handler'] or ''} -> {blocked_age(since)}")
            if action:
                print(f"        处理：{action[:140]}")

    # 孤儿台账条目（已补码/路径漂移）：非阻塞提示，便于清理。
    # blocked 可承载 security(()) 匿名挂起，故同时对照匿名命中集合；public 条目对照
    # 匿名命中集合，路径改名/补门后不再被引用的孤儿会一并提示（评审建议 5）。
    live_keys = {(h["method"], h["path"]) for h in hits}
    anon_keys = {(h["method"], h["path"]) for h in public_hits}
    orphans = []
    for section in ("jwt_only", "blocked", "public"):
        for e in data.get(section, []):
            key = (e.get("method"), e.get("path"))
            if section == "jwt_only" and key in live_keys:
                continue
            if section == "blocked" and (key in live_keys or key in anon_keys):
                continue
            if section == "public" and key in anon_keys:
                continue
            orphans.append(f"{section}:{e.get('method')} {e.get('path')}")
    if orphans:
        print(f"  [warn] {len(orphans)} 条台账在当前源码无对应命中（可能已补码/路径变更/改类），可清理：")
        for o in orphans[:20]:
            print(f"    - {o}")
    return 0


def check_legacy(root: str, hits=None) -> int:
    """旧数字基线模式（无 exemptions 台账时使用，兼容 selftest 与历史环境）。"""
    if hits is None:
        hits = scan_placeholders(root)
    total = len(hits)
    per = {}
    for h in hits:
        per[h["module"]] = per.get(h["module"], 0) + 1
    base_path = os.path.join(root, BASELINE)
    if not os.path.exists(base_path):
        print(f"[Gate OA] FAIL: 缺少基线 {BASELINE} 且无 {EXEMPTIONS}")
        return 1
    data = json.load(open(base_path, encoding="utf-8"))
    base = int(data.get("baseline", 0))
    detail = " ".join(f"{k}={v}" for k, v in sorted(per.items(), key=lambda x: -x[1]))
    if total > base:
        print(f"[Gate OA] FAIL: 空 security 占位 {total} > 基线 {base}")
        print(f"  明细：{detail}")
        print("  新增端点请写具体权限码；确需豁免的，在 PR 说明后下调基线（--update）或登记台账。")
        return 1
    state = "可下调" if total < base else "持平"
    print(f"[Gate OA] PASS: 空 security 占位 {total} / 基线 {base}（{state}）")
    print(f"  明细：{detail}")
    return 0


def update_legacy(root: str) -> int:
    hits = scan_placeholders(root)
    total = len(hits)
    per = {}
    for h in hits:
        per[h["module"]] = per.get(h["module"], 0) + 1
    base_path = os.path.join(root, BASELINE)
    data = json.load(open(base_path, encoding="utf-8")) if os.path.exists(base_path) else {}
    data["baseline"] = total
    data["per_module"] = per
    json.dump(data, open(base_path, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
    open(base_path, "a", encoding="utf-8").write("\n")
    print(f"[Gate OA] 基线已更新为 {total}")
    return 0


def selftest_legacy() -> bool:
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        os.makedirs(os.path.join(tmp, "svc", "demo", "src"))
        os.makedirs(os.path.join(tmp, "config"))
        doc = os.path.join(tmp, "svc", "demo", "src", "routes.rs")
        base = os.path.join(tmp, "config", "openapi-security-ratchet.json")

        def write(n):
            body = "\n".join("    %s" % NEEDLE for _ in range(n))
            open(doc, "w").write("fn routes() {\n%s\n}\n" % body)

        def write_baseline(n):
            json.dump({"baseline": n, "per_module": {}}, open(base, "w"))

        def run():
            import subprocess
            return subprocess.run(
                [sys.executable, os.path.abspath(__file__), "--check"],
                cwd=tmp, capture_output=True, text=True)

        write(1); write_baseline(1)
        if run().returncode != 0:
            print("[openapi-security-ratchet-selftest] FAIL: 基线内占位未放行")
            return False
        write(2)
        if run().returncode != 1:
            print("[openapi-security-ratchet-selftest] FAIL: 超基线未置红")
            return False
        write(0)
        r = run()
        if r.returncode != 0 or "可下调" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: 下降未提示可下调")
            return False
    print("[openapi-security-ratchet-selftest] PASS（旧数字模式：持平/下降/超基线）")
    return True


def selftest_ledger() -> bool:
    import tempfile
    import subprocess
    with tempfile.TemporaryDirectory() as tmp:
        os.makedirs(os.path.join(tmp, "svc", "demo", "src"))
        os.makedirs(os.path.join(tmp, "config"))
        src = os.path.join(tmp, "svc", "demo", "src", "routes.rs")
        led = os.path.join(tmp, "config", "openapi-security-exemptions.json")

        def run():
            return subprocess.run(
                [sys.executable, os.path.abspath(__file__), "--check"],
                cwd=tmp, capture_output=True, text=True)

        # 已登记端点 + 注释中的示例文本：应 PASS，且注释不计。
        open(src, "w").write(
            '#[utoipa::path(get, security(("BearerAuth" = [])), path = "/a")]\n'
            "async fn a() {}\n"
            "// security((\"BearerAuth\" = [])) 注释示例\n"
        )
        json.dump({"version": 1, "jwt_only": [
            {"method": "GET", "path": "/a", "handler": "a", "module": "demo", "source": "x"}
        ], "blocked": []}, open(led, "w"))
        r = run()
        if r.returncode != 0 or "未登记 0" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: 已登记+注释应放行\n", r.stdout, r.stderr)
            return False

        # 新增未登记端点：必须 FAIL。
        with open(src, "a") as fh:
            fh.write('#[utoipa::path(post, security(("BearerAuth" = [])), path = "/b")]\n'
                     "async fn b() {}\n")
        r = run()
        if r.returncode != 1 or "/b" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: 未登记端点未置红\n", r.stdout)
            return False

        # 完全匿名 security(())：未登记 → FAIL（此前只认 BearerAuth 空 scope，可绕过）
        # 先把上一步的 /b 正常登记，隔离出 public 这一类。
        data = json.load(open(led))
        data["jwt_only"].append({"method": "POST", "path": "/b", "handler": "b",
                                 "module": "demo", "source": "x", "class": "auth-lifecycle"})
        json.dump(data, open(led, "w"))
        with open(src, "a") as fh:
            fh.write('#[utoipa::path(get, security(()), path = "/pub")]\n'
                     "async fn pub_h() {}\n")
        r = run()
        if r.returncode != 1 or "public" not in r.stdout or "/pub" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: security(()) 未登记未置红\n", r.stdout)
            return False
        # 登记到 public 类后 → PASS
        data = json.load(open(led))
        data["public"] = [{"method": "GET", "path": "/pub", "handler": "pub_h",
                           "module": "demo", "source": "x", "class": "public-endpoint",
                           "reason": "selftest 公开端点"}]
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 0 or "未登记 0" not in r.stdout or "public 1" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: public 台账登记后未放行\n", r.stdout)
            return False

        # security(()) 登记 blocked 但缺 required_action → FAIL（不得把匿名挂起合法化）
        data = json.load(open(led))
        data["public"] = []
        data["blocked"] = [{
            "method": "GET", "path": "/pub", "handler": "pub_h",
            "module": "demo", "source": "x", "class": "anonymous-pending-auth",
        }]
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 1 or "required_action" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: blocked 匿名缺 required_action 未置红\n",
                  r.stdout)
            return False
        # 补齐 required_action 后 → PASS，且 blocked 挂起在输出中可见
        data["blocked"][0]["required_action"] = "补 JWT 层后迁移 jwt_only"
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 0 or "blocked 挂起" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: blocked 带 action 后未放行\n", r.stdout)
            return False

        # 多行 security(\n ()\n) 必须被块级扫描命中（评审建议1：逐行匹配会漏）。
        with open(src, "a") as fh:
            fh.write(
                '#[utoipa::path(get, path = "/multi",\n'
                '    security(\n'
                '        ()\n'
                '    ))]\n'
                "async fn multi_h() {}\n"
            )
        data = json.load(open(led))
        data["blocked"] = []
        data["public"] = [
            {"method": "GET", "path": "/pub", "handler": "pub_h", "module": "demo",
             "source": "x", "class": "public-endpoint", "reason": "selftest 公开端点"},
            {"method": "GET", "path": "/multi", "handler": "multi_h", "module": "demo",
             "source": "x", "class": "public-endpoint", "reason": "多行写法公开端点"},
        ]
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 0 or "public 2" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: 多行 security(()) 未被块级扫描/登记\n",
                  r.stdout, r.stderr)
            return False

        # public 条目缺 reason → FAIL（评审建议2：与 blocked.required_action 对称）。
        data["public"][0].pop("reason")
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 1 or "reason" not in r.stdout or "/pub" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: public 缺 reason 未置红\n", r.stdout)
            return False
        # 补齐 reason 后 → PASS。
        data["public"][0]["reason"] = "补写公开依据"
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 0:
            print("[openapi-security-ratchet-selftest] FAIL: public 补齐 reason 后未放行\n",
                  r.stdout)
            return False

        # 空 scope BearerAuth=[] 登记 blocked（member-check-pending）：必须进 WARN 明细，
        # 不能只贡献一句 blocked 计数（评审阻断 2）。
        with open(src, "a") as fh:
            fh.write('#[utoipa::path(get, security(("BearerAuth" = [])), path = "/jwtblock")]\n'
                     "async fn jwtblock_h() {}\n")
        data["blocked"] = [{
            "method": "GET", "path": "/jwtblock", "handler": "jwtblock_h", "module": "demo",
            "source": "x", "class": "member-check-pending",
            "required_action": "补房间成员归属校验后迁移 jwt_only",
        }]
        json.dump(data, open(led, "w"))
        r = run()
        if r.returncode != 0 or "/jwtblock" not in r.stdout or "member-check-pending" not in r.stdout:
            print("[openapi-security-ratchet-selftest] FAIL: 空 scope blocked 未进 WARN 明细\n",
                  r.stdout, r.stderr)
            return False
    print("[openapi-security-ratchet-selftest] PASS（台账模式：登记放行/注释排除/未登记置红/"
          "blocked 挂起/多行匿名块级扫描/public reason 强校验）")
    return True


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--update", action="store_true", help="仅旧数字模式：把基线更新为当前计数")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        ok = selftest_legacy() and selftest_ledger()
        print("[openapi-security-ratchet-selftest]", "SELFTEST PASS" if ok else "SELFTEST FAIL")
        sys.exit(0 if ok else 1)

    if args.update:
        if os.path.exists(EXEMPTIONS):
            # 与 AG 基线门禁同一判据：CI 内一律禁写人工治理台账，本地开发才提示退出。
            if os.environ.get("CI") or os.environ.get("GITHUB_ACTIONS"):
                print("[Gate OA] FAIL: CI 环境禁止 --update 改写人工治理台账；"
                      "请在本地编辑（reason/source 不会被脚本覆盖）。")
                sys.exit(1)
            print("[Gate OA] 台账模式下不自动改写人工治理文件；请编辑 "
                  f"{EXEMPTIONS}（reason/source 不会被脚本覆盖）。")
            sys.exit(0)
        sys.exit(update_legacy("."))

    # 默认 check
    sys.exit(check_ledger("."))


if __name__ == "__main__":
    main()
