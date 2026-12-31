#!/usr/bin/env bash
# =============================================================================
# prefetch-actions-archive.sh v3.1  —  预热 runner 的 action 归档缓存
#   布局与 runner 一致：<CACHE>/<owner>_<repo>/<resolvedSha>.tar.gz
#
# 演进（2026-12-19）：
#   v1：API 解析 + 单镜像 → 未认证 60 次/小时，跑两轮就被限流（「失败 27/成功 0」）；
#       且镜像日志写进了 stdout，被 $(...) 吃成 URL 的一部分。
#   v3：git ls-remote 解析 + 镜像多选 + git 协议兜底（bare clone + git archive）。
#   v3.1：再加一条 **本地 sha 映射表**（/etc/topems/action-archive-sha-map.txt）。
#       ws01/ws06/ws08 这些宿主到 github.com 的 git 协议时通时不通，
#       原来整轮「FAIL resolve」拿不到 sha；映射表由控制面（ws04，gh 认证 5000/h）
#       生成后分发，弱网宿主只负责下载。
# =============================================================================
set -uo pipefail

CACHE="${ARCHIVE_CACHE_DIR:-/home/tykj/action-archive}"
SHA_MAP="${ARCHIVE_SHA_MAP:-/etc/topems/action-archive-sha-map.txt}"
ACTIONS_FILE="${ARCHIVE_ACTIONS_FILE:-/etc/topems/action-archive-actions.txt}"
MIRRORS=(
  "https://ghfast.top/https://github.com"
  "https://gh-proxy.com/https://github.com"
)
PROBE_SHA="b906affcce14559ad1aafd4ab0e942779e9f58b1"
PROBE_REPO="pnpm/action-setup"

ACTIONS=(
  actions/cache@v5
  actions/checkout@v4
  actions/checkout@v5
  actions/configure-pages@v5
  actions/deploy-pages@v4
  actions/download-artifact@v5
  actions/github-script@v7
  actions/setup-node@v4
  actions/setup-node@v5
  actions/setup-python@v5
  actions/upload-artifact@v5
  actions/upload-pages-artifact@v3
  anchore/sbom-action@v0
  aquasecurity/trivy-action@v0.36.0
  azure/setup-kubectl@v4
  docker/build-push-action@v6
  docker/login-action@v3
  docker/metadata-action@v5
  docker/setup-buildx-action@v3
  dorny/paths-filter@v4
  pnpm/action-setup@v4
)

ts()  { date '+%Y-%m-%d %H:%M:%S'; }
log() { echo "[$(ts)] $*" >&2; }

mkdir -p "$CACHE" || exit 1

resolve() {  # $1=repo $2=ref → sha（先查映射表，再 git ls-remote）
  local repo="$1" ref="$2" out sha
  if [ -r "$SHA_MAP" ]; then
    sha=$(awk -F'\t' -v k="$repo@$ref" '$1==k {print $2; exit}' "$SHA_MAP")
    if [ -n "$sha" ]; then echo "$sha"; return 0; fi
  fi
  case "$ref" in
    [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*) echo "$ref"; return 0 ;;
  esac
  out=$(timeout 20 git ls-remote "https://github.com/$repo" \
          "refs/tags/$ref^{}" "refs/tags/$ref" "refs/heads/$ref" 2>/dev/null)
  echo "$out" | awk '$2 ~ /\^\{\}$/ {print $1; exit}'
  echo "$out" | awk '$2 !~ /\^\{\}$/ {print $1; exit}'
}

mirror_ok() {  # $1=mirror
  local code
  code=$(curl -sL -o /dev/null -w '%{http_code}' -m 20 \
           "$1/$PROBE_REPO/archive/$PROBE_SHA.tar.gz" 2>/dev/null)
  [ "$code" = "200" ] || [ "$code" = "206" ]
}

git_fallback() {  # $1=repo $2=sha $3=out
  local repo="$1" sha="$2" out="$3" td rc
  td=$(mktemp -d) || return 1
  if timeout 180 git clone -q --bare "https://github.com/$repo" "$td/r.git" 2>/dev/null \
     && git -C "$td/r.git" cat-file -e "$sha^{commit}" 2>/dev/null; then
    git -C "$td/r.git" archive --format=tar.gz --prefix="$(basename "$repo")-$sha/" "$sha" > "$td/a.tar.gz" 2>/dev/null
    if [ -s "$td/a.tar.gz" ] && tar -tzf "$td/a.tar.gz" >/dev/null 2>&1; then
      mv "$td/a.tar.gz" "$out"; rc=0
    else rc=1; fi
  else rc=1; fi
  rm -rf "$td"
  return $rc
}

USABLE=()
for m in "${MIRRORS[@]}"; do
  if mirror_ok "$m"; then USABLE+=("$m"); log "镜像可用：$m"; else log "镜像跳过：$m"; fi
done
[ ${#USABLE[@]} -eq 0 ] && log "无可用 tarball 镜像，全部走 git 兜底"

if [ -r "$ACTIONS_FILE" ]; then
  mapfile -t ACTIONS < "$ACTIONS_FILE"
  log "清单来自 $ACTIONS_FILE（${#ACTIONS[@]} 条）"
fi

ok=0; skip=0; fail=0; gitfb=0
for item in "${ACTIONS[@]}"; do
  repo="${item%@*}"; ref="${item##*@}"
  sha=$(resolve "$repo" "$ref" | head -1)
  if [ -z "${sha:-}" ]; then log "FAIL resolve $item"; fail=$((fail+1)); continue; fi

  dir="$CACHE/${repo//\//_}"
  mkdir -p "$dir"
  out="$dir/$sha.tar.gz"
  if [ -s "$out" ] && tar -tzf "$out" >/dev/null 2>&1; then skip=$((skip+1)); continue; fi

  done_ok=0
  for m in "${USABLE[@]}"; do
    tmp="$out.part.$$"
    if curl -fsSL -m 180 "$m/$repo/archive/$sha.tar.gz" -o "$tmp" 2>/dev/null \
       && tar -tzf "$tmp" >/dev/null 2>&1; then
      mv "$tmp" "$out"; done_ok=1; ok=$((ok+1)); log "ok   $item ($sha)"
      break
    fi
    rm -f "$tmp"
  done
  if [ "$done_ok" = "0" ]; then
    if git_fallback "$repo" "$sha" "$out"; then
      gitfb=$((gitfb+1)); log "git  $item ($sha)"
    else
      fail=$((fail+1)); log "FAIL $item ($sha)"
    fi
  fi
done

log "完成：镜像新增 $ok / git 兜底 $gitfb / 已存在 $skip / 失败 $fail；缓存 $(du -sh "$CACHE" 2>/dev/null | cut -f1) / $(find "$CACHE" -name '*.tar.gz' | wc -l) 个归档"
[ "$fail" -eq 0 ]
