#!/bin/bash
# 本地 codeload 镜像预热（v4）
# 解析 uses → commit sha，把 ref 形态和 sha 形态都灌进缓存；runner 2.339 实际请求的是 sha 形态
set -uo pipefail
LOOP=0
[ "${1:-}" = "--loop" ] && { LOOP=1; shift; }
LIST=${1:-/etc/codeload-mirror/warm-urls.txt}
USES=/etc/codeload-mirror/uses.tsv
SHAMAP=/etc/codeload-mirror/sha-map.tsv
LOG=/var/log/codeload-warm.log
REPO=/home/tykj/_work-7/TOPEMS/TOPEMS
PAR=8

log() { echo "[$(date '+%F %T')] $*" >> "$LOG"; }

# 1) 采集 uses（repo<TAB>ref）
collect_uses() {
  cd "$REPO" 2>/dev/null || return 0
  grep -rhoE 'uses:[[:space:]]*[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(/[^@[:space:]]+)?@[^[:space:]]+' .github/ 2>/dev/null \
    | sed 's/uses:[[:space:]]*//' \
    | awk -F'@' '{split($1,a,"/"); print a[1]"/"a[2]"\t"$2}' | sort -u > "$USES"
}

# 2) 解析 sha（gh 已认证，走 5000/h 配额）
resolve_shas() {
  touch "$SHAMAP"
  while IFS=$'\t' read -r repo ref; do
    [ -n "${repo:-}" ] || continue
    grep -qF "$repo@$ref" "$SHAMAP" && continue
    sha=$(sudo -n -u tykj -H gh api "repos/$repo/commits/$ref" --jq .sha 2>/dev/null | head -1)
    if [ -n "$sha" ]; then
      printf '%s@%s\t%s\n' "$repo" "$ref" "$sha" >> "$SHAMAP"
      log "解析 $repo@$ref -> ${sha:0:12}"
    else
      log "解析失败 $repo@$ref"
    fi
  done < "$USES"
}

# 3) 生成 URL 清单（ref 形态 + sha 形态）
build_list() {
  {
    while IFS=$'\t' read -r repo ref; do
      [ -n "${repo:-}" ] || continue
      echo "https://codeload.github.com/$repo/tar.gz/$ref"
    done < "$USES"
    while IFS=$'\t' read -r rr sha; do
      [ -n "${rr:-}" ] || continue
      repo=${rr%@*}
      echo "https://codeload.github.com/$repo/tar.gz/$sha"
    done < "$SHAMAP"
  } | sed 's|gitHub.com|github.com|' | sort -u > "$LIST"
}

one() {
  local u="$1" r code size t
  for try in 1 2 3; do
    r=$(curl -s -o /dev/null -m 240 -w "%{http_code} %{size_download} %{time_total}" "$u" 2>/dev/null)
    code=${r%% *}; size=$(echo "$r" | awk '{print $2}'); t=$(echo "$r" | awk '{print $3}')
    [ "$code" = "200" ] && [ "${size:-0}" -gt 1000 ] && { log "OK ${size}B ${t}s $u"; return 0; }
    log "重试$try code=$code size=$size $u"
    sleep 3
  done
  log "FAIL $u"
}
export -f one log; export LOG

pass() {
  collect_uses
  resolve_shas
  build_list
  log "=== 一轮开始，$(wc -l < "$LIST") 条，并发 $PAR ==="
  xargs -a "$LIST" -P "$PAR" -I{} bash -c 'one "$@"' _ {}
  log "=== 一轮结束，缓存 $(du -sh /var/cache/codeload | cut -f1) / $(find /var/cache/codeload -type f | wc -l) 个对象 ==="
}

if [ "$LOOP" -eq 1 ]; then while true; do pass; sleep 1800; done; else pass; fi
