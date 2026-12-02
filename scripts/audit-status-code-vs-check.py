#!/usr/bin/env python3
"""代码写入值 ↔ DB CHECK 值域一致性审计。

背景
----
值域闭合（B1）此前只核对了「DB CHECK 是否存在」「前后端值集是否对齐」，
没核对**代码真正写进去的值是否被 CHECK 接受**。这类冲突在运行时表现为
CHECK 违反 → 500，且单测若跑在无约束的库上会假绿。本脚本把这条补上：

- DB 侧：取所有 status/state 列上 convalidated 的 CHECK，解析允许值集；
- 代码侧：扫 svc/**/*.rs 里 `SET col = 'v'` 形态的**写**入（复用
  audit-status-flow-closure.py 的 LIT/_lit_kind/_stmt_ctx，读写判定与语句
  归属保持同一套口径，避免两处漂移）；
- 判定：写入值 ∉ CHECK 允许集 → 违规（该语句执行即被 DB 拒绝）。

归属必须带 schema（`finance.x` / `srm.x`），只匹配表名会把同名跨 schema
表的写入算到另一方头上——erp.suppliers 与 srm.suppliers 就踩过这个坑。

用法::

    python3 scripts/audit-status-code-vs-check.py --dsn "dbname=topems_prod"
    python3 scripts/audit-status-code-vs-check.py --probe          # 离线自证
    python3 scripts/audit-status-code-vs-check.py --json out.json

退出码：0=无违规（或仅 --probe 通过），1=有违规。
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CLOSURE = os.path.join(ROOT, "scripts", "audit-status-flow-closure.py")

SQL_CONSTRAINTS = """
select n.nspname, c.relname, a.attname, con.conname, pg_get_constraintdef(con.oid)
from pg_constraint con
join pg_class c on c.oid = con.conrelid
join pg_namespace n on n.oid = c.relnamespace
join pg_attribute a on a.attrelid = c.oid and a.attnum = any(con.conkey)
where con.contype = 'c'
  and con.convalidated
  and a.attname in ('status', 'state')
  and n.nspname not in ('pg_catalog', 'information_schema')
order by n.nspname, c.relname, a.attname
"""


def load_closure():
    """按路径加载 closure 脚本，复用其读写判定与语句归属。"""
    spec = importlib.util.spec_from_file_location("_closure", CLOSURE)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    for name in ("LIT", "_lit_kind", "_stmt_ctx"):
        if not hasattr(mod, name):
            raise SystemExit(f"closure 脚本缺少 {name}，口径无法复用")
    return mod


def parse_values(definition: str):
    """从 CHECK 定义里抽允许值集；解析不出返回 None。"""
    m = re.search(r"ARRAY\[(.*?)\]", definition, re.S)
    if m:
        vals = re.findall(r"'([^']*)'::", m.group(1)) or re.findall(r"'([^']*)'", m.group(1))
        return set(vals)
    m = re.search(r"'\{([^}]*)\}'", definition)
    if m:
        return {v.strip() for v in m.group(1).split(",") if v.strip()}
    return None


def load_constraints(dsn: str):
    out = subprocess.run(
        ["psql", "-d", dsn, "-tAF", "\x1f", "-c", SQL_CONSTRAINTS],
        capture_output=True, text=True,
    )
    if out.returncode != 0:
        raise SystemExit(f"查约束失败: {out.stderr.strip()}")
    rows, unparsed = [], []
    for line in out.stdout.splitlines():
        if not line.strip():
            continue
        sch, tbl, col, cname, defn = line.split("\x1f", 4)
        vals = parse_values(defn)
        if vals is None:
            unparsed.append((sch, tbl, col, cname, defn))
            continue
        rows.append({"schema": sch, "table": tbl, "column": col,
                     "constraint": cname, "values": sorted(vals)})
    return rows, unparsed


def load_sources():
    files = []
    skip = {"target", "node_modules", ".git"}
    for base, dirs, names in os.walk(os.path.join(ROOT, "svc")):
        dirs[:] = [d for d in dirs if d not in skip]
        for n in names:
            if not n.endswith(".rs"):
                continue
            p = os.path.join(base, n)
            try:
                with open(p, encoding="utf-8", errors="ignore") as fh:
                    files.append((os.path.relpath(p, ROOT), fh.read()))
            except OSError:
                continue
    return files


INS = re.compile(r"INSERT\s+INTO\s+([a-z_]+\.[a-z_0-9]+)\s*\(([^)]*)\)\s*VALUES\s*\(", re.I)


def split_top(text: str):
    """按顶层逗号切 VALUES 元组，括号嵌套与单引号内的逗号不切。"""
    parts, cur, depth, in_q = [], "", 0, False
    for ch in text:
        if ch == "'":
            in_q = not in_q
        if not in_q:
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif ch == "," and depth == 0:
                parts.append(cur.strip())
                cur = ""
                continue
        cur += ch
    parts.append(cur.strip())
    return parts


def find_inserts(sources, constraints):
    """INSERT INTO t (cols) VALUES ('v', …) 的字面量 status 值。

    与 SET 形态互补：`SET col = 'v'` 是更新，INSERT 是建行时的初值，两条路径
    都能踩 CHECK。只取首组元组（多行 VALUES 的第二组起不扫），参数（$1）跳过。
    """
    by_table = {}
    for c in constraints:
        if c["column"] in ("status", "state"):
            by_table.setdefault(f"{c['schema']}.{c['table']}", []).append(c)

    hits = {}
    for rel, src in sources:
        if "INSERT INTO" not in src:
            continue
        for m in INS.finditer(src):
            tbl = m.group(1).lower()
            targets = by_table.get(tbl)
            if not targets:
                continue
            cols = [c.strip().strip('"') for c in m.group(2).split(",")]
            i, depth, j = m.end(), 1, m.end()
            while j < len(src) and depth > 0:
                if src[j] == "(":
                    depth += 1
                elif src[j] == ")":
                    depth -= 1
                j += 1
            if depth != 0:
                continue
            vals = split_top(src[i:j - 1])
            if len(vals) != len(cols):
                continue
            for col, val in zip(cols, vals):
                if not re.fullmatch(r"'[a-z][a-z0-9_]*'", val):
                    continue
                for c in targets:
                    if c["column"] != col:
                        continue
                    key = (c["schema"], c["table"], col, val.strip("'"))
                    line = src[:m.start()].count("\n") + 1
                    hits.setdefault(key, []).append(f"{rel}:{line}")
    return hits


def find_writes(closure, sources, constraints):
    """返回 {(schema,table,column,value): [位置...]}。"""
    by_col = {}
    for c in constraints:
        by_col.setdefault(c["column"], []).append(c)

    hits = {}
    for rel, src in sources:
        # 快速过滤：文件里必须出现至少一个被审计的列名
        cols_here = [col for col in by_col if col in src]
        if not cols_here:
            continue
        lits = list(closure.LIT.finditer(src))
        if not lits:
            continue
        for mt in lits:
            col = mt.group(1)
            if col not in cols_here:
                continue
            if closure._lit_kind(src, mt.start()) != "write":
                continue
            ctx = closure._stmt_ctx(src, mt.start())
            for c in by_col[col]:
                # 归属带 schema，避免同名跨 schema 串味
                if not re.search(rf"\b{re.escape(c['schema'])}\.{re.escape(c['table'])}\b", ctx):
                    continue
                val = mt.group(2)
                key = (c["schema"], c["table"], col, val)
                line = src[: mt.start()].count("\n") + 1
                hits.setdefault(key, []).append(f"{rel}:{line}")
    return hits


PARAM_SET = re.compile(r"\bSET\s+(status|state)\s*=\s*\$\d+", re.I)


def count_param_writes(sources):
    """`SET status = $n` 的处数——运行期才定值，本判据看不到，只报出来不让它静默。"""
    n = 0
    for _rel, src in sources:
        if "SET " not in src.upper():
            continue
        n += len(PARAM_SET.findall(src))
    return n


def judge(closure, constraints, sources=None):
    if sources is None:
        sources = load_sources()
    hits = find_writes(closure, sources, constraints)
    for key, locs in find_inserts(sources, constraints).items():
        hits.setdefault(key, []).extend(locs)
    allowed = {(c["schema"], c["table"], c["column"]): set(c["values"]) for c in constraints}
    violations, ok = [], []
    for (sch, tbl, col, val), locs in sorted(hits.items()):
        entry = {"schema": sch, "table": tbl, "column": col, "value": val,
                 "sites": sorted(set(locs))}
        if val in allowed[(sch, tbl, col)]:
            ok.append(entry)
        else:
            violations.append(entry)
    return violations, ok


PROBE_CONSTRAINTS = [
    {"schema": "mes", "table": "probe_inspections", "column": "status",
     "constraint": "probe_inspections_status_check",
     "values": ["pending", "inspecting", "passed"]},
]
PROBE_BAD = """
async fn f() {
    sqlx::query("UPDATE mes.probe_inspections SET status = 'scrapped' WHERE id = $1");
}
"""
PROBE_GOOD = """
async fn f() {
    sqlx::query("UPDATE mes.probe_inspections SET status = 'passed' WHERE id = $1");
}
"""
PROBE_INSERT_BAD = """
async fn f() {
    sqlx::query("INSERT INTO mes.probe_inspections (id, status) VALUES ($1, 'bogus')");
}
"""
PROBE_INSERT_GOOD = """
async fn f() {
    sqlx::query("INSERT INTO mes.probe_inspections (id, status) VALUES ($1, 'pending')");
}
"""


def probe():
    closure = load_closure()
    bad, _ = judge(closure, PROBE_CONSTRAINTS, [("probe_bad.rs", PROBE_BAD)])
    good_v, good_ok = judge(closure, PROBE_CONSTRAINTS, [("probe_good.rs", PROBE_GOOD)])
    ins_bad, _ = judge(closure, PROBE_CONSTRAINTS, [("probe_ins_bad.rs", PROBE_INSERT_BAD)])
    ins_good_v, ins_good_ok = judge(
        closure, PROBE_CONSTRAINTS, [("probe_ins_good.rs", PROBE_INSERT_GOOD)])
    failures = []
    if len(bad) != 1 or bad[0]["value"] != "scrapped":
        failures.append(f"反证失败：SET 越界写入未被检出（{bad}）")
    if good_v:
        failures.append(f"正证失败：SET 合规写入被判违规（{good_v}）")
    if not good_ok or good_ok[0]["value"] != "passed":
        failures.append("正证失败：SET 合规写入未被计入 ok")
    if len(ins_bad) != 1 or ins_bad[0]["value"] != "bogus":
        failures.append(f"反证失败：INSERT 越界值未被检出（{ins_bad}）")
    if ins_good_v:
        failures.append(f"正证失败：INSERT 合规值被判违规（{ins_good_v}）")
    if not ins_good_ok or ins_good_ok[0]["value"] != "pending":
        failures.append("正证失败：INSERT 合规值未被计入 ok")
    if failures:
        print("PROBE FAIL")
        for f in failures:
            print("  -", f)
        return 1
    print("PROBE PASS  SET 与 INSERT 两形态各证双向：越界命中、合规放行")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dsn", default=os.environ.get("TOPEMS_AUDIT_DSN", "dbname=topems_prod"))
    ap.add_argument("--json", dest="json_path")
    ap.add_argument("--probe", action="store_true", help="离线自证：不连库，双分支验证判据")
    args = ap.parse_args()

    if args.probe:
        return probe()

    closure = load_closure()
    constraints, unparsed = load_constraints(args.dsn)
    violations, ok = judge(closure, constraints)

    param = count_param_writes(load_sources())
    print(f"约束 {len(constraints)} 条；解析失败 {len(unparsed)} 条；"
          f"代码写入值 {len(ok) + len(violations)} 组，越界 {len(violations)} 组")
    print(f"  盲区：`SET status = $n` 参数化写入 {param} 处未判定（运行期定值，静态扫不到）")
    for v in violations:
        print(f"  ✗ {v['schema']}.{v['table']}.{v['column']} 写入 {v['value']!r} 不在 CHECK 内"
              f"  ← {v['sites'][0]}（共 {len(v['sites'])} 处）")
    for u in unparsed:
        print(f"  · 未解析 {u[0]}.{u[1]}.{u[2]} ({u[3]})")

    if args.json_path:
        with open(args.json_path, "w", encoding="utf-8") as fh:
            json.dump({"constraints": constraints, "violations": violations,
                       "ok": ok, "unparsed": [list(u) for u in unparsed]},
                      fh, ensure_ascii=False, indent=2)
        print(f"JSON → {args.json_path}")

    return 1 if violations else 0


if __name__ == "__main__":
    sys.exit(main())
