#!/usr/bin/env python3
"""迁移文件不得自带事务控制（BEGIN / COMMIT / ROLLBACK）——秒级检查。

为什么单独成一条
----------------
validate.sh 里本来就有这条判据，但它只在 migration-drill 里跑：drill 要建库、恢复
生产基线快照、跑完前向迁移，分钟级且要连库。而这条错误的后果是「DDL 已提交、账本
未写」的半应用态（2026-11-14 实测复现：18 条约束已放宽、账本行 0），属于必须在
提交前拦下来的类型，不该等到几分钟后的 drill 才发现。

与 validate.sh 的分工
--------------------
- 本脚本：只判这一件事，毫秒级，pre-push 第 54 条；
- validate.sh：全量（文件名/版本序/幂等性/多职责/checksum…），在 drill 第 [3/6] 步跑。
两者读**同一份** `scripts/migration/legacy-transaction-block-allowlist.txt`，口径不分叉。

作用域（--scope）
----------------
  head      （默认）只判 git HEAD 里的迁移文件。已落库的才该由本侧负责；工作区与他
            人 staged 的文件不判——这与 fmt 归属报告器的「落点代替人」是同一思想。
  worktree  判磁盘（等价于 validate.sh 的行为，排障用）
  staged    判 index（提交前自查某一次 add 的内容）

用法
----
  python3 scripts/ci/check-migration-txn-blocks.py
  python3 scripts/ci/check-migration-txn-blocks.py --scope worktree --detail
  python3 scripts/ci/check-migration-txn-blocks.py --probe     # 反证：注入违规，断言判红
  python3 scripts/ci/check-migration-txn-blocks.py --json

退出码：0 无违规 / 1 有违规 / 2 用法或环境错误
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys

# MIG_TXN_ROOT：允许外部抽查把扫描根指到临时仓（--scope worktree 走磁盘），
# 这样坏输入不必落进真实仓。未设置时保持原行为。
ROOT = os.environ.get('MIG_TXN_ROOT') or os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ALLOWLIST = os.path.join(ROOT, 'scripts/migration/legacy-transaction-block-allowlist.txt')
TXN_RE = re.compile(r'^[ \t]*(BEGIN|COMMIT|ROLLBACK)[ \t]*;')
VERSION_RE = re.compile(r'^(\d+)')
SKIP_SUFFIX = ('.backup', '.sql.backup', '.down.sql')


def migration_dirs() -> list[str]:
    """与 validate.sh 的 MIGRATION_DIRS 一致：database/migrations、migrations、svc/*/migrations。"""
    dirs = ['database/migrations', 'migrations']
    svc = os.path.join(ROOT, 'svc')
    if os.path.isdir(svc):
        for name in sorted(os.listdir(svc)):
            rel = f'svc/{name}/migrations'
            if os.path.isdir(os.path.join(ROOT, rel)):
                dirs.append(rel)
    return dirs


def allowlist() -> set[str]:
    if not os.path.isfile(ALLOWLIST):
        return set()
    out = set()
    for line in open(ALLOWLIST, encoding='utf-8'):
        line = line.split('#', 1)[0].strip()
        if line:
            out.add(line)
    return out


def version_of(path: str) -> str:
    m = VERSION_RE.match(os.path.basename(path))
    return m.group(1) if m else ''


def is_migration(path: str) -> bool:
    return path.endswith('.sql') and not path.endswith(SKIP_SUFFIX)


def scan_text(rel: str, text: str, allowed: set[str]) -> list[dict]:
    hits = []
    for lineno, line in enumerate(text.splitlines(), 1):
        if TXN_RE.match(line):
            hits.append({'file': rel, 'line': lineno, 'stmt': line.strip()})
    if hits and version_of(rel) in allowed:
        for h in hits:
            h['allowlisted'] = True
    return hits


def scan_head(dirs: list[str]) -> tuple[list[dict], int, str]:
    """git grep 直接扫 HEAD 树，一次进程调用。"""
    existing = [d for d in dirs if os.path.isdir(os.path.join(ROOT, d))]
    if not existing:
        return [], 0, 'HEAD'
    proc = subprocess.run(
        ['git', '-C', ROOT, 'grep', '-n', '-I', '-E',
         r'^[[:space:]]*(BEGIN|COMMIT|ROLLBACK)[[:space:]]*;', 'HEAD', '--', *existing],
        capture_output=True, text=True, timeout=120)
    if proc.returncode not in (0, 1):
        raise RuntimeError(f'git grep 失败：{proc.stderr.strip()[:200]}')
    hits = []
    for raw in proc.stdout.splitlines():
        parts = raw.split(':', 3)
        if len(parts) < 4:
            continue
        _rev, path, lineno, content = parts
        if not is_migration(path):
            continue
        # 与 validate.sh 的 -maxdepth 1 对齐：只判目录直属的迁移文件，
        # retired/ 之类的归档子目录不参与（它们不参与 apply-forward）。
        if os.path.dirname(path) not in existing:
            continue
        hits.append({'file': path, 'line': int(lineno), 'stmt': content.strip()})
    listing = subprocess.run(
        ['git', '-C', ROOT, 'ls-tree', '-r', '--name-only', 'HEAD', '--', *existing],
        capture_output=True, text=True, timeout=120)
    total = sum(1 for p in listing.stdout.splitlines()
                if is_migration(p) and os.path.dirname(p) in existing)
    return hits, total, 'HEAD'


def scan_worktree(dirs: list[str]) -> tuple[list[dict], int, str]:
    hits, total = [], 0
    for d in dirs:
        base = os.path.join(ROOT, d)
        if not os.path.isdir(base):
            continue
        for name in sorted(os.listdir(base)):
            if not is_migration(name):
                continue
            full = os.path.join(base, name)
            if not os.path.isfile(full):
                continue
            total += 1
            try:
                text = open(full, encoding='utf-8', errors='replace').read()
            except OSError:
                continue
            hits += scan_text(f'{d}/{name}', text, set())
    return hits, total, 'worktree'


def scan_staged(dirs: list[str]) -> tuple[list[dict], int, str]:
    proc = subprocess.run(
        ['git', '-C', ROOT, 'diff', '--cached', '--name-only', '--diff-filter=ACM', '--', *dirs],
        capture_output=True, text=True, timeout=120)
    files = [p for p in proc.stdout.splitlines() if is_migration(p)]
    hits = []
    for path in files:
        show = subprocess.run(['git', '-C', ROOT, 'show', f':{path}'],
                              capture_output=True, text=True, timeout=60)
        if show.returncode == 0:
            hits += scan_text(path, show.stdout, set())
    return hits, len(files), 'staged'


def evaluate(raw_hits: list[dict], allowed: set[str]) -> dict:
    violations, waived = [], []
    for h in raw_hits:
        (waived if version_of(h['file']) in allowed else violations).append(h)
    return {'violations': violations, 'waived': waived}


def probe() -> int:
    """反证：构造一条未豁免的违规 + 一条已豁免的，断言判红/放行。"""
    allowed = allowlist()
    sample = {'file': 'database/migrations/29991231000000_probe.sql', 'line': 1, 'stmt': 'COMMIT;'}
    waived = {'file': 'database/migrations/20261202000019_probe.sql', 'line': 1, 'stmt': 'BEGIN;'}
    r = evaluate([sample, waived], allowed)
    ok = len(r['violations']) == 1 and len(r['waived']) == 1
    print(f"[probe] 未豁免违规 {len(r['violations'])} 条（期望 1）/ 豁免 {len(r['waived'])} 条（期望 1）→ "
          f"{'判红正确' if ok else '判据异常'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--scope', choices=['head', 'worktree', 'staged'], default='head')
    ap.add_argument('--detail', action='store_true')
    ap.add_argument('--probe', action='store_true')
    ap.add_argument('--json', action='store_true')
    args = ap.parse_args()

    if args.probe:
        return probe()

    dirs = migration_dirs()
    allowed = allowlist()
    try:
        if args.scope == 'head':
            raw, total, label = scan_head(dirs)
        elif args.scope == 'worktree':
            raw, total, label = scan_worktree(dirs)
        else:
            raw, total, label = scan_staged(dirs)
    except (RuntimeError, OSError, subprocess.SubprocessError) as exc:
        print(f'[Gate MIG-TXN] ERROR {exc}', file=sys.stderr)
        return 2

    r = evaluate(raw, allowed)
    result = {'scope': label, 'files': total, 'allowlist': len(allowed),
              'violations': r['violations'], 'waived': len(r['waived'])}

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(f"[Gate MIG-TXN] scope={label} 迁移文件 {total} 个 / 豁免 {len(allowed)} 条 → "
              f"违规 {len(r['violations'])} 条 / 命中豁免 {len(r['waived'])} 条")
        if r['violations']:
            for v in r['violations'][:20]:
                print(f"  ✗ {v['file']}:{v['line']}  {v['stmt']}")
            print('  修法：删掉文件内的 BEGIN;/COMMIT;/ROLLBACK;（外层 apply-forward 已是 --single-transaction）。')
            print('  已应用且 checksum 固化的历史迁移不得回改，只能在 legacy-transaction-block-allowlist.txt 登记。')
        elif args.detail and r['waived']:
            for w in r['waived']:
                print(f"  · {w['file']}:{w['line']} 已在豁免清单")

    if r['violations']:
        print(f"[Gate MIG-TXN] FAIL：{len(r['violations'])} 条迁移自带事务控制", file=sys.stderr)
        return 1
    print('[Gate MIG-TXN] PASS：没有未豁免的事务控制语句')
    return 0


if __name__ == '__main__':
    sys.exit(main())
