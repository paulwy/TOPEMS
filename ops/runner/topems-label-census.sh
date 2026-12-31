#!/bin/bash
# TOPEMS runner 标签普查：重启/重注册后标签可能被清空，导致 heavy/io 静默归零
export PATH=/usr/local/bin:$PATH
LOG=/home/tykj/ci-watch/label-census.log
CSV=/home/tykj/ci-watch/labels.csv
ALERT="/mnt/c/Users/admin/Desktop/Runner标签告警.txt"
now=$(date "+%F %T")

raw=$(gh api 'repos/paulwy/TOPEMS/actions/runners?per_page=100' \
  --jq '.runners[]|"\(.name)\t\(.status)\t\([.labels[]?.name]|join("+"))"' 2>/dev/null)
if [ -z "$raw" ]; then
  echo "$now CHK-FAIL gh api 无返回" >> "$LOG"
  exit 0
fi

cnt() { echo "$raw" | awk -F'\t' -v L="$1" 'index("+"$3"+", "+"L"+")>0' | wc -l; }
bare=$(echo "$raw" | awk -F'\t' 'index("+"$3"+", "+topems-ci+")==0' | wc -l)

short=""; line="$now"
for spec in topems-ci:23 heavy:14 io:8 tail:4 lane-1:13 lane-2:14; do
  L=${spec%:*}; MIN=${spec#*:}; n=$(cnt "$L")
  line="$line $L=$n"
  [ "$n" -lt "$MIN" ] && short="$short $L=$n(<$MIN)"
done
line="$line bare=$bare"
echo "$line" >> "$LOG"
[ -s "$CSV" ] || echo "ts,topems_ci,heavy,io,tail,lane1,lane2,bare" > "$CSV"
echo "$(date -u +%FT%TZ),$(cnt topems-ci),$(cnt heavy),$(cnt io),$(cnt tail),$(cnt lane-1),$(cnt lane-2),$bare" >> "$CSV"
[ "$(wc -l < "$CSV")" -gt 366 ] && { tail -n 366 "$CSV" > "$CSV.tmp" && mv "$CSV.tmp" "$CSV"; }
[ "$(wc -l < "$LOG")" -gt 720 ] && { tail -n 720 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"; }

if [ -n "$short" ]; then
  printf "%s\n\n标签数量低于基线:%s\n\n基线: topems-ci>=23 heavy>=14 io>=8 tail>=4 lane-1>=13 lane-2>=14\n处理:\n  gh api -X POST repos/paulwy/TOPEMS/actions/runners/<id>/labels -f 'labels[]=heavy'\n" \
    "$now$short" "$short" > "$ALERT" 2>/dev/null
else
  [ -f "$ALERT" ] && rm -f "$ALERT"
fi

exit 0
