#!/usr/bin/env python3
"""C1：资源级「有写无读」检测

背景
----
后端权限有两层：模块级（`mes:read` / `mes:write`）与资源级（`mes:material_issue:create`）。
读端点通常校验模块级 read 或走 `require_module_access(module)` 模块门，
所以「资源只有写码」在功能上不一定坏；但它意味着**无法表达"只读授权"**——
想把某个角色设成"能看不能改"，没有 :read 码可授。

2026-11-30 C1 已把 15 组这类资源补齐（`20261202000010`），全库 write-only 资源归零。
本脚本把「归零」变成可复跑的门禁：出现新的 write-only 资源即 FAIL，
要么补 :read，要么在 `scripts/ci/resource-read-gaps-allow.json` 登记理由（如纯后台批量任务确实无列表页）。

用法
----
  python3 scripts/audit-resource-read-gaps.py --dsn dbname=topems_prod
  python3 scripts/audit-resource-read-gaps.py --dsn dbname=topems_prod --gate
  python3 scripts/audit-resource-read-gaps.py --dsn dbname=topems_prod --json
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ALLOW = ROOT / "scripts/ci/resource-read-gaps-allow.json"

READ_ACTIONS = {"read"}
WRITE_ACTIONS = {"create", "update", "delete", "approve", "write"}


def psql(dsn: str, sql: str) -> list[list[str]]:
    cmd = ["psql", "-d", dsn, "-tAF", "|", "-c", sql]
    out = subprocess.run(cmd, capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"psql 失败: {out.stderr.strip()}")
    rows = []
    for line in out.stdout.splitlines():
        if line.strip():
            rows.append(line.split("|"))
    return rows


# module 段不许下划线：过滤正则 `^[a-z-]+:[a-z0-9_]+:(read|...)$` 的
# 第一段是 [a-z-]+，第一版写成 probe_mod 直接被正则滤掉，注入后依然 PASS。
PROBE_CODE = "probe:probe_res:create"
PROBE_SETUP = (
    f"DELETE FROM public.core_permissions WHERE code='{PROBE_CODE}';"
    f"INSERT INTO public.core_permissions(code,name,resource,action) "
    f"VALUES ('{PROBE_CODE}','探针-写','probe_res','create');"
)
PROBE_TEARDOWN = f"DELETE FROM public.core_permissions WHERE code='{PROBE_CODE}';"


def _run_gate(dsn: str) -> subprocess.CompletedProcess:
    return subprocess.run([sys.executable, __file__, "--gate", "--dsn", dsn],
                          capture_output=True, text=True)


def probe(dsn: str) -> int:
    """双分支反证：干净库应 PASS；多一条只有 :create 没有 :read 的码应 FAIL。

    只往 `public.core_permissions` 插一行 `probe_mod:probe_res:create`，
    `finally` 必删——反证不能在权限表里留下任何东西。
    """
    base = _run_gate(dsn)
    green = base.returncode == 0
    r0 = subprocess.run(["psql", "-d", dsn, "-tAc", PROBE_SETUP], capture_output=True, text=True)
    if r0.returncode != 0:
        raise SystemExit(f"probe 准备失败：{r0.stderr.strip()}")
    try:
        injected = _run_gate(dsn)
        out = injected.stdout + injected.stderr
        hit = "probe:probe_res" in out
        red = injected.returncode == 1 and hit
    finally:
        subprocess.run(["psql", "-d", dsn, "-tAc", PROBE_TEARDOWN], capture_output=True, text=True)
    ok = green and red
    print(f"[probe] 干净库 rc={base.returncode}（期望 0）/ 注入 {PROBE_CODE} 后 "
          f"rc={injected.returncode} 命中={hit}（期望 1/True）："
          f"{'双分支正确' if ok else '判据失灵'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dsn", default=os.environ.get("TOPEMS_AUDIT_DSN", "dbname=topems_prod"))
    ap.add_argument("--gate", action="store_true")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--probe", action="store_true",
                    help="双分支反证：干净库 PASS，注入一条 write-only 权限码应 FAIL，跑完必删")
    args = ap.parse_args()

    if args.probe:
        return probe(args.dsn)

    # 三段码：module:resource:action
    rows = psql(
        args.dsn,
        """
        select split_part(code, ':', 1) || ':' || split_part(code, ':', 2) as resource,
               split_part(code, ':', 3) as action,
               string_agg(code, ',' order by code) as codes
        from public.core_permissions
        where deleted_at is null
          and code ~ '^[a-z-]+:[a-z0-9_]+:(read|create|update|delete|approve|write)$'
        group by 1, 2
        """,
    )
    actions_by_res: dict[str, set[str]] = defaultdict(set)
    codes_by_res: dict[str, list[str]] = defaultdict(list)
    for resource, action, codes in rows:
        actions_by_res[resource].add(action)
        codes_by_res[resource].extend(c for c in codes.split(",") if c)

    # 模块级 read 是否存在（决定读通路类型）
    module_reads = {
        r[0]
        for r in psql(
            args.dsn,
            "select code from public.core_permissions where deleted_at is null and code ~ '^[a-z-]+:read$'",
        )
    }

    gaps = []
    for res, acts in sorted(actions_by_res.items()):
        if acts & READ_ACTIONS:
            continue
        if not (acts & WRITE_ACTIONS):
            continue
        module = res.split(":", 1)[0]
        gaps.append(
            {
                "resource": res,
                "actions": sorted(acts),
                "codes": sorted(codes_by_res[res]),
                "read_path": "module_read" if f"{module}:read" in module_reads else "module_access",
                "suggest": f"{res}:read",
            }
        )

    allow = set()
    if ALLOW.exists():
        allow = set(json.loads(ALLOW.read_text(encoding="utf-8")).get("allow", []))

    if args.json:
        print(json.dumps({"gaps": gaps, "allowed": sorted(allow)}, ensure_ascii=False, indent=2))
    else:
        print(f"[C1] 三段码资源 {len(actions_by_res)} 个；write-only {len(gaps)} 个（豁免 {len(allow)}）")
        for g in gaps:
            flag = "ALLOW" if g["resource"] in allow else "GAP  "
            print(f"  {flag} {g['resource']:38s} {','.join(g['actions']):22s} 读通路={g['read_path']}")

    if args.gate:
        bad = [g for g in gaps if g["resource"] not in allow]
        if bad:
            print(f"[Gate RESOURCE-READ] FAIL：{len(bad)} 个资源有写无读且未登记豁免", file=sys.stderr)
            for g in bad[:20]:
                print(f"  + {g['resource']}（建议补 {g['suggest']}）", file=sys.stderr)
            print(f"  补码或写入 {ALLOW.relative_to(ROOT)} 的 allow 列表", file=sys.stderr)
            return 1
        print(
            f"[Gate RESOURCE-READ] PASS：write-only 资源 {len(gaps)} 个"
            + (f"（{len(allow)} 个已豁免）" if allow else "")
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
