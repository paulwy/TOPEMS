#!/bin/bash
# 标签纠偏：以 inventory 为准，只修改不一致的 runner（每轮最多 40 个）
exec 9>/var/lock/topems-label-reconcile.lock; flock -n 9 || exit 0
export HOME=/home/tykj
LOG=/var/log/topems-label-reconcile.log
INV=/etc/topems/lane-inventory.tsv
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }
[ -r "$INV" ] || exit 0
sudo -n -u tykj -H gh api "repos/paulwy/TOPEMS/actions/runners?per_page=100" 2>/dev/null | tee /tmp/lr.json >/dev/null
python3 - <<'PY' > /tmp/lr_put.sh
import json
rs={r["name"]:(r["id"],{l["name"] for l in r["labels"]}-{"self-hosted","Linux","X64"}) for r in json.load(open("/tmp/lr.json"))["runners"]}
n=0
for l in open("/etc/topems/lane-inventory.tsv"):
    p=l.strip().split("\t")
    if len(p)<4: continue
    name,labels=p[0],set(p[3].split(","))
    if name not in rs: continue
    rid,cur=rs[name]
    if cur==labels: continue
    n+=1
    if n>200: break
    args=" ".join('-f labels[]=%s'%x for x in sorted(labels))
    print('sudo -n -u tykj -H gh api -X PUT "repos/paulwy/TOPEMS/actions/runners/%d/labels" %s >/dev/null 2>&1 && echo "%s"'%(rid,args,name))
PY
cnt=$(grep -c . /tmp/lr_put.sh 2>/dev/null); cnt=${cnt:-0}
[ "$cnt" -eq 0 ] && exit 0
bash /tmp/lr_put.sh | tr '\n' ' ' | cut -c1-400 >> "$LOG"
say "纠偏 $cnt 个 runner"
if [ -f "$LOG" ]; then c=$(wc -l < "$LOG"); [ "$c" -gt 1000 ] && { tail -400 "$LOG" > "$LOG.tmp"; mv "$LOG.tmp" "$LOG"; }; fi
exit 0
