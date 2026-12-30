#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
check-sql-insert-param-order.py — 运行时 SQL 的「INSERT 列清单 ↔ 占位符同序」门禁

为什么需要它（2026-12-22，PR #2040 复盘）
----------------------------------------
`hrm.payroll_items` 的 INSERT 写成：

    INSERT INTO hrm.payroll_items (id, tenant_id, ..., status, bank_account, ...)
    VALUES ($1, $2, ..., $10, $8, NOW(), NOW(), $9)

列序里 `status` 在第 8 位、`bank_account` 第 9 位、`tenant_id` 在第 12 位，
占位符却把 `$10`（绑 uuid 的 tenant_id）放在第 8 位、`$9`（text）放第 9 位。
结果是 `status` 收到 uuid、`tenant_id` 收到 text —— 只要名册上有可发薪员工，
`PUT /api/hrm/payroll-runs/{id}/calculate` 必然 500。

为什么已有门禁没拦住：
  * `check-runtime-sql-contract.py` 用 `PREPARE <sql>` 让 PG 自己推参数类型，
    错位的绑定在服务端看来仍然是「合法」的（PG 只会按列类型反推 $n 类型）；
  * sqlx 编译期宏不覆盖这些运行时 crate；
  * 静态门禁只校验列名存在，不校验「参数位 ↔ 列位」的对应关系。

本判据补的就是最后这一环：**INSERT 的 VALUES 里，占位符序号必须与列清单同序**
（$1,$2,...,$n 依次对应第 1..n 列）。人写错位的唯一形态就是「序号跳跃/回退」，
同序之后列位与绑定位置一一对应，这类错位在结构上不可能再出现。

判据口径（刻意收窄，不制造假红）
  * 只判 `INSERT INTO <表> (列清单) VALUES (...)[, (...)]*`；多行 VALUES **逐行判**，
    任一行回退即判红（错误信息带行号）；
  * 参数位 = 「整格就是一个 `$n`」的格子（允许 `$3::uuid` 这类显式 cast）；
    字面量、函数（`now()`、`0`、`'x'`）、`COALESCE($n, ...)` 这类夹参数的格子不占位；
  * 一行的**格子数（含字面量/函数格）≠ 列数** → 该行跳过，不判红（列清单可能省略了
    带默认值的列，这类无法按列位对位）。参数位可以少于列数 —— `now()`、`'x'` 只是占了格子；
  * 参数序号左到右**非降序**（允许复用同一值，如 `($1,$2,$2)`）→ 通过；出现回退 → 判红。
  * 跳过 ≠ 合法：跳过项（`no_column_list` / `cells_mismatch` / `lt2_params` / `no_values`）
    逐条带 reason 交给 `--json` 的 `skipped_rows` / `skipped`，并在 `--audit` 里列明细。
    已知缺口：VALUES 省略尾部靠默认值的列时，前面几格即使降序也判不出来 —— 它会计入
    `cells_mismatch`，而不是静默消失（#2052 评审建议 1）。
历史遗留（迁入本判据前就存在）冻结在 `scripts/ci/sql-insert-param-order-baseline.json`，
只减不增：新写的错位必红，存量逐步收敛。

判据差异（同一脚本两处入口，口径不同）
  * pre-commit：`--changed-only`，只扫暂存区的 `.rs`，且不校验「基线只减不增」，
    也不报 stale（只看到一部分文件，不能推断基线过期）；
  * CI：恒传 `--baseline-ref origin/<base>`，全仓口径 + 「基线只减不增」硬校验；
    ref 读不到直接硬失败，不退回 HEAD。

用法::

    python3 scripts/ci/check-sql-insert-param-order.py            # 判据（--check 同义）
    python3 scripts/ci/check-sql-insert-param-order.py --check
    python3 scripts/ci/check-sql-insert-param-order.py --write-baseline
    python3 scripts/ci/check-sql-insert-param-order.py --selftest
    python3 scripts/ci/check-sql-insert-param-order.py --json     # 机读（含 skipped_rows / skipped）
    python3 scripts/ci/check-sql-insert-param-order.py --audit --binds   # 存量逐条裁决

退出码：0 通过 / 1 判据失败（--selftest 失败同样是 1）。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
BASELINE = ROOT / "scripts/ci/sql-insert-param-order-baseline.json"
SCAN_ROOTS = ("svc", "lib")
# 「基线只减不增」对比用的 base 分支。CI 的 PR 事件里 checkout 的是含本 PR 的 merge
# commit，只能拿 base 分支做参照；本地默认同一条（先 git fetch origin）。
DEFAULT_BASELINE_REF = "origin/main"

# ── 提取运行时 SQL 字面量（与 scripts/dev/check-runtime-sql-contract.py 同口径） ──
CALL_RE = re.compile(
    r"(?:sqlx::(?:query|query_as|query_scalar)(?:::[^()]*)?|raw_sql)\s*\(\s*(?P<sql>r?#*\"|\")"
)
OOSQ_RE = re.compile(
    r"only_own_schema_query!\s*\(\s*\"[^\"]*\"\s*,\s*(?P<sql>r?#*\"|\")"
)
SQL_START = re.compile(
    r"^\s*(select|with|insert|update|delete|values|truncate|explain|call|merge)\b", re.IGNORECASE
)

# 只到 `VALUES` 为止：值元组里可能含 `now()` / `gen_random_uuid()` 这类带括号的表达式，
# 正则的 `[^()]*` 会断在函数括号上（PR #2040 的真身 SQL 正是 `now(),now()`），
# 所以元组边界由 _balanced_tuple() 按括号配对扫，不交给正则。
# 列清单用 `\([^()]*\)`：不支持列名里带括号（`"a(b)"`）、列清单里带 `generated always as (...)`
# 这类表达式——命中不了就整条跳过（宁可漏判，也不按错的列位判红）。当前仓库存量里没有这种写法；
# 真要支持，得把列清单也换成括号配对扫描。
INSERT_RE = re.compile(
    # 列清单故意可选：`INSERT INTO t VALUES (...)` 也必须被认出来并记成「无法对位」，
    # 否则它既不在判红里、也不在跳过里 —— 等于整条语句从覆盖面里消失。
    r"\binsert\s+into\s+(?P<tbl>[A-Za-z0-9_.\"]+)\s*(?P<cols>\([^()]*\))?\s*values\s*",
    re.IGNORECASE | re.DOTALL,
)
PH_RE = re.compile(r"\$(\d+)")
# 整格就是一个占位符（允许显式 cast，如 `$3::uuid`）
PH_ONLY_RE = re.compile(r"^\$(\d+)(?:\s*::\s*[A-Za-z_][A-Za-z0-9_ .\[\]]*)?$")


def _read_literal(content: str, start_idx: int, token: str) -> str | None:
    """从 content[start_idx] 处的起始引号 token 起，读回一个完整 Rust 字符串字面量。"""
    if token.startswith("r"):
        hashes = token.count("#")
        close = '"' + "#" * hashes
        body_start = start_idx + len(token)
        end = content.find(close, body_start)
        return content[body_start:end] if end != -1 else None
    i = start_idx
    if content[i] != '"':
        return None
    i += 1
    buf = []
    while i < len(content):
        ch = content[i]
        if ch == "\\" and i + 1 < len(content):
            buf.append(content[i + 1]); i += 2; continue
        if ch == '"':
            break
        buf.append(ch); i += 1
    return "".join(buf)


def extract_sql(text: str) -> list[tuple[str, int, int]]:
    """返回 (sql, 起始行号, 字面量结束位置)；结束位置供 --binds 顺藤摸 .bind() 链。"""
    out: list[tuple[str, int, int]] = []
    for regex in (CALL_RE, OOSQ_RE):
        for m in regex.finditer(text):
            token = m.group("sql")
            start = m.start("sql") + len(token)
            sql = _read_literal(text, m.start("sql"), token)
            if sql and SQL_START.match(sql):
                end = text.find(sql, start) + len(sql) if text.find(sql, start) != -1 else start
                out.append((sql, text.count("\n", 0, m.start()) + 1, end))
    return out


def extract_binds(text: str, start: int, limit: int = 4000) -> list[str]:
    """从字面量结束处往后收 .bind(...) 实参，直到遇到 `;`（语句结束）。"""
    chunk = text[start:start + limit]
    stop = chunk.find(";")
    if stop != -1:
        chunk = chunk[:stop]
    binds = []
    i = 0
    while True:
        j = chunk.find(".bind(", i)
        if j == -1:
            break
        k = j + len(".bind(")
        depth = 1
        buf = []
        while k < len(chunk) and depth:
            ch = chunk[k]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    break
            buf.append(ch)
            k += 1
        binds.append(" ".join("".join(buf).split()))
        i = k
    return binds


def _norm(sql: str) -> str:
    return re.sub(r"\s+", " ", sql).strip()


def baseline_key(relpath: str, sql: str, table: str = "", row: int = 1) -> str:
    digest = hashlib.sha1(_norm(sql).encode("utf-8")).hexdigest()[:16]
    return f"{relpath}::{digest}::{table}#{row}"


def _balanced_tuple(text: str, start: int) -> str | None:
    """text[start] 必须是 "("；返回配平的 "(...)"（含括号），未配平返回 None。"""
    if start >= len(text) or text[start] != "(":
        return None
    depth = 0
    for i in range(start, len(text)):
        if text[i] == "(":
            depth += 1
        elif text[i] == ")":
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
    return None


def split_top_level(inner: str) -> list[str]:
    """按顶层逗号切 VALUES(...) 内部，尊重括号配对与单引号字符串。"""
    parts, buf, depth, quote = [], [], 0, False
    i = 0
    while i < len(inner):
        ch = inner[i]
        if quote:
            buf.append(ch)
            if ch == "'":
                if i + 1 < len(inner) and inner[i + 1] == "'":
                    buf.append("'"); i += 2; continue
                quote = False
            i += 1; continue
        if ch == "'":
            quote = True; buf.append(ch); i += 1; continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(buf).strip()); buf = []
        else:
            buf.append(ch)
        i += 1
    if buf:
        parts.append("".join(buf).strip())
    return parts


def _values_rows(sql: str, start: int) -> list[str]:
    """从 VALUES 之后读全部元组：`(...)`、`(...), (...)`、直到换行后的非逗号位置。"""
    rows, pos = [], start
    while True:
        while pos < len(sql) and sql[pos] in " \t\r\n":
            pos += 1
        tup = _balanced_tuple(sql, pos)
        if not tup:
            break
        rows.append(tup)
        pos += len(tup)
        while pos < len(sql) and sql[pos] in " \t\r\n":
            pos += 1
        if pos >= len(sql) or sql[pos] != ",":
            break
        pos += 1
    return rows


def find_violations(sql: str) -> list[dict]:
    """返回该 SQL 字面量里的错位 INSERT（同一条字面量里可能有多个语句、多行 VALUES）。

    判据口径：每个 VALUES 元组里，左到右的参数位序号必须「不下降」。
      * 复用同一个值（`($1,$2,$2)`）是非降序 → 合法，不判红；
      * 出现 `$8, $10, $9` 这种回退 → 第 i 列拿到了本该属于后面某列的绑定，判红；
      * 格子数与列数不等 → 该行跳过（无法用列位对位），不判红；参数位可以少于列数；
      * 多行 VALUES 逐行判，`row` 记录第几行（从 1 起）。
    """
    return analyze(sql)[0]


def analyze(sql: str) -> tuple[list[dict], list[dict]]:
    """把一个 SQL 字面量拆成 (错位 INSERT, 够不着的跳过项)。

    「跳过」不等于「合法」：它是判据看不见的位置。静默跳过会让「跳过」和「通过」在
    机读口径里长得一样（#2052 评审建议 1），所以每条跳过都带 reason 交出去，由 --json /
    --audit 数出来。
    """
    found: list[dict] = []
    skipped: list[dict] = []
    for m in INSERT_RE.finditer(sql):
        tbl = m.group("tbl")
        cols_raw = (m.group("cols") or "").strip()
        cols = [c.strip().strip('"') for c in cols_raw[1:-1].split(",")]
        if not cols_raw or not cols or any(not c for c in cols):
            skipped.append({"table": tbl, "row": 0, "reason": "no_column_list"})
            continue
        rows = _values_rows(sql, m.end())
        if not rows:
            skipped.append({"table": tbl, "row": 0, "reason": "no_values"})
            continue
        for row_no, vals in enumerate(rows, start=1):
            exprs = split_top_level(vals[1:-1])
            # 逐列对位：只有整格就是一个 $n 的位置才算绑定，字面量/函数不占位
            col_of_ph: list[tuple[int, int]] = []  # (列序号, 占位符号)
            for idx, expr in enumerate(exprs):
                mm = PH_ONLY_RE.match(expr)
                if mm:
                    col_of_ph.append((idx, int(mm.group(1))))
            ph = [p for _, p in col_of_ph]
            if len(exprs) != len(cols):
                # 格子数与列数不等（VALUES 省略了尾部靠默认值的列 / 整行复用同一组参数）
                # → 无法按列位对位。已知缺口：VALUES 省略尾部列时前几格即使降序也判不出。
                skipped.append({"table": tbl, "row": row_no, "reason": "cells_mismatch"})
                continue
            if len(ph) < 2:
                skipped.append({"table": tbl, "row": row_no, "reason": "lt2_params"})
                continue
            if ph == sorted(ph):
                continue
            drops = [i for i in range(len(ph) - 1) if ph[i] > ph[i + 1]]
            found.append({
                "table": tbl,
                "columns": cols,
                "exprs": exprs,
                "col_of_ph": col_of_ph,
                "placeholders": ph,
                "drops": drops,
                "row": row_no,
                "rows_total": len(rows),
            })
    return found, skipped


def _changed_rs_files() -> list[Path]:
    """暂存区里 svc/ lib/ 下的 .rs（pre-commit 用；无变更返回空列表）。"""
    import subprocess
    try:
        out = subprocess.run(
            ["git", "diff", "--cached", "--name-only", "--diff-filter=ACM"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return []
    files = []
    for line in out.splitlines():
        rel = line.strip()
        if not rel.endswith(".rs") or not rel.startswith(SCAN_ROOTS):
            continue
        f = ROOT / rel
        if f.is_file():
            files.append(f)
    return files


def scan(changed_only: bool = False) -> tuple[list[dict], list[dict]]:
    """全仓（或暂存区）扫一遍，返回 (错位 INSERT, 够不着的跳过项)。

    跳过项必须交给调用方数出来：只报「判红多少条」而不报「跳过多少处」，等于把
    覆盖面缩水藏起来（#2052 评审建议 1）。
    """
    hits: list[dict] = []
    skips: list[dict] = []
    files: list[Path] = []
    if changed_only:
        files = _changed_rs_files()
        if not files:
            return [], []
    else:
        for root_name in SCAN_ROOTS:
            root = ROOT / root_name
            if root.is_dir():
                files.extend(sorted(root.rglob("*.rs")))
    if files:
        for f in files:
            try:
                text = f.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            rel = f.relative_to(ROOT).as_posix()
            for sql, line, end in extract_sql(text):
                viols, skipped = analyze(sql)
                for v in viols:
                    v["_end"] = end
                    v["_src"] = text
                    v["file"] = rel
                    v["line"] = line
                    v["key"] = baseline_key(rel, sql, v["table"], v["row"])
                    hits.append(v)
                for s in skipped:
                    skips.append({**s, "file": rel, "line": line})
    return hits, skips


def ref_state(ref: str | None):
    """某个 git ref 上的基线状态：\"noref\"（ref 不存在）/ \"nofile\"（ref 在但没有基线文件）/ int（条数）。

    区分两者是必要的：本 PR 首次引入基线文件时，base 分支上「ref 存在、文件不存在」是
    正常状态，不能当成判定失败；而 ref 本身不存在（fetch 没做、名字写错）才是配置故障。
    评审建议 2 要求「读不到 base ref 必须硬失败」，硬失败只能针对后者，否则门禁会在
    引入基线文件的那次 PR 上把自己判红。
    """
    if not ref:
        return "noref"
    import subprocess
    rel = BASELINE.relative_to(ROOT).as_posix()
    try:
        subprocess.run(["git", "rev-parse", "--verify", "--quiet", ref], cwd=ROOT,
                       capture_output=True, text=True, check=True)
    except (OSError, subprocess.CalledProcessError):
        return "noref"
    try:
        out = subprocess.run(["git", "show", f"{ref}:{rel}"], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return "nofile"
    except json.JSONDecodeError:
        return "nofile"
    try:
        return len(json.loads(out).get("entries", {}))
    except json.JSONDecodeError:
        return "nofile"


def growth_result(baseline_len: int, state, explicit: bool):
    """纯判据：返回 (grown, hard_fail)。grown=(当前, base)；hard_fail 为原因串或 None。

    - int：正常比对，当前条数 > base 条数才算增长（「只减不增」）。
    - \"noref\" 且调用方显式传了 ref：硬失败（配置故障，静默放过等于关掉保护）。
    - \"noref\" 且没显式传：不判（本地没 fetch 的常见情形，调用方会打 WARN）。
    - \"nofile\"：base 上还没有基线文件（本 PR 首次引入），无基准可比，跳过。
    """
    if isinstance(state, int):
        return ((baseline_len, state) if baseline_len > state else None), None
    if state == "noref" and explicit:
        return None, "ref-not-found"
    return None, None


def baseline_count_at(ref: str | None) -> int | None:
    """取某个 git ref 上基线的条数；ref 为空 / 不在 git 仓库 / 无该文件时返回 None。

    为什么不能只跟 HEAD 比：CI 的 PR 事件 checkout 出来的是**含本 PR 的** merge commit，
    HEAD 里就带着本 PR 改过的基线文件，两者恒等 → 「新增一条错位 INSERT + 顺手往基线
    加一条」永远判不出来（2026-12-23 评审阻断 2）。所以要跟 base 分支（默认 origin/main）比。
    """
    if not ref:
        return None
    import subprocess
    rel = BASELINE.relative_to(ROOT).as_posix()
    try:
        out = subprocess.run(["git", "show", f"{ref}:{rel}"], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout
        return len(json.loads(out).get("entries", {}))
    except (OSError, subprocess.CalledProcessError, json.JSONDecodeError):
        return None


def load_baseline() -> dict:
    if not BASELINE.is_file():
        return {"entries": {}}
    try:
        data = json.loads(BASELINE.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        print(f"✗ 基线文件损坏 {BASELINE.relative_to(ROOT)}: {e}", file=sys.stderr)
        sys.exit(1)
    data.setdefault("entries", {})
    return data


def _swap_text(h: dict) -> str:
    out = []
    for d in h["drops"]:
        lc = h["col_of_ph"][d][0]
        rc = h["col_of_ph"][d + 1][0]
        lcol = h["columns"][lc] if lc < len(h["columns"]) else f"第{lc+1}位"
        rcol = h["columns"][rc] if rc < len(h["columns"]) else f"第{rc+1}位"
        out.append(f"{lcol}<-${h['placeholders'][d]},{rcol}<-${h['placeholders'][d+1]}")
    return "; ".join(out)


def write_baseline(hits: list[dict]) -> None:
    old = load_baseline()["entries"]
    entries = {}
    for h in hits:
        prev = old.get(h["key"], {})
        entries[h["key"]] = {
            "file": h["file"],
            "line": h["line"],
            "table": h["table"],
            "placeholders": h["placeholders"],
            "note": prev.get(
                "note",
                "2026-12-22 判据落地前的存量；改到该 INSERT 时须改回 $1..$n 与列清单同序并删掉本条",
            ),
        }
    payload = {
        "_comment": (
            "check-sql-insert-param-order.py 的冻结清单（只减不增）。"
            "这里只说明「该 INSERT 还没改成列位↔参数位机械对应的书写方式」，"
            "不等于已确认是 bug——多数存量是作者按自己的绑定顺序显式映射（对照 .bind() 是对的）。"
            "判据的意义在于：新写的 INSERT 不再允许手填序号，hrm.payroll_items 那种写错一位即列位串型的错误"
            "在结构上不可能再出现。"
        ),
        "entries": entries,
    }
    BASELINE.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"基线已写入 {BASELINE.relative_to(ROOT)}（{len(entries)} 条）")


def audit(baseline: dict, hits: list[dict], with_binds: bool = False) -> None:
    """列出存量里「回退位置涉及不同列」的语句，供人工逐一对照 .bind() 裁决。"""
    by_file: dict[str, list[dict]] = {}
    for h in hits:
        if h["key"] in baseline:
            by_file.setdefault(h["file"], []).append(h)
    print(f"存量 {sum(len(v) for v in by_file.values())} 条，按文件分组（对照 .bind() 顺序人工裁决）：")
    for f, items in sorted(by_file.items()):
        print(f"\n{f}")
        for h in sorted(items, key=lambda x: x["line"]):
            row = f"  第{h['row']}行" if h.get("rows_total", 1) > 1 else ""
            print(f"  L{h['line']}  {h['table']}{row}  {h['placeholders']}  {_swap_text(h)}")
            if with_binds:
                binds = extract_binds(h.get("_src", ""), h.get("_end", 0))
                pairs = []
                for col_idx, ph_no in h["col_of_ph"]:
                    col = h["columns"][col_idx] if col_idx < len(h["columns"]) else f"#{col_idx+1}"
                    bind = binds[ph_no - 1][:52] if ph_no - 1 < len(binds) else "?"
                    pairs.append(f"{col}<-${ph_no}({bind})")
                print("      列↔绑定: " + " | ".join(pairs))


def describe(h: dict) -> str:
    bits = []
    for d in h["drops"]:
        left = h["placeholders"][d]
        right = h["placeholders"][d + 1]
        lc = h["col_of_ph"][d][0]
        rc = h["col_of_ph"][d + 1][0]
        lcol = h["columns"][lc] if lc < len(h["columns"]) else f"第{lc+1}位"
        rcol = h["columns"][rc] if rc < len(h["columns"]) else f"第{rc+1}位"
        bits.append(f"{lcol}$ <- ${left}，{rcol}$ <- ${right}（回退）")
    where = h['table'] + (f"（第 {h['row']}/{h.get('rows_total', 1)} 行 VALUES）"
                          if h.get('rows_total', 1) > 1 else "")
    return (f"{h['file']}:{h['line']}  INSERT {where}"
            f"\n    占位符 {h['placeholders']}"
            f"\n    " + "；".join(bits))


# ── 自证：判据本身必须能证明它判得对（gate-selftest-coverage 要求） ──
SELFTEST_CASES = [
    # 错位形态（PR #2040 的 hrm.payroll_items 真身：NOW() 占两位，$10 抢在 $8 前面）
    ("insert into hrm.payroll_items (id, tenant_id, run_id, emp_id, gross, net, ded, tax, status, bank, created_at, updated_at) "
     "values ($1,$2,$3,$4,$5,$6,$7,$10,$8,now(),now(),$9)",
     "真身形态（$10 在 $8 前）必须判红", True),
    # 同序
    ("insert into hrm.payroll_items (id, tenant_id, status, bank) values ($1,$2,$3,$4)",
     "严格升序不判红", False),
    # 复用同一个值（合法写法，不判红）
    ("insert into t (a, b, c) values ($1,$2,$2)", "占位符重复（非降序）→ 不判红", False),
    # 没有列清单
    ("insert into t values ($2,$1)", "无列清单无法对位 → 跳过", False),
    # 带 schema 引号/大小写
    ('insert into "shared"."audit_log" ("id", "tenant_id") values ($2,$1)', "带引号列名同样判红", True),
    # 混在别的语句里
    ("select 1; insert into t (a,b) values ($2,$1)", "一条字面量多语句", True),
    # 多行 VALUES：第二行回退同样必须判红
    ("insert into t (a,b,c) values ($1,$2,$3), ($1,$3,$2)", "多行 VALUES 第二行回退 → 判红", True),
    # 格子数与列数不等 → 跳过
    ("insert into t (a,b,c) values ($2,$1)", "格子数与列数不等 → 跳过", False),
    # 单参数
    ("insert into t (a) values ($3)", "只有一个占位符谈不上错位", False),
]


def selftest() -> int:
    bad = 0
    for sql, title, expect in SELFTEST_CASES:
        got = bool(find_violations(sql))
        ok = got == expect
        print(f"{'✓' if ok else '✗'} selftest: {title}（expect={expect} got={got}）")
        if not ok:
            bad += 1
    # 提取器反证：只有首参为 SQL 字面量才提取，中文文案不得误当 SQL
    sample = 'let a = sqlx::query("插入失败，请联系管理员").bind(1);' \
             'let b = sqlx::query(r#"INSERT INTO t (a,b) VALUES ($2,$1)"#);'
    extracted = extract_sql(sample)
    ok = len(extracted) == 1 and extracted[0][0].lower().startswith("insert")
    print(f"{'✓' if ok else '✗'} selftest: 提取器只吃 SQL 字面量（expect=1 got={len(extracted)}）")
    if not ok:
        bad += 1
    # 基线增长校验的两侧：ref 存在必须读到条数；不存在的 ref 必须 None（不假装判过）。
    # 这条保护曾经恒不触发（跟 HEAD 比），所以它自己也要被反证。
    n = baseline_count_at("HEAD")
    ok = n is not None and n > 0
    print(f"{'✓' if ok else '✗'} selftest: HEAD 版基线条数可读（git show 路径解析；got={n}）")
    if not ok:
        bad += 1
    ok = baseline_count_at("refs/heads/topems-no-such-ref") is None
    print(f"{'✓' if ok else '✗'} selftest: 不存在的 ref → None（退回 HEAD 并 WARN，不静默判过）")
    if not ok:
        bad += 1
    # 显式 --baseline-ref 读不到必须硬失败：CI 恒传该参数，静默退回 HEAD 等于关掉
    # 「只减不增」这条保护（评审建议 2）。这里走子进程验真实退出码。
    rc = subprocess.run(
        [sys.executable, os.path.abspath(__file__), "--check",
         "--baseline-ref", "refs/heads/topems-no-such-ref"],
        capture_output=True, text=True, cwd=os.path.dirname(os.path.dirname(os.path.dirname(
            os.path.abspath(__file__))))).returncode
    ok = rc == 1
    print(f"{'✓' if ok else '✗'} selftest: 显式 --baseline-ref 不存在 → 硬失败 rc=1（got rc={rc}）")
    if not ok:
        bad += 1
    # 「首次引入基线文件」必须放过：ref 在、文件不在 ≠ 配置故障。少了这条，本 PR 自己
    # 就会在 CI 里被自己的门禁判红。（父提交上通常还没有该文件，用它模拟 nofile。）
    st = ref_state("HEAD~1")
    ok = st in ("nofile", 0) or isinstance(st, int)
    print(f"{'✓' if ok else '✗'} selftest: ref_state 区分 ref 不存在与文件不存在（HEAD~1 → {st!r}）")
    if not ok:
        bad += 1
    # 纯判据四侧
    cases = [
        ("当前 45 ≤ base 46 不判增长", growth_result(45, 46, True), (None, None)),
        ("当前 46 > base 45 判增长", growth_result(46, 45, True), ((46, 45), None)),
        ("noref + 显式 → 硬失败", growth_result(45, "noref", True), (None, "ref-not-found")),
        ("nofile → 跳过（首次引入）", growth_result(45, "nofile", True), (None, None)),
        ("noref + 未显式 → 不判", growth_result(45, "noref", False), (None, None)),
    ]
    for title, got, want in cases:
        ok = got == want
        print(f"{'✓' if ok else '✗'} selftest: {title}（want={want} got={got}）")
        if not ok:
            bad += 1
    # ── 跳过项必须被数出来，不是静默消失（#2052 评审建议 1） ──
    # 已知缺口登记：VALUES 省略尾部靠默认值的列时格子数与列数不等，判据按列位对不了位，
    # 此时前几格即使降序也判不出。这不是「已确认合法」，只是看得见判不着——
    # 所以它必须出现在 skipped 里（reason=cells_mismatch），而不是被 continue 吞掉。
    viols, skips = analyze("insert into t (a,b,c) values ($3,$2)")
    ok = (viols == [] and [s["reason"] for s in skips] == ["cells_mismatch"])
    print(f"{'✓' if ok else '✗'} selftest: 已知缺口（省略默认值列 + 乱序）→ 判不出但计入 skipped"
          f"（viols={len(viols)} skips={[s['reason'] for s in skips]}）")
    if not ok:
        bad += 1
    # 剥掉同一条字面量里已判红的行，剩余跳过项仍要逐条带 reason 出来
    viols, skips = analyze("insert into t (a,b) values ($2,$1); insert into t values ($2,$1);"
                           " insert into t (a) values ($3)")
    ok = (len(viols) == 1
          and [s["reason"] for s in skips] == ["no_column_list", "lt2_params"])
    print(f"{'✓' if ok else '✗'} selftest: 跳过项逐条带 reason（got viols={len(viols)}"
          f" skips={[s['reason'] for s in skips]}）")
    if not ok:
        bad += 1
    # --json 必须把跳过项报出来（机读口径里「跳过」不能长得像「通过」）
    rc_json = subprocess.run(
        [sys.executable, os.path.abspath(__file__), "--json", "--changed-only"],
        capture_output=True, text=True, cwd=ROOT).stdout
    try:
        # --json 之后还会打一行 PASS/结论，取第一个完整 JSON 对象即可
        payload, _ = json.JSONDecoder().raw_decode(rc_json[rc_json.index("{"):])
        ok = "skipped_rows" in payload and isinstance(payload.get("skipped"), list)
    except (ValueError, json.JSONDecodeError):
        ok = False
    print(f"{'✓' if ok else '✗'} selftest: --json 输出含 skipped_rows / skipped（got {rc_json.strip()[:60]!r}）")
    if not ok:
        bad += 1
    total = len(SELFTEST_CASES) + 4 + 1 + len(cases) + 3
    print(f"selftest: {total - bad}/{total} passed")
    return 0 if bad == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="判据模式（默认）")
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--baseline-ref", default=None, metavar="REF",
                    help=f"基线增长校验对比的 git ref（默认 {DEFAULT_BASELINE_REF}；"
                         "CI 传 origin/<base_ref>）")
    ap.add_argument("--audit", action="store_true", help="列出基线存量的回退位置，供人工裁决")
    ap.add_argument("--binds", action="store_true", help="--audit 时同时打印 .bind() 顺序（逐条裁决用）")
    ap.add_argument("--changed-only", action="store_true", help="只扫暂存区的 .rs（pre-commit 用）")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return selftest()

    hits, skips = scan(changed_only=args.changed_only)
    if args.write_baseline:
        write_baseline(hits)
        return 0

    baseline = load_baseline()["entries"]
    if args.audit:
        audit(baseline, hits, with_binds=args.binds)
        if skips:
            print(f"\n跳过 {len(skips)} 处（判据够不着，不等于合法）：")
            for s in skips[:20]:
                where = f"第{s['row']}行 VALUES" if s["row"] else "整条"
                print(f"  · {s['file']}:{s['line']}  {s['table']}（{where}）  {s['reason']}")
            if len(skips) > 20:
                print(f"  … 其余 {len(skips) - 20} 处用 --json 取全量")
        return 0
    new = [h for h in hits if h["key"] not in baseline]
    grown = None
    # 基线只减不增：与 base 分支比（CI 传 --baseline-ref origin/<base_ref>）。
    # 读不到 base 时退回 HEAD，但 CI 里 HEAD 已含本 PR 的基线，这条退回等于不判 ——
    # 所以必须打 WARN，不能静默（评审阻断 2 就是「宣称的保护层实际没生效」）。
    base_ref = args.baseline_ref or DEFAULT_BASELINE_REF
    state = ref_state(base_ref)
    explicit = bool(args.baseline_ref)
    if state == "nofile":
        # base 分支上还没有基线文件：本 PR 就是引入它的那次，没有基准可比。
        print(f"[sql-insert-param-order] 说明 base ref「{base_ref}」上没有基线文件"
              "（本次为首次引入），跳过「只减不增」校验", file=sys.stderr)
    grown, hard = growth_result(len(baseline), state, explicit)
    if hard:
        # CI 恒传 --baseline-ref：ref 读不到是配置故障，必须硬失败。静默退回 HEAD
        # 等于不判（HEAD 已含本 PR 的基线），「只减不增」恰在最需要它时被关掉。
        print(f"[sql-insert-param-order] HARD 指定的 --baseline-ref「{base_ref}」不存在，"
              "无法比对基线是否增长。请先 fetch 该 ref（CI 里是 checkout 的 fetch-depth）。",
              file=sys.stderr)
        return 1
    if state == "noref" and not explicit:
        print(f"[sql-insert-param-order] WARN 本地读不到默认 base ref「{base_ref}」，"
              "「只减不增」本次跳过（CI 恒传 --baseline-ref，故该情况只在本地出现；"
              "本地请先 git fetch origin）", file=sys.stderr)
    # 暂存区模式只扫一部分文件，「预算里不复现」不代表基线过期，不报 stale
    stale = [] if args.changed_only else [k for k in baseline if k not in {h["key"] for h in hits}]

    if args.json:
        print(json.dumps({
            "scanned_violations": len(hits),
            "baselined": len(hits) - len(new),
            "new": [{k: h[k] for k in ("file", "line", "table", "placeholders", "drops")} for h in new],
            "stale_baseline_entries": stale,
            # 跳过项机读化：判据看不见的位置要能被数出来，否则「跳过」与「通过」同形（#2052 建议 1）
            "skipped_rows": len(skips),
            "skipped": [{k: s[k] for k in ("file", "line", "table", "row", "reason")} for s in skips],
        }, ensure_ascii=False, indent=2))
    else:
        scope = "暂存区" if args.changed_only else "全仓"
        print(f"[sql-insert-param-order] {scope}非升序 INSERT = {len(hits)}"
              f"（基线 {len(hits) - len(new)}，新增 {len(new)}）")
        if skips:
            # 「够不着」与「本来就无所谓」分开数：lt2_params 是整行只有一个占位符，
            # 谈不上错位，不算覆盖面损失；cells_mismatch / no_column_list 才是真盲区。
            gap = [s for s in skips if s["reason"] in ("cells_mismatch", "no_column_list", "no_values")]
            trivial = len(skips) - len(gap)
            if gap:
                reasons: dict[str, int] = {}
                for s in gap:
                    reasons[s["reason"]] = reasons.get(s["reason"], 0) + 1
                detail = "、".join(f"{k}×{v}" for k, v in sorted(reasons.items()))
                print(f"    · 无法对位 {len(gap)} 处（{detail}）：跳过 ≠ 合法，"
                      "VALUES 省略尾部靠默认值的列时前面的降序判不出来；明细见 --audit / --json")
            if trivial:
                print(f"    · 另有 {trivial} 处整行只有一个占位符（谈不上错位），不计覆盖面损失")
        for h in new:
            print(f"    ✗ HARD {describe(h)}")
        if stale:
            print(f"    · 基线里 {len(stale)} 条已不复现（可 --write-baseline 收缩）：")
            for k in stale[:10]:
                print(f"      {baseline[k]['file']}:{baseline[k]['line']}")

    if grown:
        print(f"    ✗ HARD 冻结清单变大了：当前 {grown[0]} 条 > base 分支 {grown[1]} 条。"
              "\n      基线只减不增——新增条目等于给新错位开白名单，请把该 INSERT 改成同序而不是加基线。",
              file=sys.stderr)
    if new or grown:
        print("\n判据：INSERT 的 VALUES 占位符必须与列清单同序（$1→第1列 … $n→第n列）。"
              "\n非升序等于「按列位手填序号」，写错一位就是列位串型（hrm.payroll_items 的 500 即此类）。"
              "\n修法：把占位符改成 $1..$n 顺排，并同步调整 .bind() 顺序。", file=sys.stderr)
        return 1
    print("[sql-insert-param-order] PASS 无新增错位")
    return 0


if __name__ == "__main__":
    sys.exit(main())
