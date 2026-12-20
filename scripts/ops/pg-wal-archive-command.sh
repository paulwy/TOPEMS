#!/usr/bin/env bash
# pg-wal-archive-command.sh — PostgreSQL archive_command 包装：把 WAL 段原子写入本地归档目录。
#
# 在 postgresql.conf 中配置（路径按实际安装，PG18 Homebrew；推荐用 ALTER SYSTEM，见 runbook）：
#   archive_mode    = on
#   archive_command = '/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-archive-command.sh %p %f'
#   archive_timeout = 300s
#
# 设计要点：
#   - 先写 <name>.tmp.<pid> 再 rename，避免 PostgreSQL 读到半成品；
#   - 目标已存在且字节一致时视为 PG 重试（幂等成功）；内容不同则失败并告警，绝不覆盖；
#   - 源文件不存在时给出独立错误（不能误报成“内容冲突”）；
#   - sync 失败至少写一行到 PG 日志（stderr），不静默吞掉；
#     注意 macOS 无参 sync 会刷整机脏页（含 SMB 挂载卷），QNAP 挂载时可能拖慢每次归档，
#     若实测归档积压，按 runbook §7 评估改为文件级 fsync（勿直接删 sync）；
#   - 只写本机磁盘作为暂存；异机副本由 pg-wal-offsite-sync.sh 异步 rsync 到 QNAP/TC。
#
# 注意：archive_mode 是 postmaster 级参数，开启需重启 PostgreSQL（见 runbook）。
set -euo pipefail

SRC="${1:-}"
WAL_NAME="${2:-}"
ARCHIVE_DIR="${TOPEMS_WAL_ARCHIVE_DIR:-/Users/xingzhai/topems/pg-wal-archive}"

if [[ -z "$SRC" || -z "$WAL_NAME" ]]; then
  echo "usage: $0 <wal-path> <wal-filename>" >&2
  exit 2
fi

# 源 WAL 必须存在；PG 重试时理论上不会出现“源已被回收”，出现即异常，单独报错。
if [[ ! -f "$SRC" ]]; then
  echo "WAL archive source missing: $SRC ($WAL_NAME)" >&2
  exit 1
fi

mkdir -p "$ARCHIVE_DIR"
DST="$ARCHIVE_DIR/$WAL_NAME"

if [[ -f "$DST" ]]; then
  if cmp -s "$SRC" "$DST"; then
    # 同一 WAL 段重复归档（PG 重试），幂等成功。
    exit 0
  fi
  echo "WAL archive conflict: $DST already exists with different content" >&2
  exit 1
fi

TMP="$DST.tmp.$$"
cleanup() { rm -f "$TMP" 2>/dev/null || true; }
trap cleanup EXIT

cp "$SRC" "$TMP"
# 尽力刷盘；失败不阻断 rename（PG 已把归档视为成功），但必须在 PG 日志留痕。
# 无参 sync 在 macOS 会连带刷 SMB 等挂载卷；若归档延迟明显，按 runbook §7 评估文件级落盘。
if ! sync 2>/dev/null; then
  echo "WAL archive warning: sync failed for ${WAL_NAME}（仍尝试原子 rename）" >&2
fi
mv "$TMP" "$DST"

exit 0
