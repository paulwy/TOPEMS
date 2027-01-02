#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""[Gate MENU-PERM-ALIGN] 菜单权限码对齐门禁（2027-01 定稿口径）

口径（见 docs/audit/2027-01/menu-permission-convergence.md R1–R4）：
  菜单码 = 该菜单页面主接口在后端实际挂的门码；后端只有模块门（require_module_access /
  require_module_write）时，用模块读码 `<module>:read`。

判据（--gate 全过才放行）：
  1) active 菜单的 permissions->>'permission' 必须属于
     {config/menu-permission-map.json 的 enforced（后端有精确门）} ∪ {<module>:read}
     ∪ {pending 里的过渡登记}；空权限码一律 FAIL（菜单不能被无码豁免）。
  2) pending 里登记的菜单 code 必须仍存在于 active 菜单——修好一条就必须删一条登记，
     否则判「过期登记」FAIL，逼登记只收缩不膨胀。
  3) enforced / host_map 的目标码必须在 core_permissions 存在（防止清单里写着不存在的码）。
  4) 同一菜单 code 不得同时命中合规判定与 pending（冗余登记）。

为什么必须连库：菜单权限码的权威在 public.core_menus（侧边栏按 code 取 DB 行，后端
my_menu_tree 用 permissions 过滤可见性）。无 DSN 时按同族门禁（menu-db-verify /
perm-3way-db）的约定 SKIP + WARN，退出码 0，不阻断离线开发。

用法：
  python3 scripts/ci/check-menu-permission-alignment.py --gate
  python3 scripts/ci/check-menu-permission-alignment.py --gate --dsn 'postgresql:///topems?host=/tmp'
  python3 scripts/ci/check-menu-permission-alignment.py --json
  python3 scripts/ci/check-menu-permission-alignment.py --selftest
"""
import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MAP_PATH = os.path.join(ROOT, 'config', 'menu-permission-map.json')
TAG = '[Gate MENU-PERM-ALIGN]'


def load_map(path: str = MAP_PATH) -> dict:
    with open(path, encoding='utf-8') as fh:
        return json.load(fh)


def psql(dsn: str, sql: str) -> str:
    out = subprocess.run(['psql', dsn, '-Atc', sql], capture_output=True, text=True, timeout=60)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip()[:400] or f'psql rc={out.returncode}')
    return out.stdout.strip()


def classify(menu_code: str, perm: str, mp: dict) -> tuple[str, str]:
    """返回 (verdict, reason)，verdict ∈ ok / pending / exempt / fail。"""
    if not perm:
        if menu_code in mp.get('exempt_no_permission', {}):
            return 'exempt', mp['exempt_no_permission'][menu_code]
        return 'fail', '菜单未声明权限码（不能靠无码豁免可见性；确需留白请登记 exempt_no_permission）'
    if menu_code in mp.get('pending', {}) and perm not in mp.get('enforced', []):
        target = mp['pending'][menu_code].get('target', '?')
        return 'pending', f'过渡登记，建议目标 {target}'
    if perm in mp.get('enforced', []):
        return 'ok', '后端有精确门'
    module = perm.split(':')[0]
    if perm == f'{module}:read':
        return 'ok', '模块读码（与模块门同源）'
    return 'fail', f'既非 <module>:read，也不在 enforced / pending：{perm}'


def check_fe_arrays(base_dir: str, mp: dict, perms: set[str]) -> dict:
    """页面级 requiredPermissions 数组校验（2027-01 第一步：只锁 read/audit 类）。

    ModuleGate 在 permissions 非空时会**覆盖** module/action 检查，所以这些数组是页面访问的唯一门。
    口径：read/audit 类元素必须是 <module>:read、后端精确门（enforced）或 pending 模块的码；
    非 read 类元素（write/admin/create…）留待第二步，仅计数为待办，不判红。
    fe_fine_grained = 明确保留细粒度码的例外（如 finance:settlement:approve 后端有精确门、
    模块按口径不收粗码），登记即放行；登记后数组不再引用它，判「过期登记」。
    """
    import glob
    import re

    read_actions = {'read', 'audit'}
    # 非 read 动作统一收敛为模块粗动作（CRUD 的 create/update 都归 write）
    coarse = {'create': 'write', 'update': 'write', 'write': 'write',
              'admin': 'admin', 'delete': 'delete', 'approve': 'approve'}
    arr_re = re.compile(r"requiredPermissions:\s*\[([^\]]*)\]", re.S)
    fails: list[dict] = []
    pending_mods = set(mp.get('host_map', {}))
    fine = mp.get('fe_fine_grained', {})
    seen_fine: set[str] = set()
    arrays = 0
    deferred: list[dict] = []
    for path in sorted(glob.glob(os.path.join(base_dir, '*', 'config.ts'))):
        text = open(path, encoding='utf-8').read()
        for m in arr_re.finditer(text):
            arrays += 1
            line = text[:m.start()].count('\n') + 1
            for code in re.findall(r"'([^']+)'", m.group(1)):
                mod, action = code.split(':')[0], code.split(':')[-1]
                if code in mp.get('enforced', []) or mod in pending_mods:
                    continue
                if code in fine:
                    seen_fine.add(code)
                    continue
                if code not in perms:
                    fails.append({'code': code, 'permission': code,
                                  'reason': f'requiredPermissions 引用了不存在的权限码（{os.path.basename(os.path.dirname(path))}:{line}）'})
                    continue
                want = f'{mod}:read' if action in read_actions else f'{mod}:{coarse.get(action, action)}'
                if code == want:
                    continue
                if action not in read_actions:
                    # 第二步口径：非 read 元素统一收敛为 <m>:action；仍写细码的记为待办（不判红）
                    deferred.append({'file': os.path.basename(os.path.dirname(path)),
                                     'line': line, 'code': code, 'want': want})
                    continue
                fails.append({'code': code, 'permission': code,
                              'reason': f'requiredPermissions 的读码未收敛为 {mod}:read（{os.path.basename(os.path.dirname(path))}:{line}）'})

    # fe_fine_grained 登记必须仍被引用（过期登记判红），且码本身必须在 core_permissions
    for code in sorted(set(fine) - seen_fine):
        fails.append({'code': '(fe_fine_grained)', 'permission': code,
                      'reason': '过期登记：页面数组已不再引用该细码，请从 menu-permission-map.json 的 fe_fine_grained 删除'})
    for code in sorted(seen_fine):
        if code not in perms:
            fails.append({'code': code, 'permission': code,
                          'reason': 'fe_fine_grained 登记的码在 core_permissions 不存在'})
    return {'arrays': arrays, 'fails': fails, 'deferred': deferred}


def evaluate(menus: list[tuple[str, str]], mp: dict, perms: set[str]) -> dict:
    """menus = [(code, permission)]；返回报告（纯函数，selftest 直接调）。"""
    fails: list[dict] = []
    pending_hits: list[dict] = []
    exempt_hits: list[dict] = []
    seen_pending = set()
    seen_exempt = set()
    ok_count = 0
    for code, perm in menus:
        verdict, reason = classify(code, perm, mp)
        if verdict == 'fail':
            fails.append({'code': code, 'permission': perm, 'reason': reason})
        elif verdict == 'pending':
            seen_pending.add(code)
            pending_hits.append({'code': code, 'permission': perm, 'reason': reason})
        elif verdict == 'exempt':
            seen_exempt.add(code)
            exempt_hits.append({'code': code, 'permission': perm, 'reason': reason})
        else:
            ok_count += 1

    # 2) 过期登记：修好了却没删登记
    stale = sorted(set(mp.get('pending', {})) - seen_pending)
    for code in stale:
        fails.append({'code': code, 'permission': mp['pending'][code].get('perm', ''),
                      'reason': '过期登记：该菜单已不再命中 pending，请从 menu-permission-map.json 删除'})
    for code in sorted(set(mp.get('exempt_no_permission', {})) - seen_exempt):
        fails.append({'code': code, 'permission': '',
                      'reason': '过期豁免：该菜单已不是空权限码（或已不存在），请从 exempt_no_permission 删除'})

    # 3) 清单里的码必须真实存在
    for code in sorted(mp.get('enforced', [])):
        if code not in perms:
            fails.append({'code': '(enforced)', 'permission': code,
                          'reason': 'enforced 清单里的码在 core_permissions 不存在'})
    warns: list[dict] = []
    for module, spec in sorted(mp.get('host_map', {}).items()):
        target = spec.get('target', '') if isinstance(spec, dict) else str(spec)
        needs_seed = bool(spec.get('needs_seed')) if isinstance(spec, dict) else False
        if target and target in perms:
            continue
        if needs_seed:
            # 已确认要新增、但还没落种子码：登记为待办，不阻断（否则所有人被卡在这条上）
            warns.append({'module': module, 'target': target,
                          'reason': 'needs_seed：目标码尚未入库，确认宿主后与角色授权同批新增'})
        else:
            fails.append({'code': f'(host_map:{module})', 'permission': target,
                          'reason': 'host_map 目标码在 core_permissions 不存在（需先补种子码）'})

    return {
        'menu_count': len(menus),
        'ok_count': ok_count,
        'pending': pending_hits,
        'exempt': exempt_hits,
        'fails': fails,
        'warns': warns,
        'passed': not fails,
    }


def selftest() -> int:
    """反证判据本身：细码漏登必须红、模块读码必须绿、pending 过期必须红、清单码缺失必须红。"""
    bad: list[str] = []
    base = {
        'enforced': ['finance:voucher:read', 'wms:read'],
        'host_map': {'aps': 'mes:read'},
        'pending': {},
    }
    # 带一条 pending 的版本：命中时放行且计待确认，缺席时判过期登记
    with_pending = {**base, 'pending': {'aps-dashboard': {'perm': 'aps:dashboard:read', 'target': 'mes:read'}}}
    perms = {'finance:voucher:read', 'wms:read', 'mes:read', 'erp:read', 'aps:dashboard:read',
             'mes:write', 'wms:stock:write'}

    r = evaluate([('wms-stock', 'wms:stock:read')], base, perms)
    if r['passed']:
        bad.append('未登记的细码未置红')

    r = evaluate([('wms-home', 'wms:read')], base, perms)
    if not r['passed']:
        bad.append(f'模块读码被误判为红：{r["fails"]}')

    r = evaluate([('fin-voucher', 'finance:voucher:read')], base, perms)
    if not r['passed']:
        bad.append(f'enforced 精确门被误判为红：{r["fails"]}')

    r = evaluate([('aps-dashboard', 'aps:dashboard:read')], with_pending, perms)
    if not r['passed'] or not r['pending']:
        bad.append('pending 登记未按「放行 + 待确认」处理')

    # 反证：登记了但菜单已经没有它 → 过期登记必须红
    r = evaluate([('other-menu', 'erp:read')], with_pending, perms)
    if r['passed']:
        bad.append('过期登记（菜单已不存在）未置红')

    # 反证：enforced 里写了库里没有的码 → 必须红
    r = evaluate([('wms-home', 'wms:read')], {**base, 'enforced': ['ghost:read']}, perms)
    if r['passed']:
        bad.append('enforced 里的幽灵码未置红')

    # 反证：host_map 目标码不存在且未标 needs_seed → 必须红
    r = evaluate([('wms-home', 'wms:read')],
                 {**base, 'host_map': {'aps': {'target': 'aps:read', 'needs_seed': False}}}, perms)
    if r['passed']:
        bad.append('host_map 目标码不存在未置红')

    # 反证：标了 needs_seed 的缺码只能记待办，不能置红（否则整批被卡死）
    r = evaluate([('wms-home', 'wms:read')],
                 {**base, 'host_map': {'bi': {'target': 'bi:read', 'needs_seed': True}}}, perms)
    if not r['passed'] or not r['warns']:
        bad.append('needs_seed 缺码未按「放行 + 待办」处理')

    # 反证：空权限码不能被放行（未登记豁免时）
    r = evaluate([('no-perm', '')], base, perms)
    if r['passed']:
        bad.append('空权限码未置红')

    # 反证：登记了 exempt_no_permission 的空码必须放行且计入豁免（hrm-setup 这类引导页）
    r = evaluate([('hrm-setup', '')], {**base, 'exempt_no_permission': {'hrm-setup': '建号前引导页'}}, perms)
    if not r['passed'] or not r['exempt']:
        bad.append('exempt_no_permission 登记的空码未按「放行 + 计豁免」处理')

    # 反证：豁免过期（菜单已有码或已不存在）必须置红
    r = evaluate([('wms-home', 'wms:read')],
                 {**base, 'exempt_no_permission': {'gone-menu': '过期'}}, perms)
    if r['passed']:
        bad.append('过期豁免未置红')

    # 反证：页面级 requiredPermissions —— 读码未收敛置红、模块读码/精确门/pending 放行、
    # 非 read 只记待办、悬空码置红
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        d = os.path.join(tmp, 'probe')
        os.makedirs(d)
        with open(os.path.join(d, 'config.ts'), 'w', encoding='utf-8') as fh:
            fh.write("export default {\n"
                     "  a: { requiredPermissions: ['wms:stock:read'] },\n"
                     "  b: { requiredPermissions: ['wms:read'] },\n"
                     "  c: { requiredPermissions: ['finance:voucher:read'] },\n"
                     "  d: { requiredPermissions: ['aps:dashboard:read'] },\n"
                     "  e: { requiredPermissions: ['wms:stock:write'] },\n"
                     "  f: { requiredPermissions: ['ghost:x:read'] },\n"
                     "  g: { requiredPermissions: ['mes:write'] },\n"
                     "  h: { requiredPermissions: ['ghost:fine:write'] },\n"
                     "};\n")
        fe_map = {**base, 'host_map': {'aps': {'target': 'mes:read'}}}
        fe = check_fe_arrays(tmp, fe_map, perms)
        got = {f['code'] for f in fe['fails']}
        if 'wms:stock:read' not in got:
            bad.append('requiredPermissions 里未收敛的读码未置红')
        if 'wms:read' in got or 'finance:voucher:read' in got or 'aps:dashboard:read' in got:
            bad.append('requiredPermissions 把模块读码/精确门/pending 码误判为红')
        if 'ghost:x:read' not in got:
            bad.append('requiredPermissions 的悬空码未置红')
        if not any(x['code'] == 'wms:stock:write' for x in fe['deferred']):
            bad.append('requiredPermissions 的非 read 细码未记为待办')
        if 'mes:write' in got or any(x['code'] == 'mes:write' for x in fe['deferred']):
            bad.append('requiredPermissions 把已收敛的 <m>:action 误判为红或待办')
        if fe['arrays'] != 8:
            bad.append(f'requiredPermissions 数组计数错：{fe["arrays"]}')

        # fe_fine_grained：登记即放行（不红不待办）、登记后未被引用判过期、登记的幽灵码判红
        fe_ok = check_fe_arrays(tmp, {**fe_map, 'fe_fine_grained': {'wms:stock:write': '保细码'}}, perms)
        if any(f['code'] == 'wms:stock:write' for f in fe_ok['fails']) or \
                any(x['code'] == 'wms:stock:write' for x in fe_ok['deferred']):
            bad.append('fe_fine_grained 登记的细码未放行')
        fe_stale = check_fe_arrays(tmp, {**fe_map, 'fe_fine_grained': {'wms:stock:create': '保细码'}}, perms)
        if not any(f['code'] == '(fe_fine_grained)' for f in fe_stale['fails']):
            bad.append('fe_fine_grained 过期登记未置红')
        fe_ghost = check_fe_arrays(tmp, {**fe_map, 'fe_fine_grained': {'ghost:fine:write': '保细码'}}, perms)
        if not any(f['code'] == 'ghost:fine:write' for f in fe_ghost['fails']):
            bad.append('fe_fine_grained 登记的幽灵码未置红')

    if bad:
        print(f'{TAG} SELFTEST FAIL', file=sys.stderr)
        for b in bad:
            print(f'  - {b}', file=sys.stderr)
        return 1
    print(f'{TAG} SELFTEST PASS：细码漏登置红 / 模块读码放行 / enforced 放行 / '
          'pending 放行且计待确认 / 过期登记置红 / 清单幽灵码置红 / host_map 缺码置红 / 空码置红 / '
          'requiredPermissions 读码未收敛置红·模块读码放行·悬空码置红·非 read 记待办·'
          'fe_fine_grained 登记放行/过期置红/幽灵码置红')
    return 0


def resolve_dsn(arg: str | None) -> str | None:
    if arg:
        return arg
    for key in ('TOPEMS_AUDIT_DSN', 'DATABASE_URL', 'RLS_POLICY_DB_URL',
                'MIGRATION_DRIFT_DB_URL', 'TEST_DATABASE_URL'):
        val = os.environ.get(key)
        if val:
            return val
    env_file = os.path.join(ROOT, '.env')
    if os.path.exists(env_file):
        for line in open(env_file, encoding='utf-8', errors='replace'):
            if line.startswith('DATABASE_URL='):
                return line.split('=', 1)[1].strip()
    return None


def main() -> int:
    if '--selftest' in sys.argv:
        return selftest()

    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn')
    ap.add_argument('--gate', action='store_true')
    ap.add_argument('--json', action='store_true')
    args = ap.parse_args()

    mp = load_map()
    dsn = resolve_dsn(args.dsn)
    if not dsn:
        print(f'{TAG} SKIP 未配置 DSN（--dsn / TOPEMS_AUDIT_DSN / DATABASE_URL / .env），'
              '跳过连库菜单权限码对齐校验')
        return 0

    try:
        menus = []
        for line in psql(dsn, "select code || E'\\t' || coalesce(permissions->>'permission','') "
                              "from public.core_menus where status='active' and deleted_at is null").splitlines():
            code, _, perm = line.partition('\t')
            if code:
                menus.append((code, perm))
        perms = {p for p in psql(dsn, 'select code from public.core_permissions').splitlines() if p}
    except Exception as exc:  # noqa: BLE001 - psql 不可用/连不上都要给结论，不能裸 traceback
        print(f'{TAG} FAIL 连库查询失败：{exc}', file=sys.stderr)
        return 2

    r = evaluate(menus, mp, perms)
    fe = check_fe_arrays(os.path.join(ROOT, 'apps/web/src/module-configs'), mp, perms)
    r['fails'].extend(fe['fails'])
    r['passed'] = r['passed'] and not fe['fails']
    r['fe_arrays'] = fe['arrays']
    r['fe_deferred'] = len(fe['deferred'])
    r['enforced_count'] = len(mp.get('enforced', []))
    r['pending_registry'] = len(mp.get('pending', {}))

    if args.json:
        print(json.dumps(r, ensure_ascii=False, indent=2))
    else:
        print(f'{TAG} 菜单 {r["menu_count"]} 条 / 后端精确门 {r["enforced_count"]} 码 / '
              f'过渡登记 {r["pending_registry"]} 条 / 待确认命中 {len(r["pending"])} 条 / '
              f'有意豁免 {len(r.get("exempt", []))} 条 / '
              f'页面权限数组 {r["fe_arrays"]} 个（非 read 待办 {r["fe_deferred"]} 条）')
        for w in r.get('warns', []):
            print(f'{TAG} 待办：{w["module"]} → {w["target"]}（{w["reason"]}）')
        if r['fails']:
            print(f'{TAG} FAIL：{len(r["fails"])} 项不合口径', file=sys.stderr)
            for f in r['fails'][:40]:
                print(f'  - [{f["code"]}] {f["permission"]} — {f["reason"]}', file=sys.stderr)
            if len(r['fails']) > 40:
                print(f'  … 其余 {len(r["fails"]) - 40} 项见 --json', file=sys.stderr)
        else:
            print(f'{TAG} PASS：菜单权限码全部落在「后端精确门 / <module>:read / 过渡登记」内')

    if args.gate and not r['passed']:
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
