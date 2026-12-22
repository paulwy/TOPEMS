#!/usr/bin/env bash
# gh-mirror-sync.sh — TOPEMS 本地 git 镜像同步（自托管 runner 集群）
#
# 部署位置：/home/tykj/bin/gh-mirror-sync.sh（属主 tykj:tykj，755）
# 调度：/etc/cron.d/topems-gh-mirror → */3 * * * * tykj /home/tykj/bin/gh-mirror-sync.sh
# 消费方：/usr/bin/git 是 topems-git-shim，MIRROR=git://127.0.0.1/TOPEMS.git
#
# 为什么需要这个文件（2026-12-22）：
#   原脚本只做 `git fetch --prune --tags`，从不 repack。每 3 分钟一次同步就新增一个 pack，
#   实测 2 天涨到 56~78 个 pack / 8400+ loose，clone 从 3 秒退化到 39 秒，
#   直接把 ws03 的 CI checkout 拖到 616 秒超时。
#
# 三道保护（缺一不可）：
#   1) compact：pack 数 > THRESHOLD 且距上次 compact 超过 COOLDOWN 才全量 repack；
#   2) 与 CI 互斥：宿主上有活跃 Runner.Worker 就跳过本轮 compact（不是降优先级，是不参与竞争）；
#   3) 低优先级：ionice -c3 + nice -n 19，即使开始跑也不抢 IO/CPU。
#   2 和 3 都是 2026-12-22 的教训——只做 3 不够：clippy 的链接阶段是突发 IO，
#   idle 类 IO 仍会排队把 Rust Lint 拖过 45 分钟上限。
#
# 第四道：源校验（2026-12-22 决策 D2，见 RUNBOOK「D2」一节）
#   本脚本从三个第三方代理拉取，而这份 mirror 就是 runner 的检出源。`git fetch` 不校验
#   签名，代理方可以把某个 commit 换成另一份**合法**历史，CI 照样检出、编译、发产物；
#   `git fsck` 只查对象损坏，查不出这种替换。所以 fetch 之后必须做**哈希对账**，不通过就
#   回滚本次 refs、保留上一份可用镜像（fail-closed）。
#   TOPEMS_MIRROR_VERIFY=quorum（默认，直连不通时要求两个不同代理一致）
#                        =strict（只认直连，不通就不更新）
#                        =off（仅排障，日志留 WARN）
#
# 验证：
#   bash gh-mirror-sync.sh                       # 手跑一次，看 sync.log
#   git -C /home/tykj/gh-mirror/TOPEMS.git count-objects -v | grep packs
#   tail -5 /home/tykj/gh-mirror/sync.log        # 出现 "compact ok packs=N -> M" 即生效
set -uo pipefail
export PATH=/usr/local/bin:/usr/bin:/bin

M=${TOPEMS_MIRROR:-/home/tykj/gh-mirror/TOPEMS.git}
LOG=${TOPEMS_MIRROR_LOG:-/home/tykj/gh-mirror/sync.log}
LOCK=${TOPEMS_MIRROR_LOCK:-/tmp/gh-mirror-sync.lock}
GIT=${TOPEMS_MIRROR_GIT:-/usr/bin/git.real}
[ -x "$GIT" ] || GIT=/usr/lib/git-core/git

# compact 触发条件
THRESHOLD=${TOPEMS_MIRROR_PACK_THRESHOLD:-20}   # pack 数超过就考虑 compact
COOLDOWN=${TOPEMS_MIRROR_COMPACT_COOLDOWN:-3600} # 两次 compact 最小间隔（秒）
# 让路判据：宿主有 Runner.Worker 且 load1 > 核数 * 该比例 时让路
LOAD_PCT=${TOPEMS_MIRROR_LOAD_PCT:-70}
# 保底：距上次 compact 超过这么多秒就无条件做一次（仍走 ionice）。
# 没有保底的话，多 runner 宿主 24 小时都有 job，"有 worker 就让路"会把 compact 永久饿死
# ——2026-12-22 实测：本机 WSL 常驻 8 个 Runner.Worker，首版判据导致 compact 一次都没跑到。
FORCE_AFTER=${TOPEMS_MIRROR_FORCE_AFTER:-43200}

case "${1:-}" in
  --selftest) SELFTEST=1 ;;
  "") ;;
  *) echo "未知参数: $1" >&2; exit 64 ;;
esac

active_workers() {
  # 宿主上正在跑的 GitHub Actions Job 数。
  local n
  n=$(ps -eo args 2>/dev/null | grep -c '[R]unner.Worker' || true)
  echo "${n:-0}"
}

load1_x100() {
  # /proc/loadavg 第一列，放大 100 倍避免浮点运算
  awk '{printf "%d\n", $1 * 100}' /proc/loadavg
}

compact_if_needed() {
  local pck now last t0 pck2 workers load cores busy defer
  pck=$("$GIT" -C "$M" count-objects -v 2>/dev/null | awk '/^packs:/{print $2}')
  pck=${pck:-0}
  [ "$pck" -gt "$THRESHOLD" ] || return 0

  now=$(date +%s)
  last=$(cat "$M/.last-compact" 2>/dev/null || echo 0)
  last_try=$(cat "$M/.last-attempt" 2>/dev/null || echo 0)
  # 成功与失败都要退避。repack 被 timeout 300 打断时最需要退避：3 分钟的 cron
  # 会让它每轮重新起跑，占空比 5/6，正好把本脚本要保护的 CI IO 占满。
  [ $((now - last)) -gt "$COOLDOWN" ] || return 0
  [ $((now - last_try)) -gt "$COOLDOWN" ] || return 0

  # 保护 2：宿主正被 CI 重压时让路（3 分钟后 cron 自然重试）。
  workers=$(active_workers)
  load=$(load1_x100)          # 放大 100 倍，例如 14.01 → 1401
  cores=$(nproc)
  busy=0
  # 用 x100 单位直接比，避免整除把 14.01 截成 14 而漏判繁忙
  [ "$load" -gt $(( cores * LOAD_PCT )) ] && busy=1
  load_raw=${load%??}.${load: -2}
  defer=0
  if [ "$workers" -gt 0 ] && [ "$busy" -eq 1 ] && [ $((now - last)) -lt "$FORCE_AFTER" ]; then
    defer=1
  fi
  if [ "$defer" -eq 1 ]; then
    echo "[$(date -Is)] compact deferred: packs=$pck workers=$workers load=$load_raw cores=$cores" >> "$LOG"
    return 0
  fi

  t0=$now
  # 保护 3：最低 IO / CPU 优先级。
  if timeout 300 ionice -c3 nice -n 19 "$GIT" -C "$M" repack -a -d -q 2>/dev/null; then
    ionice -c3 nice -n 19 "$GIT" -C "$M" prune-packed 2>/dev/null || true
    echo "$now" > "$M/.last-compact"
    pck2=$("$GIT" -C "$M" count-objects -v 2>/dev/null | awk '/^packs:/{print $2}')
    echo "[$(date -Is)] compact ok packs=$pck -> ${pck2:-?} $(( $(date +%s) - t0 ))s workers=$workers load=$load_raw" >> "$LOG"
  else
    # 记失败时间戳，否则下一轮 cron（3 分钟后）会立刻重放一次 300 秒的 repack。
    echo "$now" > "$M/.last-attempt"
    echo "[$(date -Is)] compact FAILED packs=$pck workers=$workers load=$load_raw（${COOLDOWN}s 内不再重试）" >> "$LOG"
  fi
}

# ---------- 源校验（决策 D2） ----------
VERIFY=${TOPEMS_MIRROR_VERIFY:-quorum}
DIRECT_URL=${TOPEMS_MIRROR_DIRECT:-https://github.com/paulwy/TOPEMS.git}
PROXIES=(
  "https://ghfast.top/https://github.com/paulwy/TOPEMS.git"
  "https://ghproxy.net/https://github.com/paulwy/TOPEMS.git"
  "https://gh-proxy.com/https://github.com/paulwy/TOPEMS.git"
)
VERIFY_SRC=unknown

# 取某个源的 heads，输出 `sha refs/heads/x`（一行一条）。$1 支持 url 或 file://（自证用）。
heads_of() {
  case "$1" in
    file://*) sed -e 's/[[:space:]]*$//' -e '/^$/d' "${1#file://}" 2>/dev/null ;;
    *) timeout 90 "$GIT" ls-remote --heads "$1" 2>/dev/null \
         | awk 'NF >= 2 { print $1 " " $2 }' ;;
  esac
}

# 比对权威列表与镜像列表，打印不一致项。$1=权威 $2=镜像
#   远端有 & 镜像有 & SHA 不同	→ 内容被替换
#   远端有 & 镜像没有		→ 少同步（不算篡改，下一轮会补）
#   远端没有 & 镜像有		→ 凭空多出的分支，必须报
diff_heads() {
  awk 'NR == FNR { r[$2] = $1; next }
       {
         if ($2 in r) { seen[$2] = 1; if (r[$2] != $1) print $2 "\tmirror=" $1 "\tremote=" r[$2] }
         else print $2 "\tmirror=" $1 "\tremote=absent"          # 凭空多出来的分支
       }
       END { for (k in r) if (!(k in seen)) print k "\tmirror=missing\tremote=" r[k] }' "$1" "$2" \
    | while IFS=$'\t' read -r ref detail; do
        [ -n "$ref" ] || continue
        # mirror=missing 是「还没同步到」，不是篡改：下一轮会补上，不计入失败
        case "$detail" in *"mirror=missing"*) continue ;; esac
        printf '%s\t%s\n' "$ref" "$detail"
      done
}

# 返回 0=通过 1=不一致 2=拿不到独立证据。$1=本次 fetch 成功的源（只为日志）
verify_mirror() {
  local used=$1 lf f1 f2 d picked p
  lf=$(mktemp); f1=$(mktemp); f2=$(mktemp)
  "$GIT" -C "$M" for-each-ref --format='%(objectname) %(refname)' refs/heads > "$lf"

  if [ "$VERIFY" = "off" ]; then
    VERIFY_SRC="off"
    echo "[$(date -Is)] WARN source-verify off（排障模式，本轮未校验）used=$used" >> "$LOG"
    rm -f "$lf" "$f1" "$f2"; return 0
  fi

  if heads_of "$DIRECT_URL" > "$f1" && [ -s "$f1" ]; then
    VERIFY_SRC="direct"
  elif [ "$VERIFY" = "strict" ]; then
    echo "[$(date -Is)] WARN source-verify: 直连不可用，strict 模式不更新镜像 used=$used" >> "$LOG"
    rm -f "$lf" "$f1" "$f2"; return 2
  else
    # quorum：换两个不同于本次的代理，两者结果必须一致才当权威
    picked=()
    for p in "${PROXIES[@]}"; do
      [ "$p" = "$used" ] && continue
      picked+=("$p")
      [ "${#picked[@]}" -ge 2 ] && break
    done
    if [ "${#picked[@]}" -lt 2 ]; then
      echo "[$(date -Is)] WARN source-verify: 可用代理不足两个，无法构成 quorum used=$used" >> "$LOG"
      rm -f "$lf" "$f1" "$f2"; return 2
    fi
    if ! heads_of "${picked[0]}" > "$f1" || [ ! -s "$f1" ] \
       || ! heads_of "${picked[1]}" > "$f2" || [ ! -s "$f2" ]; then
      echo "[$(date -Is)] WARN source-verify: quorum 取数失败（${picked[0]} / ${picked[1]}）" >> "$LOG"
      rm -f "$lf" "$f1" "$f2"; return 2
    fi
    if ! diff -q <(sort "$f1") <(sort "$f2") >/dev/null 2>&1; then
      echo "[$(date -Is)] WARN source-verify: 两个代理给出的 heads 不一致，无法判定权威（${picked[0]} vs ${picked[1]}）" >> "$LOG"
      rm -f "$lf" "$f1" "$f2"; return 2
    fi
    VERIFY_SRC="quorum"
    echo "[$(date -Is)] source-verify: 直连不可用，已用 quorum（${picked[0]##*/} vs ${picked[1]##*/}）" >> "$LOG"
  fi

  d=$(diff_heads "$f1" "$lf")
  if [ -n "$d" ]; then
    echo "[$(date -Is)] ALERT source-mismatch src=$VERIFY_SRC used=$used" >> "$LOG"
    printf '%s\n' "$d" | head -5 | sed 's/^/    /' >> "$LOG"
    rm -f "$lf" "$f1" "$f2"; return 1
  fi
  rm -f "$lf" "$f1" "$f2"
  return 0
}

# 校验失败时把 refs/heads 恢复到 fetch 之前的快照（$1），并删掉本次凭空多出的分支。
# 标签不回滚：tag 不参与 CI 检出，留着也不会被构建。
rollback_refs() {
  local prev=$1 now
  now=$(mktemp)
  "$GIT" -C "$M" for-each-ref --format='%(objectname) %(refname)' refs/heads > "$now"
  while read -r sha ref; do
    [ -n "${ref:-}" ] || continue
    "$GIT" -C "$M" update-ref "$ref" "$sha" 2>/dev/null || true
  done < "$prev"
  awk 'NR == FNR { p[$2] = 1; next } !($2 in p) { print $2 }' "$prev" "$now" \
    | while read -r ref; do
        [ -n "${ref:-}" ] || continue
        "$GIT" -C "$M" update-ref -d "$ref" 2>/dev/null || true
      done
  rm -f "$now"
}

# ---------- 自证（--selftest） ----------
# 源校验是安全判据，不能只靠人肉推演；这 6 条覆盖「一致 / 被替换 / 少同步 / 多出分支 /
# 直连不可用 / 回滚」。全部离线，用 file:// 当权威源，不碰网络。
do_selftest() {
  local tmp fail=0 rc work c1 c2
  tmp=$(mktemp -d) || return 1
  M="$tmp/mirror.git"; LOG="$tmp/sync.log"; : > "$LOG"
  work="$tmp/w"
  "$GIT" init -q --bare "$M" || { echo "selftest: init 失败"; rm -rf "$tmp"; return 1; }
  "$GIT" init -q "$work"
  "$GIT" -C "$work" -c user.email=t@t -c user.name=t commit -q --allow-empty -m a
  c1=$("$GIT" -C "$work" rev-parse HEAD)
  "$GIT" -C "$work" -c user.email=t@t -c user.name=t commit -q --allow-empty -m b
  c2=$("$GIT" -C "$work" rev-parse HEAD)
  # 把两个 commit 的对象送进镜像库（update-ref 只认库里已有的对象）
  "$GIT" -C "$work" push -q "$M" "$c1:refs/heads/main" "$c2:refs/heads/side" || {
    echo "selftest: 造库失败"; rm -rf "$tmp"; return 1; }
  "$GIT" -C "$M" update-ref -d refs/heads/side

  printf '%s refs/heads/main\n' "$c1" > "$tmp/ok.txt"
  printf '%s refs/heads/main\n' "$c2" > "$tmp/bad.txt"
  printf '%s refs/heads/main\n%s refs/heads/side\n' "$c1" "$c2" > "$tmp/more.txt"
  printf '%s refs/heads/main\n' "$c1" > "$tmp/prev.txt"

  VERIFY=quorum; DIRECT_URL="file://$tmp/ok.txt"
  verify_mirror "src-a"; rc=$?
  [ "$rc" -eq 0 ] || { echo "✗ 用例1 一致应通过，实得 rc=$rc"; fail=1; }

  DIRECT_URL="file://$tmp/bad.txt"
  verify_mirror "src-a"; rc=$?
  [ "$rc" -eq 1 ] || { echo "✗ 用例2 内容被替换应拒绝，实得 rc=$rc"; fail=1; }

  DIRECT_URL="file://$tmp/more.txt"
  verify_mirror "src-a"; rc=$?
  [ "$rc" -eq 0 ] || { echo "✗ 用例3 少同步不应拒绝，实得 rc=$rc"; fail=1; }

  "$GIT" -C "$M" update-ref refs/heads/ghost "$c2"
  DIRECT_URL="file://$tmp/ok.txt"
  verify_mirror "src-a"; rc=$?
  [ "$rc" -eq 1 ] || { echo "✗ 用例4 多出分支应拒绝，实得 rc=$rc"; fail=1; }
  "$GIT" -C "$M" update-ref -d refs/heads/ghost

  VERIFY=strict; DIRECT_URL="file://$tmp/nope.txt"
  verify_mirror "src-a"; rc=$?
  [ "$rc" -eq 2 ] || { echo "✗ 用例5 strict 且直连不可用应返回 2，实得 rc=$rc"; fail=1; }

  "$GIT" -C "$M" update-ref refs/heads/main "$c2"
  rollback_refs "$tmp/prev.txt"
  [ "$("$GIT" -C "$M" rev-parse refs/heads/main)" = "$c1" ] || { echo "✗ 用例6 回滚未还原 main"; fail=1; }

  rm -rf "$tmp"
  if [ "$fail" -eq 0 ]; then echo "selftest: 6/6 通过"; else echo "selftest: 有用例失败（见上）"; fi
  return "$fail"
}

if [ "${SELFTEST:-0}" = "1" ]; then do_selftest; exit $?; fi

exec 9>"$LOCK"
flock -n 9 || exit 0


PREV=$(mktemp)
"$GIT" -C "$M" for-each-ref --format='%(objectname) %(refname)' refs/heads > "$PREV" 2>/dev/null || :
for url in "${PROXIES[@]}"; do
  timeout 240 "$GIT" -C "$M" fetch --prune --tags "$url" '+refs/heads/*:refs/heads/*' >/tmp/ghm.out 2>&1 || continue
  verify_mirror "$url"; rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "[$(date -Is)] ok via $url $("$GIT" -C "$M" rev-parse --short refs/heads/main) verify=$VERIFY_SRC" >> "$LOG"
    rm -f "$PREV"
    compact_if_needed
    exit 0
  fi
  rollback_refs "$PREV"
  if [ "$rc" -eq 1 ]; then
    echo "[$(date -Is)] rejected: 源内容与独立通道不符，已回滚 refs，镜像保留上一版（url=$url）" >> "$LOG"
  else
    echo "[$(date -Is)] rejected: 拿不到独立证据（rc=$rc），已回滚 refs，镜像保留上一版（url=$url）" >> "$LOG"
  fi
  rm -f "$PREV"
  exit 0
done

echo "[$(date -Is)] FAIL all: $(tail -2 /tmp/ghm.out | tr '\n' ' ')" >> "$LOG"
exit 1
