#!/bin/bash
# 保证 inventory 内的 actions.runner.* unit 处于 enabled + active；被外部 disable/stop 后自愈
LOG=/var/log/runner-lane-guard.log
INV=/etc/topems/lane-inventory.tsv
in_inv() { awk -F'\t' -v n="$1" '$1==n{f=1} END{exit !f}' "$INV" 2>/dev/null; }

for f in /etc/systemd/system/actions.runner.*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f")
  nm=${u#actions.runner.paulwy-TOPEMS.}; nm=${nm%.service}
  in_inv "$nm" || continue
  en=$(systemctl is-enabled "$u" 2>/dev/null)
  if [ "$en" != "enabled" ]; then
    systemctl enable "$u" >/dev/null 2>&1
    echo "$(date '+%F %T') enable $u (was ${en:-unknown})" >> "$LOG"
  fi
  st=$(systemctl is-active "$u" 2>/dev/null)
  if [ "$st" = "inactive" ] || [ "$st" = "failed" ]; then
    if ! pgrep -f "runner-.*/bin/Runner.Worker" >/dev/null 2>&1; then
      systemctl start "$u" >/dev/null 2>&1
      echo "$(date '+%F %T') start $u (was $st)" >> "$LOG"
    fi
  fi
done

# retired 目录保持不可变
if [ -d /opt/gh/retired ] && ! lsattr -d /opt/gh/retired 2>/dev/null | grep -q '^....i'; then
  chattr +i /opt/gh/retired 2>/dev/null && echo "$(date '+%F %T') re-lock /opt/gh/retired" >> "$LOG"
fi

# unit 被删（svc.sh uninstall）→ 仅对 inventory 内 lane 重装；.disabled/.broken 目录一律跳过
for d in /opt/gh/runner-* /home/tykj/actions-runner-*; do
  [ -d "$d" ] || continue
  case "$d" in *.disabled*|*.broken*|*.old*|*service.d*|*retired*) continue;; esac
  [ -f "$d/.runner" ] || continue
  nm=$(grep -o '"agentName": *"[^"]*"' "$d/.runner" 2>/dev/null | sed 's/.*"\([^"]*\)"$/\1/' | tr -d '\r')
  [ -z "$nm" ] && continue
  in_inv "$nm" || continue
  u="actions.runner.paulwy-TOPEMS.$nm.service"
  if [ ! -e "/etc/systemd/system/$u" ]; then
    ( cd "$d" && sudo -n ./svc.sh install tykj >/dev/null 2>&1 )
    in_inv "$nm" && systemctl enable --now "$u" >/dev/null 2>&1
    echo "$(date '+%F %T') reinstall $u" >> "$LOG"
  fi
done
