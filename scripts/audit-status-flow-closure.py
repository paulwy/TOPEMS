#!/usr/bin/env python3
"""判断「流转边推出来的值集」是不是闭合的——闭了就能当闸门，没闭就只是个猜测。

为什么需要这一步
----------------
S 段那 11 列的值集是从 SQL 里抽的迁移边（`UPDATE ... SET status='x' WHERE status='y'`），
比「前端配色表」硬，但只覆盖被迁移过的值。真正的问题是：代码里还可能存在
只被 INSERT 一次、或只被 WHERE 比较、但从不出现在 SET 里的值。那些值一旦漏掉，
约束上线就拦住它们。

判据很直接：把所有对该列的等值字面量（`col = 'x'`，且上下文提到该表）都捞出来，
如果全部落在「迁移边值集 ∪ INSERT 值 ∪ 读值」里，说明集合闭合，可以当候选；
漏了任何一个是 `leak`，列出位置——这种列加约束就是给自己埋雷。

用法
----
  python3 scripts/audit-status-flow-closure.py --write
  python3 scripts/audit-status-flow-closure.py --check
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FLOW = ROOT / 'docs/database/status-flow-design-2026-11-30.json'
EVIDENCE = ROOT / 'docs/database/status-evidence-2026-11-30.json'
OUT_JSON = ROOT / 'docs/database/status-flow-closure-2026-11-30.json'
OUT_MD = ROOT / 'docs/database/status-flow-closure-2026-11-30.md'

# 历史残留 `plugin_*` schema → 真身服务 schema 的显式白名单归一（与 evidence/dead-column 同口径）。
# 只列已核实真身的映射；规则推导可能误伤 plugin_code / plugin_crm 等其他 plugin_ 前缀。
SCHEMA_ALIAS = {'plugin_finance': 'finance', 'plugin_wms': 'wms', 'plugin_mes': 'mes'}


def resolve_schema(schema: str) -> str:
    """归一到真身服务 schema；未登记的旧 schema 原样返回。"""
    return SCHEMA_ALIAS.get(schema, schema)

LIT = re.compile(r"\b([a-z_]+)\s*=\s*'([a-z][a-z0-9_]*)'")

STMT_START = re.compile(r"\b(SELECT|UPDATE|INSERT\s+INTO|DELETE\s+FROM)\b", re.I)
KW = re.compile(r"\b(SET|VALUES|WHERE|AND|OR|HAVING|ON|CHECK)\b", re.I)


def _stmt_ctx(src: str, pos: int) -> str:
    """从最近的 SQL 语句开头到命中位置。

    原先用固定 900 字符窗口判“上下文提到该表”，同一函数里先后查两张表时会串味：
    `qa_lims_instrument_data` 的扫描把后面 `qa_lims_collection_tasks` 的
    `status = 'active'` 算成了它的泄漏。按语句截断后，归属只认本条 SQL。
    """
    head = src[max(0, pos - 4000):pos]
    start = 0
    for m in STMT_START.finditer(head):
        start = m.start()
    return head[start:] + src[pos:pos + 200]


def _lit_kind(src: str, pos: int) -> str:
    """这条 `列 = '值'` 是写还是读：看前面最近的那个 SQL 关键字。

    SET / VALUES 之后是写；WHERE / AND / OR / HAVING / ON / CHECK 之后是读。
    原实现一律记成 `writes`，于是 `WHERE status = 'calibration'` 这种统计口径的
    读取被当成“写了集合外的值”，凭空制造泄漏。
    """
    last = ''
    for m in KW.finditer(src[max(0, pos - 300):pos]):
        last = m.group(1).upper()
    return 'write' if last in ('SET', 'VALUES') else 'read'


ENUM_SQL = (
    "select c.table_schema||'.'||c.table_name||'.'||c.column_name||'|'||t.typname||'|'||"
    "string_agg(e.enumlabel,',' order by e.enumsortorder) "
    "from information_schema.columns c "
    "join pg_namespace n on n.nspname=c.table_schema "
    "join pg_type t on t.typtype='e' and t.typnamespace=n.oid "
    " and (t.typname = c.table_name||'_'||c.column_name "
    "   or t.typname = rtrim(c.table_name,'s')||'_'||c.column_name "
    "   or t.typname = c.column_name) "
    "join pg_enum e on e.enumtypid=t.oid "
    "where c.column_name like '%status%' and c.data_type in ('character varying','text') "
    "group by c.table_schema, c.table_name, c.column_name, t.typname")


def _dsn() -> str:
    # 2026-12-12：原来三处写死 `-d topems_prod` 且不看返回码。连不上 -> stdout 为空 ->
    # existing_tables() 空集 -> 所有列判成「表已整表归档」-> `--write` 把闭合产物清成
    # 0 列，`--check` 则恒红。断库必须炸掉，不能变成静默的错误结论。
    return os.environ.get('TOPEMS_DSN') or os.environ.get('DATABASE_URL') or 'topems_prod'


def _psql(sql: str) -> str:
    r = subprocess.run(['psql', _dsn(), '-tAc', sql],
                       capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f'psql 失败（{_dsn()}）：{r.stderr.strip()}\n{sql}')
    return r.stdout


def existing_tables() -> set[str]:
    """现役表集合。整表已归档（`_deprecated_*`）之后，列级闭合审计没有对象可扫。"""
    return {l.strip() for l in _psql(
        "select n.nspname||'.'||c.relname from pg_class c "
        "join pg_namespace n on n.oid=c.relnamespace where c.relkind in ('r','p')"
    ).splitlines() if l.strip()}


def pg_enums() -> dict[str, dict]:
    """列上有同义 PG enum 的，直接拿枚举标签当值集。

    `bi.reports.status` 的写入是 `COALESCE($3::bi.report_status::text, status)`，
    静态扫描只能看到 tests 里的 draft/published，于是被判成「值集只来自测试」——
    可库里 `bi.report_status` 明明是六值枚举，写入端还强制过类型转换。
    """
    out = {}
    for line in _psql(ENUM_SQL).splitlines():
        if not line.strip():
            continue
        key, typ, labels = line.split('|')
        out[key] = {'type': typ, 'values': labels.split(',')}
    return out


def indirect(col: str) -> re.Pattern:
    """`SET col = $1` / `SET col = var`：值在运行期才定，静态闭合证不了。

    analytics_datasources 就是这种：探测失败写 `error`，而 `error` 不是字面量，
    只在 `let new_status = if ok {"active"} else {"error"}` 里出现。闭合审计看不见它，
    如果按「闭合」签下去，第一次探测失败就撞约束。
    """
    return re.compile(rf"\bSET\s+{re.escape(col)}\s*=\s*(?:\$|[:@]?\w)")


def rel(p: Path) -> str:
    return str(p.relative_to(ROOT))


def read(p: Path) -> str:
    return p.read_text(encoding='utf-8', errors='ignore')


def walk_rs(base: Path):
    for dirpath, _, names in os.walk(base):
        if '/target' in dirpath or '/.git' in dirpath:
            continue
        for n in names:
            if n.endswith('.rs'):
                yield Path(dirpath) / n


def owners(pairs: set[tuple[str, str]]) -> dict[str, str]:
    """按「哪个服务目录里真的引用了这张表」定 owner，`schema.table` 全名权重更高。

    不用 evidence 记录的 owner，也不按 schema 投票——两者都会串：
    `bi.reports` 与 `hrm.reports` 同名；`core` schema 只有 3 条证据，
    众数落到 ai，而 plugin_instances 的真身在 unified-core / plugin-registry。
    只按裸表名也会串（`reports` 在 finance 也有一张），所以全名命中记 10 分。
    """
    if not pairs:
        return {}
    # 全名线索同时登记旧 schema 名与真身名，命中真身名归回旧 key（生成物 key 保留旧名）。
    full_names: dict[str, str] = {}
    for s, t in pairs:
        old = f'{s}.{t}'
        full_names[old] = old
        real = resolve_schema(s)
        if real != s:
            full_names[f'{real}.{t}'] = old
    full = re.compile(r'\b(' + '|'.join(sorted(re.escape(k) for k in full_names)) + r')\b')
    bare = re.compile(r'\b(' + '|'.join(sorted({re.escape(t) for _, t in pairs})) + r')\b')
    score: dict[str, dict[str, int]] = {}
    for p in walk_rs(ROOT / 'svc'):
        svc = p.relative_to(ROOT / 'svc').parts[0]
        src = read(p)
        for m in full.finditer(src):
            old = full_names[m.group(1)]
            score.setdefault(old, {}).setdefault(svc, 0)
            score[old][svc] += 10
        for m in bare.finditer(src):
            score.setdefault(m.group(1), {}).setdefault(svc, 0)
            score[m.group(1)][svc] += 1
    out = {}
    for s, t in pairs:
        full_sc = score.get(f'{s}.{t}', {})
        if full_sc:
            # 全名出现过的服务就是真身，别再叠裸表名——裸名会被同名表带偏
            out[f'{s}.{t}'] = max(full_sc, key=full_sc.get)
            continue
        bare_sc = score.get(t, {})
        if len(bare_sc) == 1:
            out[f'{s}.{t}'] = next(iter(bare_sc))
        # 裸名命中多个服务且没有全名线索：归属不明，留空让报告说出来
    return out


def candidates() -> list[dict]:
    d = json.loads(FLOW.read_text(encoding='utf-8'))
    enums = pg_enums()
    tables = existing_tables()
    rows = []
    archived: list[str] = []
    for c in d.get('columns', []):
        allowed: set[str] = set(c.get('values') or [])
        allowed |= set(c.get('insert_values') or [])
        allowed |= set(c.get('read_values') or [])
        for e in c.get('edges') or []:
            for side in ('from', 'to'):
                v = e.get(side)
                # '*' 表示「任意前置状态」，不是值
                if isinstance(v, str) and v and v != '*':
                    allowed.add(v)
        if len(allowed) < 2:
            continue
        schema, table, column = c['key'].split('.')
        if f'{schema}.{table}' not in tables:
            archived.append(c['key'])
            continue
        edges = c.get('edges') or []
        en = enums.get(c['key'])
        if en:
            allowed |= set(en['values'])
        rows.append({'key': c['key'], 'schema': schema, 'table': table,
                     'column': column, 'allowed': sorted(allowed), 'enum': en,
                     # 值集若全部来自 tests/，那只是测试断言用的字面量，不代表生产写什么
                     'test_only': bool(edges) and all('/tests/' in (e.get('where') or '') for e in edges)})
    own = owners({(r['schema'], r['table']) for r in rows})
    for r in rows:
        r['owner'] = own.get(f"{r['schema']}.{r['table']}", '')
    if archived:
        print(f'[flow-closure] 跳过 {len(archived)} 列（表已整表归档）：'
              f'{", ".join(archived)}', file=sys.stderr)
    return rows


def scan(item: dict, src_cache: dict[str, list[tuple[str, str]]]) -> tuple[list[str], list[str]]:
    """(生产泄漏, 测试泄漏)。生产泄漏是真缺陷；测试里的字面量只是用例数据。"""
    owner = item['owner']
    if not owner:
        return ['<owner 未知，跳过扫描>'], [], [], []
    if owner not in src_cache:
        base = ROOT / 'svc' / owner
        src_cache[owner] = [(rel(p), read(p)) for p in walk_rs(base)] if base.is_dir() else []
    prod, test, ind, reads = [], [], [], []
    pat_ind = indirect(item['column'])
    seen: set[str] = set()
    for path, src in src_cache[owner]:
        is_test = '/tests/' in path or path.endswith('_test.rs')
        for m in pat_ind.finditer(src):
            ctx = src[max(0, m.start() - 900):m.start() + 200]
            if not re.search(rf"\b{re.escape(item['table'])}\b", ctx):
                continue
            line = src[:m.start()].count('\n') + 1
            ind.append(f'{path}:{line} SET {item["column"]} = <运行期值>')
            break
        for m in LIT.finditer(src):
            if m.group(1) != item['column']:
                continue
            ctx = _stmt_ctx(src, m.start())
            if not re.search(rf"\b{re.escape(item['table'])}\b", ctx):
                continue
            v = m.group(2)
            if v in item['allowed']:
                continue
            line = src[:m.start()].count('\n') + 1
            if _lit_kind(src, m.start()) == 'read':
                # 读值不是泄漏：按口径「迁移边 ∪ INSERT 值 ∪ 读值」，读到的值本就合法。
                hit = f'{path}:{line} reads {v}'
                if hit not in reads:
                    reads.append(hit)
                continue
            hit = f'{path}:{line} writes {v}'
            if v in seen:
                continue
            seen.add(v)
            (test if is_test else prod).append(hit)
    return prod, test, ind, reads


def build() -> tuple[list[dict], str]:
    cache: dict[str, list[tuple[str, str]]] = {}
    rows = []
    for it in candidates():
        prod, test, ind, reads = scan(it, cache)
        rows.append({**it, 'prod_leak': prod, 'test_leak': test, 'indirect': ind, 'reads': reads,
                     # 有 enum 兜底的列不算「值集只来自测试」：值域是库类型定的，
                     # 流转边只是它的子集。
                     #
                     # reads（读越界）也要参与闭合判定：`WHERE status = 'calibration'`
                     # 不进写集不代表这个值不存在，恰恰说明写集推得比真实值域窄——
                     # 拿这种集合当闸门，签下去就会拒绝合法写入
                     # （lims.qa_lab_instruments.status 就是这么被误判成闭合的）。
                     'closed': (not it['test_only'] or bool(it.get('enum')))
                               and not prod and not ind and not reads})
    closed = [r for r in rows if r['closed']]
    enum_covered = [r for r in rows if r['closed'] and r['test_only'] and r.get('enum')]
    test_only = [r for r in rows if r['test_only'] and not r['closed']]
    mid = [r for r in rows if r['indirect'] and not r['test_only'] and not r['prod_leak']]
    read_gap = [r for r in rows if r['reads'] and not r['closed'] and not r['test_only'] and not r['indirect']]
    leaky = [r for r in rows if not r['closed'] and not r['test_only'] and not r['indirect']
             and not r['reads']]
    L = ['# 流转边值集闭合性（2026-11-30）', '',
         f'对 `status-flow-design` 里有值集的 {len(rows)} 列，扫一遍该服务内所有 '
         '`列 = \'字面量\'`（上下文须提到表名），检查是否全部落在迁移边值集内。'
         '生产代码与 `tests/` 分开算——测试里的字面量只是用例数据，不能当值域证据。', '',
         f'- 闭合 **{len(closed) - len(enum_covered)} 列**：生产代码里出现的每个值都在集合里，且值集不是纯测试来的，可当闸门用',
         f'- 枚举兜底 **{len(enum_covered)} 列**：流转边只有测试值，但列上有同义 PG enum，值域由类型定',
         f'- 值集只来自测试 **{len(test_only)} 列**：集合本身不可信，先别签',
         f'- 生产泄漏 **{len(leaky)} 列**：生产代码在用集合外的值，签下去就是拒绝合法写入',
         f'- 读值越界 **{len(read_gap)} 列**：只有 `WHERE 列 = \'x\'` 读到集合外的值，'
         '说明写集推得比真实值域窄，同样不能当闸门',
         f'- 有参数化写入口 **{len(mid)} 列**：值在运行期才定（`SET col = $1`），闭合证不了',
         f"- 只读过滤值 **{sum(len(r.get('reads') or []) for r in rows)} 处**："
         "`WHERE 列 = 'x'` 是读不是写，不算泄漏", '',
         '## 闭合（可进候选）', '',
         '| 列 | 值集 | 依据服务 | 测试里出现集合外值 |', '| --- | --- | --- | --- |']
    for r in closed:
        if r in enum_covered:      # 值域靠 enum 定，另立一节，不在流转边闭合里重报
            continue
        extra = '、'.join(f'`{x.split(" writes ")[-1]}`' for x in r['test_leak']) or '—'
        L.append(f"| `{r['key']}` | {', '.join(f'`{v}`' for v in r['allowed'])} | `{r['owner']}` | {extra} |")
    L.append('')
    if enum_covered:
        L += ['## 枚举兜底（值域由 PG enum 定，不靠流转边）', '',
              '这几列的流转边全抽自 `tests/`，单看流转边不可信；但列上有同义的 PG enum 类型，'
              '写入端还做过 `::<enum>::text` 转换 —— 值域在库里有定义，比任何静态扫描权威。', '',
              '| 列 | 枚举类型 | 值集 |', '| --- | --- | --- |']
        for r in enum_covered:
            L.append(f"| `{r['key']}` | `{r['enum']['type']}` | {', '.join(f'`{v}`' for v in r['enum']['values'])} |")
        L.append('')
    if test_only:
        L += ['## 值集只来自测试（不可信）', '',
              '流转边全部抽自 `tests/`，说明这几个值只是用例里写过的，不代表生产口径。'
              '这里没有「泄漏」可言——集合本身就没依据。', '',
              '| 列 | 测试里抽到的值集 | 依据服务 | 生产代码里实际出现的值 |',
              '| --- | --- | --- | --- |']
        for r in test_only:
            prod_vals = '、'.join(f'`{x.split(" writes ")[-1]}`' for x in r['prod_leak']) or '—'
            L.append(f"| `{r['key']}` | {', '.join(f'`{v}`' for v in r['allowed'])} | `{r['owner']}` | {prod_vals} |")
        L.append('')
    if read_gap:
        L += ['## 读值越界（写集偏窄，不能当闸门）', '',
              '这些列的写入值都落在集合内，但生产代码有 `WHERE 列 = \'x\'` 读到了集合外的值。'
              '读不需要通过 CHECK，所以运行时不会报错——可一旦把写集当 CHECK 签下去，'
              '界面按这些值过滤就再也查不到数据。先把读值并进值集，再谈闭合。', '',
              '| 列 | 现有写集 | 读到的集合外值 |', '| --- | --- | --- |']
        for r in read_gap:
            L.append(f"| `{r['key']}` | {', '.join(f'`{v}`' for v in r['allowed'])} | "
                     + '<br>'.join(f'`{x.split(" reads ")[-1]}`' for x in r['reads']) + ' |')
        L.append('')
    if leaky:
        L += ['## 生产泄漏（先定这些值去留）', '',
              '| 列 | 已有值集 | 生产代码里的值 |', '| --- | --- | --- |']
        for r in leaky:
            L.append(f"| `{r['key']}` | {', '.join(f'`{v}`' for v in r['allowed'])} | "
                     + '<br>'.join(f'`{x}`' for x in r['prod_leak']) + ' |')
        L.append('')
    if mid:
        L += ['## 有参数化写入口（闭合不可证）', '',
              '这些列的写入是 `SET col = $1`，静态扫不到实际值。同表若有 `let x = if .. {"a"} else {"b"}`'
              ' 这类分支，实际可能写入集合外的值——`bi.analytics_datasources` 的 `error` 就是这么漏的。', '',
              '| 列 | 已知值集 | 参数化写入 |', '| --- | --- | --- |']
        for r in mid:
            L.append(f"| `{r['key']}` | {', '.join(f'`{v}`' for v in r['allowed'])} | "
                     + '<br>'.join(f'`{x}`' for x in r['indirect'][:3]) + ' |')
        L += ['', '**这 2 列的实参都直接来自请求体，不是内部分支**，所以不是「再扫一遍」能定的：',
              '',
              '- `bi.analytics_datasources`：INSERT 走 `req.status.unwrap_or("inactive")`'
              '（`datasource.rs:383`），探测更新走 `if ok {"active"} else {"error"}`；'
              '外部传什么都进库。',
              '- `core.core_plugin_instances`：心跳 `SET runtime_status = $2` 绑 `&req.status`'
              '（`runtime.rs:271`），平台级接口、无租户上下文，同样原样落库。',
              '',
              '动作顺序反了：这 2 列要先在代码里加**入参白名单**（枚举或 `match` 校验），'
              '再谈约束——先加约束是把一个裸奔接口的脏值变成 500。', '']
    L += ['## 复跑', '', '```bash',
          'python3 scripts/audit-status-flow-closure.py --write',
          'python3 scripts/audit-status-flow-closure.py --check', '```', '']
    return rows, '\n'.join(L)


UNIT_CASES = [
    # (源码, 期望列, 期望值, 期望类别)
    ("UPDATE t SET status = 'a' WHERE id = 1", 'status', 'a', 'write'),
    ("SELECT count(*) FROM t WHERE status = 'b'", 'status', 'b', 'read'),
    ("SELECT 1 FROM t WHERE a = 1 AND status = 'c'", 'status', 'c', 'read'),
    ("UPDATE t SET a = 1, status = 'e'", 'status', 'e', 'write'),
]


def _unit_cases() -> bool:
    """把刚修的两个判定钉住：读写分类、按语句归属。

    这两个函数此前没有断言，`where 当写` 的 bug 是靠人眼看报告发现的。
    """
    ok = True
    for src, col, val, want in UNIT_CASES:
        hit = None
        for m in LIT.finditer(src):
            if m.group(1) == col and m.group(2) == val:
                hit = m.start()
                break
        if hit is None:
            print(f'  ✗ 用例没抓到位：{src!r}', file=sys.stderr)
            ok = False
            continue
        got = _lit_kind(src, hit)
        if got != want:
            print(f'  ✗ {src!r} → {got}（期望 {want}）', file=sys.stderr)
            ok = False

    # 注：LIT 只匹配 `列 = '值'`，INSERT 的 `(col) VALUES ('x')` 不在其内——
    # INSERT 值集由 candidates() 从迁移文件单独抽，不走这条扫描。

    # 串味：同一函数两条语句，第二条的归属不能把第一张表带上
    src = ("sqlx::query(\"SELECT * FROM a WHERE status = 'x'\");"
           "sqlx::query(\"SELECT * FROM b WHERE status = 'active'\");")
    pos = src.rindex("'active'")
    ctx = _stmt_ctx(src, pos)
    if 'FROM b' not in ctx or 'FROM a' in ctx:
        print(f'  ✗ 语句归属串味：ctx={ctx[:80]!r}', file=sys.stderr)
        ok = False
    return ok


def selftest() -> int:
    """双分支反证：真报告应同步（绿），报告被改一个字节应判红。

    只改临时副本（`--json-path`），真实生成物一个字节都不动——
    反证不能变成对受保护产物的写操作。
    """
    import tempfile

    if not _unit_cases():
        print('[selftest] 判定函数用例失败（读写分类 / 语句归属）')
        return 1

    # Gate ST 的 CI job 不带 Postgres；没有库时 `--check` 拿不到 enum 值集，
    # 同步分支必然红，属于环境缺失而不是判据失灵。显式 SKIP，避免把「没库」
    # 误报成「自证失败」。
    #
    # 2026-12-22：机器上连 psql 客户端都没有时，subprocess.run 抛
    # FileNotFoundError 而不是返回非零——SKIP 分支根本没走到，整条自证以 traceback
    # 收场（Gate ST 在 main 上常驻红就是这么来的）。客户端缺失等价于「无库可用」，
    # 归到同一个 SKIP。
    try:
        probe = subprocess.run(['psql', '-d', 'topems_prod', '-tAc', 'select 1'],
                               capture_output=True, text=True)
    except (FileNotFoundError, OSError) as exc:
        print(f'[selftest] SKIP：本机没有可用的 psql 客户端（{exc.__class__.__name__}），'
              '按无库口径跳过同步分支')
        return 0
    if probe.returncode != 0:
        print('[selftest] SKIP：本机无 topems_prod 连接（Gate ST 无数据库服务）')
        return 0

    if not (OUT_JSON.exists() and OUT_MD.exists()):
        print('[selftest] 缺生成物，先 --write', file=sys.stderr)
        return 1

    def run(json_path: str | None = None) -> subprocess.CompletedProcess:
        cmd = [sys.executable, __file__, '--check']
        if json_path:
            cmd += ['--json-path', json_path]
        return subprocess.run(cmd, capture_output=True, text=True)

    green = run()
    green_ok = green.returncode == 0

    raw = OUT_JSON.read_text(encoding='utf-8')
    tampered = raw.replace('"leak": 0', '"leak": 99', 1)
    if tampered == raw:  # 全闭合时没有 "leak": 0，换个稳定的字段改
        tampered = raw.replace('"closed": ', '"closed": 0, "probe_extra": ', 1)
    with tempfile.TemporaryDirectory() as tmp:
        bad = Path(tmp) / 'bad.json'
        bad.write_text(tampered, encoding='utf-8')
        red = run(str(bad))
    red_ok = red.returncode == 1 and '不同步' in (red.stdout + red.stderr)

    ok = green_ok and red_ok
    print(f'[selftest] 同步 rc={green.returncode}（期望 0）/ 篡改副本后 rc={red.returncode}'
          f'（期望 1）：{"双分支正确" if ok else "判据失灵"}')
    return 0 if ok else 1


FILE_LINE_RE = re.compile(r'(:)\d+(?= )')


def normalize_lines(text: str) -> str:
    """把 `svc/x.rs:1228 reads ...` 里的行号抹成占位，只留下「哪个文件、怎么读写的」。"""
    return FILE_LINE_RE.sub(r'\1<N>', text)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--write', action='store_true')
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--selftest', action='store_true', help='双分支反证（只改临时副本）')
    ap.add_argument('--json-path', help='--check 比对的 json 路径（自测用）')
    a = ap.parse_args()

    if a.selftest:
        return selftest()

    json_path = Path(a.json_path) if a.json_path else OUT_JSON

    rows, md = build()
    payload = json.dumps({'rows': rows,
                          'closed': sum(1 for r in rows if r['closed']),
                          'leak': sum(1 for r in rows if not r['closed'])},
                         ensure_ascii=False, indent=1) + '\n'
    if a.check:
        if not (json_path.exists() and OUT_MD.exists()):
            print('[flow-closure] FAIL 缺生成物，重跑 --write', file=sys.stderr)
            return 1
        # 行号只是给人指路的坐标：上面插了几行代码就整批 ±N，判据跟着红会让每个
        # 碰过 svc/** 的 PR 都去 amend 一次（2026-12-30 这里就卡住过一条主线）。比对时
        # 抹掉 `文件:行号` 里的行号，真变了（值集/写入点增减/闭合结论）才判红；
        # 行号本身由 --write 顺手刷准，不作为合入条件。
        same_json = normalize_lines(json_path.read_text(encoding='utf-8')) == normalize_lines(payload)
        same_md = normalize_lines(OUT_MD.read_text(encoding='utf-8')) == normalize_lines(md)
        if not (same_json and same_md):
            print('[flow-closure] FAIL 生成物与当前代码/流转设计不同步，重跑 --write', file=sys.stderr)
            return 1
        if json_path.read_text(encoding='utf-8') != payload or OUT_MD.read_text(encoding='utf-8') != md:
            print('[flow-closure] PASS（仅行号漂移，--write 可顺手刷准）')
            return 0
        print(f"[flow-closure] PASS {len(rows)} 列（闭合 {sum(1 for r in rows if r['closed'])}）")
        return 0
    if a.write:
        OUT_JSON.write_text(payload, encoding='utf-8')
        OUT_MD.write_text(md, encoding='utf-8')
        print(f"[flow-closure] 已写 {rel(OUT_JSON)} 与 {rel(OUT_MD)}"
              f"（{len(rows)} 列，闭合 {sum(1 for r in rows if r['closed'])}）")
    return 0


if __name__ == '__main__':
    sys.exit(main())
