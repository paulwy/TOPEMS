#!/usr/bin/env python3
"""RLS 覆盖审计：找出「有租户列却无 RLS 策略」的业务表。

背景（2026-11-30）
------------------
遗留清单 §8 记录「业务 schema 无策略表 191 张」，但这个数把三类完全不同的表混在一起：

1. 有 `tenant_id` 列、app 角色有完整 DML 权限、却没有任何策略 —— 租户数据在 RLS 层面完全裸奔；
2. `_deprecated_*` / `_archive_*` 弃用与归档表 —— 已无写入，不必补策略；
3. 无租户列的表（字典、全局配置、日志）—— RLS 不适用于它们，补策略反而是错的。

用同一个数字讨论「RLS 做完没」没有意义。本脚本按这三类拆分，并把第 1 类作为门禁
基线：**新增一张「有 tenant_id 却无策略」的表即 FAIL**，防止新表再次裸奔。

用法
----
  python3 scripts/audit-rls-coverage.py --dsn "dbname=topems_prod"           # 出报告（会改写 docs/database/rls-coverage-2026-11-30.md）
  python3 scripts/audit-rls-coverage.py --dsn "dbname=topems_prod" --gate    # 门禁（只读，不改写报告）
  python3 scripts/audit-rls-coverage.py --dsn "dbname=topems_prod" --write-baseline

报告的落点是 DSN 的事实快照，所以只有「不带 --gate 的手工出报告」才写它。
2026-12-12 修：此前 --gate 也顺手写报告，于是 pre-commit 拿夹具库跑一次，
就把生产口径的「L1 = 0 张」改写成夹具口径的「L1 = 17 张」，树永远脏、
还有把夹具数字提交上去的风险。门禁只判定，不落盘。

无 `--dsn` 或连不上库时，`--gate` 直接 SKIP（与仓库其他连库门禁一致），保证离线可用。
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
BASELINE = REPO_ROOT / "scripts" / "ci" / "rls-coverage-baseline.json"
GLOBAL_ALLOW = REPO_ROOT / "scripts" / "ci" / "rls-global-tables-allow.json"
EMPTY_TENANT_ALLOW = REPO_ROOT / "scripts" / "ci" / "rls-empty-tenant-allow.json"
REPORT = REPO_ROOT / "docs" / "database" / "rls-coverage-2026-11-30.md"

# 业务 schema：与 audit-resource-read-gaps.py / 权限盘点口径保持一致，排除 archive（归档区）
BIZ_SCHEMAS = [
    "portal", "finance", "public", "master_data", "ehs", "mes", "erp", "lims", "scm",
    "pm", "wms", "qms", "mobile", "hrm", "pdm", "gis", "crm", "rs", "srm", "integration",
    "bi", "flow", "core", "ai", "iam", "ticket", "communication", "tms", "rd",
    "unified_core", "plugin_finance", "analytics",
]

TENANT_COLS = ("tenant_id", "tenant_code", "tenant")
DISPOSABLE_PREFIXES = ("_deprecated_", "_archive_")

SQL = r"""
WITH biz AS (
  SELECT n.nspname AS sch, c.relname AS tbl, c.relrowsecurity AS rls_on
  FROM pg_class c
  JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind = 'r'
    AND n.nspname = ANY(ARRAY[{schemas}])
    AND c.relname NOT LIKE '\_sqlx%'
), ten AS (
  SELECT DISTINCT table_schema, table_name
  FROM information_schema.columns
  WHERE column_name = ANY(ARRAY[{cols}]) AND table_schema = ANY(ARRAY[{schemas}])
), pol AS (
  SELECT DISTINCT schemaname, tablename FROM pg_policies
)
SELECT b.sch, b.tbl, b.rls_on,
       (t.table_name IS NOT NULL) AS has_tenant_col,
       (p.tablename IS NOT NULL) AS has_policy
FROM biz b
LEFT JOIN ten t ON t.table_schema = b.sch AND t.table_name = b.tbl
LEFT JOIN pol p ON p.schemaname = b.sch AND p.tablename = b.tbl
ORDER BY b.sch, b.tbl;
"""


ALLOW_ALL_SQL = """
SELECT schemaname, tablename, policyname
FROM pg_policies
WHERE qual = 'true'
ORDER BY schemaname, tablename, policyname;
"""


def q(dsn: str, sql: str) -> list[list[str]]:
    psql = subprocess.run(
        ["psql", "-d", dsn, "-At", "-F", "\t", "-c", sql],
        capture_output=True, text=True, timeout=180,
    )
    if psql.returncode != 0:
        raise RuntimeError(psql.stderr.strip())
    return [line.split("\t") for line in psql.stdout.splitlines() if line]


def collect(dsn: str) -> list[dict]:
    schemas = ",".join(f"'{s}'" for s in BIZ_SCHEMAS)
    cols = ",".join(f"'{c}'" for c in TENANT_COLS)
    rows = q(dsn, SQL.format(schemas=schemas, cols=cols))
    out = []
    for sch, tbl, rls_on, has_tenant, has_policy in rows:
        out.append({
            "schema": sch,
            "table": tbl,
            "rls_enabled": rls_on == "t",
            "has_tenant_col": has_tenant == "t",
            "has_policy": has_policy == "t",
        })
    return out


EMPTY_TENANT_SQL = r"""
SELECT schemaname, tablename, policyname, cmd
FROM pg_policies
WHERE COALESCE(qual, '') ~ 'current_setting\(''app\.tenant_id''::text, true\) IS NULL'
   OR COALESCE(qual, '') ~ 'current_setting\(''app\.tenant_id''::text, true\) = ''''::text'
   OR COALESCE(qual, '') ~ 'NULLIF\(current_setting\(''app\.tenant_id''::text, true\), ''''::text\) IS NULL'
   OR COALESCE(with_check, '') ~ 'current_setting\(''app\.tenant_id''::text, true\) IS NULL'
   OR COALESCE(with_check, '') ~ 'NULLIF\(current_setting\(''app\.tenant_id''::text, true\), ''''::text\) IS NULL'
ORDER BY schemaname, tablename, policyname;
"""


def collect_empty_tenant(dsn: str) -> list[dict]:
    # 策略在「会话没设 app.tenant_id」时直接放行。
    # 标准模板 tenant_id = NULLIF(current_setting(...,true),'')::uuid 在无上下文时结果为 NULL → 拒绝；
    # 这里显式判空后返回 true → 全表可读。只应出现在必须脱离请求上下文工作的系统路径。
    return [{"schema": sch, "table": tbl, "policy": pol, "cmd": cmd}
            for sch, tbl, pol, cmd in q(dsn, EMPTY_TENANT_SQL)]


BAD_GUC_SQL = r"""
SELECT schemaname, tablename, policyname
FROM pg_policies
WHERE COALESCE(qual, '') ~ 'current_setting\(''app\.tenant_id''::text\)'
   OR COALESCE(with_check, '') ~ 'current_setting\(''app\.tenant_id''::text\)'
ORDER BY schemaname, tablename, policyname;
"""


def collect_bad_guc(dsn: str) -> list[dict]:
    """策略里用 current_setting('app.tenant_id') 而没带 missing_ok=true。

    会话未设该 GUC 时 PostgreSQL 会抛 unrecognized configuration parameter，
    而不是返回 NULL——无上下文查询直接 500。全库标准模板都带 true。
    """
    return [{"schema": sch, "table": tbl, "policy": pol}
            for sch, tbl, pol in q(dsn, BAD_GUC_SQL)]


def collect_allow_all(dsn: str) -> list[dict]:
    return [{"schema": sch, "table": tbl, "policy": pol}
            for sch, tbl, pol in q(dsn, ALLOW_ALL_SQL)]


def classify(rows: list[dict]) -> tuple[list, list, list]:
    uncovered, disposable, no_tenant = [], [], []
    for r in rows:
        if r["has_policy"]:
            continue
        if r["table"].startswith(DISPOSABLE_PREFIXES):
            disposable.append(r)
        elif r["has_tenant_col"]:
            uncovered.append(r)
        else:
            no_tenant.append(r)
    return uncovered, disposable, no_tenant


def write_report(uncovered: list, disposable: list, no_tenant: list, allow_all: list, bad_guc: list,
                 empty_tenant: list) -> None:
    lines = [
        "# RLS 覆盖分层（2026-11-30）",
        "",
        "> 生成：`python3 scripts/audit-rls-coverage.py --dsn \"dbname=topems_prod\"`。",
        "> 回答遗留清单 §8 的「191 张无策略表」到底是什么。",
        "",
        "## 结论",
        "",
        f"- **L1 有 tenant 列却无策略（真裸奔）**：{len(uncovered)} 张",
        f"- L2 弃用 / 归档表（`_deprecated_*`、`_archive_*`，不必补）：{len(disposable)} 张",
        f"- L3 无租户列（字典 / 全局配置 / 日志，RLS 不适用）：{len(no_tenant)} 张",
        "",
        "口径说明：`topems_app` 不是表 owner、不是 superuser、不走 BYPASSRLS，"
        "而这些表对它有完整 DML 权限——所以 L1 的每一张都是**真实的跨租户可读写面**，"
        "不是「策略写了但没生效」这种伪问题。",
        "",
        "## L1：有 tenant 列却无策略",
        "",
    ]
    if uncovered:
        lines += ["| 表 | RLS 已启用 |", "| --- | --- |"]
        lines += [f"| `{r['schema']}.{r['table']}` | {'是' if r['rls_enabled'] else '否'} |" for r in uncovered]
    else:
        lines.append("无。全库所有带租户列的业务表均已挂策略。")
    lines += ["", "## L2：弃用 / 归档表", "", "| 表 |", "| --- |"]
    lines += [f"| `{r['schema']}.{r['table']}` |" for r in disposable]
    lines += ["", "## L3：无租户列（按 schema 汇总）", "", "| schema | 表数 |", "| --- | --- |"]
    agg: dict[str, int] = {}
    for r in no_tenant:
        agg[r["schema"]] = agg.get(r["schema"], 0) + 1
    lines += [f"| {k} | {v} |" for k, v in sorted(agg.items(), key=lambda x: -x[1])]
    lines.append("")
    lines += ["", "## 全局可读策略（`qual = true`）登记", "",
              "这些策略对 `topems_app` 无条件放行。逐条判定为「本就该全局」后登记在",
              "`scripts/ci/rls-global-tables-allow.json`；未登记即门禁 FAIL。", ""]
    if allow_all:
        lines += ["| 表 | 策略 | 状态 |", "| --- | --- | --- |"]
        registered = json.loads(GLOBAL_ALLOW.read_text(encoding="utf-8")) if GLOBAL_ALLOW.exists() else {}
        for r in allow_all:
            k = f"{r['schema']}.{r['table']}"
            lines.append(f"| `{k}` | `{r['policy']}` | {'已登记' if k in registered else '**未登记**'} |")
    else:
        lines.append("无。")
    lines += ["", "## 策略模板一致性：current_setting 缺 missing_ok", "",
              "用 `current_setting('app.tenant_id')` 而不带 `true` 时，会话没设该 GUC 会直接报错"
              "（unrecognized configuration parameter），无上下文查询 500；带 `true` 则返回 NULL、策略判假。", ""]
    if bad_guc:
        lines += ["| 表 | 策略 |", "| --- | --- |"]
        lines += [f"| `{r['schema']}.{r['table']}` | `{r['policy']}` |" for r in bad_guc]
    else:
        lines.append("无。全库策略统一使用 `current_setting(..., true)`。")
    lines.append("")
    lines += ["", "## 无租户上下文时放行的策略（P7 的实质）", "",
              "标准模板在会话没设 `app.tenant_id` 时判假（0 行）；这类策略显式判空后放行，"
              "等于**任何后台任务、运维直连都能看到全表**。只允许出现在必须脱离请求上下文的系统路径。", ""]
    if empty_tenant:
        reg = json.loads(EMPTY_TENANT_ALLOW.read_text(encoding="utf-8")) if EMPTY_TENANT_ALLOW.exists() else {}
        lines += ["| 表 | 策略 | 命令 | 状态 |", "| --- | --- | --- | --- |"]
        for r in empty_tenant:
            k = f"{r['schema']}.{r['table']}"
            lines.append(f"| `{k}` | `{r['policy']}` | {r['cmd']} | {'已登记' if k in reg else '**未登记**'} |")
    else:
        lines.append("无。")
    lines.append("")
    lines.append("L3 不代表「漏建」：这些表没有租户维度列，按设计就是全局表。"
                 "若其中有应当隔离却漏了 tenant_id 列的，属于建模问题，不在 RLS 这一层解决。")
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text("\n".join(lines) + "\n", encoding="utf-8")


def key(r: dict) -> str:
    return f"{r['schema']}.{r['table']}"


PROBE_TABLE = "public._probe_rls_bare"
PROBE_SETUP = (f"DROP TABLE IF EXISTS {PROBE_TABLE}; "
               f"CREATE TABLE {PROBE_TABLE}(id bigserial primary key, tenant_id uuid);")
PROBE_TEARDOWN = f"DROP TABLE IF EXISTS {PROBE_TABLE};"


def _run_gate(dsn: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, __file__, "--gate", "--dsn", dsn, "--no-report"],
        capture_output=True, text=True,
    )


def probe(dsn: str) -> int:
    """双分支反证：先证明干净库 PASS，再证明多一张裸奔表会 FAIL。

    只在 `public` 建一张 `_probe_rls_bare`（带 tenant_id、无策略、命中 L1），
    `finally` 必删。全程 `--no-report`，报告的 md 一个字节都不动。
    """
    base = _run_gate(dsn)
    green = base.returncode == 0
    r0 = subprocess.run(["psql", "-d", "topems_prod", "-tAc", PROBE_SETUP],
                        capture_output=True, text=True)
    if r0.returncode != 0:
        raise SystemExit(f"probe 准备失败：{r0.stderr.strip()}")
    try:
        injected = _run_gate(dsn)
        hit = PROBE_TABLE in (injected.stdout + injected.stderr)
        red = injected.returncode == 1 and hit
    finally:
        subprocess.run(["psql", "-d", "topems_prod", "-tAc", PROBE_TEARDOWN],
                       capture_output=True, text=True)
    ok = green and red
    print(f"[probe] 干净库 rc={base.returncode}（期望 0）/ 注入 {PROBE_TABLE} 后 "
          f"rc={injected.returncode} 命中={hit}（期望 1/True）："
          f"{'双分支正确' if ok else '判据失灵'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dsn")
    ap.add_argument("--gate", action="store_true")
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--no-report", action="store_true",
                    help="不刷新报告文件（--probe 内部使用：反证不能改动要交付的产物）")
    ap.add_argument("--probe", action="store_true",
                    help="双分支反证：干净库应 PASS，注入裸奔表应 FAIL，跑完必删")
    args = ap.parse_args()

    if args.probe:
        return probe(args.dsn or "dbname=topems_prod")

    if not args.dsn:
        if args.gate:
            print("[Gate RLS-COVERAGE] SKIP：未提供 --dsn")
            return 0
        ap.error("缺少 --dsn")

    try:
        rows = collect(args.dsn)
    except Exception as exc:  # noqa: BLE001
        if args.gate:
            # 显式给了 DSN 却连不上，绝不能算通过：无库=无法判定，必须 red（rc=2）。
            # 2026-12-07 修：此前这里打 SKIP 并 return 0，等于「库挂了门禁还绿」。
            print(f"[Gate RLS-COVERAGE] ERROR：连库失败 {exc}", file=sys.stderr)
            return 2
        raise

    uncovered, disposable, no_tenant = classify(rows)
    allow_all = collect_allow_all(args.dsn)
    bad_guc = collect_bad_guc(args.dsn)
    empty_tenant = collect_empty_tenant(args.dsn)

    if args.write_baseline:
        BASELINE.write_text(json.dumps(sorted(key(r) for r in uncovered), ensure_ascii=False, indent=2) + "\n",
                            encoding="utf-8")
        print(f"[baseline] 写入 {BASELINE}（{len(uncovered)} 条）")

    # 门禁只判定、不落盘：报告是「某个 DSN 的事实快照」，夹具库跑出的数字不能覆盖生产口径。
    if not args.no_report and not args.gate:
        write_report(uncovered, disposable, no_tenant, allow_all, bad_guc, empty_tenant)

    print(f"业务表 {len(rows)} / 有策略 {sum(1 for r in rows if r['has_policy'])} / "
          f"L1 裸奔 {len(uncovered)} / L2 弃用 {len(disposable)} / L3 无租户列 {len(no_tenant)}")

    if not args.gate:
        return 0

    base = set(json.loads(BASELINE.read_text(encoding="utf-8"))) if BASELINE.exists() else set()
    current = {key(r) for r in uncovered}
    added, fixed = sorted(current - base), sorted(base - current)
    if added:
        print(f"[Gate RLS-COVERAGE] FAIL：新增 {len(added)} 张有租户列却无策略的表")
        for t in added:
            print(f"  + {t}")
        print("  修复：给这些表 ENABLE ROW LEVEL SECURITY + rls_tenant_isolation 策略，"
              "或用 --write-baseline 明确登记为例外")
        return 1
    registered = json.loads(GLOBAL_ALLOW.read_text(encoding="utf-8")) if GLOBAL_ALLOW.exists() else {}
    unregistered = [f"{r['schema']}.{r['table']}" for r in allow_all if f"{r['schema']}.{r['table']}" not in registered]
    if unregistered:
        print(f"[Gate RLS-COVERAGE] FAIL：{len(unregistered)} 张表的 allow_all 策略未登记")
        for t in sorted(set(unregistered)):
            print(f"  + {t}")
        print(f"  修复：在 {GLOBAL_ALLOW.relative_to(REPO_ROOT)} 登记并写明为何该表应全局可读；"
              "否则改成 rls_tenant_isolation 策略")
        return 1

    if bad_guc:
        print(f"[Gate RLS-COVERAGE] FAIL：{len(bad_guc)} 条策略的 current_setting 缺 missing_ok")
        for r in bad_guc:
            print(f"  + {r['schema']}.{r['table']} :: {r['policy']}")
        print("  修复：改成 current_setting('app.tenant_id', true)，"
              "否则会话未设 GUC 时查询直接报错")
        return 1

    empty_reg = json.loads(EMPTY_TENANT_ALLOW.read_text(encoding="utf-8")) if EMPTY_TENANT_ALLOW.exists() else {}
    empty_bad = sorted({r["schema"] + "." + r["table"] for r in empty_tenant} - set(empty_reg))
    if empty_bad:
        print(f"[Gate RLS-COVERAGE] FAIL：{len(empty_bad)} 张表的策略在无租户上下文时放行且未登记")
        for t in empty_bad:
            print(f"  + {t}")
        print(f"  修复：改成标准模板（无上下文即拒绝）；确属后台同步路径则在 "
              f"{EMPTY_TENANT_ALLOW.relative_to(REPO_ROOT)} 登记并写明为什么必须脱离上下文")
        return 1

    allow_tables = {r["schema"] + "." + r["table"] for r in allow_all}
    empty_tables = {r["schema"] + "." + r["table"] for r in empty_tenant}
    print(f"[Gate RLS-COVERAGE] PASS：L1 裸奔 {len(current)} 张（基线 {len(base)}）；"
          f"allow_all {len(allow_tables)} 张均已登记；空上下文放行 {len(empty_tables)} 张均已登记")
    if fixed:
        print(f"  可收紧基线：{len(fixed)} 张已补策略 → {', '.join(fixed[:5])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
