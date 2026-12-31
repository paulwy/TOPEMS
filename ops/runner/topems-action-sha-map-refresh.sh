#!/usr/bin/env bash
# =============================================================================
# topems-action-sha-map-refresh.sh v2 — 刷新 action 清单 + ref→sha 映射表并分发
#
# 相对 v1 的两处升级：
#   1. **清单不再硬编码**：直接扫仓库里 `.github/workflows/**.yml` 与
#      `.github/actions/**/action.y*ml` 的 `uses:`，把 `owner/repo@ref` 抽出来。
#      这样工作流升级 action（`@v4`→`@v6`）或新增第三方 action 时，
#      清单、映射表、各宿主缓存会自动跟上，不再依赖人工同步两份列表。
#   2. 分发两份文件：`action-archive-actions.txt`（清单）+ `action-archive-sha-map.txt`（表）。
#      弱网宿主只读这两个文件，不再自己做 `git ls-remote`。
#
# 只在控制面 ws04 跑（有 gh 认证 5000/h + 池私钥），cron 每日 04:20。
# =============================================================================
set -uo pipefail

REPO=paulwy/TOPEMS
KEY=/home/tykj/.ssh/id_ws_pool
SSH_OPTS="-i $KEY -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8"
TMPD=$(mktemp -d)
trap 'rm -rf "$TMPD"' EXIT
OUT_LIST="$TMPD/actions.txt"
OUT_MAP="$TMPD/map.txt"

log() { echo "[$(date '+%F %T')] $*"; }

# ---- 1. 从仓库里抽 uses: 清单 ----------------------------------------------
scan_files() {  # 输出一堆 .yml/.yaml 的 path
  gh api "repos/$REPO/git/trees/main?recursive=1" --jq \
    '.tree[]|select(.type=="blob")|select(.path|test("^\\.github/(workflows|actions)/.*\\.ya?ml$"))|.path' 2>/dev/null
}

: > "$OUT_LIST"
for path in $(scan_files); do
  gh api "repos/$REPO/contents/$path" --jq '.content' 2>/dev/null \
    | tr -d '\n' | base64 -d 2>/dev/null \
    | sed -E 's/#.*$//' | grep -oE 'uses:[[:space:]]*[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+@[A-Za-z0-9_.-]+' \
    | sed -E 's/uses:[[:space:]]*//' >> "$OUT_LIST"
done
sort -u "$OUT_LIST" -o "$OUT_LIST"
log "清单：$(wc -l < "$OUT_LIST") 条（来自仓库工作流/复合 action）"
sed 's/^/    /' "$OUT_LIST"

if [ ! -s "$OUT_LIST" ]; then log "清单为空（API 失败？），保留旧文件不更新"; exit 1; fi

# ---- 2. 解析 ref → sha ------------------------------------------------------
: > "$OUT_MAP"
fail=0; total=0
while IFS= read -r item; do
  [ -z "$item" ] && continue
  total=$((total+1))
  repo="${item%@*}"; ref="${item##*@}"
  j=$(timeout 25 gh api "repos/$repo/git/ref/tags/$ref" 2>/dev/null) \
    || j=$(timeout 25 gh api "repos/$repo/git/ref/heads/$ref" 2>/dev/null) \
    || { log "  FAIL $item"; fail=$((fail+1)); continue; }
  s=$(printf '%s' "$j" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d["object"]["sha"],d["object"]["type"])' 2>/dev/null)
  sha=$(echo "$s" | awk '{print $1}'); typ=$(echo "$s" | awk '{print $2}')
  if [ "$typ" = "tag" ] && [ -n "$sha" ]; then
    sha=$(timeout 25 gh api "repos/$repo/git/tags/$sha" --jq .object.sha 2>/dev/null)
  fi
  if [ -n "${sha:-}" ]; then printf '%s\t%s\n' "$item" "$sha" >> "$OUT_MAP"
  else log "  FAIL $item"; fail=$((fail+1)); fi
done < "$OUT_LIST"
sort -u "$OUT_MAP" -o "$OUT_MAP"

if [ "$fail" -gt $((total / 3)) ]; then
  log "解析失败 $fail/$total，本次不更新（保留旧表）"; exit 1
fi

# ---- 3. 落地本机 + 分发 -----------------------------------------------------
install_one() {  # $1=src $2=dst
  sudo -n install -o root -g root -m 644 "$1" "$2"
}
install_one "$OUT_LIST" /etc/topems/action-archive-actions.txt
install_one "$OUT_MAP"  /etc/topems/action-archive-sha-map.txt
log "本机：清单 $(wc -l < /etc/topems/action-archive-actions.txt) 行 / 表 $(wc -l < /etc/topems/action-archive-sha-map.txt) 行"

push_file() {  # $1=host $2=src $3=dst
  local h=$1 src=$2 dst=$3 want have
  want=$(sha256sum "$src" | cut -d' ' -f1)
  have=$(ssh $SSH_OPTS admin@"$h" "bash -c \"sha256sum $dst 2>/dev/null | cut -d' ' -f1\"" 2>/dev/null || true)
  [ "$want" = "$have" ] && { echo "  $h $(basename "$dst") 已是最新"; return 0; }
  if ssh $SSH_OPTS admin@"$h" 'bash -c "cat > /tmp/x.new"' < "$src" 2>/dev/null \
     && ssh $SSH_OPTS admin@"$h" "bash -c \"sudo -n install -o root -g root -m 644 /tmp/x.new $dst && rm -f /tmp/x.new\"" 2>/dev/null; then
    echo "  $h $(basename "$dst") 已更新"
  else
    echo "  $h $(basename "$dst") FAIL"
  fi
}

for h in ws01 ws03 ws06 ws07 ws08 ws09 ws10; do
  push_file "$h" "$OUT_LIST" /etc/topems/action-archive-actions.txt
  push_file "$h" "$OUT_MAP"  /etc/topems/action-archive-sha-map.txt
done
log "完成"
