#!/usr/bin/env python3
"""shell 门禁的静默失效：`set -o pipefail` 下 `git ... | grep -q` 恒失败。

问题
----
`grep -q` 命中第一处即退出。管道左侧是 git diff / git ls-files 这类大输出时，
git 还没写完就收到 SIGPIPE，退出码 141；`set -o pipefail` 于是把整条管道判为失败。
写成 `if ! git diff ... | grep -Eq "$RE"; then SKIP` 的门禁，就变成**只要 diff 够大
就恒 SKIP**——而且 SKIP 看起来像「本次无关，跳过」，谁也不会去查。

2026-12-01 实测：`check-ledger-ddl-drift.sh` 在 1243 个变更文件（含 46 个迁移）时
仍打印 SKIP；`check-migration-insert-shape.sh` 同一写法同一症状。两条门禁在此之前
从未执行过真正的检查。手工复现：`set -o pipefail; git diff --name-only A...HEAD | grep -q x` → 141。

判据
----
文件含 `pipefail`，且存在形如 `<大输出 git 命令> ... | grep -<flags>q` 的行 → FAIL。
左侧只认 git diff / git ls-files / git log / git show（其它命令输出量不定，
不做启发式猜测，避免误伤）。修法：先把输出落到变量，再对变量做 `grep -Eq <<< "$VAR"`。

用法
----
  python3 scripts/ci/check-shell-pipefail-grepq.py
  python3 scripts/ci/check-shell-pipefail-grepq.py --detail
  python3 scripts/ci/check-shell-pipefail-grepq.py --probe   # 反证：临时文件注入违规，断言判红
  python3 scripts/ci/check-shell-pipefail-grepq.py --json

退出码：0 无违规 / 1 有违规
"""
from __future__ import annotations

import argparse
import io
import json
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PIPEFAIL_RE = re.compile(r'set\s+-[a-z]*o\s+pipefail|set\s+-[a-z]*e[a-z]*u[a-z]*o\s+pipefail')
RISKY_RE = re.compile(r'\bgit\s+(?:diff|ls-files|log|show)\b[^|]*\|\s*grep\s+-[A-Za-z]*q[A-Za-z]*\b')
SKIP_DIRS = {'.git', 'node_modules', 'target', 'dist', '.next'}


def scan_file(path: str, rel: str) -> list[dict]:
    try:
        text = io.open(path, encoding='utf-8', errors='replace').read()
    except OSError:
        return []
    if not PIPEFAIL_RE.search(text):
        return []
    hits = []
    for lineno, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if stripped.startswith('#'):
            continue
        if RISKY_RE.search(line):
            hits.append({'file': rel, 'line': lineno, 'code': stripped[:160]})
    return hits


def walk() -> list[dict]:
    hits = []
    for base, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            if not name.endswith(('.sh', '.bash')):
                continue
            full = os.path.join(base, name)
            rel = os.path.relpath(full, ROOT).replace(os.sep, '/')
            hits += scan_file(full, rel)
    return hits


PROBE_BODY = """#!/usr/bin/env bash
set -euo pipefail
if ! git diff --name-only HEAD...HEAD 2>/dev/null | grep -Eq 'database/migrations'; then
  echo SKIP
  exit 0
fi
"""


def probe() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        p = os.path.join(tmp, 'probe.sh')
        io.open(p, 'w', encoding='utf-8').write(PROBE_BODY)
        hits = scan_file(p, 'probe.sh')
    ok = len(hits) == 1
    print(f'[probe] 注入「pipefail + git diff | grep -Eq」→ 命中 {len(hits)} 处（期望 1）：'
          f"{'判红正确' if ok else '判据异常'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--detail', action='store_true')
    ap.add_argument('--probe', action='store_true')
    ap.add_argument('--json', action='store_true')
    args = ap.parse_args()

    if args.probe:
        return probe()

    hits = walk()
    if args.json:
        print(json.dumps({'violations': hits, 'count': len(hits)}, ensure_ascii=False, indent=2))
    elif hits:
        print(f'[Gate SH-PIPEFAIL] FAIL：{len(hits)} 处 `git … | grep -q` 在 pipefail 下会恒失败')
        for h in hits[:20]:
            print(f"  ✗ {h['file']}:{h['line']}")
            if args.detail:
                print(f"      {h['code']}")
        print('  修法：CHANGED="$(git diff --name-only A...B)"; grep -Eq "$RE" <<< "$CHANGED"')
        print('  原因：grep -q 命中即退出 → git 收 SIGPIPE(141) → pipefail 判整条管道失败 → 恒 SKIP。')
    else:
        print('[Gate SH-PIPEFAIL] PASS：没有「pipefail + git | grep -q」组合')

    if hits:
        print(f'[Gate SH-PIPEFAIL] FAIL：{len(hits)} 处静默失效的 shell 门禁', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
