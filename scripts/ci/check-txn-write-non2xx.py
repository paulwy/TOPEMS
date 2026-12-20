#!/usr/bin/env python3
"""门禁：请求事务内写入后不得返回非 2xx。

背景
----
`tenant_middleware` 为每个请求开启一个事务，按响应码决定提交/回滚：
2xx → COMMIT，非 2xx → ROLLBACK。因此，**在请求事务里写入后再返回 4xx/5xx**
等于把刚写入的数据静默丢掉：调用方看到失败，库里也没有；日志里两边都"正常"，
排查时无法区分"没写"和"写了又回滚"。

处置
----
* 确实要失败的写路径：先显式回滚（`rollback()` / `guard.take()`），再返回非 2xx；
  这样语义是"主动中止"，可读、可审计。
* 或者把失败分支移到写入之前。

本脚本做静态检查：在**带请求事务**（`txn_arc` / `RlsTxnCell`）的处理函数里，
若写入语句之后出现非 2xx 返回，且两者之间没有显式回滚，则报违规。

误报处理
--------
如属"UPDATE ... RETURNING 未命中行 → 404"这类未产生写入的合法分支，登记到
`scripts/ci/txn-write-non2xx-allowlist.json`（file + function + reason）。

用法
----
  python3 scripts/ci/check-txn-write-non2xx.py
  python3 scripts/ci/check-txn-write-non2xx.py --changed-only
退出码：0 通过，1 有违规。
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

WRITE_RE = re.compile(r"\b(INSERT\s+INTO|UPDATE\s+[\w.\"]+|DELETE\s+FROM)\b", re.I)
TXN_MARKERS = ("txn_arc", "RlsTxnCell", "Transaction<'static, Postgres>")
# 判据口径（2026-12-14 修订之二）
# --------------------------------
# 上一版只认 `ApiResponse::error(4xx)` / `server_error` / `from(TopemsError)` /
# `StatusCode::*`，把 `ApiResponse::bad_request / not_found / conflict / forbidden /
# unauthorized / unprocessable / not_implemented / unavailable / bad_gateway` 以及
# `api_error(4xx, …)` 全漏掉了——而这些便捷构造器才是仓内写端点的常用写法，
# 于是「写入后返回 4xx」的主路径长期不在判据里（实测补上后新增 181 处候选）。
NON_2XX_RE = re.compile(
    r"ApiResponse::error\(\s*[45]\d\d"
    r"|ApiResponse::(?:server_error|bad_request|not_found|unauthorized|forbidden|"
    r"conflict|unprocessable|not_implemented|unavailable|bad_gateway)\b"
    r"|ApiResponse::from\(\s*TopemsError"
    r"|api_error\(\s*[45]\d\d"
    r"|StatusCode::(?:BAD_REQUEST|UNAUTHORIZED|FORBIDDEN|NOT_FOUND|CONFLICT|"
    r"UNPROCESSABLE_ENTITY|TOO_MANY_REQUESTS|INTERNAL_SERVER_ERROR|BAD_GATEWAY|"
    r"SERVICE_UNAVAILABLE|GATEWAY_TIMEOUT)"
)
ROLLBACK_RE = re.compile(r"(\.rollback\(\)|guard\.take\(\))")
# 「写入未命中行」守卫：命中这些形状说明写入没有产生数据，后续 404/409 不构成丢数据。
NO_WRITE_GUARD_RE = re.compile(
    r"rows_affected\(\)\s*(?:==|>|<=|<)\s*[01]\b"
    r"|(?:Ok\()?None\)?\s*=>"
    r"|\.is_none\(\)"
    # `let Some(x) = row else { … }`（let-else 守卫）；`if let Some(t) = …` 是普通条件，不算
    r"|(?<!if )let\s+Some\([^)]*\)\s*="
)
FN_RE = re.compile(r"^\s*(?:pub\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)\s*[<(]")
ALLOWLIST = ROOT / "scripts" / "ci" / "txn-write-non2xx-allowlist.json"

# 判据口径（2026-12-10 修订）
# ----------------------------
# 旧口径用 `\b(INSERT\s+INTO|UPDATE\s+[\w.\"]+|DELETE\s+FROM)\b` 直接扫整个函数体，
# 连 `tracing::error!("update settings failed: {}", e)` 这种日志文案都会被判成写语句：
# main 上 21 条命中里有 9 条是这么来的（tenant handler 的只读包装与其 500 分支被误报）。
#
# 两条修正，都是「判据更严」而不是放宽：
#   1. `WRITE_RE` 要求 UPDATE 表名（可带别名）后面必须跟 `SET`：日志文案是
#      “update settings failed”，真 SQL 是 `UPDATE public.core_tenants SET …` /
#      `UPDATE wms.wave_picks w SET …`。别名可选组必须留，仓内有 15 处这种写法。
#   2. 扫描前抹掉注释（`//`、`/* */`），避免把注释里贴的 SQL 当成本次写入；
#      字符串字面量原样保留——仓内 SQL 就写在字符串里，剥掉等于不检查。
#      已知边界：字符字面量里的引号（`'"'`）会按字符串起始处理，当前被扫的 txn 函数里没有这种写法。
# 同时补 `--selftest`：5 态反证（日志文案不算写、注释不算写、真写后 404 判红、
# 别名 UPDATE 后 404 判红、真写后先 rollback 再 404 不判红）。
WRITE_RE = re.compile(
    r'\b(INSERT\s+INTO|UPDATE\s+[\w."]+(?:\s+(?:AS\s+)?[A-Za-z_][A-Za-z0-9_]*)?\s+SET\b|DELETE\s+FROM)\b',
    re.I,
)


def strip_comments(text: str) -> str:
    """抹掉 `//` 与 `/* */` 注释；字符串/raw 字符串内容原样保留（长度不变，行号可回指）。"""
    out: list[str] = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "\"":
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == "\"":
                    j += 1
                    break
                j += 1
            out.append(text[i:j])
            i = j
        elif ch == "r" and i + 1 < n and text[i + 1] in "#\"":
            hashes = 0
            k = i + 1
            while k < n and text[k] == "#":
                hashes += 1
                k += 1
            if k < n and text[k] == "\"":
                j = k + 1
                while j < n:
                    if text[j] == "\"" and text[j + 1 : j + 1 + hashes] == "#" * hashes:
                        j = j + 1 + hashes
                        break
                    j += 1
            else:
                j = i + 1
            out.append(text[i:j])
            i = j
        elif text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append("".join("\n" if c == "\n" else " " for c in text[i:j]))
            i = j
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def load_allowlist() -> set[tuple[str, str]]:
    if not ALLOWLIST.exists():
        return set()
    data = json.loads(ALLOWLIST.read_text(encoding="utf-8"))
    return {(e["file"], e["function"]) for e in data.get("allow", [])}


def rust_files(changed_only: bool) -> list[Path]:
    if changed_only:
        try:
            out = subprocess.run(
                ["git", "diff", "--cached", "--name-only", "--diff-filter=ACM"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=True,
            ).stdout
            files = [ROOT / p for p in out.splitlines() if re.match(r"^svc/.*\.rs$", p)]
            if files:
                return files
        except (subprocess.CalledProcessError, FileNotFoundError):
            pass
    return sorted((ROOT / "svc").rglob("*.rs"))


def function_bodies(text: str):
    """粗粒度切函数：返回 (name, start_line, body_text)。按花括号配对。"""
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        m = FN_RE.match(lines[i])
        if not m:
            i += 1
            continue
        name = m.group(1)
        depth = 0
        started = False
        body: list[str] = []
        j = i
        while j < len(lines):
            line = lines[j]
            body.append(line)
            depth += line.count("{") - line.count("}")
            if "{" in line:
                started = True
            if started and depth <= 0:
                break
            j += 1
        yield name, i + 1, "\n".join(body)
        i = j + 1


def scan_text(rel: str, text: str, allow: set[tuple[str, str]]) -> list[str]:
    """对一段源码文本做判定（`check_file` 与 `--selftest` 共用同一条路径）。"""
    # 跳过测试模块（从 #[cfg(test)] 起截断，仓内约定放在文件末尾）
    cut = text.find("#[cfg(test)]")
    scanned = text if cut < 0 else text[:cut]
    violations: list[str] = []

    for name, start, body in function_bodies(scanned):
        if not any(marker in body for marker in TXN_MARKERS):
            continue
        # 只看代码，不看日志文案/注释（见文件头「判据口径」）
        code = strip_comments(body)
        write = WRITE_RE.search(code)
        if not write:
            continue
        after = code[write.end():]
        hit = NON_2XX_RE.search(after)
        if not hit:
            continue
        # 非 2xx 若落在写入自身的 `Err(e)` 分支里，说明写入根本没成功（无数据可丢），跳过
        branch = None
        for b in re.finditer(r"\b(Ok|Err)\s*\(", after[: hit.start()]):
            branch = b
        if branch is not None and branch.group(1) == "Err":
            continue
        # 写入与非 2xx 之间显式回滚 = 主动中止，允许
        between = after[: hit.start()]
        if ROLLBACK_RE.search(between):
            continue
        # 「未命中行」守卫：写入本身没落到任何行，报 404/409 不涉及丢数据。
        #   - rows_affected() == 0 / < 1：UPDATE/DELETE 未命中
        #   - rows_affected() > 0：404 落在 >0 的 else 分支里（先 commit 再判命中）
        #   - Ok(None) / None => / let Some(..) else：fetch_optional 未命中
        if NO_WRITE_GUARD_RE.search(between):
            continue
        if (rel, name) in allow:
            continue
        line_no = start + body[: write.start()].count("\n")
        violations.append(
            f"{rel}:{line_no} fn {name}(): 请求事务内写入后返回非 2xx"
            f"（{hit.group(0)}），且写入与返回之间无 rollback/take"
        )
    return violations


def check_file(path: Path, allow: set[tuple[str, str]]) -> list[str]:
    rel = path.relative_to(ROOT).as_posix()
    return scan_text(rel, path.read_text(encoding="utf-8", errors="ignore"), allow)


SELFTEST_CASES = [
    # (说明, 源码, 期望是否判红)
    (
        "① 日志文案里的 update 不算写语句",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    tracing::error!("update settings failed: {}", e);
    if bad {
        return core_err(StatusCode::INTERNAL_SERVER_ERROR, "写入失败");
    }
}
''',
        False,
    ),
    (
        "② 注释里贴的 SQL 不算写语句",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    // UPDATE public.core_tenants SET deleted_at = NOW() WHERE id = $1
    let mut scope = state.db.scope_with(txn).await?;
    return core_err(StatusCode::NOT_FOUND, "Tenant not found");
}
''',
        False,
    ),
    (
        "③ 真 SQL 写入后 404 且无 rollback → 判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    sqlx::query(r#"UPDATE public.core_tenants SET deleted_at = NOW() WHERE id = $1"#)
        .execute(&mut scope).await?;
    return core_err(StatusCode::NOT_FOUND, "Tenant not found");
}
''',
        True,
    ),
    (
        "④ 别名 UPDATE（UPDATE <表> <别名> SET）后 404 → 判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    sqlx::query("UPDATE wms.wave_picks w SET status = $2 WHERE w.id = $1")
        .execute(&mut scope).await?;
    return core_err(StatusCode::NOT_FOUND, "Wave pick not found");
}
''',
        True,
    ),
    (
        "⑤ 便捷构造器 ApiResponse::bad_request（此前未纳入判据）→ 判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    sqlx::query("UPDATE rs.project_phases SET progress = $2 WHERE id = $1")
        .execute(&mut scope).await?;
    return ApiResponse::bad_request("参数不合法");
}
''',
        True,
    ),
    (
        "⑥ 便捷构造器 ApiResponse::conflict 后无 rollback → 判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    sqlx::query("DELETE FROM public.core_tenant_users WHERE user_id = $1")
        .execute(&mut scope).await?;
    ApiResponse::conflict("并发冲突")
}
''',
        True,
    ),
    (
        "⑦ rows_affected()==0 → 409 是「没写进去」，不判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    let r = sqlx::query("UPDATE qms.qa_eightd_reports SET title = $2 WHERE id = $1")
        .execute(&mut scope).await?;
    match r {
        r if r.rows_affected() == 0 => ApiResponse::conflict("状态已变化"),
        _ => ApiResponse::success(()),
    }
}
''',
        False,
    ),
    (
        "⑧ UPDATE ... RETURNING 的 Ok(None) → 404 是「没命中」，不判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    match sqlx::query("UPDATE mobile.oa_meetings SET title = $1 WHERE id = $2 RETURNING *")
        .fetch_optional(&mut scope).await
    {
        Ok(Some(_)) => ApiResponse::success(()),
        Ok(None) => ApiResponse::not_found("会议不存在"),
    }
}
''',
        False,
    ),
    (
        "⑨ let Some(row) = … else 守卫 → 404 不判红；if let Some 是普通条件，仍按 400 判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    let row = sqlx::query("UPDATE mdm.x SET status = 'approved' WHERE id = $1 RETURNING id")
        .fetch_optional(&mut scope).await.unwrap_or(None);
    let Some(_row) = row else {
        return ApiResponse::not_found("未找到");
    };
    ApiResponse::success(())
}

async fn g(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    let r = sqlx::query("UPDATE rs.project_milestones SET status = $2 WHERE id = $1")
        .fetch_one(&mut scope).await?;
    if let Some(target) = want {
        if r.status != target {
            return ApiResponse::bad_request("非法流转");
        }
    }
    ApiResponse::success(())
}
''',
        True,
    ),
    (
        "⑩ 真 SQL 写入后先 rollback 再 404 → 不判红",
        '''
async fn h(Extension(txn_arc): Extension<RlsTxnCell>) {
    let mut scope = state.db.scope_with(txn).await?;
    sqlx::query("DELETE FROM public.core_tenant_users WHERE user_id = $1")
        .execute(&mut scope).await?;
    let _ = guard.take();
    return core_err(StatusCode::NOT_FOUND, "Member not found");
}
''',
        False,
    ),
]


def run_selftest() -> int:
    ok = True
    for label, src, expect_red in SELFTEST_CASES:
        got = scan_text("selftest/synthetic.rs", src, set())
        red = bool(got)
        status = "OK" if red == expect_red else "MISMATCH"
        if red != expect_red:
            ok = False
        print(f"  {status} {label} → {'判红' if red else '不判红'}")
        if red != expect_red:
            print("    ", got)
    print(f"SELFTEST PASS（{len(SELFTEST_CASES)} 态）" if ok else "SELFTEST FAIL")
    return 0 if ok else 1


def main() -> int:
    if "--selftest" in sys.argv:
        return run_selftest()
    changed_only = "--changed-only" in sys.argv
    allow = load_allowlist()
    violations: list[str] = []
    for path in rust_files(changed_only):
        violations.extend(check_file(path, allow))

    if violations:
        print("❌ [Gate TXN-2XX] 请求事务内写入后返回非 2xx：")
        for v in violations:
            print("   -", v)
        print(
            "\n说明：非 2xx 会触发请求事务回滚，写入等于被静默丢弃。"
            "请在返回前显式 rollback()/guard.take()，或把失败分支移到写入之前。"
        )
        return 1

    print("[Gate TXN-2XX] OK：未发现「请求事务内写入后返回非 2xx」的路径")
    return 0


if __name__ == "__main__":
    sys.exit(main())
