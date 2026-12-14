#!/usr/bin/env python3
"""报告「写操作结果被丢弃」的存量位置（只读，不阻断门禁）。

`report-silent-db-default.py` 只覆盖「查询（fetch*）失败被 unwrap 成默认值」。
本脚本补另一类盲区：**写操作的结果根本没有被检查**。

判定口径（两类）：

  A. 结果丢弃的 SQL：`let _ = sqlx::query...`（含 `query!` / `query_as!` /
     `only_own_schema_query!`），无论读写 —— 语句失败时调用方一无所知。
  B. 写事务提交丢弃：`let _ = <expr>.commit()`，且同一函数体内出现过写语句
     （`INSERT` / `UPDATE` / `DELETE` / `MERGE` 大写关键字，或 `.execute(`）。
     只读函数里丢弃 commit 无实质影响，不计。

口径补充：跳过 `**/tests/**` 目录，以及文件内 `#[cfg(test)]` 模块区间 ——
测试清理与夹具里的丢弃不是线上 handler，统计只对生产代码计数。

用法：
  python3 scripts/ci/report-silent-write.py            # 打印汇总
  python3 scripts/ci/report-silent-write.py --write    # 同时写 docs/quality/silent-write-inventory.md
"""
import collections
import glob
import re
import sys

ROOTS = ['svc/**/*.rs', 'lib/**/*.rs']
FN_START = re.compile(r'^(?P<indent>[ ]*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+\w+')
DISCARD_SQL = re.compile(r'let\s+_\s*=\s*(?:sqlx::|only_own_schema_query!|sqlx::query)')
DISCARD_COMMIT = re.compile(r'let\s+_\s*=\s*[^;]*?\.commit\s*\(\s*\)')
WRITE_SQL = re.compile(r'\b(INSERT\s+INTO|UPDATE\s+[a-zA-Z0-9_."]+\s+SET|DELETE\s+FROM|MERGE\s+INTO)\b')
EXECUTE = re.compile(r'\.execute\s*\(')


def strip_code_lines(lines):
    """把字符串字面量、字符字面量与注释里的花括号屏蔽掉，供括号计数使用。

    不追求完整的 Rust 词法（raw string / 嵌套块注释按最常见形态处理），目标是
    让 `json!({...})`、SQL 文本里的括号不干扰函数区间判定。
    """
    out = []
    in_block = False
    for line in lines:
        res = []
        i = 0
        n = len(line)
        while i < n:
            if in_block:
                j = line.find('*/', i)
                if j < -1:
                    break
                if j == -1:
                    i = n
                    break
                in_block = False
                i = j + 2
                continue
            c = line[i]
            if c == '/' and i + 1 < n and line[i + 1] == '*':
                in_block = True
                i += 2
                continue
            if c == '/' and i + 1 < n and line[i + 1] == '/':
                break
            if c == '"' or (c == 'r' and i + 1 < n and line[i + 1] == '"'):
                if c == 'r':
                    i += 1
                i += 1
                while i < n:
                    if line[i] == '\\':
                        i += 2
                        continue
                    if line[i] == '"':
                        i += 1
                        break
                    i += 1
                res.append('"str"')
                continue
            if c == "'":
                res.append(' ')
                i += 1
                while i < n:
                    if line[i] == '\\':
                        i += 2
                        continue
                    if line[i] == "'":
                        i += 1
                        break
                    i += 1
                continue
            if c in '{}':
                res.append(c)
            else:
                res.append('_')
            i += 1
        out.append(''.join(res))
    return out


def functions(s):
    """按花括号配平返回 (start_line, end_line) 的函数区间（1-based，含端点）。"""
    lines = s.split('\n')
    masked = strip_code_lines(lines)
    spans = []
    i = 0
    while i < len(lines):
        m = FN_START.match(lines[i])
        if not m:
            i += 1
            continue
        depth = 0
        seen_open = False
        j = i
        while j < len(lines):
            for ch in masked[j]:
                if ch == '{':
                    depth += 1
                    seen_open = True
                elif ch == '}':
                    depth -= 1
            if seen_open and depth <= 0:
                break
            j += 1
        spans.append((i + 1, min(j + 1, len(lines))))
        i = j + 1
    return spans


def test_module_spans(s):
    """返回文件内 `#[cfg(test)]` mod 的花括号区间（1-based，含端点）。"""
    lines = s.split('\n')
    masked = strip_code_lines(lines)
    spans = []
    for i, line in enumerate(lines):
        if not re.match(r'\s*#\[cfg\(test\)\]', line):
            continue
        j = i + 1
        while j < len(lines) and not re.search(r'\bmod\s+\w+\s*\{', lines[j]):
            j += 1
        if j >= len(lines):
            continue
        depth = 0
        seen_open = False
        k = j
        while k < len(lines):
            for ch in masked[k]:
                if ch == '{':
                    depth += 1
                    seen_open = True
                elif ch == '}':
                    depth -= 1
            if seen_open and depth <= 0:
                break
            k += 1
        spans.append((j + 1, min(k + 1, len(lines))))
    return spans


def fn_of(spans, line):
    for a, b in spans:
        if a <= line <= b:
            return a
    return 0


def scan():
    rows = []
    for pattern in ROOTS:
        for f in sorted(glob.glob(pattern, recursive=True)):
            if '/tests/' in f:
                continue  # 集成测试断言用，不是线上 handler
            s = open(f).read()
            lines = s.split('\n')
            spans = functions(s)
            test_spans = test_module_spans(s)
            for idx, line in enumerate(lines, 1):
                if any(a <= idx <= b for a, b in test_spans):
                    continue
                if DISCARD_SQL.search(line):
                    kind = 'A_丢弃SQL结果'
                elif DISCARD_COMMIT.search(line):
                    a = fn_of(spans, idx)
                    body = '\n'.join(lines[a - 1:idx]) if a else line
                    if not (WRITE_SQL.search(body) or EXECUTE.search(body)):
                        continue
                    kind = 'B_写事务提交丢弃'
                else:
                    continue
                rows.append((f, idx, kind, ' '.join(line.strip().split())[:100]))
    return rows


def main():
    rows = scan()
    by_file = collections.Counter(r[0] for r in rows)
    kind_sql = sum(1 for r in rows if r[2].startswith('A'))
    kind_commit = sum(1 for r in rows if r[2].startswith('B'))
    total, files = len(rows), len(by_file)
    print(f'silent_write: {total} 处 / {files} 文件 '
          f'(丢弃SQL结果 {kind_sql} / 写事务提交丢弃 {kind_commit})')

    if '--write' not in sys.argv:
        for f, n in by_file.most_common(20):
            print(f'{n:5d}  {f}')
        return

    out = [
        '# 写操作静默存量清单',
        '',
        '由 `python3 scripts/ci/report-silent-write.py --write` 生成，勿手改。',
        '',
        '## 口径',
        '',
        '- A 类（丢弃 SQL 结果）：`let _ = sqlx::query...` —— 语句失败时调用方完全不知情；',
        '- B 类（写事务提交丢弃）：`let _ = <expr>.commit()`，且同一函数体内有写语句'
        '（`INSERT INTO` / `UPDATE ... SET` / `DELETE FROM` / `MERGE INTO` 或 `.execute(`）；',
        '- 只读函数里丢弃 commit 不计（回滚与提交对只读事务等价）；',
        '- 不区分主数据与附属记账，逐条处置时按 handler 语义判断；',
        '- 跳过 `**/tests/**` 与文件内 `#[cfg(test)]` 模块（测试清理不计入线上 handler 存量）。',
        '',
        f'## 现状：{total} 处 / {files} 个文件（A 类 {kind_sql}，B 类 {kind_commit}）',
        '',
        '处置口径：写操作失败必须让调用方看到（返回真实 5xx，或明确的降级标记 + `tracing::warn`）；'
        '绝不能「写失败照样回 200 成功」。',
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
        '## 明细（A 类）',
        '',
        '| 文件:行 | 语句 |',
        '|---|---|',
    ]
    for f, line, kind, txt in rows:
        if kind.startswith('A'):
            out.append(f'| `{f}:{line}` | `{txt}` |')
    out += [
        '',
        '## 明细（B 类）',
        '',
        '| 文件:行 | 语句 |',
        '|---|---|',
    ]
    for f, line, kind, txt in rows:
        if kind.startswith('B'):
            out.append(f'| `{f}:{line}` | `{txt}` |')
    out += [
        '',
        '## 分批建议',
        '',
        '1. 先修 B 类里写主数据的（新建/更新/删除/状态流转）：提交失败必须 5xx；',
        '2. 再修 A 类里的写语句（`INSERT` / `UPDATE` / `DELETE`）：失败必须 5xx；',
        '3. A 类里的一次性清理/审计写入可保留丢弃，但必须补 `tracing::warn`；',
        '4. 只读 SQL 的结果丢弃（如 `SELECT` 预热）应补充注释说明为何不关心结果。',
        '',
    ]
    open('docs/quality/silent-write-inventory.md', 'w').write('\n'.join(out))
    print('written docs/quality/silent-write-inventory.md')


main()
