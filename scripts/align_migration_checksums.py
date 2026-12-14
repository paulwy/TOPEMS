#!/usr/bin/env python3
"""把 checksum 漂移的迁移记录对齐到当前文件（以库内已发生的效应为准）。

默认 dry-run，只有 --apply 才写库。写库时先在 _migration_checksum_audit 留痕，
再更新 _sqlx_migrations.checksum，整批单事务，失败全回滚。

为避免全量重锚误伤未核验的历史行，可用 --only 限定版本（逗号分隔，可重复传入）。
白名单外若仍存在漂移，脚本会在任何写库之前 fail-closed 中止；白名单内但账本已
一致、或生产尚未 success 的版本只提示、不写。

用法:
  python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod"            # 预览
  python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod" --apply     # 执行
  python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod" \
      --only 20261207160000,20261208080000 --apply                                  # 只对齐指定版本
  python3 scripts/align_migration_checksums.py --selftest                             # 纯函数自证（不连库）
"""

import argparse
import glob
import hashlib
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MIG_DIR = os.path.join(ROOT, 'database', 'migrations')


def sh(cmd, stdin=None, timeout=300):
    return subprocess.run(cmd, input=stdin, capture_output=True, text=True, timeout=timeout)


def parse_only(raw_values):
    """解析 --only：支持逗号分隔与重复传入，返回 int 版本集合。

    空段（首尾或连续逗号）容忍跳过；非纯数字 token 抛 ValueError，
    避免把拼写错误（如少一位、带空格以外的字符）静默当成「无此版本」。
    """
    versions = set()
    for raw in raw_values or []:
        for token in str(raw).split(','):
            token = token.strip()
            if not token:
                continue
            if not token.isdigit():
                raise ValueError(
                    '非法迁移版本号 %r：应为纯数字时间戳，多个版本用逗号分隔' % token
                )
            versions.add(int(token))
    return versions


def filter_todo(all_todo, only, applied, disk):
    """按白名单筛选待对齐项（纯函数，便于 selftest）。

    all_todo: [(version, filename, old_sha, new_sha), ...]，已按 version 排序。
    applied:  {version: old_sha}，仅含 success 的账本记录。
    disk:     {version: (filename, sha384)}，磁盘迁移文件。

    返回 (todo, outside, already_ok, not_applied, unknown)：
      todo          本次真正要 UPDATE 的漂移行；
      outside       漂移但不在白名单（only 模式下必须 fail-closed，不写库）；
      already_ok    白名单内但账本 checksum 已与磁盘一致；
      not_applied   白名单内、磁盘有文件但生产未 success（pending/failed，跳过）；
      unknown       白名单内但账本与磁盘都不存在（多半是版本号拼写错误）。

    不传白名单时 todo=all_todo、其余分类为空，保持历史全量行为。
    """
    if not only:
        return list(all_todo), [], [], [], []

    known = set(applied) | set(disk)
    unknown = sorted(v for v in only if v not in known)
    outside = [t for t in all_todo if t[0] not in only]
    todo = [t for t in all_todo if t[0] in only]

    already_ok = []
    not_applied = []
    for v in sorted(only):
        if v in applied and v in disk and applied[v] == disk[v][1]:
            already_ok.append(v)
        elif v in disk and v not in applied:
            not_applied.append(v)

    return todo, outside, already_ok, not_applied, unknown


def selftest():
    failures = []

    # parse_only：逗号分隔、重复传入、空白裁剪、空段容忍
    if parse_only(['20260101000001, 20260101000002', '20260101000003']) != {
        20260101000001, 20260101000002, 20260101000003
    }:
        failures.append('parse_only 未正确解析逗号/重复/空白')
    if parse_only(['1,,2,']) != {1, 2}:
        failures.append('parse_only 应容忍连续/首尾空段')
    if parse_only([]) != set():
        failures.append('空 --only 应为空集合')
    for bad in ('abc', '1.0', '-1', '12a'):
        try:
            parse_only([bad])
            failures.append('非法 token 未报错: %r' % bad)
        except ValueError:
            pass

    applied = {1: 'a', 2: 'b', 3: 'c'}
    disk = {1: ('f1.sql', 'x'), 2: ('f2.sql', 'b'), 3: ('f3.sql', 'y')}
    all_todo = [(1, 'f1.sql', 'a', 'x'), (3, 'f3.sql', 'c', 'y')]

    # 无白名单：全量返回，不产生分类
    todo, outside, already_ok, not_applied, unknown = filter_todo(
        all_todo, set(), applied, disk
    )
    if [t[0] for t in todo] != [1, 3] or outside or already_ok or not_applied or unknown:
        failures.append('无白名单时应返回全部漂移且无附加分类')

    # 白名单命中 1；2 已一致；3 漂移但在白名单外（outside 必须被识别）
    todo, outside, already_ok, not_applied, unknown = filter_todo(
        all_todo, {1, 2}, applied, disk
    )
    if [t[0] for t in todo] != [1]:
        failures.append('白名单筛选 todo 错误: %r' % todo)
    if [t[0] for t in outside] != [3]:
        failures.append('白名单外漂移未被识别: %r' % outside)
    if already_ok != [2]:
        failures.append('已一致版本未归类: %r' % already_ok)

    # 白名单内：1 已一致、9 未 success，二者都不进 todo
    applied2 = {1: 'x'}
    disk2 = {1: ('f1.sql', 'x'), 9: ('f9.sql', 'z')}
    todo, outside, already_ok, not_applied, unknown = filter_todo(
        [], {1, 9}, applied2, disk2
    )
    if todo or already_ok != [1] or not_applied != [9]:
        failures.append(
            '已一致/未应用归类错误: todo=%r ok=%r not_applied=%r'
            % (todo, already_ok, not_applied)
        )

    # 白名单版本在账本与磁盘都不存在：unknown
    _, _, _, _, unknown = filter_todo([], {99}, applied, disk)
    if unknown != [99]:
        failures.append('未知版本未识别: %r' % unknown)

    if failures:
        print('[ALIGN] SELFTEST FAIL', file=sys.stderr)
        for item in failures:
            print('  - %s' % item, file=sys.stderr)
        return 1
    print('[ALIGN] SELFTEST PASS：--only 解析 / 白名单筛选 / 白名单外 fail-closed / '
          '已一致·未应用·未知分类')
    return 0


def main():
    ap = argparse.ArgumentParser(
        description='把已应用但 checksum 漂移的迁移对齐到当前磁盘字节（默认 dry-run）'
    )
    ap.add_argument('--dsn', required=True)
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--reason', default='迁移文件在应用后被等价改写（schema 预置化 + 幂等护栏），库内效应已与现文件一致')
    ap.add_argument(
        '--only', action='append', default=[],
        help='只对齐指定版本，逗号分隔或重复传入；白名单外若仍有漂移则中止（fail-closed）',
    )
    args = ap.parse_args()

    try:
        only = parse_only(args.only)
    except ValueError as exc:
        print('参数错误: %s' % exc, file=sys.stderr)
        return 2

    out = sh(['psql', args.dsn, '-Atq', '-c',
              "SELECT version || '|' || encode(checksum,'hex') FROM _sqlx_migrations WHERE success"])
    if out.returncode != 0:
        print('读取记账失败: %s' % (out.stderr or '').strip(), file=sys.stderr)
        return 2
    applied = {}
    for line in out.stdout.splitlines():
        if line.strip():
            v, c = line.split('|')
            applied[int(v)] = c.lower()

    # 同一 version 多文件时沿用历史行为：取排序后的第一个（glob 已排序）。
    disk = {}
    for p in sorted(glob.glob(os.path.join(MIG_DIR, '*.sql'))):
        head = os.path.basename(p).split('_', 1)[0]
        if head.isdigit() and int(head) not in disk:
            with open(p, 'rb') as f:
                disk[int(head)] = (os.path.basename(p), hashlib.sha384(f.read()).hexdigest())

    all_todo = []
    for v in sorted(set(disk) & set(applied)):
        name, cur = disk[v]
        if cur != applied[v]:
            all_todo.append((v, name, applied[v], cur))

    todo, outside, already_ok, not_applied, unknown = filter_todo(
        all_todo, only, applied, disk
    )

    if unknown:
        print('错误：--only 中以下版本在 success 账本与磁盘文件中均不存在，已中止（未写库）: %s'
              % ', '.join(str(v) for v in unknown), file=sys.stderr)
        return 2

    if outside:
        print('错误：白名单外仍有 %d 条漂移，已中止（未写库）。请确认后扩大 --only，'
              '或先单独处置这些未核验版本：' % len(outside), file=sys.stderr)
        for v, name, old, new in outside:
            print('  %d  %s\n    %s -> %s' % (v, name, old[:16], new[:16]), file=sys.stderr)
        return 2

    print('漂移 %d 条' % len(todo))
    for v, name, old, new in todo:
        print('  %d  %s\n    %s -> %s' % (v, name, old[:16], new[:16]))

    if only:
        if already_ok:
            print('白名单内已一致（跳过）: %s' % ', '.join(str(v) for v in already_ok))
        if not_applied:
            print('白名单内未在生产 success（跳过）: %s'
                  % ', '.join(str(v) for v in not_applied))

    if not todo:
        print('无需对齐')
        return 0
    if not args.apply:
        print('\n(dry-run，加 --apply 执行)')
        return 0

    sql = ['BEGIN;',
           """CREATE TABLE IF NOT EXISTS _migration_checksum_audit (
                  version      bigint      NOT NULL,
                  old_checksum bytea       NOT NULL,
                  new_checksum bytea       NOT NULL,
                  aligned_by   text        NOT NULL DEFAULT current_user,
                  aligned_at   timestamptz NOT NULL DEFAULT now(),
                  reason       text,
                  PRIMARY KEY (version, aligned_at)
              );"""]
    for v, _n, _old, new in todo:
        reason = args.reason.replace("'", "''")
        sql.append(
            "INSERT INTO _migration_checksum_audit (version, old_checksum, new_checksum, reason)\n"
            "SELECT version, checksum, decode('%s','hex'), '%s' FROM _sqlx_migrations WHERE version = %d;"
            % (new, reason, v))
        sql.append("UPDATE _sqlx_migrations SET checksum = decode('%s','hex') WHERE version = %d;"
                   % (new, v))
    sql.append('COMMIT;')

    r = sh(['psql', args.dsn, '-q', '-v', 'ON_ERROR_STOP=1'], stdin='\n'.join(sql))
    if r.returncode != 0:
        print('对齐失败（已回滚）: %s' % (r.stderr or '').strip(), file=sys.stderr)
        return 1
    print('\n已对齐 %d 条，留痕写入 _migration_checksum_audit' % len(todo))
    return 0


if __name__ == '__main__':
    if '--selftest' in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
