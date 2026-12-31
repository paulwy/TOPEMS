#!/usr/bin/env python3
"""
money-type-audit.py — TOPEMS 金额/比率类型分层审计（契约 docs/developer/standards/money-type-convention.md）

规则（全部静态，不连库、不编译）：
  M1 实体层金额字段用 f64/f32        FromRow 实体 struct 内金额词表字段类型为 f64/f32
  M2 金额列被强转浮点                SQL 内 `<金额列>::float8|::float4|::real`（含 sum(...)::float8）
  M3 聚合路径浮点解码                `get::<[Option<]f64>("sum_/avg_/total_/金额词")` 绕过实体解码
  M4 出参边界把金额 Decimal 转回 f64  `<金额字段>.to_f64()`（比率词表豁免，见 §3.3）
  M5 `_rate` 二次乘 100（仅前端）    apps/web 里对 `*_rate` 字段再 `* 100`：该字段刻度本就是 0–100，
                                    前端再乘一次就放大 100 倍（§2 刻度表「前端不得再 * 100」）

退出码：0 = 无基线外新增；1 = 存在基线外新增（棘轮只降不升）；2 = 脚本自身错误
用法：
  python3 scripts/money-type-audit.py                  # 默认 check（棘轮）
  python3 scripts/money-type-audit.py --write-baseline # 重写基线（仅在本批确实消除存量后）
  python3 scripts/money-type-audit.py --service mes    # 单服务
  python3 scripts/money-type-audit.py --json out.json  # 落 JSON 报告
  python3 scripts/money-type-audit.py --selftest       # 四态自证（不读仓库，走临时夹具）
"""
import argparse
import datetime
import io
import json
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "money-type-baseline.json")

# ── 词表 ────────────────────────────────────────────────────────────────────
# 金额词：命中即按 §2「金额 → numeric(18,4) → Decimal」判
MONEY_TOKENS = {
    "amount", "price", "cost", "balance", "budget", "tax", "allocation",
    "payable", "receivable", "debit", "credit", "subtotal", "fee",
    "salary", "wage", "invoice", "payment", "contract",
}
# 比率词：金额判定里必须排除（rate / ratio 等按 §2 走列类型，不属 M1/M4 违规）
RATIO_TOKENS = {
    "rate", "ratio", "score", "confidence", "probability", "weight",
    "accuracy", "threshold", "percentage", "percent", "pct", "index",
    "factor", "days", "hours", "count", "quantity",
}

FIELD_LINE = re.compile(
    r"^\s*(?:pub\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(Option<)?\s*(f64|f32)\s*(>)?\s*,?\s*$")
STRUCT_DEF = re.compile(r"^\s*(?:pub\s+)?struct\s+\w+(?:<[^>]*>)?\s*(?:where[^{]*)?\{", re.M)

CAST_FLOAT = re.compile(
    r"(?i)([A-Za-z_][A-Za-z0-9_]*)\s*::\s*(?:float8|float4|real|double\s+precision)\b")
SUM_CAST_FLOAT = re.compile(
    r"(?i)\b(?:sum|avg|coalesce)\s*\([^()]*\)\s*::\s*(?:float8|float4|real|double\s+precision)\b")
GET_F64 = re.compile(
    r"(?i)\b(?:get|try_get)\s*::\s*<(?:Option<\s*)?\s*f64\s*>?\s*>\s*\(\s*[\"']([^\"']+)[\"']")
TO_F64 = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)\.to_f64(?:_retain)?\s*\(\s*\)")
RATE_TIMES_100 = re.compile(
    r"(?i)\b([A-Za-z_][A-Za-z0-9_]*_rate)\b[^;\n]{0,40}?\*\s*100(?:\.0+)?\b"
    r"|\b100(?:\.0+)?\s*\*\s*([A-Za-z_][A-Za-z0-9_]*_rate)\b")
EXEMPT = "money-type-convention: exempt"
RULES = {
    "M1": "实体层金额字段 f64",
    "M2": "金额列强转浮点",
    "M3": "聚合路径浮点解码",
    "M4": "出参金额转回 f64",
    "M5": "_rate 二次乘 100（仅前端）",
}


def rel(path, root):
    try:
        return os.path.relpath(path, root)
    except ValueError:
        return path


def tokens(name):
    return [t for t in name.lower().split("_") if t]


def is_money(name):
    """金额判定按「下划线分词后整词命中」，避免 tax_rate 因含 tax 被误判为金额。"""
    ts = tokens(name)
    if any(t in RATIO_TOKENS for t in ts):
        return False
    return any(t in MONEY_TOKENS for t in ts)


def window_has_money(text):
    ts = [t for t in re.split(r"[^a-z0-9]+", text.lower()) if t]
    if any(t in RATIO_TOKENS for t in ts):
        return False
    return any(t in MONEY_TOKENS for t in ts)


def find_struct_block(content, start):
    depth, i = 0, start
    while i < len(content):
        if content[i] == "{":
            depth += 1
        elif content[i] == "}":
            depth -= 1
            if depth == 0:
                return content[start:i]
        i += 1
    return content[start:]


def rust_files(root, service=None):
    for dirpath, _dirs, files in os.walk(os.path.join(root, "svc")):
        parts = dirpath.split(os.sep)
        svc = "svc-root"
        if "svc" in parts and parts.index("svc") + 1 < len(parts):
            svc = parts[parts.index("svc") + 1]
        if service and svc != service:
            continue
        for fn in sorted(files):
            if fn.endswith(".rs"):
                yield os.path.join(dirpath, fn)


def web_files(root):
    base = os.path.join(root, "apps", "web", "src")
    if not os.path.isdir(base):
        return
    for dirpath, _dirs, files in os.walk(base):
        for fn in sorted(files):
            if fn.endswith((".ts", ".tsx")):
                yield os.path.join(dirpath, fn)


def scan_m1(path, content):
    out = []
    for sm in STRUCT_DEF.finditer(content):
        before = content[max(0, sm.start() - 600):sm.start()]
        derives = re.findall(r"#\[derive\(([^\]]*)\)\]", before)
        if not derives or "FromRow" not in derives[-1]:
            continue
        name_m = re.search(r"struct\s+(\w+)", content[sm.start():sm.end()])
        sname = name_m.group(1) if name_m else "?"
        block = find_struct_block(content, sm.end() - 1)
        lines = block.splitlines()
        for idx, line in enumerate(lines):
            fm = FIELD_LINE.match(line)
            if not fm:
                continue
            field = fm.group(1)
            if not is_money(field):
                continue
            j = idx - 1
            while j >= 0 and (lines[j].strip().startswith(("//", "#[")) or not lines[j].strip()):
                j -= 1
            if EXEMPT in "\n".join(lines[j + 1:idx + 1]):
                continue
            out.append((f"M1|{sname}.{field}", f"实体层金额字段 f64：{sname}.{field}"))
    return out


def scan_m2(path, content):
    out = []
    lines = content.splitlines()
    for idx, line in enumerate(lines):
        s = line.strip()
        if s.startswith("//"):
            continue
        for m in CAST_FLOAT.finditer(line):
            ident = m.group(1)
            if is_money(ident):
                out.append((f"M2|{ident}", f"金额列强转浮点：{ident}::{m.group(0).split('::')[-1].strip()}"))
        for _m in SUM_CAST_FLOAT.finditer(line):
            window = line[max(0, _m.start() - 120):_m.end()]
            if window_has_money(window):
                out.append((f"M2|sum_cast", "聚合金额强转浮点：sum/avg/coalesce(...)::float"))
    return out


def scan_m3(path, content):
    out = []
    for m in GET_F64.finditer(content):
        alias = m.group(1)
        if is_money(alias) or re.match(r"(?i)^(?:sum|avg|max|min|total)_", alias):
            out.append((f"M3|{alias}", f"聚合路径浮点解码：get::<f64>(\"{alias}\")"))
    return out


def scan_m4(path, content):
    out = []
    for m in TO_F64.finditer(content):
        ident = m.group(1)
        if is_money(ident):
            out.append((f"M4|{ident}", f"出参边界金额转回 f64：{ident}.to_f64()"))
    return out


def scan_m5(path, content):
    out = []
    for m in RATE_TIMES_100.finditer(content):
        ident = m.group(1) or m.group(2)
        out.append((f"M5|{ident}", f"_rate 二次乘 100：{ident} * 100"))
    return out


def collect(root, service=None, include_web=True):
    violations = []
    scanned = 0
    for path in list(rust_files(root, service)) + (list(web_files(root)) if include_web and not service else []):
        scanned += 1
        with io.open(path, "r", encoding="utf-8", errors="replace") as f:
            content = f.read()
        r = rel(path, root)
        for rule, hits in (
            ("M1", scan_m1(path, content) if r.endswith(".rs") else []),
            ("M2", scan_m2(path, content) if r.endswith(".rs") else []),
            ("M3", scan_m3(path, content) if r.endswith(".rs") else []),
            ("M4", scan_m4(path, content)),
            ("M5", scan_m5(path, content) if r.startswith("apps/") else []),
        ):
            for key, msg in hits:
                violations.append({"rule": rule, "path": r, "key": f"{key}@{r}", "msg": msg})
    return violations, scanned


def load_baseline():
    if not os.path.exists(BASELINE_PATH):
        return {"updated_at": None, "keys": [], "occurrences": {}}
    with io.open(BASELINE_PATH, "r", encoding="utf-8") as f:
        data = json.load(f)
    data.setdefault("keys", [])
    data.setdefault("occurrences", {})
    return data


def gate(keys, occ, baseline):
    """棘轮判据：基线外的新 key，以及「已登记 key 的出现次数超出基线」。

    只比 key 集合会漏掉「在已登记文件里对已登记列再加一处 ::float8」——同一 key
    出现次数变多但集合没变，静默放行。所以次数也算增量。
    """
    base_keys = set(baseline.get("keys", []))
    base_occ = baseline.get("occurrences", {}) or {}
    new = [k for k in keys if k not in base_keys]
    grown = []
    for k in keys:
        if k in base_keys:
            cap = int(base_occ.get(k, 0))
            if occ.get(k, 0) > cap:
                grown.append((k, occ.get(k, 0), cap))
    return new, grown


def summarise(keys, violations):
    occ = {}
    for v in violations:
        occ[v["key"]] = occ.get(v["key"], 0) + 1
    keys_by_rule, occ_by_rule = {}, {}
    for k in keys:
        rule = k.split("|")[0]
        keys_by_rule[rule] = keys_by_rule.get(rule, 0) + 1
    for v in violations:
        occ_by_rule[v["rule"]] = occ_by_rule.get(v["rule"], 0) + 1
    for rule in RULES:
        keys_by_rule.setdefault(rule, 0)
        occ_by_rule.setdefault(rule, 0)
    return occ, keys_by_rule, occ_by_rule


def selftest():
    """四态自证：M1 命中且比率不误报 / 豁免生效 / M2-M5 命中 / 棘轮对新增与次数增长判红。"""
    fails = 0

    def check(desc, cond):
        nonlocal fails
        if cond:
            print(f"  ok   {desc}")
        else:
            print(f"  FAIL {desc}")
            fails += 1

    with tempfile.TemporaryDirectory() as tmp:
        svc = os.path.join(tmp, "svc", "demo", "src")
        os.makedirs(svc)
        web_dir = os.path.join(tmp, "apps", "web", "src")
        os.makedirs(web_dir)

        with io.open(os.path.join(svc, "bad.rs"), "w", encoding="utf-8") as f:
            f.write(
                "#[derive(FromRow)]\nstruct Row {\n"
                "    pub id: i64,\n"
                "    pub total_amount: f64,\n"
                "    pub tax_rate: f64,\n"
                "    pub amount: Decimal,\n"
                "}\n"
                "fn q() { let _ = sqlx::query(\"select sum(total_amount)::float8 from t\"); }\n"
                "fn r(row: &PgRow) { let _: Option<f64> = row.get::<Option<f64>>(\"sum_total_amount\"); }\n"
                "fn s(v: &Money) { let _ = v.total_amount.to_f64(); }\n"
            )
        with io.open(os.path.join(web_dir, "page.ts"), "w", encoding="utf-8") as f:
            f.write("export const pct = (row: Row) => row.on_time_delivery_rate * 100;\n")
        with io.open(os.path.join(svc, "ok.rs"), "w", encoding="utf-8") as f:
            f.write(
                "#[derive(FromRow)]\nstruct Row2 {\n"
                "    // money-type-convention: exempt 历史遗留，下批收口\n"
                "    pub legacy_amount: f64,\n"
                "    pub tax_rate: f64,\n"
                "    pub amount: Decimal,\n"
                "}\n"
            )

        v, _ = collect(tmp)
        keys = sorted({x["key"] for x in v})
        occ, keys_by_rule, _ = summarise(keys, v)

        check("M1 命中 total_amount: f64", any(k.startswith("M1|Row.total_amount") for k in keys))
        check("M1 不误报比率 tax_rate", not any("Row.tax_rate" in k for k in keys))
        check("M1 豁免注释生效", not any("Row2.legacy_amount" in k for k in keys))
        check("M1 不误报 Decimal 金额", not any("Row.amount" in k for k in keys))
        check("M2 命中金额列强转浮点", any(k.startswith("M2|") for k in keys))
        check("M3 命中 get::<f64>(\"sum_total_amount\")", any(k.startswith("M3|") for k in keys))
        check("M4 命中 total_amount.to_f64()", any(k.startswith("M4|") for k in keys))
        check("M5 命中前端 _rate * 100", any(k.startswith("M5|") for k in keys))
        check("汇总口径一致：key 数 == 各规则 key 数之和",
              sum(keys_by_rule.values()) == len(keys))

        # 棘轮三态：用生产同一套 gate() 判定，不是拿 keys 自证 keys
        full_base = {"keys": keys, "occurrences": dict(occ)}
        new0, grown0 = gate(keys, occ, full_base)
        check("棘轮：基线齐全 → 不判红", new0 == [] and grown0 == [])

        partial = {"keys": keys[:-1], "occurrences": {k: v for k, v in occ.items() if k in keys[:-1]}}
        new1, grown1 = gate(keys, occ, partial)
        check("棘轮：基线外新增 key → 判红", new1 == [keys[-1]] and grown1 == [])

        grown_occ = dict(occ)
        first = keys[0]
        grown_occ[first] = grown_occ.get(first, 0) + 1
        base_occ = {k: v for k, v in occ.items() if k != first}
        base_occ[first] = occ.get(first, 0)
        new2, grown2 = gate(keys, grown_occ, {"keys": keys, "occurrences": base_occ})
        check("棘轮：已登记 key 次数增长 → 判红",
              new2 == [] and [g[0] for g in grown2] == [first])

    if fails:
        print(f"SELFTEST FAIL（{fails} 项）")
        return 1
    print("SELFTEST PASS（四态：命中与比率不误报 / 豁免 / M2-M5 / 棘轮新增与次数增长判红）")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--service")
    ap.add_argument("--json")
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--no-web", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    if not os.path.isdir(os.path.join(ROOT, "svc")):
        print("money-type-audit: 找不到 svc/，请在仓库根运行", file=sys.stderr)
        return 2

    violations, scanned = collect(ROOT, args.service, include_web=not args.no_web)
    keys = sorted({v["key"] for v in violations})
    occ, keys_by_rule, occ_by_rule = summarise(keys, violations)

    baseline = load_baseline()
    new_keys, grown = gate(keys, occ, baseline)

    print(f"=== 金额/比率类型审计（扫描 {scanned} 个文件，命中 {len(keys)} 条）===")
    for rule in RULES:
        print(f"  {rule} {RULES[rule]:26s} {keys_by_rule.get(rule, 0):4d} 条 / {occ_by_rule.get(rule, 0):4d} 次")
    print(f"  基线登记 {len(baseline.get('keys', []))} 条；基线外新增 {len(new_keys)} 条；次数增长 {len(grown)} 条")

    if new_keys:
        print("\n=== 基线外新增（须阻断）===")
        shown = {v["key"]: v["msg"] for v in violations}
        for k in new_keys[:40]:
            print(f"  NEW {shown.get(k, k)}  [{k}]")
        if len(new_keys) > 40:
            print(f"  ... 其余 {len(new_keys) - 40} 处见 --json 报告")

    if grown:
        print("\n=== 已登记 key 出现次数超出基线（须阻断）===")
        for k, now, cap in grown[:40]:
            print(f"  GROW {k}  {cap} → {now} 次")
        if len(grown) > 40:
            print(f"  ... 其余 {len(grown) - 40} 处见 --json 报告")

    if args.write_baseline:
        payload = {
            "updated_at": datetime.date.today().isoformat(),
            "total": len(keys),
            "by_rule": keys_by_rule,
            "occurrences_by_rule": occ_by_rule,
            "occurrences": occ,
            "keys": keys,
        }
        with io.open(BASELINE_PATH, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False, indent=2)
        print(f"\n基线已写入 {BASELINE_PATH}（{len(keys)} 条）")
        return 0

    if args.json:
        with io.open(args.json, "w", encoding="utf-8") as f:
            json.dump(
                {"scanned": scanned, "total": len(keys), "by_rule": keys_by_rule,
                 "occurrences_by_rule": occ_by_rule,
                 "new": new_keys, "grown": grown, "violations": violations},
                f, ensure_ascii=False, indent=2)
        print(f"\n报告已写入 {args.json}")

    if new_keys or grown:
        print("\n❌ 存在基线外新增或次数增长：按契约 §3 改回 Decimal / 去掉 ::float8；"
              "本批确有收口后可用 --write-baseline 下调基线")
        return 1
    print("\n✅ 无基线外新增、无次数增长")
    return 0


if __name__ == "__main__":
    sys.exit(main())
