#!/usr/bin/env python3
"""501 契约 ↔ 实现一致性门禁（纯静态，不编译、不连库）。

为什么需要它
------------
「接口把失败伪装成成功」治理里最难守住的一条是：handler 已经诚实返回 501，但
`#[utoipa::path]` 的 responses 只写了 200。契约里于是没有「未实现」这个状态，前端照
200 的类型去解析、网关按 200 做重试，最终又把「未实现」当成「成功但空数据」。

这类漂移此前靠人工批次扫（第 144～148 批逐条补 501，共 30 余处），代价是每轮都要
全仓重扫；而新写的别名/转发 handler 很容易再漏一次 —— 2026-12-12 实测：
`POST /api/ehs/sync/to-lims`、`POST /api/ehs/sync/to-qms` 两个已挂载的别名 handler
转发到 501 的主 handler，注解却只有 200（`svc/ehs/src/modules/data_sync.rs`）。

判据（双向，任一方向红即门禁红）
--------------------------------
对每个 `#[utoipa::path(...)]` 与其后第一个 `fn`：
  * 实现侧：函数体内直接构造 501（`not_implemented(` / `StatusCode::NOT_IMPLEMENTED` /
    `err_json(501` / `error_json(501`），或调用了**同一文件内**的 501 提供者
    （薄转发别名：`foo_alias() -> foo().await`），记为「实现 501」；
  * 契约侧：注解块内 `status = 501`。
  A. 实现 501 但契约缺 501 → FAIL（契约漏报未知状态）。
  B. 契约声明 501 但实现没有 → FAIL（契约承诺一个永不发生的状态）。

闭包只做同文件传播：跨文件薄转发的调用图会被 `check_permission` 这类公共函数放大成
上千条假阳性（2026-12-12 实测 773 条噪音），得不偿失；同文件闭包已覆盖现有全部别名形态。

用法::
    python3 scripts/ci/check-501-contract-coverage.py
    python3 scripts/ci/check-501-contract-coverage.py --root <仓库根>
    python3 scripts/ci/check-501-contract-coverage.py --selftest

退出码：0 通过 / 1 有漂移 / 2 扫描根不存在。
"""
import os
import re
import sys
import tempfile

DEFAULT_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

PATH_ATTR = re.compile(r"#\[utoipa::path\(")
FN_DECL = re.compile(r"\bfn\s+([A-Za-z0-9_]+)\s*(?:<[^;{}]*?>)?\s*\(")
CALL = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\(")
IMPL_501 = re.compile(
    r"not_implemented\s*\(|StatusCode::NOT_IMPLEMENTED|"
    r"err_json\s*\(\s*501|error_json\s*\(\s*501"
)
ATTR_501 = re.compile(r"status\s*=\s*501|StatusCode::NOT_IMPLEMENTED")

# 括号是最常见的调用/关键字噪声，闭包判定里排除；其余名字只要命中同文件 501 提供者即传播。
CALL_NOISE = {
    "if", "while", "for", "match", "return", "Some", "Ok", "Err", "Self",
    "format", "vec", "assert", "assert_eq", "println", "write", "Some", "None",
}

SKIP_DIR_PARTS = ("/tests/", "/examples/", "/benches/")
SKIP_FILE_SUFFIX = ("_test.rs", "_tests.rs", "_ratchet.rs")


def scan_files(root):
    for base in ("svc", "lib"):
        top = os.path.join(root, base)
        if not os.path.isdir(top):
            continue
        for dirpath, _, files in os.walk(top):
            for name in files:
                if not name.endswith(".rs"):
                    continue
                if any(part in dirpath for part in SKIP_DIR_PARTS):
                    continue
                if name.endswith(SKIP_FILE_SUFFIX):
                    continue
                yield os.path.join(dirpath, name)


def attr_blocks(text):
    out = []
    for m in PATH_ATTR.finditer(text):
        i = m.end() - 1
        depth = 0
        j = i
        while j < len(text):
            ch = text[j]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        out.append((m.start(), j + 1, text[m.start():j + 1]))
    return out


def fn_body(text, m):
    start = m.start()
    brace = text.find("{", start)
    if brace == -1:
        return ""
    depth = 0
    k = brace
    while k < len(text):
        if text[k] == "{":
            depth += 1
        elif text[k] == "}":
            depth -= 1
            if depth == 0:
                return text[start:k + 1]
        k += 1
    return ""


def providers_in_file(text):
    """本文件内 501 提供者集合（直接构造 + 同文件薄转发闭包）。"""
    bodies = {}
    for m in FN_DECL.finditer(text):
        bodies.setdefault(m.group(1), []).append(fn_body(text, m))
    providers = {n for n, bs in bodies.items() if any(IMPL_501.search(b) for b in bs)}
    changed = True
    while changed:
        changed = False
        for name, bs in bodies.items():
            if name in providers:
                continue
            for body in bs:
                if providers & (set(CALL.findall(body)) - CALL_NOISE):
                    providers.add(name)
                    changed = True
                    break
    return providers


def check(root):
    impl_no_attr, attr_no_impl, handlers = [], [], 0
    for path in scan_files(root):
        text = open(path, encoding="utf-8", errors="replace").read()
        blocks = attr_blocks(text)
        if not blocks:
            continue
        providers = providers_in_file(text)
        for start, end, block in blocks:
            m = FN_DECL.search(text, end)
            if not m:
                continue
            handlers += 1
            name = m.group(1)
            body = fn_body(text, m)
            has_attr = bool(ATTR_501.search(block))
            has_impl = bool(IMPL_501.search(body)) or name in providers
            where = (os.path.relpath(path, root), text[:start].count("\n") + 1, name)
            if has_impl and not has_attr:
                impl_no_attr.append(where)
            elif has_attr and not has_impl:
                attr_no_impl.append(where)
    return handlers, impl_no_attr, attr_no_impl


FIXTURE_BAD_A = '''
#[utoipa::path(get, path = "/api/x/impl501", responses((status = 200, description = "OK")))]
pub async fn impl501_but_attr_200() -> ApiResponse<Value> {
    ApiResponse::not_implemented("尚未实现")
}
'''

FIXTURE_BAD_A_ALIAS = '''
fn unavailable<T>(e: &str) -> ApiResponse<T> { ApiResponse::not_implemented(e) }

#[utoipa::path(get, path = "/api/x/alias", responses((status = 200, description = "OK")))]
pub async fn alias_handler() -> ApiResponse<Value> { unavailable("x") }
'''

FIXTURE_BAD_B = '''
#[utoipa::path(get, path = "/api/x/attr501", responses((status = 200, description = "OK"), (status = 501, description = "未实现")))]
pub async fn attr501_but_real() -> ApiResponse<Value> {
    ApiResponse::success(json!({"ok": true}), "ok")
}
'''

FIXTURE_GOOD = '''
fn unavailable<T>(e: &str) -> ApiResponse<T> { ApiResponse::not_implemented(e) }

#[utoipa::path(get, path = "/api/x/good", responses((status = 200, description = "OK"), (status = 501, description = "未实现")))]
pub async fn good_alias() -> ApiResponse<Value> { unavailable("x") }

#[utoipa::path(get, path = "/api/x/good2", responses((status = 200, description = "OK")))]
pub async fn good_real() -> ApiResponse<Value> { ApiResponse::success(json!({}), "ok") }
'''


def _run_fixture(root, body):
    f = os.path.join(root, "svc", "fixture", "mod.rs")
    os.makedirs(os.path.dirname(f), exist_ok=True)
    with open(f, "w", encoding="utf-8") as fh:
        fh.write(body)
    handlers, a, b = check(root)
    return handlers, len(a), len(b)


def selftest():
    failures = []
    with tempfile.TemporaryDirectory() as td:
        cases = (
            ("直接实现 501 但注解只 200", FIXTURE_BAD_A, (1, 1, 0)),
            ("同文件薄转发到 501 但注解只 200", FIXTURE_BAD_A_ALIAS, (1, 1, 0)),
            ("注解声明 501 但实现返回成功", FIXTURE_BAD_B, (1, 0, 1)),
            ("好样本：501 声明与实现一致", FIXTURE_GOOD, (2, 0, 0)),
        )
        for label, body, expect in cases:
            got = _run_fixture(td, body)
            if got != expect:
                failures.append(f"{label}: got {got} expect {expect}")
    if failures:
        for f in failures:
            print(f"✗ selftest: {f}", file=sys.stderr)
        return 1
    print("✓ selftest：A 向坏样本 2 例红 / B 向坏样本 1 例红 / 好样本绿")
    return 0


def main(argv):
    if "--selftest" in argv:
        return selftest()
    root = DEFAULT_ROOT
    if "--root" in argv:
        root = argv[argv.index("--root") + 1]
    if not os.path.isdir(root):
        print(f"✗ 扫描根不存在: {root}", file=sys.stderr)
        return 2

    handlers, impl_no_attr, attr_no_impl = check(root)
    print(f"扫描 {handlers} 个带 utoipa::path 的 handler")
    if impl_no_attr:
        print(f"✗ A 向（实现 501 / 契约缺 501）：{len(impl_no_attr)} 处", file=sys.stderr)
        for rel, line, name in impl_no_attr:
            print(f"    {rel}:{line}: {name}", file=sys.stderr)
    if attr_no_impl:
        print(f"✗ B 向（契约声明 501 / 实现无 501）：{len(attr_no_impl)} 处", file=sys.stderr)
        for rel, line, name in attr_no_impl:
            print(f"    {rel}:{line}: {name}", file=sys.stderr)
    if impl_no_attr or attr_no_impl:
        print("  修法：实现返回 501 就在 responses 里加 (status = 501, description = \"未实现：<原因>\")；"
              "契约写了 501 就必须让 handler 真的返回 501，二者只保留真实的那一侧。", file=sys.stderr)
        return 1
    print("✓ 501 契约与实现一致（双向 0 处漂移）")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
