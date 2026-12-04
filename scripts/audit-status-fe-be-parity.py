#!/usr/bin/env python3
"""校验「前端 DTO 的状态值集」与「后端实际写入的状态值集」是否一致。

为什么需要这一层
----------------
DB 的 `CHECK` 只拦代码往库里写错值，拦不住另一种漂移：**前端类型声明了一套值，
后端写的是另一套**。两边都自洽，编译也过，只是页面上的判断分支永远不命中。

本轮就是这么撞见一个真 bug：`mobile.offline_operations.sync_status` 前端声明
`idle | syncing | success | failed`，后端实际写 `pending | syncing | synced | failed`。
前端若按 `success` 判「已同步」，那段代码从来没被执行过。

绑定规则（宁缺毋滥）
--------------------
字段同名不足以定表——`status`、`approval_status` 在几十张表里都有。所以要求：

  1. 前端文件在 `apps/*/src/api/<seg>/` 下，且 `<seg>` 是真实 schema 名（`admin` 这类
     聚合目录直接排除）；
  2. 在该文件的 interface 块里，候选表必须「命中列数唯一最多」，且命中 ≥ 2 列；
  3. 或退化规则：该 union 列名在 `<seg>` schema 内只归属一张表（如 `sync_status`）。

后端值集只取「有权威来源」的：`status-evidence` 的 A/C 级值集、`status-flow-design`
的值与读取值。取不到就标 `unverified`，不判失败——宁可少报，不做猜测。

用法
----
  python3 scripts/audit-status-fe-be-parity.py --write
  python3 scripts/audit-status-fe-be-parity.py --gate     # 有未登记的不一致即 FAIL
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / 'docs/database/status-check-catalog.json'
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
BASELINE = ROOT / 'status-fe-be-parity-baseline.json'
OUT_MD = ROOT / 'docs/database/status-fe-be-parity-2026-11-30.md'
OUT_JSON = ROOT / 'docs/database/status-fe-be-parity-2026-11-30.json'

# 前端 api 目录名 → schema 名。只列能一一对应的；`admin` 这种聚合目录不列，
# 让它自然落空，避免 `api/admin/monitoring.ts` 的 healthy/degraded 被误配到 MES 点检表。
SEG_SCHEMA = {
    'ai': 'ai', 'analytics': 'bi', 'bi': 'bi', 'communication': 'communication',
    'core': 'core', 'ehs': 'ehs', 'finance': 'finance', 'gis': 'gis', 'hrm': 'hrm',
    'lims': 'lims', 'mes': 'mes', 'mobile': 'mobile', 'pm': 'pm', 'qms': 'qms',
    'rd': 'rd', 'scm': 'scm', 'srm': 'srm', 'wms': 'wms', 'erp': 'erp',
    'unified-core': 'core', 'unified_core': 'core',
}

# 历史残留 `plugin_*` schema → 真身服务 schema 的显式白名单归一（与 dead-column/evidence 同口径）。
# 只列已核实真身的映射；规则推导可能误伤 plugin_code / plugin_crm 等其他 plugin_ 前缀。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)


# 跨表高频列名，单独不足以定表（仍需「命中列数唯一最多」兜底）。
COMMON = {'status', 'approval_status', 'quality_status', 'adjustment_status',
          'inspection_status', 'sync_status', 'overall_status', 'review_status'}

AUDIT_FIELDS = {'request_details', 'response_details', 'user_agent', 'ip_address',
                'entity_type', 'entity_ids'}

UNION_FIELD = re.compile(r"(\w+)\??\s*:\s*((?:'[a-z_]+'\s*\|\s*)*'[a-z_]+')")
INTERFACE = re.compile(r'(?:export\s+)?interface\s+\w+[^{]*\{(.*?)\n\}', re.S)
FIELD_NAME = re.compile(r'\b([a-z][a-z0-9_]*)\??\s*:')


def load_backend() -> dict[str, set[str]]:
    """有权威来源的后端值集：table.column → 允许值。"""
    be: dict[str, set[str]] = {}
    ev = json.loads(EVIDENCE.read_text(encoding='utf-8'))
    for b in ('A_confirmed', 'C_single'):
        for r in ev.get(b, []):
            # 值集在 evidence[] 里逐条挂着（可能来自多个证据源），不在顶层。
            vals: set[str] = set()
            for e in r.get('evidence') or []:
                vals.update(e.get('values') or [])
            if not vals:
                vals.update(r.get('values') or [])
            if vals:
                be.setdefault(r['key'], set()).update(vals)
    if FLOW.exists():
        for c in json.loads(FLOW.read_text(encoding='utf-8'))['columns']:
            vals = (set(c.get('values') or []) | set(c.get('read_values') or [])
                    | set(c.get('insert_values') or []))
            if vals:
                be.setdefault(c['key'], set()).update(vals)
    return be


def load_tables() -> dict[str, set[str]]:
    cat = json.loads(CATALOG.read_text(encoding='utf-8'))['uncovered']
    tabs: dict[str, set[str]] = {}
    for u in cat:
        tabs.setdefault(f"{u['schema']}.{u['table']}", set()).add(u['column'])
    return tabs


def collect(tabs: dict[str, set[str]], be: dict[str, set[str]]) -> list[dict]:
    out: list[dict] = []
    for app in ('web', 'mobile', 'desktop'):
        base = ROOT / 'apps' / app / 'src' / 'api'
        if not base.is_dir():
            continue
        for f in sorted(base.rglob('*')):
            if f.suffix not in ('.ts', '.tsx'):
                continue
            seg = f.relative_to(base).parts[0]
            schema = SEG_SCHEMA.get(seg)
            if not schema:
                continue
            txt = f.read_text(encoding='utf-8', errors='ignore')
            if '|' not in txt:
                continue
            rel = str(f.relative_to(ROOT))
            seg_tabs = {t: cs for t, cs in tabs.items() if resolve_schema(t.split('.')[0]) == schema}
            for im in INTERFACE.finditer(txt):
                body = im.group(1)
                names = set(FIELD_NAME.findall(body))
                # 跨域通用审计 DTO 不参与本 schema 的表绑定。
                # rd/types.ts 的 AuditLog（status 'success'|'partial'|'error'）是 audit_logs
                # 的行，审计日志统一落 public.audit_logs，不由本 schema 的表承载；但 rd schema
                # 的 uncovered 只有 deploys.status 一列，唯一归属规则会把它错绑到
                # rd.deploys.status，与后端 7 值集（active/archived/failed/inactive/
                # pending/running/success）比出假 diff。含审计专属字段即跳过。
                if AUDIT_FIELDS & names:
                    continue
                unions = {m.group(1): re.findall(r"'([a-z_]+)'", m.group(2))
                          for m in UNION_FIELD.finditer(body)}
                if not unions:
                    continue
                scored = sorted(((len(names & cs), t) for t, cs in seg_tabs.items()), reverse=True)
                if not scored or scored[0][0] == 0:
                    continue
                if scored[0][0] >= 2 and len(scored) > 1 and scored[0][0] == scored[1][0]:
                    continue  # 并列最大 → 定不了表，宁可丢
                best_n, table = scored[0]
                cs = seg_tabs[table]
                for col, vals in unions.items():
                    if col not in cs or len(vals) < 2:
                        continue
                    # 退化规则：命中只有 1 列且是高频列名时，要求该列在此 schema 内唯一归属
                    if best_n < 2:
                        # interface 只命中 1 列：只有当这列在该 schema 内唯一归属一张表才敢绑，
                        # 否则 `status` 这种列名会随便配给第一张表。
                        owners = [t for t, c in seg_tabs.items() if col in c]
                        if len(owners) != 1:
                            continue
                    key = f'{table}.{col}'
                    fe = sorted(set(vals))
                    bv = be.get(key)
                    if not bv:
                        verdict = 'unverified'
                    elif set(fe) == set(bv):
                        verdict = 'ok'
                    else:
                        verdict = 'diff'
                    out.append({'key': key, 'fe': fe, 'be': sorted(bv) if bv else [],
                                'fe_only': sorted(set(fe) - set(bv or set())),
                                'be_only': sorted(set(bv or set()) - set(fe)),
                                'verdict': verdict, 'source': rel})
    # 同一 key 可能被多个文件声明，合并：任一 diff 即 diff
    merged: dict[str, dict] = {}
    for r in out:
        m = merged.get(r['key'])
        if not m:
            merged[r['key']] = r
        else:
            if r['verdict'] == 'diff' and m['verdict'] != 'diff':
                merged[r['key']] = r
            elif m['verdict'] == 'unverified' and r['verdict'] == 'ok':
                merged[r['key']] = r
    return [merged[k] for k in sorted(merged)]


def render(rows: list[dict]) -> str:
    n_ok = sum(1 for r in rows if r['verdict'] == 'ok')
    n_diff = sum(1 for r in rows if r['verdict'] == 'diff')
    n_un = sum(1 for r in rows if r['verdict'] == 'unverified')

    L = ['# 前端 DTO 与后端写入值集比对（2026-11-30）', '',
         f'共绑定 {len(rows)} 对：一致 {n_ok} / **不一致 {n_diff}** / 后端无权威值集 {n_un}。', '',
         'DB 的 `CHECK` 拦不住这类漂移——前端声明一套值、后端写另一套，两边都自洽，'
         '只是页面上的判断分支永远不命中。', '',
         '绑定规则宁缺毋滥：字段同名不足以定表（`status` 在几十张表里都有），'
         '要求文件在 `api/<schema>/` 下、interface 内命中列数唯一最多且 ≥2，'
         '或该列在 schema 内唯一归属一张表。`api/admin/` 这类聚合目录直接排除。', '',
         '## 不一致', '']
    diffs = [r for r in rows if r['verdict'] == 'diff']
    if diffs:
        L += ['| 列 | 前端声明 | 后端写入 | 前端多出 | 后端多出 | 来源 |',
              '| --- | --- | --- | --- | --- | --- |']
        for r in diffs:
            L.append(f"| `{r['key']}` | {', '.join(r['fe'])} | {', '.join(r['be'])} | "
                     f"{', '.join(r['fe_only']) or '—'} | {', '.join(r['be_only']) or '—'} | `{r['source']}` |")
    else:
        L.append('无。')

    L += ['', '## 一致', '']
    oks = [r for r in rows if r['verdict'] == 'ok']
    if oks:
        L += ['| 列 | 值集 | 来源 |', '| --- | --- | --- |']
        for r in oks:
            L.append(f"| `{r['key']}` | {', '.join(r['fe'])} | `{r['source']}` |")
    else:
        L.append('无。')

    L += ['', '## 后端无权威值集（不判，待 evidence 覆盖）', '']
    uns = [r for r in rows if r['verdict'] == 'unverified']
    if uns:
        L += ['| 列 | 前端声明 | 来源 |', '| --- | --- | --- |']
        for r in uns:
            L.append(f"| `{r['key']}` | {', '.join(r['fe'])} | `{r['source']}` |")
    else:
        L.append('无。')

    L += ['', '## 口径', '',
          '`diff` 才是缺陷：要么前端类型跟着后端改，要么后端补值。`unverified` 不是通过，'
          '是后端这一列还没有权威值集，等 evidence 补上后自动进入比对。', '',
          '## 复跑', '', '```bash',
          'python3 scripts/audit-status-fe-be-parity.py --write',
          'python3 scripts/audit-status-fe-be-parity.py --gate', '```', '']
    return '\n'.join(L)


def rebase(root: Path) -> None:
    """把 ROOT 与四个输入路径重定向到别的目录（自测用：不碰真仓库）。"""
    global ROOT, CATALOG, EVIDENCE, FLOW, BASELINE, OUT_MD, OUT_JSON
    ROOT = root
    CATALOG = ROOT / 'docs/database/status-check-catalog.json'
    EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
    FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
    BASELINE = ROOT / 'status-fe-be-parity-baseline.json'
    OUT_MD = ROOT / 'docs/database/status-fe-be-parity-2026-11-30.md'
    OUT_JSON = ROOT / 'docs/database/status-fe-be-parity-2026-11-30.json'


SELFTEST_FRONTEND = """export interface ProbeRow {
  status?: 'a' | 'c';
  code?: string;
}
"""


def selftest() -> int:
    """双分支反证：造一套最小 fixture（catalog + evidence + 前端 DTO）。

    红：前端声明 a|c、后端值集 a|b → 必须 FAIL 且命中 `wms.probe_t.status`。
    绿：前端改成 a|b → 必须 PASS。只证红不证绿，等于没证明绑定规则没把整片判成 diff。
    """
    import json as _json
    import tempfile

    tmp = Path(tempfile.mkdtemp(prefix='parity-'))
    try:
        (tmp / 'docs/database').mkdir(parents=True)
        (tmp / 'apps/web/src/api/wms').mkdir(parents=True)
        (tmp / 'docs/database/status-check-catalog.json').write_text(_json.dumps({
            'uncovered': [
                {'schema': 'wms', 'table': 'probe_t', 'column': 'status'},
                {'schema': 'wms', 'table': 'probe_t', 'column': 'code'},
            ]
        }), encoding='utf-8')
        (tmp / 'docs/database/status-evidence-2026-11-30.json').write_text(_json.dumps({
            'A_confirmed': [{'key': 'wms.probe_t.status', 'evidence': [{'values': ['a', 'b']}]}],
            'C_single': [],
        }), encoding='utf-8')
        (tmp / 'status-fe-be-parity-baseline.json').write_text(
            _json.dumps({'allow': [], 'known_drift': []}), encoding='utf-8')
        fe = tmp / 'apps/web/src/api/wms/probe.ts'

        def run() -> subprocess.CompletedProcess:
            return subprocess.run([sys.executable, __file__, '--gate', '--root', str(tmp)],
                                  capture_output=True, text=True)

        fe.write_text(SELFTEST_FRONTEND, encoding='utf-8')
        red = run()
        red_ok = red.returncode == 1 and 'wms.probe_t.status' in (red.stdout + red.stderr)

        fe.write_text(SELFTEST_FRONTEND.replace("'a' | 'c'", "'a' | 'b'"), encoding='utf-8')
        green = run()
        green_ok = green.returncode == 0

        ok = red_ok and green_ok
        print(f'[selftest] 红分支 rc={red.returncode} 命中={red_ok} / '
              f'绿分支 rc={green.returncode}：{"双分支正确" if ok else "判据失灵"}')
        return 0 if ok else 1
    finally:
        import shutil
        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--gate', action='store_true')
    ap.add_argument('--root', help='输入/输出根目录（自测用）')
    ap.add_argument('--selftest', action='store_true', help='双分支反证（临时 fixture，不碰真仓库）')
    a = ap.parse_args()

    if a.selftest:
        return selftest()
    if a.root:
        rebase(Path(a.root).resolve())

    tabs, be = load_tables(), load_backend()
    rows = collect(tabs, be)
    md = render(rows)

    if a.gate:
        base = json.loads(BASELINE.read_text(encoding='utf-8')) if BASELINE.exists() else {}
        allow = set(base.get('allow') or [])
        allow |= {d['key'] for d in (base.get('known_drift') or [])}
        bad = [r for r in rows if r['verdict'] == 'diff' and r['key'] not in allow]
        if bad:
            print(f'[parity] FAIL {len(bad)} 处未登记的端值不一致：', file=sys.stderr)
            for r in bad:
                print(f"  - {r['key']}: 前端 {r['fe']} / 后端 {r['be']}（{r['source']}）", file=sys.stderr)
            return 1
        # `allow` 只是豁免：列不再不一致就说明豁免过期，必须删掉，否则会掩盖新问题。
        stale = set(base.get('allow') or []) - {r['key'] for r in rows if r['verdict'] == 'diff'}
        if stale:
            print(f'[parity] FAIL 基线里有 {len(stale)} 条已不再不一致，请从 status-fe-be-parity-baseline.json 移除：',
                  file=sys.stderr)
            for k in sorted(stale):
                print(f'  - {k}', file=sys.stderr)
            return 1
        # `known_drift` 是待修缺陷：一旦后端值集补齐、变成真正可比对的不一致，
        # 就该从登记里删掉交给门禁管，而不是继续靠文字说明。
        # 三件事都说明这条登记该删了：已经一致（ok）、已经能被门禁判定（diff）、
        # 或者前端那个 DTO 都改了/删了导致这列不再参与比对（不在 rows 里）。
        present = {r['key']: r['verdict'] for r in rows}
        settled = [d['key'] for d in (base.get('known_drift') or [])
                   if present.get(d['key']) in ('ok', 'diff') or d['key'] not in present]
        if settled:
            print(f'[parity] FAIL {len(settled)} 条已知不一致已可机器判定，请从 known_drift 移除：', file=sys.stderr)
            for k in settled:
                print(f'  - {k}', file=sys.stderr)
            return 1
        drift = base.get('known_drift') or []
        # PASS 必须打出三态分母：只写「6 对」分不清是「都比对过且一致」还是
        # 「大部分 unverified（后端还没有权威值集，等于没比）」。数字假不出来。
        n_ok = sum(1 for r in rows if r['verdict'] == 'ok')
        n_un = sum(1 for r in rows if r['verdict'] == 'unverified')
        print(f'[parity] PASS {len(rows)} 对（一致 {n_ok} / 后端无权威值集 {n_un}）；'
              f'允许的已知不一致 {len(drift)} 条' +
              (f"，待修：{', '.join(d['key'] for d in drift)}" if drift else ''))
        return 0

    if a.write:
        OUT_JSON.write_text(json.dumps({'rows': rows, 'md': md}, ensure_ascii=False, indent=1),
                            encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        by: dict[str, int] = {}
        for r in rows:
            by[r['verdict']] = by.get(r['verdict'], 0) + 1
        print(f'[parity] {len(rows)} 对，{by}')
        for r in rows:
            if r['verdict'] == 'diff':
                print(f"  DIFF {r['key']}: fe={r['fe']} be={r['be']}")
        print(f'[parity] 已写 {OUT_MD.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
