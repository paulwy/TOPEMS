#!/bin/bash
# 保证 inventory 内的 actions.runner.* unit 处于 enabled + active；被外部 disable/stop 后自愈
# 例外：`/etc/topems/lane-hold` 里列出的 lane 视为「有意下线」，不 enable / 不 start / 不重装（2027-01-02 加）
LOG=/var/log/runner-lane-guard.log
INV=/etc/topems/lane-inventory.tsv
HOLD=/etc/topems/lane-hold
in_inv() { awk -F'\t' -v n="$1" '$1==n{f=1} END{exit !f}' "$INV" 2>/dev/null; }

# 人工 hold：每行一个 lane（runner 名），`#` 起为注释，空行忽略，行内空格容忍。
# 语义＝「不自愈」，不主动杀正在跑的实例：停服由操作者自己 systemctl stop，hold 只负责不把它拉回来。
declare -A HELD=()
if [ -r "$HOLD" ]; then
  while IFS= read -r h; do
    [ -n "$h" ] && HELD["$h"]=1
  done < <(awk '{ sub(/\r$/, ""); sub(/#.*/, ""); sub(/^[[:space:]]+/, ""); sub(/[[:space:]]+$/, ""); if ($0 != "") print }' "$HOLD" 2>/dev/null)
fi
in_hold() { [ -n "${HELD[$1]:-}" ]; }

# hold 命中时每 10 分钟只记一条，避免 30s 一轮把日志刷满
hold_log() {  # $1=unit $2=state
  local m
  m="/run/runner-lane-guard.hold.$(basename "$1" .service)"
  if [ -e "$m" ] && [ -n "$(find "$m" -newermt '-10 minutes' -print 2>/dev/null)" ]; then
    return 0
  fi
  echo "$(date '+%F %T') hold skip $1 (state=${2:-unknown}, listed in $HOLD)" >> "$LOG"
  : > "$m" 2>/dev/null || true
}

# lane 名 -> runner 目录映射：判断「本条 lane 自己的 Runner.Worker 是否还在跑」用，
# 不用宿主级 pgrep（同宿主其他 lane 在跑 job 时不会挡住本 lane 的自愈）
declare -A DIRMAP=()
for dd in /opt/gh/runner-* /home/tykj/actions-runner-*; do
  [ -d "$dd" ] || continue
  case "$dd" in *.disabled*|*.broken*|*.old*|*service.d*|*retired*) continue;; esac
  [ -f "$dd/.runner" ] || continue
  an=$(grep -o '"agentName": *"[^"]*"' "$dd/.runner" 2>/dev/null | sed 's/.*"\([^"]*\)"$/\1/' | tr -d '\r')
  [ -n "$an" ] && DIRMAP["$an"]="$dd"
done

for f in /etc/systemd/system/actions.runner.*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f")
  nm=${u#actions.runner.paulwy-TOPEMS.}; nm=${nm%.service}
  in_inv "$nm" || continue
  st=$(systemctl is-active "$u" 2>/dev/null)
  if in_hold "$nm"; then
    hold_log "$u" "$st"
    continue
  fi
  en=$(systemctl is-enabled "$u" 2>/dev/null)
  if [ "$en" != "enabled" ]; then
    systemctl enable "$u" >/dev/null 2>&1
    echo "$(date '+%F %T') enable $u (was ${en:-unknown})" >> "$LOG"
  fi
  if [ "$st" = "inactive" ] || [ "$st" = "failed" ]; then
    d=${DIRMAP[$nm]:-}
    if [ -n "$d" ] && pgrep -f "$d/bin/Runner.Worker" >/dev/null 2>&1; then
      echo "$(date '+%F %T') skip start $u (was $st, own worker alive in $d)" >> "$LOG"
    else
      systemctl start "$u" >/dev/null 2>&1
      echo "$(date '+%F %T') start $u (was $st, dir=${d:-unknown})" >> "$LOG"
    fi
  fi
done

# retired 目录保持不可变
if [ -d /opt/gh/retired ] && ! lsattr -d /opt/gh/retired 2>/dev/null | grep -q '^....i'; then
  chattr +i /opt/gh/retired 2>/dev/null && echo "$(date '+%F %T') re-lock /opt/gh/retired" >> "$LOG"
fi

# unit 被删（svc.sh uninstall）→ 仅对 inventory 内 lane 重装；.disabled/.broken 目录一律跳过；hold 内的 lane 不管
for d in /opt/gh/runner-* /home/tykj/actions-runner-*; do
  [ -d "$d" ] || continue
  case "$d" in *.disabled*|*.broken*|*.old*|*service.d*|*retired*) continue;; esac
  [ -f "$d/.runner" ] || continue
  nm=$(grep -o '"agentName": *"[^"]*"' "$d/.runner" 2>/dev/null | sed 's/.*"\([^"]*\)"$/\1/' | tr -d '\r')
  [ -z "$nm" ] && continue
  in_inv "$nm" || continue
  in_hold "$nm" && continue
  u="actions.runner.paulwy-TOPEMS.$nm.service"
  if [ ! -e "/etc/systemd/system/$u" ]; then
    ( cd "$d" && sudo -n ./svc.sh install tykj >/dev/null 2>&1 )
    in_inv "$nm" && systemctl enable --now "$u" >/dev/null 2>&1
    echo "$(date '+%F %T') reinstall $u" >> "$LOG"
  fi
done
