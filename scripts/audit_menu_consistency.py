#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
audit_menu_consistency.py — TOPEMS 前端 navItems ↔ DB core_menus 菜单对账脚本（只读）

用途（审计整改 P1 对账机制）：
  1. 解析 apps/web/src/module-configs/<mod>/config.ts 的 navItems（code / path，path 变量引用解析）；
  2. 解析菜单基线（2026-11-30 起为「全量并集」）：database/init + 所有 *menu* 迁移 + 012_menu，
     不再只读单一 20260724000005 旧种子（旧口径会误报 274 项假孤儿）。
  3. 输出四类不一致：
     - orphan_FE：前端 navItem 在 DB 无对应 code（MENU_ORPHAN_FE）
     - orphan_DB：DB 种子在前端 navItems 无对应 code（MENU_ORPHAN_DB）
     - path_mismatch：同 code 前后端 path 不一致
     - dup_in_fe：同模块内 navItems code 重复
  4. --emit-sql 生成补种 SQL 草稿（orphan_FE 真实功能项补 core_menus；permission 以 <module>:read 占位，
     需人工按权限码统一专项校准；aps 等并入项以 --skip 模块排除）。

用法：
  python3 scripts/audit_menu_consistency.py                 # 控制台输出不一致清单（markdown 表格）
  python3 scripts/audit_menu_consistency.py --json          # 输出 JSON
  python3 scripts/audit_menu_consistency.py --gate          # 门禁：orphan_FE/path_mismatch 非零则退出码 1
  python3 scripts/audit_menu_consistency.py --verify-db     # 连库校验（前端 ↔ 运行时 public.core_menus 真值）
  python3 scripts/audit_menu_consistency.py --verify-db --gate   # 连库门禁（CI 用）
  python3 scripts/audit_menu_consistency.py --emit-sql -o /tmp/backfill.sql   # 生成补种 SQL 草稿
  python3 scripts/audit_menu_consistency.py --skip aps erp  # 排除模块（迁移过渡期模块）

--verify-db 的口径（2026-11-30 生产库实测校准）：
  * 全局菜单行 = tenant_id IS NULL；租户行 = tenant_id = <tenant>。
    只按固定租户查会把 453 条全局行全判成缺失（实测踩坑）。
  * 运行时有效集 = status='active' AND deleted_at IS NULL。
  * 除前后端 code 对比外，同时检查生产库特有的三类硬缺陷：
      - 旧系统租户回潮（tenant_id = ...0001 / ...0000，违反 W7/B1 不变量）
      - 组悬空（group_id 指向不存在的组）与 group 码不一致（如 master_master vs master_data_master）
      - 全局行重复 code（UNIQUE(tenant_id,code) 不约束 NULL，重复会双倍渲染）
  * DSN 优先级与 audit_permission_codes.py 一致：--dsn > TOPEMS_AUDIT_DSN > .env:DATABASE_URL > env:DATABASE_URL。

依赖：Python 3.8+ 标准库 + psql（--verify-db 需要）。只读，不修改任何项目文件。
"""
import re, os, sys, json, glob, shutil, subprocess

# MENU_AUDIT_ROOT：供 --selftest 指向临时仓（默认恒为真实仓根，生产行为不变）
ROOT = os.environ.get('MENU_AUDIT_ROOT') or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MODS_DIR = os.path.join(ROOT, "apps", "web", "src", "module-configs")
SEED_FILE = os.path.join(ROOT, "database", "migrations", "20260724000005_seed_module_menus.sql")


# ---------- 前端解析 ----------

def find_array(text, start_idx):
    start = text.find('[', start_idx)
    if start == -1:
        return None
    depth = 0
    i = start
    in_str = False
    while i < len(text):
        c = text[i]
        if in_str:
            if c == '\\':
                i += 2
                continue
            if c in ('"', "'"):
                in_str = False
            i += 1
            continue
        if c in ('"', "'"):
            in_str = True
            i += 1
            continue
        if c == '[':
            depth += 1
        elif c == ']':
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
        i += 1
    return None


def split_elements(array_text):
    body = array_text[1:-1]
    elems = []
    depth = 0
    i = 0
    in_str = False
    start = 0
    while i < len(body):
        c = body[i]
        if in_str:
            if c == '\\':
                i += 2
                continue
            if c in ('"', "'"):
                in_str = False
            i += 1
            continue
        if c in ('"', "'"):
            in_str = True
            i += 1
            continue
        if c in '[{':
            depth += 1
        elif c in ']}':
            depth -= 1
        elif c == ',' and depth == 0:
            elems.append(body[start:i])
            start = i + 1
        i += 1
    if start < len(body):
        elems.append(body[start:])
    return [e.strip() for e in elems if e.strip()]


def grab_field(block, field):
    m = re.search(r'\b' + field + r'\s*:\s*["\']([^"\']*)["\']', block)
    if m:
        return m.group(1)
    m2 = re.search(r'\b' + field + r'\s*:\s*([A-Za-z_][A-Za-z0-9_.]*)', block)
    return m2.group(1) if m2 else None


def resolve_array(text, key):
    for m in re.finditer(r'\b' + key + r'\s*:', text):
        nxt = text[m.end():].lstrip()
        if nxt.startswith('['):
            return find_array(text, m.end())
        m2 = re.match(r'([A-Za-z_][A-Za-z0-9_]*)', nxt)
        if m2:
            var = m2.group(1)
            pat = re.compile(r'const\s+' + var + r'(?:\s*:\s*[^=]+)?\s*=\s*(\[)')
            fm = pat.search(text)
            if fm:
                return find_array(text, fm.start(1))
    return None


def resolve_path(text, raw, alt_text=None):
    """MES_PATHS.workStations → 常量对象内 workStations: '/mes/work-stations' → '/mes/work-stations'
    config.ts 内找不到时回退查找同模块 paths.ts（如 FINANCE_PATHS.*）。"""
    if raw and raw.startswith('/'):
        return raw
    m = re.match(r'([A-Za-z_][A-Za-z0-9_]*\.)([A-Za-z_][A-Za-z0-9_]*)', raw or '')
    if not m:
        return None
    key = m.group(2)
    for src in (text, alt_text or ''):
        fm = re.search(r'\b' + key + r'\s*:\s*["\']([^"\']+)["\']', src)
        if fm:
            return fm.group(1)
    return None


def parse_navitems(cfg_path):
    text = open(cfg_path, encoding='utf-8').read()
    mod_dir = os.path.dirname(cfg_path)
    alt_text = ''
    for cand in ('paths.ts', 'path.ts'):
        p = os.path.join(mod_dir, cand)
        if os.path.exists(p):
            alt_text = open(p, encoding='utf-8').read()
            break
    nav_arr = resolve_array(text, 'navItems')
    items = []
    if nav_arr:
        for elem in split_elements(nav_arr):
            code = grab_field(elem, 'code')
            raw_path = grab_field(elem, 'path')
            if not code:
                continue
            path = resolve_path(text, raw_path, alt_text) if raw_path else None
            items.append({
                'code': code,
                'path': path,
                'rawPath': raw_path,
                'group': grab_field(elem, 'group'),
                'labelKey': grab_field(elem, 'labelKey') or grab_field(elem, 'label'),
                'icon': grab_field(elem, 'icon'),
                'permission': grab_field(elem, 'permission'),
                'showInSidebar': grab_field(elem, 'showInSidebar'),
            })
    return items


def zh_name_for(mod, label_key):
    """'mes.nav.mes-work-stations' 或 i18n.t('mes.nav.xxx') → apps/web/src/i18n/locales/zh/<mod>.json 中文名"""
    if not label_key:
        return None
    m = re.search(r"i18n\.t\('([^']+)'\)", label_key)
    if m:
        label_key = m.group(1)
    try:
        path = os.path.join(ROOT, 'apps', 'web', 'src', 'i18n', 'locales', 'zh', mod + '.json')
        text = open(path, encoding='utf-8').read()
        m = re.search(r'"' + re.escape(label_key) + r'"\s*:\s*"([^"]*)"', text)
        return m.group(1) if m else None
    except OSError:
        return None


# ---------- DB 种子解析 ----------

def menu_seed_files():
    """返回菜单基线的全部来源：单一旧种子 + init 建表 + 所有 *menu* 迁移 + 012_menu。
    审计整改（A 方案）后，基线必须是「全量并集」，否则只读单一旧种子会把已批次补种的
    菜单误报为 orphan_FE（实测 274 项假孤儿，真实缺口仅 4 项）。"""
    files = [SEED_FILE]
    init = os.path.join(ROOT, 'database', 'init', '06_iam_schema.sql')
    if os.path.exists(init):
        files.append(init)
    files += sorted(glob.glob(os.path.join(ROOT, 'database', 'migrations', '*menu*.sql')))
    # 基线不能只看文件名：有些路径/租户修正是写在「文件名不含 menu」的迁移里的
    # （例 20261101130000_mes_work_stations_path_unify.sql 的 UPDATE core_menus）。
    # 这里把所有实际写 core_menus 的顶层迁移都纳入，按文件名排序保证顺序稳定。
    for f in sorted(glob.glob(os.path.join(ROOT, 'database', 'migrations', '*.sql'))):
        if f in files:
            continue
        try:
            with open(f, encoding='utf-8', errors='replace') as fh:
                body = fh.read()
        except OSError:
            continue
        if 'core_menus' in body and re.search(r'(?is)\b(insert\s+into|update|delete\s+from)\b[^;]*core_menus', body):
            files.append(f)
    m012 = os.path.join(ROOT, 'database', 'migrations', '012_menu.sql')
    if os.path.exists(m012):
        files.append(m012)
    seen = set()
    out = []
    for f in files:
        if f and f not in seen and os.path.exists(f):
            seen.add(f)
            out.append(f)
    return out


def load_union_seed(fe_all):
    """构建并集基线：先解析各迁移可识别的 VALUES，再以「带引号字面量存在性」兜底，
    保证只把「在任何菜单迁移中都未出现」的前端 code 判为 orphan_FE。"""
    seed_by_code = {}
    groups_by_mod = {}
    texts = []
    for f in menu_seed_files():
        try:
            text = open(f, encoding='utf-8').read()
        except OSError:
            continue
        texts.append(text)
        # 基线与 012_menu 为旧格式；其余按补种/批次格式解析
        is_base = (os.path.basename(f) in ('20260724000005_seed_module_menus.sql', '012_menu.sql'))
        try:
            parsed = parse_seed(f) if is_base else parse_backfill(f)
        except Exception:  # noqa: BLE001 - 个别迁移格式特殊，忽略并交由存在性兜底
            parsed = []
        for it in parsed:
            if it.get('deleted'):
                seed_by_code.pop(it['code'], None)
                continue
            if it['code'] in seed_by_code:
                if it.get('path') and it['path'].startswith('/'):
                    seed_by_code[it['code']]['path'] = it['path']
            else:
                seed_by_code[it['code']] = it
            if it.get('group'):
                groups_by_mod.setdefault(it['group'].split('_')[0], set()).add(it['group'])
    blob = '\n'.join(texts)
    # 存在性兜底：前端 code 只要在任一迁移中以 'code' 字面量出现，即视为已落库
    for code in fe_all:
        if code not in seed_by_code and ("'" + code + "'") in blob:
            seed_by_code[code] = {'code': code, 'name': code, 'path': '',
                                  'permission': '', 'group': ''}
    return seed_by_code, groups_by_mod


def parse_seed(seed_path):
    """core_menus VALUES 行: ('code', 'name', 'icon', sort, 'path', 'permission', 'group_code')"""
    items = []
    text = open(seed_path, encoding='utf-8').read()
    pat = re.compile(r"\('([^']+)',\s*'([^']+)',\s*'([^']+)',\s*\d+,\s*'([^']+)',\s*'([^']+)',\s*'([^']+)'\)")
    for m in pat.finditer(text):
        items.append({'code': m.group(1), 'name': m.group(2), 'path': m.group(4),
                      'permission': m.group(5), 'group': m.group(6)})
    return items


def parse_backfill(sql_path):
    """补种迁移 VALUES 行: ('name', 'code', 'icon', sort, 'path', 'permission', 'group_code')
    批 29 起生成器会在行首带 tenant_id 前缀，故前缀部分做可选匹配。"""
    items = []
    text = open(sql_path, encoding='utf-8').read()
    pat = re.compile(
        r"\("
        r"(?:'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}',\s*)?"
        r"'([^']*)',\s*'([^']+)',\s*'([^']+)',\s*\d+,\s*'([^']+)',\s*'([^']+)',\s*'([^']+)'\)"
    )
    for m in pat.finditer(text):
        items.append({'code': m.group(2), 'name': m.group(1), 'path': m.group(4),
                      'permission': m.group(5), 'group': m.group(6)})
    # UPDATE core_menus SET path='...' ... AND code = '...' 形式的路径同步迁移
    # 兼容 path 作为 SET 多列之一（group_id/name/permissions 在前），按语句块提取；
    # 先剥离 -- 注释行，code 优先取菜单别名 m.code（排除 g.code 组 code）。
    text_nc = '\n'.join(line.split('--', 1)[0] for line in text.splitlines())
    upd_block = re.compile(
        r"UPDATE\s+(?:(?:public|mes|iam|flow|erp|finance|unified|admin)\.)?core_menus\b[\s\S]*?;",
        re.I,
    )
    upd_path = re.compile(r"path\s*=\s*'([^']+)'")
    upd_code_alias = re.compile(r"\bm\.code\s*=\s*'([^']+)'")
    upd_code = re.compile(r"\bcode\s*=\s*'([^']+)'")
    for blk in upd_block.finditer(text_nc):
        b = blk.group(0)
        pm = upd_path.search(b)
        cm = upd_code_alias.search(b) or upd_code.search(b)
        if pm and cm:
            matched = [it for it in items if it['code'] == cm.group(1)]
            if matched:
                matched[0]['path'] = pm.group(1)
            else:
                items.append({'code': cm.group(1), 'name': cm.group(1), 'path': pm.group(1),
                              'permission': '', 'group': ''})
    # 软删迁移：UPDATE ... SET status='inactive', deleted_at=now() WHERE ... code='...'
    # 标记 deleted，audit 时从种子集合剔除（对应 orphan_DB 的清理）
    delpat = re.compile(
        r"UPDATE\s+(?:(?:mes|iam|flow|public)\.)?core_menus\s+SET\s+status\s*=\s*'inactive'[\s\S]{0,200}?code\s*=\s*'([^']+)'",
        re.I)
    for m in delpat.finditer(text):
        items.append({'code': m.group(1), 'name': m.group(1), 'path': '', 'permission': '',
                      'group': '', 'deleted': True})
    return items


# ---------- 数据库校验（--verify-db） ----------

LEGACY_TENANTS = ('00000000-0000-0000-0000-000000000001',
                  '00000000-0000-0000-0000-000000000000')



def resolve_dsn(dsn=None):
    """DSN 解析统一走 scripts/ci/lib/db-target.mjs（profile=menu-consistency）。

    背景：同一个 pre-commit 钩子里还有 check-menu-permission-codes.mjs 读同一批
    core_menus/core_permissions。改造前本脚本只认 --dsn > TOPEMS_AUDIT_DSN >
    .env:DATABASE_URL > env:DATABASE_URL，而那条走 rls-policy-snapshot；
    只设 RLS_POLICY_DB_URL 时会出现「一条连上、一条报未提供 DSN」。
    现在优先级只在一处定义（db-target PROFILE menu-consistency）：
      --dsn > TOPEMS_AUDIT_DSN > RLS_POLICY_DB_URL > MIGRATION_DRIFT_DB_URL
            > DATABASE_URL / .env MIGRATE_URL > TEST_DATABASE_URL
    缺库仍 fail-closed：返回空串，由调用方按原有文案报错，不跳过。
    """
    if dsn:
        return dsn, '--dsn'
    return _db_target_menu()


def _shell_unquote(value):
    """还原 db-target.shQuote 的单引号形式（值内的 ' 写作 '\\''）。"""
    if len(value) >= 2 and value[0] == "'" and value[-1] == "'":
        return value[1:-1].replace("'\\''", "'")
    return value


def _db_target_menu(timeout=20):
    """调 db-target CLI 取连接串与来源。返回 (url, source)，失败时 url 为空。"""
    cli = os.path.join(ROOT, 'scripts', 'ci', 'lib', 'db-target.mjs')
    if not os.path.exists(cli):
        return '', 'none（缺 scripts/ci/lib/db-target.mjs）'
    node = shutil.which('node')
    if not node:
        return '', 'none（未找到 node，无法调用 db-target）'
    try:
        proc = subprocess.run(
            [node, cli, '--hook', 'menu-consistency', '--shell'],
            capture_output=True, text=True, timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return '', 'none（db-target 调用失败: %s）' % type(exc).__name__
    if proc.returncode != 0:
        detail = (proc.stderr or '').strip().split('\n')
        first = detail[0][:160] if detail else 'rc=%d' % proc.returncode
        return '', 'none（db-target: %s）' % first
    fields = {}
    for line in proc.stdout.split('\n'):
        if not line.strip() or '=' not in line:
            continue
        key, _, raw = line.partition('=')
        fields[key.strip()] = _shell_unquote(raw)
    return fields.get('DB_TARGET_URL', ''), fields.get('DB_TARGET_SOURCE', '') or 'db-target:menu-consistency'


def _dsn_dbname(target):
    tail = target.rsplit('/', 1)[-1] if target else ''
    return tail.split('?', 1)[0] or '(unknown)'


def _psql(target, sql, timeout=60):
    """执行只读 SQL，返回 (rows, err)。rows 为按行 split 的文本行列表。"""
    try:
        proc = subprocess.run(
            ['psql', target, '-t', '-A', '-q', '-X', '-v', 'ON_ERROR_STOP=1', '-c', sql],
            capture_output=True, text=True, timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError) as exc:
        return None, '%s: %s' % (type(exc).__name__, exc)
    if proc.returncode != 0:
        return None, (proc.stderr or '').strip().split('\n')[0][:200]
    return [ln for ln in proc.stdout.split('\n') if ln.strip()], None


def _psql_json(target, sql, timeout=60):
    rows, err = _psql(target, sql, timeout)
    if err:
        return None, err
    if not rows:
        return None, '查询无返回'
    try:
        return json.loads('\n'.join(rows)), None
    except json.JSONDecodeError as exc:
        return None, 'JSON 解析失败: %s' % exc


def collect_live_menus(dsn=None):
    """读取运行时 public.core_menus（全局行 NULL + 租户行）。返回 (data, err, source)。"""
    target, source = resolve_dsn(dsn)
    if not target:
        return None, '未提供 DSN（--dsn / TOPEMS_AUDIT_DSN / RLS_POLICY_DB_URL / MIGRATION_DRIFT_DB_URL / DATABASE_URL / .env MIGRATE_URL / TEST_DATABASE_URL 均无）', source

    sql = """
SELECT json_build_object(
  'rows', (
    SELECT coalesce(json_agg(json_build_object(
             'code', m.code, 'path', m.path, 'status', m.status,
             'tenant', m.tenant_id::text, 'group', g.code)), '[]'::json)
      FROM public.core_menus m
      LEFT JOIN public.core_menu_groups g ON g.id = m.group_id
     WHERE m.deleted_at IS NULL
  ),
  'orphan_group', (
    SELECT count(*) FROM public.core_menus m
      LEFT JOIN public.core_menu_groups g ON g.id = m.group_id
     WHERE m.deleted_at IS NULL AND g.id IS NULL
  ),
  'legacy_tenant', (
    SELECT coalesce(json_agg(json_build_object('code', code, 'tenant', tenant_id::text)), '[]'::json)
      FROM public.core_menus
     WHERE deleted_at IS NULL
       AND tenant_id IN ('%s', '%s')
  ),
  'dup_global', (
    SELECT coalesce(json_agg(t), '[]'::json) FROM (
      SELECT code, count(*) AS c FROM public.core_menus
       WHERE tenant_id IS NULL AND deleted_at IS NULL
       GROUP BY code HAVING count(*) > 1
    ) t
  ),
  'global_code_index', (
    SELECT count(*) FROM pg_index i
      JOIN pg_class t ON t.oid = i.indrelid
      JOIN pg_namespace n ON n.oid = t.relnamespace
     WHERE n.nspname = 'public' AND t.relname = 'core_menus'
       AND i.indisunique
       AND pg_get_indexdef(i.indexrelid) LIKE '%%(code)%%'
       AND pg_get_indexdef(i.indexrelid) LIKE '%%tenant_id IS NULL%%'
  )
);""" % LEGACY_TENANTS

    data, err = _psql_json(target, sql)
    if err:
        return None, '%s → %s: %s' % (source, _dsn_dbname(target), err), source

    # 同名表在其他 schema 的残留副本（历史「菜单读不到」根因取证）
    schemas, serr = _psql(
        target,
        "SELECT n.nspname FROM pg_catalog.pg_class c "
        "JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace "
        "WHERE c.relname = 'core_menus' AND n.nspname IN ('iam','flow') ORDER BY 1",
    )
    shadows = []
    if not serr:
        for sch in schemas:
            sch = sch.strip()
            if not sch:
                continue
            cnt, cerr = _psql(target, 'SELECT count(*) FROM %s.core_menus' % sch)
            shadows.append({'schema': sch, 'rows': None if cerr else int(cnt[0])})
    data['shadow_schemas'] = shadows
    data['dsn_source'] = source
    data['dbname'] = _dsn_dbname(target)
    return data, None, source


def verify_db(fe_all, dsn=None):
    """前端 navItems ↔ 运行时菜单真值校验。返回 report dict（含 error 时表示无法校验）。"""
    data, err, source = collect_live_menus(dsn=dsn)
    if err:
        return {'available': False, 'error': err, 'dsn_source': source}

    rows = data.get('rows') or []
    active = [r for r in rows if (r.get('status') or '') == 'active']
    active_codes = {r['code'] for r in active}
    global_codes = {r['code'] for r in active if not r.get('tenant')}

    fe_codes = set(fe_all.keys())
    orphan_fe = sorted(fe_codes - active_codes)
    orphan_db = sorted(active_codes - fe_codes)

    # path：同 code 优先取全局行，否则取任一 active 行
    db_path = {}
    for r in active:
        c = r['code']
        if c not in db_path or not r.get('tenant'):
            db_path[c] = r.get('path')
    path_mismatch = []
    for code in sorted(fe_codes & active_codes):
        fp = fe_all[code].get('path')
        dp = db_path.get(code)
        if fp and fp.startswith('/') and dp and dp.startswith('/') and fp != dp:
            path_mismatch.append({'module': fe_all[code]['module'], 'code': code,
                                  'fePath': fp, 'dbPath': dp})

    return {
        'available': True,
        'dsn_source': data.get('dsn_source'),
        'dbname': data.get('dbname'),
        'live_total': len(rows),
        'live_active': len(active),
        'live_global': len(global_codes),
        'fe_count': len(fe_codes),
        'orphan_fe': [{'module': fe_all[c]['module'], 'code': c,
                       'path': fe_all[c].get('path')} for c in orphan_fe],
        'orphan_db': orphan_db,
        'path_mismatch': path_mismatch,
        'legacy_tenant': data.get('legacy_tenant') or [],
        'orphan_group': data.get('orphan_group') or 0,
        'dup_global': data.get('dup_global') or [],
        # 数据库层是否已挂「全局行 code 唯一」部分索引（迁移 20261202000001）
        'has_global_code_index': int(data.get('global_code_index') or 0) > 0,
        'shadow_schemas': data.get('shadow_schemas') or [],
        # 仅租户行可见、无全局行的 code：全局不可见，属租户定制，需人工确认
        'tenant_only': sorted(active_codes - global_codes),
    }


def fmt_verify(r):
    L = []
    if not r.get('available'):
        L.append('### 连库校验：SKIP')
        L.append('')
        L.append('- 原因：%s' % r.get('error'))
        L.append('- DSN 来源：%s' % r.get('dsn_source'))
        return '\n'.join(L)
    L.append('### 连库校验（%s / %s）' % (r.get('dsn_source'), r.get('dbname')))
    L.append('')
    L.append('| 指标 | 值 |')
    L.append('|---|---|')
    L.append('| 前端 navItems | %d |' % r['fe_count'])
    L.append('| 运行时菜单行（未删除） | %d |' % r['live_total'])
    L.append('| 其中 active | %d |' % r['live_active'])
    L.append('| 其中全局行(NULL) | %d |' % r['live_global'])
    L.append('| 前端有 / 运行时缺（阻塞） | **%d** |' % len(r['orphan_fe']))
    L.append('| 运行时多 / 前端无（提示） | %d |' % len(r['orphan_db']))
    L.append('| path 不一致（阻塞） | **%d** |' % len(r['path_mismatch']))
    L.append('| 旧租户回潮（阻塞） | **%d** |' % len(r['legacy_tenant']))
    L.append('| 组悬空（阻塞） | **%d** |' % r['orphan_group'])
    L.append('| 全局行重复 code（阻塞） | **%d** |' % len(r['dup_global']))
    L.append('| 数据库层全局 code 唯一索引（阻塞） | %s |'
             % ('已建' if r['has_global_code_index'] else '**缺失**'))
    L.append('')
    if r['orphan_fe']:
        L.append('**运行时缺失（前端声明但库里没有，用户看不到）**')
        L.append('')
        L.append('| 模块 | code | path |')
        L.append('|---|---|---|')
        for x in r['orphan_fe']:
            L.append('| %s | %s | %s |' % (x['module'], x['code'], x['path'] or '-'))
        L.append('')
    if r['path_mismatch']:
        L.append('**path 不一致**')
        L.append('')
        L.append('| 模块 | code | 前端 | DB |')
        L.append('|---|---|---|---|')
        for x in r['path_mismatch']:
            L.append('| %s | %s | %s | %s |' % (x['module'], x['code'], x['fePath'], x['dbPath']))
        L.append('')
    if r['legacy_tenant']:
        L.append('**旧系统租户回潮（应为 tenant_id IS NULL，否则真实租户 RLS 下不可见）**')
        L.append('')
        for x in r['legacy_tenant']:
            L.append('- %s → tenant=%s' % (x['code'], x['tenant']))
        L.append('')
    if r['dup_global']:
        L.append('**全局行重复 code（NULL 不受 UNIQUE 约束，会双倍渲染）**')
        L.append('')
        for x in r['dup_global']:
            L.append('- %s × %s' % (x['code'], x['c']))
        L.append('')
    sh = [s for s in r['shadow_schemas'] if s.get('rows') is None or s['rows'] > 0]
    if sh:
        L.append('**同名表副本仍有数据（历史「菜单读不到」根因）**')
        L.append('')
        for s in sh:
            L.append('- %s.core_menus: %s 行' % (s['schema'], s['rows']))
        L.append('')
    if r['tenant_only']:
        L.append('- 提示：%d 个 code 仅有租户行、无全局行（租户定制，全局不可见）' % len(r['tenant_only']))
        L.append('')
    return '\n'.join(L)


# ---------- 主流程 ----------

def audit(skip_mods=None, backfill_files=None):
    skip_mods = set(skip_mods or [])
    fe_by_mod = {}
    fe_all = {}
    for cfg in sorted(glob.glob(os.path.join(MODS_DIR, '*', 'config.ts'))):
        mod = os.path.basename(os.path.dirname(cfg))
        if mod in skip_mods:
            continue
        items = parse_navitems(cfg)
        fe_by_mod[mod] = items
        for it in items:
            it['name'] = zh_name_for(mod, it['labelKey'])
            fe_all[it['code']] = {'module': mod, **it}
    # 审计整改（A 方案）：基线 = 全量菜单迁移并集（替代单一旧种子，消除 274 项假孤儿）
    seed_by_code, groups_by_mod = load_union_seed(fe_all)
    backfill_count = 0
    for bf in backfill_files or []:
        for it in parse_backfill(bf):
            if it.get('deleted'):
                seed_by_code.pop(it['code'], None)
                continue
            if it['code'] in seed_by_code:
                if it.get('path'):
                    seed_by_code[it['code']]['path'] = it['path']
            else:
                seed_by_code[it['code']] = it
            if it['group']:
                mod = it['group'].split('_')[0]
                groups_by_mod.setdefault(mod, set()).add(it['group'])
            backfill_count += 1

    orphan_fe = []   # 前端有 DB 无
    orphan_db = []   # DB 有前端无
    path_mismatch = []
    dup_fe = []
    seen = set()
    for mod, items in fe_by_mod.items():
        for it in items:
            if it['code'] in seen:
                dup_fe.append({'module': mod, 'code': it['code'], 'path': it['path']})
            seen.add(it['code'])
            if it['code'] not in seed_by_code:
                orphan_fe.append({'module': mod, 'code': it['code'], 'path': it['path'],
                                  'rawPath': it['rawPath'], 'group': it['group'],
                                  'name': it.get('name'), 'icon': it.get('icon'),
                                  'permission': it.get('permission'),
                                  'showInSidebar': it.get('showInSidebar')})
            else:
                s = seed_by_code[it['code']]
                if (it['path'] and it['path'].startswith('/')
                        and s['path'] and s['path'].startswith('/')
                        and it['path'] != s['path']):
                    path_mismatch.append({'module': mod, 'code': it['code'],
                                          'fePath': it['path'], 'dbPath': s['path']})
    for code, s in seed_by_code.items():
        if code not in fe_all:
            orphan_db.append({'code': code, 'name': s['name'], 'path': s['path'],
                              'permission': s['permission'], 'group': s['group']})

    return {
        'modules': sorted(fe_by_mod.keys()),
        'navItemCount': len(fe_all),
        'seedCount': len(seed_by_code),
        'backfillCount': backfill_count,
        'groups_by_mod': {k: sorted(v) for k, v in groups_by_mod.items()},
        'orphan_fe': orphan_fe,
        'orphan_db': orphan_db,
        'path_mismatch': path_mismatch,
        'dup_fe': dup_fe,
        # --verify-db 需要前端全量条目（含 module / path / permission）
        'fe_all_by_mod': fe_by_mod,
    }


GROUP_SUFFIX_MAP = {'business': 'business', 'master': 'master', 'process': 'process',
                     'analytics': 'analytics', 'overview': 'overview', 'setting': 'business'}


def group_for(mod, fe_group, groups):
    suffix = GROUP_SUFFIX_MAP.get(fe_group, 'business')
    cand = f"{mod}_{suffix}"
    if cand in groups:
        return cand
    if f"{mod}_business" in groups:
        return f"{mod}_business"
    return None


def emit_sql(a, backfill_mods=None):
    """为 orphan_FE 生成补种 SQL 草稿（--backfill 指定模块；权限以 <module>:read 占位待校准）。"""
    if backfill_mods:
        items = [x for x in a['orphan_fe'] if x['module'] in backfill_mods]
    else:
        items = a['orphan_fe']
    mods = sorted(set(x['module'] for x in items))
    if not mods:
        return '-- 无待补种孤儿项'
    lines = []
    lines.append('-- ============================================================')
    lines.append('-- 审计整改 P1：MENU_ORPHAN_FE 补种（audit_menu_consistency.py 自动生成草稿）')
    lines.append('-- 注意：permission 以 <module>:read 占位，须按权限码统一专项校准；')
    lines.append('--       name 来自前端 i18n zh 文案，无法解析处回退为 code。')
    lines.append('-- ============================================================')
    for mod in mods:
        mod_items = [x for x in items if x['module'] == mod]
        groups = a['groups_by_mod'].get(mod, set())
        lines.append('')
        lines.append(f"-- {mod}（{len(mod_items)} 项）")
        lines.append("INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)")
        lines.append("SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active', json_build_object('permission', v.permission)")
        lines.append("FROM (VALUES")
        rows = []
        for i, it in enumerate(mod_items):
            gcode = group_for(mod, it['group'], groups)
            if gcode is None:
                print(f"[warn] {mod}/{it['code']} 无可用菜单组，跳过（模块种子组为空）", file=sys.stderr)
                continue
            name = (it.get('name') or it['code']).replace("'", "''")
            icon = it.get('icon') or 'CircleDot'
            # 批 29：permission 取前端 navItems 的真实值，缺失才回退 <module>:read 占位。
            # 注意 core_menus 无 visible 列——侧栏可见性由 navItems.showInSidebar 决定，
            # 且 getSidebarNavItems 已在注册表层过滤，DB 补种不会让已下沉项重新出现。
            perm = (it.get('permission') or '').strip() or f"{mod}:read"
            path = it['path'] or f"/{mod}/#TBD#"
            rows.append(f"    ('{name}', '{it['code']}', '{icon}', {100 + i}, '{path}', '{perm}', '{gcode}')")
        if not rows:
            continue
        lines.append(',\n'.join(rows))
        lines.append(f") AS v(name, code, icon, sort_order, path, permission, group_code)")
        lines.append("JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'")
        lines.append("ON CONFLICT (tenant_id, code) DO UPDATE SET path = EXCLUDED.path, permissions = EXCLUDED.permissions;")
    return '\n'.join(lines)


def fmt_md(a):
    L = []
    L.append(f"## 菜单对账结果（{a['navItemCount']} navItems / {a['seedCount']} DB 种子）")
    L.append("")
    L.append(f"### orphan_FE（前端有 DB 无，{len(a['orphan_fe'])} 项）")
    L.append("")
    L.append("| 模块 | code | path | group |")
    L.append("|---|---|---|---|")
    for x in sorted(a['orphan_fe'], key=lambda y: y['module']):
        L.append(f"| {x['module']} | {x['code']} | {x['path'] or x['rawPath']} | {x['group'] or '-'} |")
    L.append("")
    L.append(f"### orphan_DB（DB 有前端无，{len(a['orphan_db'])} 项）")
    L.append("")
    L.append("| code | name | path | permission |")
    L.append("|---|---|---|---|")
    for x in sorted(a['orphan_db'], key=lambda y: y['code']):
        L.append(f"| {x['code']} | {x['name']} | {x['path']} | {x['permission']} |")
    L.append("")
    L.append(f"### path_mismatch（同 code 路径不一致，{len(a['path_mismatch'])} 项）")
    L.append("")
    L.append("| 模块 | code | 前端 path | DB path |")
    L.append("|---|---|---|---|")
    for x in sorted(a['path_mismatch'], key=lambda y: y['module']):
        L.append(f"| {x['module']} | {x['code']} | {x['fePath']} | {x['dbPath']} |")
    L.append("")
    L.append(f"### dup_in_fe（同模块 navItems code 重复，{len(a['dup_fe'])} 项）")
    L.append("")
    for x in sorted(a['dup_fe'], key=lambda y: y['module']):
        L.append(f"- {x['module']}: {x['code']} ({x['path']})")
    return '\n'.join(L)


PROBE_CODE = 'probe_legacy_tenant'
# 旧系统租户 ID，与 LEGACY_TENANTS 同源。插这行只为让 legacy_tenant 非 0。
PROBE_TENANT = '00000000-0000-0000-0000-000000000001'
PROBE_DSN = os.environ.get('TOPEMS_AUDIT_DSN') or 'dbname=topems_prod'


def _run_verify_gate(dsn):
    return subprocess.run([sys.executable, __file__, '--verify-db', '--gate', '--dsn', dsn],
                          capture_output=True, text=True)


def selftest():
    """离线双分支自证：临时仓里注入「navItems code 重复 / 基线缺条目 / path 漂移」必须红，
    修正后必须绿。不碰真实仓，不连数据库。

    背景：runner 早已执行 `--selftest`，但本脚本此前从未实现该参数（main() 把未知参数
    静默忽略 → rc=0），runner 那一项长期空转。本函数补上真实现，并把三种判据各自
    的红/绿两支都断言一遍。
    """
    import shutil
    import subprocess
    import tempfile

    tmp = tempfile.mkdtemp(prefix='menu-audit-selftest-')
    checks = []

    def write(cfg_text, seed_text):
        mods = os.path.join(tmp, 'apps', 'web', 'src', 'module-configs', 'demo')
        mig = os.path.join(tmp, 'database', 'migrations')
        os.makedirs(mods, exist_ok=True)
        os.makedirs(mig, exist_ok=True)
        with open(os.path.join(mods, 'config.ts'), 'w', encoding='utf-8') as fh:
            fh.write(cfg_text)
        # 用基线种子的真实文件名，load_union_seed 才会走 parse_seed（code 在前的旧格式）
        with open(os.path.join(mig, '20260724000005_seed_module_menus.sql'),
                  'w', encoding='utf-8') as fh:
            fh.write(seed_text)

    def run(sub_args):
        return subprocess.run(
            [sys.executable, os.path.abspath(__file__)] + sub_args,
            env={**os.environ, 'MENU_AUDIT_ROOT': tmp},
            capture_output=True, text=True)

    seed_row = ("INSERT INTO public.core_menus (code,name,icon,sort,path,permission,group_code) VALUES\n"
                "('%s','%s','demo-icon',1,'%s','demo:read','demo_main');\n")

    try:
        # 分支 A：重复 code + 基线缺条目 → dup=1 / orphan_FE=1 / --gate 红
        write(
            "export const demoConfig = {\n"
            "  navItems: [\n"
            "    { code: 'demo_a', path: '/demo/a', labelKey: 'demo.a' },\n"
            "    { code: 'demo_a', path: '/demo/a2', labelKey: 'demo.a2' },\n"
            "  ],\n"
            "};\n",
            seed_row % ('demo_b', '演示B', '/demo/b'))
        ja = run(['--json'])
        try:
            a = json.loads(ja.stdout)
        except Exception:  # noqa: BLE001 - 自证要报出原文而不是吞掉
            print(f'[selftest] 分支A JSON 解析失败；stdout 前 200 字：{ja.stdout[:200]}')
            a = {}
        checks.append(('注入重复 code → dup_in_fe=1', len(a.get('dup_fe', [])) == 1))
        checks.append(('注入缺基线条目 → orphan_FE=2（两条重复 navItem 都计入）',
                       len(a.get('orphan_fe', [])) == 2))
        ga = run(['--gate'])
        checks.append(('--gate 对不一致必须红（rc=1）', ga.returncode == 1))
        checks.append(('红的原因必须指明 orphan_FE',
                       'baseline:orphan_FE=2' in (ga.stderr + ga.stdout)))

        # 分支 B：修正为单条且基线齐备 → 全 0 / --gate 绿
        write(
            "export const demoConfig = {\n"
            "  navItems: [\n"
            "    { code: 'demo_a', path: '/demo/a', labelKey: 'demo.a' },\n"
            "  ],\n"
            "};\n",
            seed_row % ('demo_a', '演示A', '/demo/a'))
        jb = run(['--json'])
        try:
            b = json.loads(jb.stdout)
        except Exception:  # noqa: BLE001
            b = {}
        checks.append(('修正后 dup_in_fe=0', len(b.get('dup_fe', [])) == 0))
        checks.append(('修正后 orphan_FE=0', len(b.get('orphan_fe', [])) == 0))
        checks.append(('修正后 orphan_DB=0', len(b.get('orphan_db', [])) == 0))
        checks.append(('修正后 path_mismatch=0', len(b.get('path_mismatch', [])) == 0))
        gb = run(['--gate'])
        checks.append(('修正后 --gate 必须绿（rc=0 且 PASS）',
                       gb.returncode == 0 and 'GATE] PASS' in gb.stderr))

        # 分支 C：同 code 前后端 path 漂移 → path_mismatch=1 且 gate 红
        write(
            "export const demoConfig = {\n"
            "  navItems: [\n"
            "    { code: 'demo_c', path: '/demo/c-new', labelKey: 'demo.c' },\n"
            "  ],\n"
            "};\n",
            seed_row % ('demo_c', '演示C', '/demo/c-old'))
        jc = run(['--json'])
        try:
            c = json.loads(jc.stdout)
        except Exception:  # noqa: BLE001
            c = {}
        checks.append(('path 漂移 → path_mismatch=1', len(c.get('path_mismatch', [])) == 1))
        checks.append(('path 漂移 → --gate 红', run(['--gate']).returncode == 1))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    failed = [name for name, passed in checks if not passed]
    for name, passed in checks:
        print(f'  {"✓" if passed else "✗"} {name}')
    if failed:
        print(f'[Gate MENU] SELFTEST FAIL：{len(failed)}/{len(checks)} 条不成立：{", ".join(failed)}')
        return 1
    print(f'[Gate MENU] SELFTEST PASS：{len(checks)} 条判据均双分支成立')
    return 0


def probe(dsn=None):
    """双分支反证：干净库 PASS；插一行「旧系统租户」菜单应 FAIL，跑完必删。

    为什么不造 orphan_group：`core_menus.group_id` 是 NOT NULL 且外键到
    `core_menu_groups(id)`（convalidated=true），**孤儿组在结构上不可能存在**——
    那条检查恒为 0。要验 gate 真会红，只能走 legacy_tenant。
    """
    target = dsn or PROBE_DSN
    base = _run_verify_gate(target)
    green = base.returncode == 0
    groups, gerr = _psql(target, 'SELECT id FROM public.core_menu_groups LIMIT 1')
    if gerr or not groups:
        raise SystemExit('probe 准备失败：取不到 core_menu_groups')
    gid = groups[0].strip()
    setup = (f"DELETE FROM public.core_menus WHERE code='{PROBE_CODE}';"
             f"INSERT INTO public.core_menus(tenant_id, group_id, name, code, status) "
             f"VALUES ('{PROBE_TENANT}','{gid}','探针-旧租户','{PROBE_CODE}','active');")
    out, err = _psql(target, setup)
    if err:
        raise SystemExit(f'probe 注入失败：{err}')
    try:
        injected = _run_verify_gate(target)
        text = injected.stdout + injected.stderr
        hit = 'legacy_tenant=1' in text or PROBE_CODE in text
        red = injected.returncode == 1 and hit
    finally:
        _psql(target, f"DELETE FROM public.core_menus WHERE code='{PROBE_CODE}';")
    ok = green and red
    print(f'[probe] 干净库 rc={base.returncode}（期望 0）/ 注入旧租户菜单后 '
          f'rc={injected.returncode} 命中={hit}（期望 1/True）：'
          f'{"双分支正确" if ok else "判据失灵"}')
    return 0 if ok else 1


def main():
    args = sys.argv[1:]
    if '--selftest' in args:
        sys.exit(selftest())
    if '--probe' in args:
        i = args.index('--dsn') if '--dsn' in args else -1
        sys.exit(probe(args[i + 1] if i >= 0 else None))
    skip = []
    if '--skip' in args:
        i = args.index('--skip')
        skip = args[i + 1:]
        args = args[:i]
    backfill = None
    if '--backfill' in args:
        i = args.index('--backfill')
        backfill = set(args[i + 1].split(','))
        args = args[:i] + args[i + 2:]
    with_backfill = []
    while '--with-backfill' in args:
        i = args.index('--with-backfill')
        with_backfill.append(args[i + 1])
        args = args[:i] + args[i + 2:]
    dsn = None
    if '--dsn' in args:
        i = args.index('--dsn')
        dsn = args[i + 1]
        args = args[:i] + args[i + 2:]

    verify = '--verify-db' in args
    gate = '--gate' in args
    as_json = '--json' in args

    a = audit(skip_mods=skip, backfill_files=with_backfill)

    # 连库校验（需要 DSN + psql）。作为独立门禁维度，不替代代码↔迁移基线校验。
    vr = None
    if verify:
        fe_all = {}
        for mod, items in ((m, a['fe_all_by_mod'][m]) for m in a['fe_all_by_mod']):
            for it in items:
                fe_all[it['code']] = {'module': mod, **it}
        vr = verify_db(fe_all, dsn=dsn)
        if as_json:
            a['verify_db'] = vr

    if as_json:
        print(json.dumps(a, ensure_ascii=False, indent=1))
    elif '--emit-sql' in args:
        sql = emit_sql(a, backfill_mods=backfill)
        if '-o' in args:
            oi = args.index('-o')
            out = args[oi + 1]
            open(out, 'w', encoding='utf-8').write(sql)
            print(f"SQL 草稿已写入 {out}（{backfill or '全部'} 模块孤儿补种）")
        else:
            print(sql)
    else:
        print(fmt_md(a))
        if vr is not None:
            print()
            print(fmt_verify(vr))

    if not gate:
        return

    fail = []
    if a['orphan_fe'] or a['path_mismatch']:
        fail.append('baseline:orphan_FE=%d/path_mismatch=%d'
                    % (len(a['orphan_fe']), len(a['path_mismatch'])))
    if vr is not None:
        if not vr.get('available'):
            # 显式要求连库校验却拿不到连接：不静默通过，避免假门禁
            print('\n[GATE] FAIL: --verify-db 无法连接数据库：%s' % vr.get('error'), file=sys.stderr)
            sys.exit(2)
        db_bad = (len(vr['orphan_fe']), len(vr['path_mismatch']), len(vr['legacy_tenant']),
                  vr['orphan_group'], len(vr['dup_global']))
        if any(db_bad) or not vr.get('has_global_code_index'):
            fail.append('runtime:missing=%d/path_mismatch=%d/legacy_tenant=%d/orphan_group=%d/'
                        'dup_global=%d/global_code_index=%s'
                        % (db_bad + ('missing' if not vr.get('has_global_code_index') else 'ok',)))

    if fail:
        print('\n[GATE] FAIL: ' + ' | '.join(fail), file=sys.stderr)
        sys.exit(1)
    detail = ''
    if vr is not None:
        detail = '（FE %d / DB active %d / 全局 %d / 孤儿组 %d）' % (
            vr.get('fe_count', 0), vr.get('live_active', 0),
            vr.get('live_global', 0), vr.get('orphan_group', 0))
    print('\n[GATE] PASS: 菜单前端↔DB 基线%s一致%s'
          % ('与运行时' if vr is not None else '', detail), file=sys.stderr)


if __name__ == '__main__':
    main()
