#!/usr/bin/env python3
"""门禁：仓库里不许出现「整个文件被 base64 覆盖」的形态。

起因（2026-12-14，PR #1725）：`lefthook.yml`、`scripts/apply-status-candidates.py`
等 7 个文件被整体写成 base64 文本，内容解出来是对的，形态却是坏的：

- `lefthook.yml` 变成单行标量 → 本地 pre-commit 一条钩子都不生效（改了照提）；
- `scripts/apply-status-candidates.py` 首行是 base64 → Gate ST 的
  「status 候选应用器」自证 `SyntaxError: invalid decimal literal`，PR 必红；
- 生成物 `gate-index.md` / `audit/README.md` 也跟着漂移，问题叠在一起很难一眼认出。

判定口径（三条同时满足才报）：
1. 文件首个非空行长度 ≥ 100，且只由 base64 字符集 `[A-Za-z0-9+/=]` 组成；
2. 全文按 base64 解码成功，且解码结果能按 UTF-8 解出、含换行；
3. 解码结果「像源码/文本」：可打印字符占比 ≥ 0.95，且首行不像 base64 本身
   （避免把「base64 的 base64」这种正常数据误报）。

白名单：`*.b64`、`*.b64.txt`、二进制扩展名，以及 `tests/` 下显式的 base64 夹具目录。

用法：
    python3 scripts/ci/check-base64-payload.py             # 只扫 git 跟踪的文件
    python3 scripts/ci/check-base64-payload.py a.yml b.py  # 只扫指定文件（pre-commit 用暂存清单）
    python3 scripts/ci/check-base64-payload.py --selftest # 自证：判红/放行双向
退出码：0 = 干净；1 = 命中；2 = 参数/环境错误
"""
from __future__ import annotations

import base64
import binascii
import re
import subprocess
import sys
import tempfile
from pathlib import Path

B64_CHARS = re.compile(r"^[A-Za-z0-9+/=]{100,}$")
SKIP_SUFFIX = {
    ".b64", ".pem", ".crt", ".key", ".png", ".jpg", ".jpeg", ".gif", ".ico",
    ".pdf", ".zip", ".gz", ".tgz", ".woff", ".woff2", ".ttf", ".otf", ".sarif",
}
SKIP_DIR_PARTS = {"node_modules", ".git", "target", "vendor", "tests/fixtures/base64"}


def is_text_like(raw: bytes) -> bool:
    if not raw or b"\n" not in raw:
        return False
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        return False
    printable = sum(1 for ch in text if ch.isprintable() or ch in "\n\r\t")
    return printable / max(len(text), 1) >= 0.95


def looks_mangled(path: Path, data: bytes) -> bool:
    if len(data) < 400 or path.suffix.lower() in SKIP_SUFFIX:
        return False
    parts = path.as_posix()
    if any(part in parts for part in SKIP_DIR_PARTS):
        return False
    first = next((line.strip() for line in data.split(b"\n") if line.strip()), b"")
    try:
        head = first.decode("ascii")
    except UnicodeDecodeError:
        return False
    if not B64_CHARS.match(head):
        return False
    compact = re.sub(rb"\s", b"", data)
    try:
        decoded = base64.b64decode(compact, validate=True)
    except (binascii.Error, ValueError):
        return False
    if not is_text_like(decoded):
        return False
    # 解码结果的首行若也像 base64，说明这本来就是 base64 数据，不是被覆盖的源码
    dec_head = next((ln.strip() for ln in decoded.split(b"\n") if ln.strip()), b"")
    try:
        dec_head_str = dec_head.decode("ascii")
    except UnicodeDecodeError:
        return True
    return not B64_CHARS.match(dec_head_str)


def tracked_files() -> list[Path]:
    out = subprocess.run(
        ["git", "ls-files", "-z"], capture_output=True, check=True
    ).stdout
    return [Path(p) for p in out.decode().split("\0") if p]


def scan(paths: list[Path]) -> list[Path]:
    hits = []
    for p in paths:
        try:
            data = p.read_bytes()
        except OSError:
            continue
        if looks_mangled(p, data):
            hits.append(p)
    return hits


def selftest() -> int:
    print("[selftest] base64 覆盖判定：判红 + 放行 双向")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        good = root / "good.py"
        good.write_bytes(b'#!/usr/bin/env python3\nprint("ok")\n' * 40)

        mangled = root / "mangled.py"
        mangled.write_bytes(base64.b64encode(good.read_bytes()))

        minified = root / "minified.json"
        minified.write_bytes(b'{"a":' + b'"x",' * 200 + b'"z":1}')

        real_b64 = root / "fixture.b64"
        real_b64.write_bytes(base64.b64encode(b"hello world\n" * 60))

        nested = root / "nested.txt"
        nested.write_bytes(base64.b64encode(base64.b64encode(b"payload\n" * 80)))

        binary = root / "blob.png"
        binary.write_bytes(base64.b64encode(bytes(range(256)) * 8))

        cases = [
            (good, False, "正常源码放行"),
            (mangled, True, "被 base64 覆盖的源码必须判红"),
            (minified, False, "单行压缩 JSON 不算（字符集不纯）"),
            (real_b64, False, ".b64 扩展名放行"),
            (nested, False, "base64 的 base64 属正常数据，放行"),
            (binary, False, "解码后是二进制，放行"),
        ]
        failed = 0
        for path, expect_hit, label in cases:
            got = looks_mangled(path, path.read_bytes())
            ok = got == expect_hit
            print(f"  {'✓' if ok else '✗'} {label}：expect={expect_hit} got={got}")
            if not ok:
                failed += 1
        if failed:
            print(f"SELFTEST FAIL：{failed} 项不符")
            return 1
        print("SELFTEST PASS：6 项判据（判红 1 / 放行 5）")
        return 0


def main(argv: list[str]) -> int:
    if "--selftest" in argv:
        return selftest()
    targets = [a for a in argv if not a.startswith("-")]
    try:
        hits = scan([Path(t) for t in targets] if targets else tracked_files())
    except subprocess.CalledProcessError as exc:
        print(f"error: 无法列出 git 跟踪文件：{exc}", file=sys.stderr)
        return 2
    if not hits:
        print("✓ base64 覆盖检查：未发现整文件被 base64 覆盖")
        return 0
    print("✗ 以下文件整份是 base64 文本（内容可能正确，形态坏了）：", file=sys.stderr)
    for p in hits:
        print(f"  - {p}（{p.stat().st_size} B；base64 解码后是文本）", file=sys.stderr)
    print("修法：base64 -d <file> > <file>.tmp && mv <file>.tmp <file>，再核对 diff 只含预期改动。", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
