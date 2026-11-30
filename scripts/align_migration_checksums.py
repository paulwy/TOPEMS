#!/usr/bin/env python3
"""把 checksum 漂移的迁移记录对齐到当前文件（以库内已发生的效应为准）。

默认 dry-run，只有 --apply 才写库。写库时先在 _migration_checksum_audit 留痕，
再更新 _sqlx_migrations.checksum，整批单事务，失败全回滚。

用法:
  python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod"            # 预览
  python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod" --apply     # 执行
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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--dsn', required=True)
    ap.add_argument('--apply', action='store_true')
    ap.add_argument('--reason', default='迁移文件在应用后被等价改写（schema 预置化 + 幂等护栏），库内效应已与现文件一致')
    args = ap.parse_args()

    out = sh(['psql', args.dsn, '-Atq', '-c',
              "SELECT version || '|' || encode(checksum,'hex') FROM _sqlx_migrations WHERE success"])
    if out.returncode != 0:
        print('读取记账失败: %s' % (out.stderr or '').strip(), file=sys.stderr)
        sys.exit(2)
    applied = {}
    for line in out.stdout.splitlines():
        if line.strip():
            v, c = line.split('|')
            applied[int(v)] = c.lower()

    files = {}
    for p in sorted(glob.glob(os.path.join(MIG_DIR, '*.sql'))):
        head = os.path.basename(p).split('_', 1)[0]
        if head.isdigit():
            files.setdefault(int(head), []).append(p)

    todo = []
    for v in sorted(set(files) & set(applied)):
        p = files[v][0]
        with open(p, 'rb') as f:
            cur = hashlib.sha384(f.read()).hexdigest()
        if cur != applied[v]:
            todo.append((v, os.path.basename(p), applied[v], cur))

    print('漂移 %d 条' % len(todo))
    for v, n, old, new in todo:
        print('  %d  %s\n    %s -> %s' % (v, n, old[:16], new[:16]))
    if not todo:
        print('无需对齐')
        return
    if not args.apply:
        print('\n(dry-run，加 --apply 执行)')
        return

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
        sys.exit(1)
    print('\n已对齐 %d 条，留痕写入 _migration_checksum_audit' % len(todo))


if __name__ == '__main__':
    main()
