#!/usr/bin/env python3
"""报告「DB 查询失败被静默归默认值」的存量位置（只读，不阻断门禁）。

判定口径：
  * 同一语句里出现 fetch_one / fetch_all / fetch_optional / query_scalar / query_as / fetch(，
    且 `.await` 之后直接 `.unwrap_or(...)` / `.unwrap_or_default(...)`；
  * 该 unwrap 表达式内没有任何 tracing:: 调用 —— 有日志的属有意降级，不计。

用法：
  python3 scripts/ci/report-silent-db-default.py            # 打印汇总
  python3 scripts/ci/report-silent-db-default.py --write    # 同时写 docs/quality/silent-db-default-inventory.md
"""
import collections
import glob
import re
import sys

ROOTS = ['svc/**/*.rs', 'lib/**/*.rs']
DB_CALL = re.compile(r'fetch_one|fetch_all|fetch_optional|query_scalar|query_as|fetch\(')
TARGET = re.compile(r'\.unwrap_or(?:_default)?\s*\(')


def close_paren(s, i):
    depth = 0
    while i < len(s):
        if s[i] == '(':
            depth += 1
        elif s[i] == ')':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return len(s) - 1


def scan():
    rows = []
    for pattern in ROOTS:
        for f in sorted(glob.glob(pattern, recursive=True)):
            s = open(f).read()
            for m in TARGET.finditer(s):
                # 上一段必须是 .await（允许中间无其它调用）
                pre = s[max(0, m.start() - 400):m.start()].rstrip()
                if not pre.endswith('.await'):
                    continue
                stmt_start = max(s.rfind('let ', 0, m.start()), s.rfind(';', 0, m.start()))
                stmt = s[stmt_start:m.start()]
                if not DB_CALL.search(stmt):
                    continue
                seg = s[m.start():close_paren(s, m.end() - 1) + 1]
                if 'tracing::' in seg:
                    continue
                line = s[:m.start()].count('\n') + 1
                var = ''
                vm = re.search(r'let\s+(?:mut\s+)?(\w+)', s[stmt_start:m.start()])
                if vm:
                    var = vm.group(1)
                rows.append((f, line, var, ' '.join(seg.split())[:80]))
    return rows


def main():
    rows = scan()
    by_file = collections.Counter(r[0] for r in rows)
    total, files = len(rows), len(by_file)
    print(f'silent_db_default: {total} 处 / {files} 文件')

    if '--write' not in sys.argv:
        for f, n in by_file.most_common(20):
            print(f'{n:5d}  {f}')
        return

    out = [
        '# DB 静默归默认值存量清单',
        '',
        '由 `python3 scripts/ci/report-silent-db-default.py --write` 生成，勿手改。',
        '',
        '## 口径',
        '',
        '- 命中：同一语句内是 DB 查询（`fetch_one` / `fetch_all` / `fetch_optional` / `query_scalar` / '
        '`query_as` / `fetch(`），`.await` 后直接 `.unwrap_or(...)` / `.unwrap_or_default(...)`；',
        '- 排除：unwrap 表达式内带 `tracing::` 的（属有意降级，至少留下日志）；',
        '- 未区分主数据与附属指标，逐条处置时按 handler 语义判断。',
        '',
        f'## 现状：{total} 处 / {files} 个文件',
        '',
        '处置口径：主数据（列表、详情、统计主值）失败必须返回真实 5xx，不允许按默认值假装成功；'
        '附属指标（趋势、排行、次要计数）若保留降级，必须留下 `tracing::warn` 并按「指标不可用」呈现，'
        '不能与真实的 0 混同。',
        '',
        '## 按文件分布（Top 40）',
        '',
        '| 处数 | 文件 |',
        '|---:|---|',
    ]
    for f, n in by_file.most_common(40):
        out.append(f'| {n} | `{f}` |')
    out += [
        '',
        '## 分批建议',
        '',
        '1. 统计/看板类接口（`*/analytics.rs`、`*stats.rs`、`dashboard_*`）：失败即 5xx，避免「没数据」误判；',
        '2. 列表接口的分页 `total`：失败即 5xx，避免页数与条目自相矛盾；',
        '3. 附属指标：保留降级但补 `tracing::warn` + 显式标记，逐步收敛。',
        '',
    ]
    open('docs/quality/silent-db-default-inventory.md', 'w').write('\n'.join(out))
    print('written docs/quality/silent-db-default-inventory.md')


main()
