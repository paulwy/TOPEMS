#!/bin/bash
LOG=/var/log/topems-disk-watch.log
STAMP=$(date '+%Y-%m-%d %H:%M:%S')
HOST=$(hostname)
OUT=""
for m in / /mnt/c /mnt/d /mnt/e; do
  [ -d "$m" ] || continue
  line=$(df -BG "$m" 2>/dev/null | tail -1)
  [ -z "$line" ] && continue
  avail=$(echo "$line" | awk '{print $4}' | tr -d 'G')
  pct=$(echo "$line" | awk '{print $5}' | tr -d '%')
  mp=$(echo "$line" | awk '{print $6}')
  case "$avail" in ''|*[!0-9]*) continue;; esac
  case "$pct" in ''|*[!0-9]*) continue;; esac
  if [ "$avail" -lt 15 ] || [ "$pct" -ge 95 ]; then flag=WARN
  elif [ "$avail" -lt 30 ] || [ "$pct" -ge 90 ]; then flag=LOW
  else flag=OK; fi
  OUT="${OUT}${STAMP} ${HOST} ${flag} mount=${mp} free_GB=${avail} use=${pct}%"$'\n'
done
printf '%s' "$OUT" >> "$LOG"
if [ -f "$LOG" ] && [ "$(wc -l < "$LOG")" -gt 3000 ]; then
  tail -n 2000 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
fi
