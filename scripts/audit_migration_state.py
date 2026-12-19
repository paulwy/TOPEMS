#!/usr/bin/env python3
"""迁移基线审计：版本号重复 / checksum 漂移 / pending 效应探针。

与 audit_menu_consistency.py 同族，只读，不改库。

用法:
  python3 scripts/audit_migration_state.py                       # 报告（无库则只做文件侧检查）
  python3 scripts/audit_migration_state.py --dsn "dbname=topems_prod"
  python3 scripts/audit_migration_state.py --dsn ... --gate      # 门禁
  python3 scripts/audit_migration_state.py --dsn ... --json
  python3 scripts/audit_migration_state.py --dsn ... --probe     # 打印 pending 逐条效应探针

DSN 优先级: --dsn > TOPEMS_AUDIT_DSN > .env:DATABASE_URL > env:DATABASE_URL

gate 语义（与菜单门禁一致）:
  0  通过
  1  版本号重复 或 checksum 漂移
  2  显式要求连库却无 DSN / 连不上（绝不静默通过）
"""

import argparse
import glob
import hashlib
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIG_DIR = os.path.join(ROOT, 'database', 'migrations')
FROZEN = os.path.join(ROOT, 'database', 'baseline', 'post-anchor-frozen.json')

DRILL_RE = re.compile(r'(_db\d+_|drill|_test_|_5433|5433_)', re.I)


def load_known_pending():
    """冻结清单里登记的迁移：pending 是设计结果，不是漏投。

    20261203000000 这类「版本号必须早于锚点才能复现空库重放顺序」的迁移，在正常
    前向投递里永远进不了账本。不把它标出来，每次审计都要重新论证一遍「这条该不该投」，
    报告读者也分不清是漏了还是本来如此。
    """
    if not os.path.exists(FROZEN):
        return {}
    try:
        with open(FROZEN, encoding='utf-8') as f:
            data = json.load(f)
    except (OSError, ValueError):
        return {}
    return {x['file']: x.get('reason', '') for x in data.get('frozen', []) if x.get('file')}


# ---------------------------------------------------------------- DSN / psql

def _project_env_value(key):
    path = os.path.join(ROOT, '.env')
    if not os.path.exists(path):
        return None
    try:
        with open(path, encoding='utf-8', errors='replace') as f:
            for line in f:
                s = line.strip()
                if not s or s.startswith('#') or '=' not in s:
                    continue
                k, v = s.split('=', 1)
                if k.strip() == key:
                    v = v.strip().strip('"').strip("'")
                    return v or None
    except OSError:
        return None
    return None


def resolve_dsn(explicit=None):
    """DSN 优先级：--dsn > env TOPEMS_AUDIT_DSN > env DATABASE_URL > .env 的 DATABASE_URL。

    2026-12-12 修正：原顺序把 `.env` 排在 `env:DATABASE_URL` 之前，于是显式
    `DATABASE_URL=...gate_v4 python3 scripts/audit_migration_state.py --gate`
    会被仓库 `.env` 里的 `postgres:///topems` 静默顶掉——门禁实际判的是另一个库，
    且报告里不显示连接来源。这类「判错库」的假红/假绿必须不可发生。
    """
    if explicit:
        return explicit, '--dsn'
    v = os.environ.get('TOPEMS_AUDIT_DSN')
    if v:
        return v, 'env:TOPEMS_AUDIT_DSN'
    v = os.environ.get('DATABASE_URL')
    if v:
        return v, 'env:DATABASE_URL'
    v = _project_env_value('DATABASE_URL')
    if v:
        return v, '.env:DATABASE_URL（兜底）'
    return None, None


def _dsn_dbname(dsn):
    m = re.search(r'dbname=([^\s&]+)', dsn)
    if m:
        return m.group(1)
    if dsn.startswith('postgres'):
        # URI 形式：postgres://[user@]host[:port]/db[?params]
        path = dsn.split('?', 1)[0]
        tail = path.rsplit('/', 1)[-1]
        return tail or '(未指定)'
    return '(未知)'.split('?')[0]
    return '?'


def _psql(target, sql):
    env = dict(os.environ)
    env['PGOPTIONS'] = env.get('PGOPTIONS', '')
    try:
        p = subprocess.run(['psql', target, '-Atq', '-v', 'ON_ERROR_STOP=1', '-c', sql],
                           capture_output=True, text=True, env=env, timeout=180)
    except Exception as e:  # noqa: BLE001
        return None, str(e)
    if p.returncode != 0:
        return None, (p.stderr or '').strip().splitlines()[-1] if p.stderr else 'psql failed'
    return p.stdout, None


def _psql_json(target, sql):
    out, err = _psql(target, sql)
    if err:
        return None, err
    try:
        return json.loads(out), None
    except json.JSONDecodeError as e:
        return None, 'JSON 解析失败: %s' % e


# ------------------------------------------------------------------ 文件侧

def load_files(mig_dir=None):
    """{version: [paths]}，版本号取文件名下划线前段。mig_dir 供注入/演练指向别的目录。"""
    files = {}
    d = mig_dir or MIG_DIR
    for p in sorted(glob.glob(os.path.join(d, '*.sql'))):
        base = os.path.basename(p)
        head = base.split('_', 1)[0]
        if not head.isdigit():
            continue
        files.setdefault(int(head), []).append(p)
    return files


def sha384(path):
    with open(path, 'rb') as f:
        return hashlib.sha384(f.read()).hexdigest()


EXEMPTIONS_FILE = os.path.join(ROOT, 'database', 'migration-exemptions.json')


def load_exemptions():
    """{文件基名: 豁免 id}，只收 approved=true 的受控修改登记。

    口径（对齐 database/migration-exemptions.json 的 policy 文本）：已提交迁移的**受控修改**
    走登记豁免制，未登记的修改仍是硬错误。本门禁据此只对未登记漂移判红。
    """
    out = {}
    try:
        with open(EXEMPTIONS_FILE, encoding='utf-8') as f:
            doc = json.load(f)
    except Exception:  # noqa: BLE001
        return out
    for e in doc.get('exemptions') or []:
        if not e.get('approved'):
            continue
        for name in e.get('files') or []:
            out[os.path.basename(name)] = e.get('id') or '(未命名豁免)'
    return out


def git_blob_matching(rel_path, db_checksum):
    """在 git 历史里找与库内 checksum 完全一致的版本，返回 commit 短 hash 或 None。"""
    try:
        revs = subprocess.run(['git', '-C', ROOT, 'log', '--all', '--format=%h', '--', rel_path],
                              capture_output=True, text=True, timeout=120).stdout.split()
    except Exception:  # noqa: BLE001
        return None
    for r in revs:
        try:
            blob = subprocess.run(['git', '-C', ROOT, 'show', '%s:%s' % (r, rel_path)],
                                  capture_output=True, timeout=60).stdout
        except Exception:  # noqa: BLE001
            continue
        if hashlib.sha384(blob).hexdigest() == db_checksum:
            return r
    return None


# ------------------------------------------------------------------ 效应探针

PATS = [
    ('present', re.compile(r'CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)', re.I)),
    ('present', re.compile(r'CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?([a-zA-Z_][\w]*)\s+ON\s+([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)', re.I)),
    ('addcol', re.compile(r'ALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)\s+ADD\s+COLUMN\s+(?:IF\s+NOT\s+EXISTS\s+)?([a-zA-Z_][\w]*)', re.I)),
    ('dropcol', re.compile(r'ALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)\s+DROP\s+COLUMN\s+(?:IF\s+EXISTS\s+)?([a-zA-Z_][\w]*)', re.I)),
    ('droptable', re.compile(r'DROP\s+TABLE\s+(?:IF\s+EXISTS\s+)?([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)', re.I)),
    ('addcon', re.compile(r'ADD\s+CONSTRAINT\s+([a-zA-Z_][\w]*)\s', re.I)),
    # 2026-12-11 补：RLS 类迁移（CREATE POLICY / CREATE TRIGGER）此前一条效应都抽不出来，
    # 漂移判定直接落到「无效应可核」，94 条历史 RLS 迁移因此无法验证。
    ('policy', re.compile(r'CREATE\s+POLICY\s+([a-zA-Z_][\w]*)\s+ON\s+([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)', re.I)),
    ('trigger', re.compile(r'CREATE\s+(?:OR\s+REPLACE\s+)?TRIGGER\s+([a-zA-Z_][\w]*)\s+.*?\s+ON\s+([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)', re.I | re.S)),
    # 2026-12-14 补：剩下 83 条无可核效应里 65 条是 INSERT 播种、7 条是 ALTER TABLE ... ENABLE RLS。
    # 数据类效应无法靠"对象存在"判断，改为对「种子行 / 行安全开关」取证。
    ('rls_on', re.compile(r'ALTER\s+TABLE\s+(?:IF\s+EXISTS\s+)?([a-zA-Z_][\w]*)\.([a-zA-Z_][\w]*)\s+ENABLE\s+ROW\s+LEVEL\s+SECURITY', re.I)),
]
# core_permissions 的 code 播种单独解析：正则表达不了"按列名取某一列"，
# 而按位置猜列序会在他人的列序变更下静默取错（AGENTS 明令禁止）。见 perm_codes()。

_PERM_INSERT_RE = re.compile(
    r'INSERT\s+INTO\s+(?:public\.)?core_permissions\s*'
    r'(?:\((?P<cols>[^)]*)\))?\s*VALUES\s*(?P<vals>.*?)(?:;|\Z)',
    re.I | re.S)
# 回退口子：列清单首列即 code、VALUES 首项即字面量（解析器失效时的旧口径）
_LEGACY_PERMCODE_RE = re.compile(
    r"INSERT\s+INTO\s+(?:public\.)?core_permissions\s*\(\s*code\s*[,)]\s*[^)]*\)"
    r"\s*VALUES\s*\(\s*'([^']+)'", re.I | re.S)


def _split_top(text, sep=','):
    """按 sep 切分，跳过括号与引号（含 '' 转义与 $tag$ 美元引用）内的 sep。"""
    out, buf, depth, quote = [], [], 0, None
    i, n = 0, len(text)
    while i < n:
        ch = text[i]
        if quote is not None:
            if quote[0] == '$':
                if text.startswith(quote, i):
                    buf.append(quote)
                    i += len(quote)
                    quote = None
                    continue
                buf.append(ch)
                i += 1
                continue
            if ch == quote:
                if i + 1 < n and text[i + 1] == quote:  # '' / "" 转义
                    buf.append(ch)
                    buf.append(quote)
                    i += 2
                    continue
                quote = None
            buf.append(ch)
            i += 1
            continue
        if ch in ("'", '"'):
            quote = ch
            buf.append(ch)
            i += 1
            continue
        if ch == '$':
            m = re.match(r'\$[A-Za-z_]*\$', text[i:])
            if m:
                quote = m.group(0)
                buf.append(quote)
                i += len(quote)
                continue
        if ch == '(':
            depth += 1
        elif ch == ')':
            depth = max(0, depth - 1)
        if ch == sep and depth == 0:
            out.append(''.join(buf))
            buf = []
        else:
            buf.append(ch)
        i += 1
    tail = ''.join(buf)
    if tail.strip():
        out.append(tail)
    return out


def _paren_body(text):
    """取 text 首个 '(' 到其配对 ')' 之间的内容；不以 '(' 开头或无配对时返回 None。"""
    if not text.lstrip().startswith('('):
        return None
    start = text.index('(')
    depth = 0
    for i in range(start, len(text)):
        if text[i] == '(':
            depth += 1
        elif text[i] == ')':
            depth -= 1
            if depth == 0:
                return text[start + 1:i]
    return None


def _unquote(v):
    """仅识别单引号字面量；函数调用、参数占位一律返回 None（不算可核效应）。"""
    v = v.strip()
    if len(v) >= 2 and v[0] == "'" and v[-1] == "'":
        return v[1:-1].replace("''", "'")
    return None


def _codes_from_tuples(cols_raw, vals_raw):
    """有列清单时：按列名定位 code 列，逐元组取该列字面量。列数不齐则放弃该元组。"""
    if not cols_raw or not vals_raw:
        return []
    cols = [c.strip().strip('"').strip().lower() for c in _split_top(cols_raw)]
    if 'code' not in cols:
        return []
    idx = cols.index('code')
    out = []
    for tup in _split_top(vals_raw):
        body = _paren_body(tup.strip())
        if body is None:
            continue
        items = _split_top(body)
        if len(items) != len(cols):
            continue  # 列数对不上就不猜，留给回退口径
        code = _unquote(items[idx])
        if code:
            out.append(code)
    return out


def perm_codes(sql):
    """抽取 core_permissions.code 的播种字面量。

    1. 有列清单且含 code 列 → 按列名取该列（不依赖列序）；
    2. 该语句解析不出任何 code（列清单缺失、列数不齐、解析异常）→ 回退旧正则，
       避免整条语句漏取；
    3. 两者皆空 → 该语句判为「无可核效应」，由上层如实计入覆盖统计。
    """
    codes = []
    for m in _PERM_INSERT_RE.finditer(sql):
        got = []
        try:
            got = _codes_from_tuples(m.group('cols'), m.group('vals'))
        except Exception:  # 解析器异常不得让整份迁移失去效应核查
            got = []
        if not got:
            got = [x.group(1) for x in _LEGACY_PERMCODE_RE.finditer(m.group(0))]
        codes.extend(got)
    return codes


def _selftest():
    """perm_codes 的反证：列序无关、字面量不串列、解析失败必须回退。
    AGENTS 要求至少三条反证，这里跑五条（含一条 monkeypatch 断掉解析器）。"""
    cases = []

    def check(name, sql, want):
        try:
            cases.append((name, want, perm_codes(sql)))
        except Exception as exc:  # 解析器抛异常本身就是不合格
            cases.append((name, want, ['<exception: %s>' % exc]))

    check('列序变化仍按列名取 code',
          "INSERT INTO core_permissions (id, name, code) "
          "VALUES ('u1','查看','finance:read');",
          ['finance:read'])
    check('字面量含逗号与转义引号不串列',
          "INSERT INTO core_permissions (code, description) VALUES ('a,b''c','n');",
          ["a,b'c"])
    check('多行 + ON CONFLICT 仍取全部元组',
          "INSERT INTO public.core_permissions (\n  name,\n  code\n) VALUES\n"
          "  ('x','p:one'),\n  ('y','p:two')\nON CONFLICT (code) DO NOTHING;",
          ['p:one', 'p:two'])
    check('列清单无 code 列时不误取同位置的其他值',
          "INSERT INTO core_permissions (id, name) VALUES ('u1','finance:read');",
          [])

    orig = globals()['_split_top']

    def boom(*a, **k):
        raise RuntimeError('parser disabled')

    globals()['_split_top'] = boom
    try:
        check('解析异常回退旧口径而非静默漏项',
              "INSERT INTO core_permissions (code, name) VALUES ('legacy:code','n');",
              ['legacy:code'])
    finally:
        globals()['_split_top'] = orig

    bad = 0
    for name, want, got in cases:
        ok = want == got
        bad += 0 if ok else 1
        print('[%s] %s want=%r got=%r' % ('PASS' if ok else 'FAIL', name, want, got))
    print('[SELFTEST] %d/%d 通过' % (len(cases) - bad, len(cases)))
    return bad == 0


def effect_targets(sql):
    """从迁移 SQL 抽取可探针的预期状态。返回 (present, absent)，元素为 (kind, ...)。"""
    sql = re.sub(r'--[^\n]*', '', sql)
    present, absent = [], []
    for kind, pat in PATS:
        for m in pat.finditer(sql):
            g = m.groups()
            if kind == 'present':
                if len(g) == 2:
                    present.append(('table', g[0], g[1]))
                else:
                    present.append(('index', g[1], g[2], g[0]))
            elif kind == 'addcol':
                present.append(('column', g[0], g[1], g[2]))
            elif kind == 'dropcol':
                absent.append(('column', g[0], g[1], g[2]))
            elif kind == 'droptable':
                absent.append(('table', g[0], g[1]))
            elif kind == 'addcon':
                present.append(('constraint', g[0]))
            elif kind == 'policy':
                present.append(('policy', g[1], g[2], g[0]))
            elif kind == 'trigger':
                present.append(('trigger', g[1], g[2], g[0]))
            elif kind == 'rls_on':
                present.append(('rls_on', g[0], g[1]))
    for code in perm_codes(sql):
        present.append(('permcode', code))
    # 去重，保持顺序
    def dedup(seq):
        seen, out = set(), []
        for x in seq:
            if x not in seen:
                seen.add(x)
                out.append(x)
        return out
    return dedup(present), dedup(absent)


def collect_catalog(target):
    sql = """
SELECT json_build_object(
  'tables', (SELECT coalesce(json_agg(t), '[]'::json) FROM (
      SELECT table_schema, table_name FROM information_schema.tables
       WHERE table_schema NOT IN ('pg_catalog','information_schema')) t),
  'columns', (SELECT coalesce(json_agg(c), '[]'::json) FROM (
      SELECT table_schema, table_name, column_name FROM information_schema.columns
       WHERE table_schema NOT IN ('pg_catalog','information_schema')) c),
  'constraints', (SELECT coalesce(json_agg(x), '[]'::json) FROM (
      SELECT conname FROM pg_constraint) x),
  'policies', (SELECT coalesce(json_agg(p), '[]'::json) FROM (
      SELECT schemaname, tablename, policyname FROM pg_policies) p),
  'triggers', (SELECT coalesce(json_agg(g), '[]'::json) FROM (
      SELECT event_object_schema AS schemaname, event_object_table AS tablename,
             trigger_name AS triggername
        FROM information_schema.triggers) g),
  'rls_tables', (SELECT coalesce(json_agg(r), '[]'::json) FROM (
      SELECT n.nspname AS schemaname, c.relname AS tablename
        FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
       WHERE c.relkind = 'r' AND c.relrowsecurity) r),
  'perm_codes', (SELECT coalesce(json_agg(p.code), '[]'::json)
                   FROM core_permissions p),
  'schemas', (SELECT coalesce(json_agg(n), '[]'::json) FROM (
      SELECT nspname AS n FROM pg_namespace) q)
);"""
    return _psql_json(target, sql)


def probe(sql, cat):
    present, absent = effect_targets(sql)
    tables = {(r['table_schema'], r['table_name']) for r in cat['tables']}
    cols = {(r['table_schema'], r['table_name'], r['column_name']) for r in cat['columns']}
    cons = {r['conname'] for r in cat['constraints']}
    policies = {(r['schemaname'], r['tablename'], r['policyname'])
                for r in cat.get('policies') or []}
    triggers = {(r['schemaname'], r['tablename'], r['triggername'])
                for r in cat.get('triggers') or []}
    rls_tables = {(r['schemaname'], r['tablename'])
                  for r in cat.get('rls_tables') or []}
    perm_codes = set(cat.get('perm_codes') or [])
    schemas = set(cat['schemas'])

    ok = miss = 0
    missing = []
    for item in present:
        if item[0] == 'table':
            hit = (item[1], item[2]) in tables
        elif item[0] == 'index':
            hit = (item[1], item[2]) in tables  # 索引挂表存在即视为具备
        elif item[0] == 'column':
            hit = (item[1], item[2], item[3]) in cols
        elif item[0] == 'policy':
            hit = (item[1], item[2], item[3]) in policies
        elif item[0] == 'trigger':
            hit = (item[1], item[2], item[3]) in triggers
        elif item[0] == 'rls_on':
            hit = (item[1], item[2]) in rls_tables
        elif item[0] == 'permcode':
            hit = item[1] in perm_codes
        else:
            hit = item[1] in cons
        if hit:
            ok += 1
        else:
            miss += 1
            missing.append(item)
    for item in absent:
        if item[0] == 'table':
            hit = (item[1], item[2]) not in tables
        else:
            hit = (item[1], item[2], item[3]) not in cols
        if hit:
            ok += 1
        else:
            miss += 1
            missing.append(item)
    total = ok + miss
    ratio = (ok / total) if total else None
    return {'total': total, 'ok': ok, 'missing': missing, 'ratio': ratio,
            'schemas_used': sorted({m[1] for m in present + absent if m[0] in ('table', 'column')} & schemas)}


# --------------------------------------------------------------------- 主流程

def audit(dsn=None, mig_dir=None):
    files = load_files(mig_dir)
    known = load_known_pending()
    report = {
        'migration_files': len(files),
        'duplicate_versions': [],
        'drill_in_migrations': [],
        'applied': None,
        'dbname': None,
        'dsn_source': None,
        'drift': [],
        'exempt_drift': [],
        'pending': [],
        'error': None,
    }
    for v, ps in files.items():
        if len(ps) > 1:
            report['duplicate_versions'].append({'version': v, 'files': [os.path.basename(p) for p in ps]})
        for p in ps:
            if DRILL_RE.search(os.path.basename(p)):
                report['drill_in_migrations'].append(os.path.basename(p))

    target, source = resolve_dsn(dsn)
    report['dsn_source'] = source
    if not target:
        return report
    report['dbname'] = _dsn_dbname(target)

    rows, err = _psql(target, "SELECT version || '|' || encode(checksum,'hex') || '|' || success::text "
                             "FROM _sqlx_migrations ORDER BY version")
    if err:
        report['error'] = '%s → %s' % (source, err)
        return report
    applied = {}
    for line in rows.splitlines():
        if not line.strip():
            continue
        v, c, ok = line.split('|')
        applied[int(v)] = {'checksum': c.lower(), 'success': ok == 'true'}
    report['applied'] = len(applied)

    cat, cerr = collect_catalog(target)
    if cerr:
        report['error'] = '读目录失败: %s' % cerr
        return report

    exempt = load_exemptions()
    for v in sorted(set(files) & set(applied)):
        p = files[v][0]
        cur = sha384(p)
        if cur == applied[v]['checksum']:
            continue
        rel = os.path.relpath(p, ROOT)
        hit = git_blob_matching(rel, applied[v]['checksum'])
        item = {
            'version': v,
            'file': os.path.basename(p),
            'git_match': hit,
            'effect': probe(open(p, encoding='utf-8', errors='replace').read(), cat),
        }
        ex = exempt.get(item['file'])
        if ex:
            item['exemption'] = ex
            report['exempt_drift'].append(item)
        else:
            report['drift'].append(item)

    for v in sorted(set(files) - set(applied)):
        p = files[v][0]
        g = report['pending']
        sql = open(p, encoding='utf-8', errors='replace').read()
        name = os.path.basename(p)
        g.append({
            'version': v,
            'file': name,
            'drill': bool(DRILL_RE.search(name)),
            'known': known.get(name),
            'effect': probe(sql, cat),
        })
    return report


def fmt_md(r):
    L = ['### 迁移基线审计']
    L.append('')
    if r['error']:
        L.append('> 库侧不可用：%s' % r['error'])
        L.append('')
    L.append('| 指标 | 值 |')
    L.append('|---|---|')
    L.append('| 迁移文件版本数 | %d |' % r['migration_files'])
    # 判的是哪个库、DSN 从哪来，必须写在报告第一屏：2026-12-12 出过「.env 顶掉环境变量、
    # 门禁实际判了另一个库」的事故，报告里没有来源就成了假绿。
    L.append('| 目标库 | `%s` |' % (r.get('dbname') or '—'))
    L.append('| DSN 来源 | %s |' % (r.get('dsn_source') or '—'))
    L.append('| 版本号重复 | **%d** |' % len(r['duplicate_versions']))
    L.append('| 疑似 drill/演练命名（提示，不阻断） | %d |' % len(r['drill_in_migrations']))
    L.append('| 已应用 | %s |' % (r['applied'] if r['applied'] is not None else '—'))
    L.append('| checksum 漂移 | **%d** |' % len(r['drift']))
    L.append('| 已登记豁免的受控修改（不阻断） | %d |' % len(r['exempt_drift']))
    L.append('| pending | **%d**（drill %d / 业务 %d / 冻结清单 known %d） |'
             % (len(r['pending']), sum(1 for x in r['pending'] if x['drill']),
                sum(1 for x in r['pending'] if not x['drill']),
                sum(1 for x in r['pending'] if x.get('known'))))
    L.append('')

    for d in r['duplicate_versions']:
        L.append('- 版本号重复 %s：%s' % (d['version'], ' / '.join(d['files'])))
    if r['duplicate_versions']:
        L.append('')

    if r['drift']:
        L.append('**checksum 漂移（已应用但文件被改）**')
        L.append('')
        L.append('| 文件 | 库内版本可追溯 commit | 现文件效应匹配 |')
        L.append('|---|---|---|')
        for d in r['drift']:
            e = d['effect']
            ratio = '—' if e['ratio'] is None else '%d/%d' % (e['ok'], e['total'])
            L.append('| %s | %s | %s |' % (d['file'], d['git_match'] or '**无匹配**', ratio))
        L.append('')

    if r['exempt_drift']:
        L.append('**已登记豁免的受控修改**（`database/migration-exemptions.json` 已批准，不阻断）')
        L.append('')
        L.append('| 文件 | 豁免 id | 库内版本可追溯 commit | 现文件效应匹配 |')
        L.append('|---|---|---|---|')
        for d in r['exempt_drift']:
            e = d['effect']
            ratio = '—' if e['ratio'] is None else '%d/%d' % (e['ok'], e['total'])
            L.append('| %s | `%s` | %s | %s |'
                     % (d['file'], d.get('exemption', ''), d['git_match'] or '**无匹配**', ratio))
        L.append('')

    if r['pending']:
        biz = [x for x in r['pending'] if not x['drill']]
        drilled = [x for x in r['pending'] if x['drill']]
        L.append('**pending 效应探针**（比例越高＝该迁移要做的事在库里已经成立）')
        L.append('')
        for group, name in ((drilled, 'drill/测试'), (biz, '业务')):
            full = sum(1 for x in group if x['effect']['ratio'] == 1.0)
            zero = sum(1 for x in group if x['effect']['ratio'] == 0.0)
            part = len(group) - full - zero
            L.append('- %s：%d 条（效应已全成立 %d / 部分 %d / 完全未生效 %d）'
                     % (name, len(group), full, part, zero))
        L.append('')
        known_items = [x for x in biz if x.get('known')]
        if known_items:
            L.append('**known-pending（`database/baseline/post-anchor-frozen.json` 已登记，'
                     '设计如此、不补投账本，不阻断）**')
            L.append('')
            for x in known_items:
                L.append('- `%s`' % x['file'])
                L.append('  - 登记原因：%s' % x['known'])
            L.append('')
    return '\n'.join(L)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn')
    ap.add_argument('--json', action='store_true')
    ap.add_argument('--gate', action='store_true')
    ap.add_argument('--probe', action='store_true', help='打印 pending 逐条效应')
    ap.add_argument('--migrations-dir',
                    help='迁移目录（默认 database/migrations；供注入演练指向临时副本）')
    ap.add_argument('--selftest', action='store_true',
                    help='只跑效应探针自检（含列序/转义/回退反证），不连库')
    args = ap.parse_args()

    if args.selftest:
        sys.exit(0 if _selftest() else 1)

    r = audit(args.dsn, args.migrations_dir)

    if args.json:
        print(json.dumps(r, ensure_ascii=False, indent=2))
    else:
        print(fmt_md(r))
        if args.probe:
            for x in r['pending']:
                e = x['effect']
                ratio = '—' if e['ratio'] is None else '%d/%d' % (e['ok'], e['total'])
                print('  %-52s ratio=%-7s missing=%s'
                      % (x['file'][:52], ratio, e['missing'][:2]))

    if not args.gate:
        return

    if r['dsn_source'] and r['error']:
        print('\n[GATE] FAIL: 无法连接数据库：%s' % r['error'], file=sys.stderr)
        sys.exit(2)
    bad = []
    if r['duplicate_versions']:
        bad.append('duplicate_versions=%d' % len(r['duplicate_versions']))
    if r['drift']:
        bad.append('checksum_drift=%d' % len(r['drift']))
    if bad:
        print('\n[GATE] FAIL: ' + '/'.join(bad), file=sys.stderr)
        sys.exit(1)
    if not r['dsn_source']:
        # 离线时只校验得了「版本号重复」这类纯文件项；不能宣称漂移/pending 干净。
        print('\n[GATE] PASS（离线）: 无重复版本号；checksum 漂移与 pending 未校验（需 --dsn 连库）',
              file=sys.stderr)
    else:
        tail = ''
        if r['exempt_drift']:
            tail = '；另有 %d 条已登记豁免的受控修改（database/migration-exemptions.json）' % len(r['exempt_drift'])
        known_n = sum(1 for x in r['pending'] if x.get('known'))
        unknown_n = len(r['pending']) - known_n
        pend = ''
        if r['pending']:
            pend = '；pending %d 条，其中 %d 条为冻结清单登记的 known-pending（设计如此）' % (
                len(r['pending']), known_n)
            if unknown_n:
                pend += '，**%d 条未登记**（需判断是否该补投）' % unknown_n
        print('\n[GATE] PASS: 迁移基线一致（无重复版本、无未登记 checksum 漂移%s%s）'
              % (tail, pend), file=sys.stderr)


if __name__ == '__main__':
    main()
