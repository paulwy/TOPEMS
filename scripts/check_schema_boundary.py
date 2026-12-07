#!/usr/bin/env python3
"""
TOPEMS 编译时 Schema 边界门禁检查（CI 用）。

背景：模块化单体要求每个服务只能查询自己的 schema（+ 显式声明的共享只读 schema）。
本脚本扫描所有 svc/*/src 的 Rust 源码中的 SQL 字符串字面量，提取 `schema.table` 引用，
对照各服务的 schema 白名单（scripts/schema_boundary.json），发现未授权跨 schema 引用即失败。

事实源分工（与 scripts/ci/check-schema-boundary.cjs 的关系）：
  - 本脚本（PYTHON 门禁）：按【服务 → schema 归属】判定，事实源 = scripts/schema_boundary.json
    （每个 service 的 schema / allow / allow_files / search_path）。扫描 ALL SQL 字面量（含
    only_own_schema_query! 宏包裹的），另做无前缀表名归属解析（scripts/schema_boundary_tables.json）。
    `allow_files` 可按仓库相对路径把跨 schema 放行收紧到具体文件与表（schema.table）。
  - scripts/ci/check-schema-boundary.cjs（NODE 门禁）：按【文件 → 裸 sqlx::query* 调用点】判定，
    事实源 = scripts/ci/schema-boundary-allowlist.json（per-file 基线）。只查未被宏包裹的裸调用。
  - 额外一条「唯一写入口」判据（2026-12-07）：cross_write_schemas（默认 master_data）里
    的 schema，除拥有它的服务外，任何服务对其表的 INSERT/UPDATE/DELETE/MERGE/TRUNCATE
    都必须在 schema_boundary.json 的 cross_write_allow 按文件登记（附 ticket），否则阻断。
    原因：schema 白名单只回答「能不能碰」，不分读写方向，SRM/SCM 直写 master_data 就是
    被白名单放行、却绕过 MDM 写入口的那类；改造收口见审计 §8.86。
  - 两者语义互补、不可互相替代；临时跨 schema 条目须在两处同时标注（schema_boundary.json 的
    allow_temporary 字段 + allowlist.json 的 _meta.temporary_entries），阶段 2 下架后一并撤销。

用法：
    python3 scripts/check_schema_boundary.py            # 全量检查（默认）
    python3 scripts/check_schema_boundary.py --svc crm  # 单服务检查
    python3 scripts/check_schema_boundary.py --json     # 输出 JSON 汇总

退出码：0=通过，1=存在未授权跨 schema 引用。
"""
import argparse
import glob
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONFIG_PATH = os.path.join(ROOT, "scripts", "schema_boundary.json")

# SQL 关键字 / 常见非 schema 前缀，出现在 `x.y` 位置时不视为 schema 引用
SQL_PREFIX_NON_SCHEMA = {
    # 关键字
    "from", "join", "into", "update", "on", "where", "select", "insert", "set",
    "values", "and", "or", "not", "in", "is", "null", "as", "asc", "desc",
    "order", "group", "by", "limit", "offset", "having", "distinct", "count",
    "sum", "avg", "min", "max", "coalesce", "case", "when", "then", "else",
    "end", "exists", "any", "all", "between", "like", "ilike", "over",
    "partition", "returning", "left", "right", "inner", "outer", "cross",
    "full", "union", "except", "intersect", "window", "filter", "within",
    "current_date", "current_timestamp", "now", "extract", "date_trunc",
    "row_number", "rank", "dense_rank", "lag", "lead", "first_value",
    "last_value", "string_agg", "array_agg", "jsonb_agg", "json_agg",
    # 类型 / 伪列
    "text", "int", "integer", "bigint", "numeric", "varchar", "bool",
    "boolean", "date", "time", "float", "float8", "double", "uuid", "json",
    "jsonb", "timestamp", "timestamptz", "interval", "void", "char",
    "smallint", "real", "serial", "bigserial", "bytea", "inet", "cidr",
    "decimal", "money", "pg_type", "pg_class", "pg_namespace", "pg_attr",
    "pg_index", "pg_attribute", "pg_constraint", "pg_database", "pg_tables",
    "pg_proc", "pg_trigger", "pg_views", "pg_matviews", "pg_roles",
    "pg_user", "pg_settings", "pg_enum", "pg_range", "pg_am", "pg_opclass",
    "pg_cast", "pg_collation", "pg_conversion", "pg_operator", "pg_stat",
    # 常见单字符别名（a/b/c/o/p/q/r/s/t/v/x/y/z/i/u/w/e/n/m/g/k/h/l/d/f）
}


def load_config():
    with open(CONFIG_PATH, "r", encoding="utf-8") as f:
        return json.load(f)


def extract_sql_strings(content):
    """从 Rust 源码提取所有字符串字面量（普通 "..." + raw r#"..."#）。"""
    sqls = []
    pos = 0
    n = len(content)
    while True:
        q = content.find('"', pos)
        rq = re.search(r'\br(?=#+")', content[pos:])
        rq_pos = pos + rq.start() if rq else -1
        starts = [i for i in (q, rq_pos) if i != -1]
        if not starts:
            break
        start = min(starts)
        if start == rq_pos:
            m = re.match(r'r(#*)"', content[start:])
            hashes = len(m.group(1))
            em = '"' + '#' * hashes
            end = content.find(em, start + m.end())
            if end == -1:
                break
            sqls.append(content[start + m.end():end])
            pos = end + len(em)
        else:
            j = start + 1
            while j < n:
                if content[j] == '\\' and j + 1 < n:
                    j += 2
                    continue
                if content[j] == '"':
                    break
                j += 1
            if j >= n:
                break
            sqls.append(content[start + 1:j])
            pos = j + 1
    return sqls


def strip_sql_line_comments(sql):
    """去掉 SQL 行注释（`--` 到行尾），避免注释里的 schema.table 被误判为真实引用。

    只在单引号字符串外识别 `--`；SQL 中的 '' 转义按一个字符处理。
    """
    out = []
    for line in sql.split("\n"):
        cut = len(line)
        in_str = False
        i = 0
        while i < len(line):
            ch = line[i]
            if in_str:
                if ch == "'":
                    if i + 1 < len(line) and line[i + 1] == "'":
                        i += 2
                        continue
                    in_str = False
            elif ch == "'":
                in_str = True
            elif ch == "-" and i + 1 < len(line) and line[i + 1] == "-":
                cut = i
                break
            i += 1
        out.append(line[:cut])
    return "\n".join(out)


def extract_schema_refs(sql):
    """从 SQL 提取可能的 schema.table 引用，返回 (schema, table) 列表。
    只提取"看起来像 schema 引用"的 x.y 结构（x 非 SQL 关键字/类型/常见别名，
    且未被本 SQL 声明为表别名）。"""
    sql = strip_sql_line_comments(sql)
    refs = []
    # 该 SQL 中已声明的表别名（FROM/JOIN t [AS] a 或 FROM/JOIN schema.t [AS] a）
    # ——避免把别名当 schema。注意表名可带 schema 前缀（如 FROM mes.bom_items bi），
    # 否则带前缀表的别名列引用（bi.material_code）会被误判为对真实 schema bi 的跨读。
    aliases = set()
    for m in re.finditer(
            r'\b(?:from|join)\s+[a-z_][a-z0-9_]*(?:\.[a-z_][a-z0-9_]*)?\s+(?:as\s+)?([a-z_][a-z0-9_]*)',
            sql, re.IGNORECASE):
        aliases.add(m.group(1).lower())
    for m in re.finditer(r'(?<![\w.])([a-z_][a-z0-9_]{1,63})\.([a-z_][a-z0-9_]{0,63})', sql, re.IGNORECASE):
        x, y = m.group(1).lower(), m.group(2).lower()
        if x in SQL_PREFIX_NON_SCHEMA:
            continue
        if x in aliases:
            continue  # 表别名，非 schema 引用
        # 排除行级安全/JSON 路径等（json->'x.y' 已在字符串外）
        refs.append((x, y))
    return refs



def is_test_file(path):
    """测试文件（tests/ 目录或 *_test*.rs 文件名）——SQL 字面量多为安全测试 payload，跳过。"""
    p = path.replace(os.sep, "/")
    if "/tests/" in p:
        return True
    base = os.path.basename(path)
    return "_test" in base or base.endswith("_tests.rs")


def strip_test_code(content):
    """粗粒度移除 #[cfg(test)] / #[test] 块与 mod tests 块，避免测试 SQL 字面量干扰边界检查。"""
    lines = content.split("\n")
    out = []
    depth = 0
    i = 0
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        if depth == 0:
            if ("#[cfg(test)]" in line or stripped.startswith("#[tokio::test]")
                    or stripped.startswith("#[test]") or stripped.startswith("#[test_case]")):
                out.append("")
                if "{" in line:
                    depth = line.count("{") - line.count("}")
                else:
                    depth = 1
                i += 1
                continue
            if stripped.startswith("mod tests") or stripped.startswith("mod test "):
                depth = line.count("{") - line.count("}")
                out.append("")
                i += 1
                continue
            out.append(line)
        else:
            depth += line.count("{") - line.count("}")
            out.append("")
        i += 1
    return "\n".join(out)


def service_schema_refs(service_dir, known_schemas, writes=None):
    """扫描单个服务的所有 SQL，收集 schema 引用（只保留 x 属于 DB 真实 schema 的）。

    writes：可选列表，顺带收集写语句（schema, table, rel, op）——同一次读取里做完，
    不再为「唯一写入口」判据重复扫一遍源码。
    """
    refs = []
    for path in glob.glob(os.path.join(service_dir, "src", "**", "*.rs"), recursive=True):
        try:
            content = open(path, encoding="utf-8").read()
        except (OSError, UnicodeDecodeError):
            continue
        if is_test_file(path):
            continue  # 测试代码 SQL 字面量不参与边界检查
        content = strip_test_code(content)
        for sql in extract_sql_strings(content):
            if not re.search(r'\b(from|into|update|join)\s+', sql, re.IGNORECASE):
                continue  # 非 SQL 字符串
            rel = os.path.relpath(path, ROOT)
            for x, y in extract_schema_refs(sql):
                if x in known_schemas:  # 只把 DB 真实 schema 名视为 schema 引用
                    refs.append((x, y, rel))
            if writes is not None:
                for m in WRITE_OP_RE.finditer(sql):
                    writes.append((m.group(1).lower(), m.group(2).lower(),
                                   rel.replace(os.sep, "/"),
                                   m.group(0).split()[0].lower()))
    return refs


WRITE_OP_RE = re.compile(
    r'\b(?:insert\s+into|update|delete\s+from|merge\s+into|truncate\s+table)\s+'
    r'([a-z_][a-z0-9_]*)\.([a-z_][a-z0-9_]*)', re.IGNORECASE)


def cte_names(sql):
    """提取 SQL 中 WITH 子句定义的 CTE 派生表名（含 RECURSIVE 与逗号分隔的后续 CTE）。

    CTE 名只在本语句内可见，FROM/JOIN 后引用的是派生结果而非物理表，
    不能按裸物理表名做 schema 归属判定，需从裸表引用集中排除。
    """
    names = set()
    for m in re.finditer(
            r'\bwith\s+(?:recursive\s+)?([a-z_][a-z0-9_]*)\s+as\s*\(', sql, re.IGNORECASE):
        names.add(m.group(1).lower())
    for m in re.finditer(r',\s*([a-z_][a-z0-9_]*)\s+as\s*\(', sql, re.IGNORECASE):
        names.add(m.group(1).lower())
    return names


def extract_bare_table_refs(sql):
    """提取无前缀表名引用（FROM/JOIN/INTO/UPDATE/TABLE/REFERENCES 后的裸表名）。"""
    sql = strip_sql_line_comments(sql)
    ctes = cte_names(sql)
    refs = set()
    for m in re.finditer(r'\b(?:from|join|into|update|table|references)\s+([a-z_][a-z0-9_]*)', sql, re.IGNORECASE):
        n = m.group(1).lower()
        if n not in SQL_PREFIX_NON_SCHEMA and n not in ctes:
            refs.add(n)
    return refs


def load_table_owner():
    """加载表名->schema 静态归属映射（scripts/schema_boundary_tables.json，由阶段0 迁移结果导出）。"""
    path = os.path.join(ROOT, "scripts", "schema_boundary_tables.json")
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        return data.get("table_owner", {}), data.get("ambiguous", {})
    except (OSError, json.JSONDecodeError):
        return {}, {}


def service_bare_refs(service_dir):
    """收集单个服务的全部无前缀表引用。"""
    refs = set()
    for path in glob.glob(os.path.join(service_dir, "src", "**", "*.rs"), recursive=True):
        try:
            content = open(path, encoding="utf-8").read()
        except (OSError, UnicodeDecodeError):
            continue
        if is_test_file(path):
            continue
        content = strip_test_code(content)
        for sql in extract_sql_strings(content):
            if not re.search(r'\b(from|into|update|join)\s+', sql, re.IGNORECASE):
                continue
            refs |= extract_bare_table_refs(sql)
    return refs


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--svc", help="只检查指定服务目录名")
    ap.add_argument("--json", action="store_true", help="输出 JSON")
    args = ap.parse_args()

    cfg = load_config()
    default_shared = set(cfg["default_shared"])
    services = cfg["services"]

    # DB 真实 schema 名集合（从配置推导 + 固定系统 schema）
    known_schemas = set(default_shared)
    for info in services.values():
        known_schemas.add(info["schema"])
        known_schemas.update(info.get("allow", []))
    # iam 没有独立的 svc 目录（模块位于 svc/unified-core/src/modules/iam 下），
    # 其 schema 不会被上面的服务配置覆盖；这里显式登记为“已知 schema”，
    # 使全仓 iam.* 引用进入跨 schema 判定（不加入任何服务的 allowed，因此仍会报违规）。
    # flow/doc_service/shared/plugin_* 同属“无独立服务目录或有独立部署”的盲区，一并纳入评估。
    known_schemas.update({"iam", "flow", "doc_service", "shared", "plugin_mes", "plugin_erp"})

    # 无前缀引用检查（阶段1 逻辑隔离）：表归属静态映射 + 存量基线豁免
    table_owner, ambiguous = load_table_owner()
    bare_baseline = {(b["service"], b["table"]) for b in cfg.get("bare_ref_baseline", [])}
    bare_allow = cfg.get("bare_ref_allow", {})

    violations = []
    bare_new = []
    bare_known = []
    cross_new = []
    summary = {}

    # 「唯一写入口」判据：cross_write_schemas 里列的 schema（默认 master_data），
    # 除拥有它的服务外，任何服务对其表的写语句都要显式登记在 cross_write_allow，
    # 否则判违规。登记项形如 "svc/srm/src/modules/supplier.rs": ["master_data.mdm_suppliers"]。
    cross_schemas = set(cfg.get("cross_write_schemas", ["master_data"]))
    owner_service = {info["schema"]: name for name, info in services.items()}
    cross_allow = {
        k.replace(os.sep, "/"): set(v)
        for k, v in cfg.get("cross_write_allow", {}).items()
    }

    for svc in sorted(services):
        if args.svc and svc != args.svc:
            continue
        info = services[svc]
        own = info["schema"]
        allowed = set(default_shared) | {own} | set(info.get("allow", []))
        # 按文件收紧的跨 schema 允许（键=仓库相对路径，值=schema 或 schema.table）。
        # 用于把服务级 allow 下沉到具体调用点，避免整服务被放行。
        file_allow = {
            k.replace(os.sep, "/"): set(v)
            for k, v in info.get("allow_files", {}).items()
        }
        service_dir = os.path.join(ROOT, "svc", svc)
        if not os.path.isdir(service_dir):
            summary[svc] = {"status": "SKIP", "refs": 0, "bare_violations": 0, "bare_known": 0}
            continue
        service_writes = []
        refs = service_schema_refs(service_dir, known_schemas, service_writes)

        # 跨写主数据：非主人服务的写语句，且未在 cross_write_allow 里登记
        cross_bad = []
        for schema, table, rel, op in service_writes:
            if schema not in cross_schemas:
                continue
            if owner_service.get(schema) == svc:
                continue
            if f"{schema}.{table}" in cross_allow.get(rel, set()):
                continue
            cross_bad.append((f"{schema}.{table}", op, rel))
        if cross_bad:
            cross_new.append((svc, cross_bad))
        bad = []
        for x, y, rel in refs:
            if x in allowed:
                continue
            per_file = file_allow.get(rel.replace(os.sep, "/"), set())
            if x in per_file or f"{x}.{y}" in per_file:
                continue
            bad.append((x, y, rel))
        if bad:
            violations.append((svc, bad))

        # 无前缀引用：解析归属 -> 跨 schema 直读检测
        sp = set(x.strip() for x in info.get("search_path", own).split(","))
        allowed_owner = set(default_shared) | {own} | sp | set(bare_allow.get(svc, []))
        bnew, bknown = [], []
        for t in sorted(service_bare_refs(service_dir)):
            if t in ambiguous:
                bknown.append((t, "ambiguous"))
                continue
            if t not in table_owner:
                continue
            owner = table_owner[t]
            if owner in allowed_owner:
                continue
            if (svc, t) in bare_baseline:
                bknown.append((t, owner))
            else:
                bnew.append((t, owner))
        if bnew:
            bare_new.append((svc, bnew))
        if bknown:
            bare_known.append((svc, bknown))

        summary[svc] = {
            "status": "FAIL" if (bad or bnew or cross_bad) else "PASS",
            "schema": own,
            "allowed": sorted(allowed),
            "refs": len(refs),
            "violations": [f"{x}.{y} in {rel}" for x, y, rel in bad],
            "bare_violations": [f"{t}->{o}" for t, o in bnew],
            "bare_known": [f"{t}->{o}" for t, o in bknown],
            "cross_writes": [f"{t} {op} in {rel}" for t, op, rel in cross_bad],
        }

    if args.json:
        print(json.dumps({
            "violations": violations, "bare_new": bare_new, "bare_known": bare_known,
            "summary": summary,
        }, ensure_ascii=False, indent=2))
    else:
        if violations:
            print("✗ Schema 边界门禁失败：存在未授权跨 schema 引用\n")
            for svc, bad in violations:
                print(f"  [{svc}] 引用未授权 schema:")
                for x, y, rel in bad:
                    print(f"      {x}.{y}  <-  {rel}")
        if bare_new:
            print("✗ Schema 边界门禁失败：存在新增无前缀跨 schema 直读（阶段1 逻辑隔离）\n")
            for svc, b in bare_new:
                print(f"  [{svc}] 无前缀直读非本服务 schema:")
                for t, o in b:
                    print(f"      {t} -> {o}.{t}")
        if cross_new:
            print("✗ Schema 边界门禁失败：非主人服务直写主数据（唯一写入口被绕过）\n")
            for svc, items in cross_new:
                print(f"  [{svc}] 直写主数据表:")
                for t, op, rel in items:
                    print(f"      {op} {t}  <-  {rel}")
            print("  处置：改走对应服务 API（主数据写入口见 lib/shared-service-client）；"
                  "确需保留的旧路径登记 scripts/schema_boundary.json 的 cross_write_allow 并注明 ticket。")
        if not violations and not bare_new and not cross_new:
            print("✓ Schema 边界门禁通过：所有服务 SQL 引用均在白名单内（含无前缀引用解析）")
        for svc, s in summary.items():
            extra = ""
            if s.get("bare_violations"):
                extra += f" 新增裸引用={len(s['bare_violations'])}"
            if s.get("bare_known"):
                extra += f" 已知基线={len(s['bare_known'])}"
            if s.get("cross_writes"):
                extra += f" 跨写主数据={len(s['cross_writes'])}"
            print(f"  {svc:15s} {s['status']:4s} schema={s['schema']:12s} 引用={s['refs']}{extra}")

    sys.exit(1 if (violations or bare_new or cross_new) else 0)


if __name__ == "__main__":
    main()
