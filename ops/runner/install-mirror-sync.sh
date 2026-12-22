#!/usr/bin/env bash
# install-mirror-sync.sh — 在单个 runner 宿主（WSL 内）安装 gh-mirror-sync.sh
#
# 不直接调用。由 deploy-mirror-sync.sh 随 gh-mirror-sync.sh 一起 scp 到
# C:/Windows/Temp/ 后，在该机器的 WSL 里执行：
#   wsl.exe -d <distro> -e bash /mnt/c/Windows/Temp/install-mirror-sync.sh
#
# 为什么单独成文件：`wsl.exe -e bash -lc '<长脚本>'` 会被 Windows 命令行层吃掉引号，
# 报 `unexpected EOF while looking for matching '`。传文件 + 执行文件是唯一可靠路径。
set -uo pipefail

SRC=/mnt/c/Windows/Temp/gh-mirror-sync.new.sh
TGT=/home/tykj/bin/gh-mirror-sync.sh
OWNER=tykj
GROUP=tykj
MODE=755

echo "host=$(hostname)"

if [ ! -f "$SRC" ]; then echo "MISSING_SRC $SRC"; exit 2; fi
tr -d '\r' < "$SRC" > /tmp/gh-mirror-sync.new.sh
bash -n /tmp/gh-mirror-sync.new.sh || { echo "SYNTAX_FAIL"; exit 3; }

mkdir -p "$(dirname "$TGT")" 2>/dev/null || true

# 备份（保留原有属主，失败不阻断）
if [ -f "$TGT" ]; then
  BAK="$TGT.bak-$(date +%Y%m%d)"
  [ -f "$BAK" ] || cp -p "$TGT" "$BAK" 2>/dev/null || true
fi

installed=0
if install -o "$OWNER" -g "$GROUP" -m "$MODE" /tmp/gh-mirror-sync.new.sh "$TGT" 2>/dev/null; then
  installed=1
fi
if [ "$installed" = 0 ]; then
  # 目录属主可能是 root（ws04 就是这样），需要 sudo
  if command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
    sudo -n install -o "$OWNER" -g "$GROUP" -m "$MODE" /tmp/gh-mirror-sync.new.sh "$TGT" || { echo "INSTALL_FAIL(sudo)"; exit 4; }
    installed=1
  else
    echo "INSTALL_FAIL(no permission, no passwordless sudo)"
    exit 4
  fi
fi

# lock 用 660（owner tykj:tykj）而不是 666：
# cron 里的 `flock -n 9 || exit 0` 是**静默跳过**，若任何用户都能预先创建并持锁，
# 同步会停止且日志里什么都没有。root 不受文件权限限制，ws07/ws09 手工排障照样能跑。
touch /tmp/gh-mirror-sync.lock 2>/dev/null || true
chown tykj:tykj /tmp/gh-mirror-sync.lock 2>/dev/null || true
chmod 660 /tmp/gh-mirror-sync.lock 2>/dev/null && echo "lock chmod 660" || true

ls -l "$TGT"
md5sum "$TGT" /tmp/gh-mirror-sync.new.sh
exit 0
