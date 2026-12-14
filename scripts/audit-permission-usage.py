#!/usr/bin/env python3
"""B4：权限码"谁在用"分级（把 1067 条 unused_by_be 拆成可判断的三类）。

背景
----
`audit_permission_consistency.py` 只报一个数字：库里 1171 个码，BE 强制点只用到 104 个，
剩下 1067 条"BE 从不校验"。但"BE 不校验"不等于"没用"——大量码是菜单可见性用的，
删了菜单就没了。真正需要关注的是另外两类：

  menu_only  只被 core_menus.permissions 引用 → 正常（菜单可见性），保留
  fe_only    前端页面用资源级细码判断（隐藏按钮/入口），而后端该端点只校验模块级粗码
             → 前后端权限粒度不一致，不是"后端不校验"：
               后端有 mes:write 就放行，前端却按 mes:equipment:create 决定可否点
  unused     三端都找不到引用 → 退役候选（退役前要确认没有动态拼接/配置注入）

扫描口径
--------
- BE：`audit_permission_consistency.py --json` 的 authority_unused_by_be 反推
- 菜单：`core_menus.permissions->>'permission'`（jsonb 是对象，不是数组）
- FE：`apps/web/src/**/*.ts(x)` 里的字符串字面量，**排除** `config/permissions.ts`
      （那是常量表，全量出现，算进去等于全部"被使用"）
      这是字符串级扫描：注释、日志里的码也会命中，量级判断够用，不追求精确调用图。

用法
----
  python3 scripts/audit-permission-usage.py                     # 打印分级
  python3 scripts/audit-permission-usage.py --json              # 机读
  python3 scripts/audit-permission-usage.py --write-report      # 写 docs/audit/.../permission-code-usage-<date>.md
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WEB_SRC = os.path.join(ROOT, 'apps', 'web', 'src')
FE_PERMISSIONS = os.path.join(WEB_SRC, 'config', 'permissions.ts')
CODE_RE = re.compile(r"['\"]([a-z][a-z0-9_-]*:[a-z0-9_:-]+)['\"]")


def psql(dsn: str, sql: str) -> list[str]:
    out = subprocess.run(['psql', dsn, '-tA', '-c', sql],
                         capture_output=True, text=True, check=True).stdout
    return [x for x in out.splitlines() if x]


def db_codes(dsn: str) -> set[str]:
    return set(psql(dsn, 'select code from core_permissions'))


def menu_codes(dsn: str) -> set[str]:
    # permissions 是 jsonb 对象 {"permission": "..."}；早先按数组解会报
    # "cannot extract elements from an object"
    return set(psql(dsn, "select distinct permissions->>'permission' from core_menus "
                         "where permissions ? 'permission'"))


def be_codes(dsn: str, codes: set[str]) -> set[str]:
    out = subprocess.run(
        [sys.executable, os.path.join(ROOT, 'scripts', 'audit_permission_consistency.py'),
         '--verify-db', '--dsn', dsn, '--json'],
        capture_output=True, text=True, check=True).stdout
    rep = json.loads(out)
    return codes - set(rep['gaps']['authority_unused_by_be'])


def fe_codes(codes: set[str]) -> dict[str, list[str]]:
    """返回 {code: [文件...]}，只统计真正出现该码字面量的文件。"""
    hits: dict[str, list[str]] = {}
    for root, dirs, files in os.walk(WEB_SRC):
        dirs[:] = [d for d in dirs if d not in ('node_modules', '__tests__', 'dist')]
        for fn in files:
            if not fn.endswith(('.ts', '.tsx')):
                continue
            path = os.path.join(root, fn)
            if path == FE_PERMISSIONS:
                continue
            try:
                text = open(path, encoding='utf-8', errors='ignore').read()
            except OSError:
                continue
            for m in CODE_RE.finditer(text):
                code = m.group(1)
                if code in codes:
                    hits.setdefault(code, [])
                    rel = os.path.relpath(path, ROOT)
                    if rel not in hits[code]:
                        hits[code].append(rel)
    return hits


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', default=os.environ.get('TOPEMS_AUDIT_DSN', 'dbname=topems_prod'))
    ap.add_argument('--json', action='store_true')
    ap.add_argument('--write-report', action='store_true')
    args = ap.parse_args()

    codes = db_codes(args.dsn)
    menu = menu_codes(args.dsn)
    be = be_codes(args.dsn, codes)
    fe_hits = fe_codes(codes)
    fe = set(fe_hits)

    # module-configs 是"模块能力声明"（P3-14 的 35 域配置），不是运行时按钮判断：
    # 它把码写在 config.ts 里供菜单/按钮渲染取用，属合规声明，不能和"页面里硬判断"混为一谈。
    cfg_only, page_use = set(), set()
    for c, files in fe_hits.items():
        if set(files) <= {f for f in files if f.startswith(os.path.join('apps', 'web', 'src', 'module-configs'))}:
            cfg_only.add(c)
        else:
            page_use.add(c)
    page_fe = page_use - be - menu
    cfg_fe = cfg_only - be - menu - page_use

    cats = {
        'be': sorted(be),
        'menu_only': sorted(menu - be),
        'module_config': sorted(cfg_fe),
        'fe_only': sorted(page_fe),
        'unused': sorted(codes - be - menu - fe),
    }
    report = {
        'generated_at': datetime.date.today().isoformat(),
        'dsn': args.dsn,
        'counts': {k: len(v) for k, v in cats.items()} | {'total': len(codes)},
        'categories': cats,
        'fe_evidence': {c: fe_hits[c] for c in cats['fe_only']},
    }

    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print(f'[B4] 权限码 {len(codes)} 条（{args.dsn}）')
        print(f'  be        {len(cats["be"]):4d}  后端强制点实际校验')
        print(f'  menu_only {len(cats["menu_only"]):4d}  只用于菜单可见性（正常，保留）')
        print(f'  module_cfg{len(cats["module_config"]):4d}  只出现在 module-configs 的能力声明（合规）')
        print(f'  fe_only   {len(cats["fe_only"]):4d}  ⚠ 前端用细码判断，后端只校验模块级粗码（粒度不一致）')
        print(f'  unused    {len(cats["unused"]):4d}  三端零引用（退役候选）')
        if cats['fe_only']:
            print('  fe_only 样例:')
            for c in cats['fe_only'][:8]:
                print(f'    - {c}  ← {", ".join(report["fe_evidence"][c][:2])}')

    if args.write_report:
        today = datetime.date.today()
        path = os.path.join(ROOT, 'docs', 'audit', today.strftime('%Y-%m'),
                            f'permission-code-usage-{today.isoformat()}.md')
        lines = [
            '# 权限码使用面分级（B4）',
            '',
            f'> 自动生成：`python3 scripts/audit-permission-usage.py --write-report`（{report["generated_at"]}）',
            '> 口径：BE = 字面量实参 + `&XxxPermission::Y` 枚举（经 to_shared 还原成码）；菜单 = core_menus.permissions->>permission；',
            '> FE = apps/web/src 字符串字面量（排除 config/permissions.ts 常量表，含注释噪声）。',
            '',
            '## 结论',
            '',
            f'库内 {len(codes)} 条权限码，按"谁在用"只有三类值得动作：',
            '',
            '| 分类 | 条数 | 怎么处理 |',
            '| --- | ---: | --- |',
            f'| `be` 后端强制点 | {len(cats["be"])} | 正常，是鉴权真源 |',
            f'| `menu_only` 仅菜单 | {len(cats["menu_only"])} | 正常，别删（删了菜单就藏了） |',
            f'| `module_config` 仅模块配置 | {len(cats["module_config"])} | 合规：module-configs 是能力声明，不是运行时判断 |',
            f'| `fe_only` 页面运行时 | {len(cats["fe_only"])} | 前后端粒度不一致：前端按资源细码藏按钮，后端只校验模块粗码。要么统一到粗码，要么后端补细码校验（需拍板） |',
            f'| `unused` 零引用 | {len(cats["unused"])} | 退役候选，删前确认没有动态拼接 |',
            '',
            '## fe_only（前后端粒度不一致）',
            '',
            '这些码被前端页面用来判断"要不要显示"，但后端对应端点校验的是**模块级粗码**',
            '（如 `mes:write`），不认资源级细码。后果是双向的：',
            '',
            '- 只有 `mes:write` 的账号：后端放行，但界面按细码把按钮藏了 → 功能不可达',
            '- 只有 `mes:equipment:create` 的账号：界面显示按钮，后端 403 → 点了报错',
            '',
            '这不是补一行 `require_permission` 就能修的：后端 MES/WMS/SCM 全域只有',
            '`read/write/admin/approve` 四档，前端却按 342 个资源动作细码渲染。',
            '要么后端下沉到资源级（改动面大），要么前端统一用模块级码（损失按钮级控制），',
            '中间态也可以只对高风险资源（合同、盘点、工单）补细码校验。属架构拍板项。',
            '',
        ]
        for c in cats['fe_only']:
            lines.append(f'- `{c}` — {", ".join(report["fe_evidence"][c][:3])}')
        lines += ['', '## unused（退役候选，前 60 条）', '']
        lines += [f'- `{c}`' for c in cats['unused'][:60]]
        if len(cats['unused']) > 60:
            lines.append(f'- … 其余 {len(cats["unused"]) - 60} 条见 `--json`')
        lines += ['', '## 复跑', '', '```bash',
                  'python3 scripts/audit-permission-usage.py --write-report',
                  'python3 scripts/audit-permission-usage.py --json > /tmp/perm-usage.json',
                  '```', '']
        with open(path, 'w', encoding='utf-8') as fh:
            fh.write('\n'.join(lines))
        print(f'[B4] 报告已写入 {os.path.relpath(path, ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
