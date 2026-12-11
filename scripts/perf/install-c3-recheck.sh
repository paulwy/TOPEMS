#!/usr/bin/env bash
# C3 权限投影采样器的安装与自检（在跑 prod 的 Mac 上执行，用户 xingzhai）
#
#   install-c3-recheck.sh --install   安装脚本+plist 到 $HOME/topems-runtime/perf，重载并触发一次 launchd 任务
#   install-c3-recheck.sh --check     纯自检：文件、launchd 状态、最后一行读数；不健康时退出码 1
#
# 目录约定（见 scripts/com.topems.c3-projection-recheck.plist 注释）：
#   运行时目录 $HOME/topems-runtime/perf —— 刻意在 git 克隆之外，
#   避免仓库内清理（`git clean -xfd` 之类）把未入库的采样器与读数一起扫掉。
set -euo pipefail

SELF_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LABEL="com.topems.c3-projection-recheck"
RUNTIME="${C3_RUNTIME_DIR:-$HOME/topems-runtime/perf}"
SCRIPT_SRC="$SELF_DIR/c3-projection-recheck.sh"
PLIST_SRC="$SELF_DIR/../$LABEL.plist"
PLIST_DST="$HOME/Library/LaunchAgents/$LABEL.plist"
UID_NUM="$(id -u)"

check_health() {
  local rc=0
  echo "== 文件 =="
  if [[ -x "$RUNTIME/c3-projection-recheck.sh" ]]; then
    echo "OK   $RUNTIME/c3-projection-recheck.sh"
  else
    echo "FAIL 缺可执行脚本：$RUNTIME/c3-projection-recheck.sh"; rc=1
  fi
  if [[ -f "$PLIST_DST" ]]; then
    echo "OK   $PLIST_DST"
  else
    echo "FAIL 缺 plist：$PLIST_DST"; rc=1
  fi

  echo "== launchd =="
  local st
  st="$(launchctl print "gui/$UID_NUM/$LABEL" 2>/dev/null || true)"
  if [[ -z "$st" ]]; then
    echo "FAIL 任务未加载（launchctl print 无输出）"; rc=1
  else
    echo "$st" | grep -E "^\s+(state|runs|last exit code) " | sed 's/^/  /' || true
    local exit_code
    exit_code="$(echo "$st" | sed -nE 's/.*last exit code = ([0-9]+).*/\1/p' | head -1)"
    if [[ -n "$exit_code" && "$exit_code" != "0" ]]; then
      echo "WARN 上次退出码 ${exit_code}（78=脚本路径不存在 EX_CONFIG，其它见日志）"
    fi
  fi

  echo "== 读数 =="
  if [[ -x "$RUNTIME/c3-projection-recheck.sh" ]]; then
    "$RUNTIME/c3-projection-recheck.sh" --check || rc=1
  fi
  return "$rc"
}

do_install() {
  mkdir -p "$RUNTIME" "$HOME/Library/LaunchAgents"
  install -m 0755 "$SCRIPT_SRC" "$RUNTIME/c3-projection-recheck.sh"
  # 模板里的路径以 $HOME 为根，安装时按本机 HOME 展开
  sed "s#/Users/xingzhai/topems-runtime#$HOME/topems-runtime#g" "$PLIST_SRC" > "$PLIST_DST"
  plutil -lint "$PLIST_DST" > /dev/null

  launchctl bootout "gui/$UID_NUM/$LABEL" 2>/dev/null || true
  launchctl bootstrap "gui/$UID_NUM" "$PLIST_DST"
  launchctl enable "gui/$UID_NUM/$LABEL"
  launchctl kickstart -k "gui/$UID_NUM/$LABEL"
  sleep 2
  echo "== 安装后自检 =="
  check_health
}

case "${1:-}" in
  --install) do_install ;;
  --check) check_health ;;
  *)
    sed -n '2,8p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 64
    ;;
esac
