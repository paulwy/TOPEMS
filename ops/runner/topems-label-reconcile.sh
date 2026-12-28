#!/bin/bash
# 标签纠偏：期望值以仓库基线 docs/ci/runner-inventory.json 为唯一权威。
# 宿主 /etc/topems/lane-inventory.tsv 只在「仓库拉不到」时回退（离线口径）。
#
# 语义：只加不删。历史实现是 PUT 全量替换，会把「基线里没有」的标签一并抹掉：
#   2026-12-26 spec 上线那次把 tail 从 14 台削到 2 台，必过检查 ci-fast（push 走 tail）
#   当场排不到机器，队列 24 条 run 全部 stalled，35 条 open PR 一起卡住。
#   要删标签必须人工；本脚本只把「机器上有、基线里没有」的标签记成 prune 待办。
# 依据：docs/ci/runner-label-contract.md §4。
exec 9>/var/lock/topems-label-reconcile.lock; flock -n 9 || exit 0
export HOME=/home/tykj
LOG=/var/log/topems-label-reconcile.log
TSV=/etc/topems/lane-inventory.tsv
RINV="repos/paulwy/TOPEMS/contents/docs/ci/runner-inventory.json?ref=main"
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }

sudo -n -u tykj -H gh api "repos/paulwy/TOPEMS/actions/runners?per_page=100" 2>/dev/null | tee /tmp/lr.json >/dev/null
[ -s /tmp/lr.json ] || { say "取 runner 列表失败，跳过"; exit 0; }

src=repo
sudo -n -u tykj -H gh api -H "Accept: application/vnd.github.raw" "$RINV" 2>/dev/null | tee /tmp/lr_inv.json >/dev/null
if [ ! -s /tmp/lr_inv.json ]; then
  src=tsv
  rm -f /tmp/lr_inv.json
  [ -r "$TSV" ] || { say "仓库基线不可达且无本地 TSV，跳过"; exit 0; }
fi

python3 - "$src" "$TSV" <<'PY' > /tmp/lr_add.sh
import json, sys

src, tsv = sys.argv[1], sys.argv[2]
api = {r["name"]: (r["id"], {l["name"] for l in r["labels"]})
       for r in json.load(open("/tmp/lr.json"))["runners"]}

if src == "repo":
    inv = json.load(open("/tmp/lr_inv.json"))
    base = set(inv.get("base_labels") or [])
    desired = {r["name"]: set(r.get("labels") or []) for r in inv.get("runners") or []}
else:
    base = set()
    desired = {}
    for line in open(tsv):
        p = line.rstrip("\n").split("\t")
        if len(p) >= 4:
            desired[p[0]] = {x for x in p[3].split(",") if x}
if not base:
    base = {"self-hosted", "Linux", "X64", "topems-ci"}

for name, want in sorted(desired.items()):
    if name not in api:
        continue                       # 基线有、API 无 → 交给 RL-8 报，不在此处理
    rid, cur = api[name]
    want = want | base
    cur_l = {x.lower() for x in cur}
    want_l = {x.lower() for x in want}
    add = sorted(x for x in want if x.lower() not in cur_l)
    prune = sorted(x for x in cur if x.lower() not in want_l)
    if prune:
        print("// prune-skip %s %s" % (name, ",".join(prune)))
    if not add:
        continue
    args = " ".join("-f labels[]=%s" % x for x in add)
    print('sudo -n -u tykj -H gh api -X POST "repos/paulwy/TOPEMS/actions/runners/%d/labels" %s >/dev/null 2>&1 && echo "%s"'
          % (rid, args, name))
PY

cnt=$(grep -vc '^//' /tmp/lr_add.sh 2>/dev/null); cnt=${cnt:-0}
prune=$(grep -c '^// prune-skip' /tmp/lr_add.sh 2>/dev/null); prune=${prune:-0}
if [ "$cnt" -gt 0 ]; then
  grep -v '^//' /tmp/lr_add.sh > /tmp/lr_add_run.sh
  bash /tmp/lr_add_run.sh 2>/dev/null | tr '\n' ' ' | cut -c1-400 >> "$LOG"
fi
say "基线=$src 补齐 $cnt 个 runner；prune 待人工 $prune 条"
if [ -f "$LOG" ]; then c=$(wc -l < "$LOG"); [ "$c" -gt 1000 ] && { tail -400 "$LOG" > "$LOG.tmp"; mv "$LOG.tmp" "$LOG"; }; fi
exit 0
