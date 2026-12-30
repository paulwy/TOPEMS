#!/bin/bash
# topems-git-shim v12
# 目的：在「外网只有 ~16KB/s、CI 代码只能走局域网镜像」的前提下，让 actions/checkout 能完成。
#
# 部署：`install -m 0755 ops/runner/git-shim.sh /usr/bin/git`（真 git 必须已在 /usr/bin/git.real）。
# 关闭镜像改写：TOPEMS_GIT_MIRROR="" ；改端点：TOPEMS_GIT_MIRROR / TOPEMS_GIT_PROXY。
# 说明见 docs/ci/lan-mirror.md。
#
# v12 相对 v11：#2488 的实机日志推翻「parents 最后一个恒为 head」。分支上本地
#   `git merge origin/main` 造出的 merge 提交 parents 是 [分支侧, main]（575d10f2 → bbd2da8b, d5a4f1d2），
#   v11 取最后一个拿到的是 **main**，job 又在 main 的树上跑、挂着本分支的 SHA（只是方向反了）。
#   v12 按事件判序：pull_request* 取最后一个（GitHub 的 PR merge 提交是 [base, head]），
#   其余（push 等）取第一个；两种顺序下若选中的正好是镜像 refs/heads/main 的 tip，一律当没得替换。
#
# v11 相对 v10：merge sha 不可达时的替换**不再拿任意 parent 兜**。v7–v10 挑的是「镜像里存在的
#   非 main 分支头」，实测会挑到 base 侧（main 前移后的旧头/别的 PR head），于是整整一条 job
#   跑在别人的树上、却挂着本 PR 的 SHA 记 success（2026-12-29 #2309 的 Gate ST 就这么假绿：
#   日志 `替换为 parent 472d58f3`，而 head 是 aa882e5e）。
#   v11 起只认 head 侧、绝不拿 base/main 顶树（v12 修正了 head 侧的判定，见上）；
#   按 sha 直接从镜像取；取不到就不替换、让 fetch 失败，并打 `[infra-red]` 注解，不用影子树顶绿。
#   逃生开关 `TOPEMS_GIT_SHIM_SUBST`：head（默认）/ parents（v10 旧行为，仅定位用）/ off（一律不替换）。
#
# v10 相对 v9：merge-sha 的 parents 不再向 .61 的自建服务要，直接查 GitHub REST（仓库是公开的，
#   无 token 也能读；限流 60 次/小时/IP，可用 TOPEMS_GITHUB_TOKEN 提高）。`.61` 从此与 shim 无关。
#   仍要兼容旧服务时设 TOPEMS_GIT_PARENTS_API=http://192.168.110.61:8891。
#
# v9 相对 v8：镜像未命中时，回退链由「一条直连」改成「代理 → 直连」。
#   2026-12-20 起每台宿主本地有全量镜像（git://127.0.0.1/TOPEMS.git，cron 每 3 分钟增量同步），
#   但**刚推的分支/单 sha** 在同步窗口内仍会 miss；v8 直接回退 github 直连，实测单 sha 要 2–3 分钟
#   （镜像未命中时 shallow-50 那条 job 从 25s 涨到 3m53s）。v9 先试 ghfast.top / gh-proxy.com 代理，
#   正常 10–30s 拿到，代理全挂才落回直连。回退顺序可用 TOPEMS_GIT_FALLBACKS 覆盖；
#   注意它的值是**前缀**（`https://ghfast.top/`，带结尾斜杠），不是完整镜像地址 ——
#   脚本会自己接 `https://github.com/<repo>`，写成完整地址会拼出双份 `https://github.com`（v9 首版 bug）。
#
# v8 相对 v7：merge sha 被替换后，`checkout` 也跟着换。
#   v7 只改写 fetch 的目标 sha，`actions/checkout` 的第二步仍拿环境里的原 merge sha 去
#   `git checkout --force <原sha>`，而那个提交本地根本不存在 → `failed with exit code 128`。
#   日志里前一步明明成功、后一步 9 毫秒就崩，最容易被误判成网络或代码问题（2026-12-14 实测）。
#   现在把 `<原sha> <替换sha>` 落进 `<repo>/.git/gitshim-subst`，checkout / reset 时按表改写。
#   不造假 ref：`update-ref` 写一个任何仓库都没有的提交，会让 --prune 与 shallow 边界一起坏。
#
# v7：镜像缺对象时的「merge sha → head 替换」兜底。
MIRROR="${TOPEMS_GIT_MIRROR-git://127.0.0.1/TOPEMS.git}"
PROXY="${TOPEMS_GIT_PROXY-}"
REAL="${TOPEMS_GIT_REAL-/usr/bin/git.real}"
FALLBACKS="${TOPEMS_GIT_FALLBACKS-https://ghfast.top/,https://gh-proxy.com/}"
PARENTS_API="${TOPEMS_GIT_PARENTS_API-}"
GH_API="${TOPEMS_GIT_GH_API-https://api.github.com}"
SUBST="${TOPEMS_GIT_SHIM_SUBST-head}"
REPO_PATH="paulwy/TOPEMS"

# run_with_mode <mirror|prefix|none> <prefix> <args...>
run_with_mode() {
  local mode="$1"; shift
  local prefix="$1"; shift
  local -a K V; local j=0
  local n="${GIT_CONFIG_COUNT-0}" i=0 k v strip
  while [ "$i" -lt "$n" ]; do
    k="$(eval "printf '%s' \"\${GIT_CONFIG_KEY_$i}\"")"
    v="$(eval "printf '%s' \"\${GIT_CONFIG_VALUE_$i}\"")"
    strip=0
    case "$k" in url.*.insteadOf) case "$v" in *github.com*) strip=1;; esac;; esac
    if [ "$strip" = 0 ]; then K[$j]="$k"; V[$j]="$v"; j=$((j+1)); fi
    i=$((i+1))
  done
  case "$mode" in
    mirror)
      if [ -n "$MIRROR" ]; then
        K[$j]="url.${MIRROR}.insteadOf"; V[$j]="https://github.com/${REPO_PATH}.git"; j=$((j+1))
        K[$j]="url.${MIRROR%.git}.insteadOf"; V[$j]="https://github.com/${REPO_PATH}"; j=$((j+1))
      fi
      ;;
    prefix)
      K[$j]="url.${prefix}https://github.com/${REPO_PATH}.git.insteadOf"
      V[$j]="https://github.com/${REPO_PATH}.git"; j=$((j+1))
      K[$j]="url.${prefix}https://github.com/${REPO_PATH}.insteadOf"
      V[$j]="https://github.com/${REPO_PATH}"; j=$((j+1))
      ;;
  esac
  if [ -n "$PROXY" ]; then K[$j]="http.proxy"; V[$j]="$PROXY"; j=$((j+1)); fi
  local idx=0 e
  for e in "${K[@]}"; do export "GIT_CONFIG_KEY_$idx=$e"; idx=$((idx+1)); done
  idx=0
  for e in "${V[@]}"; do export "GIT_CONFIG_VALUE_$idx=$e"; idx=$((idx+1)); done
  export GIT_CONFIG_COUNT=$j
  "$REAL" "$@"
  local rc=$?
  unset GIT_CONFIG_COUNT
  return $rc
}

# merge-sha 的 parents：默认查 GitHub REST（公开仓库无需 token），兼容旧的自建 parents 服务
get_parents() {
  local sha="$1" out=""
  if [ -n "$PARENTS_API" ]; then
    curl -s --max-time 15 "${PARENTS_API}/parents/${sha}" 2>/dev/null
    return
  fi
  if [ -n "${TOPEMS_GITHUB_TOKEN-}" ]; then
    out="$(curl -s --max-time 15 -H "Authorization: Bearer ${TOPEMS_GITHUB_TOKEN}" \
      -H 'Accept: application/vnd.github+json' "${GH_API}/repos/${REPO_PATH}/commits/${sha}" 2>/dev/null)"
  else
    out="$(curl -s --max-time 15 -H 'Accept: application/vnd.github+json' \
      "${GH_API}/repos/${REPO_PATH}/commits/${sha}" 2>/dev/null)"
  fi
  printf '%s' "$out" | python3 -c 'import sys,json
try:
    d=json.load(sys.stdin)
except Exception:
    sys.exit(0)
for p in d.get("parents") or []:
    s=p.get("sha") or ""
    if s: print(s)' 2>/dev/null
}

# 替换目标选择（v12）：只认 head 侧，绝不拿 base/main 影子跑。
#   $1 mode=head|parents|off
#   $2 parents 文件（一行一个 sha）
#   $3 非 main 的 ref tips 文件（只有 parents 旧行为用得到）
#   $4 事件名：pull_request* 的 merge 提交 parents 是 [base, head]；分支上本地 merge main
#      造出的提交是 [分支侧, main]（#2488 实测 575d10f2 → bbd2da8b, d5a4f1d2）
#   $5 镜像 refs/heads/main 的 tip（选中它等于拿 base 顶树，拒绝）
# 输出：可替换的 sha，或空串（表示不替换）。
choose_subst_parent() {
  local mode="$1" pf="$2" tf="$3" n p
  case "$mode" in
    off) return 0 ;;
    head)
      # 只有一条 parent（不是 merge 提交）时不替换。
      n="$(awk 'NF{n++} END{print n+0}' "$pf" 2>/dev/null)"
      [ "${n:-0}" -ge 2 ] || return 0
      case "${4:-}" in
        pull_request*) p="$(awk 'NF{s=$0} END{if (s) print s}' "$pf" 2>/dev/null)" ;;
        *)             p="$(awk 'NF{if (!f) {print; f=1}}' "$pf" 2>/dev/null)" ;;
      esac
      p="$(printf '%s' "$p" | tr -d '\r')"
      [ -n "$p" ] || return 0
      if [ -n "${5:-}" ] && [ "$p" = "$5" ]; then return 0; fi
      printf '%s' "$p"
      return 0
      ;;
    parents)
      for p in $(cat "$pf" 2>/dev/null); do
        if grep -qxF "$p" "$tf" 2>/dev/null; then printf '%s' "$p"; return 0; fi
      done
      return 0
      ;;
  esac
  return 0
}

# 替换表：<repo>/.git/gitshim-subst，一行「<原 sha> <替换 sha>」。
subst_file() {
  local d="$PWD" top
  top="$(dirname "$d")"
  while [ -n "$d" ]; do
    if [ -d "$d/.git" ]; then printf '%s\n' "$d/.git/gitshim-subst"; return 0; fi
    [ "$d" = "$top" ] && break
    top="$d"; d="$(dirname "$d")"
  done
  return 1
}

# --selftest：验两条纯逻辑（不碰镜像、不碰网络）：
#   1) 替换表改写 checkout / reset 目标；
#   2) v12 的替换目标选择：head 侧按事件判序，且拒绝单 parent / 选到 main tip。
# 部署前在任一台宿主上跑：ops/runner/git-shim.sh --selftest
if [ "${1-}" = "--selftest" ]; then
  t="$(mktemp -d 2>/dev/null || echo /tmp/git-shim-selftest.$$)"; mkdir -p "$t/.git"
  A=1111111111111111111111111111111111111111
  B=2222222222222222222222222222222222222222
  printf '%s %s\n' "$A" "$B" > "$t/.git/gitshim-subst"
  SELF="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
  out="$(cd "$t" && TOPEMS_GIT_REAL=/bin/echo TOPEMS_GIT_MIRROR='' TOPEMS_GIT_PROXY='' bash "$SELF" -c protocol.version=2 checkout --force "$A" 2>&1)"
  nofile_out="$(cd "$t" && rm -f .git/gitshim-subst && TOPEMS_GIT_REAL=/bin/echo TOPEMS_GIT_MIRROR='' TOPEMS_GIT_PROXY='' bash "$SELF" checkout --force "$A" 2>&1)"
  rc=0
  case "$out" in *"$B"*) ;; *) echo "✗ 有映射时未改写成替换 sha：$out" >&2; rc=1;; esac
  case "$out" in *"$A"*) echo "✗ 原 sha 仍出现在参数里：$out" >&2; rc=1;; esac
  case "$nofile_out" in *"$A"*) ;; *) echo "✗ 无映射时不该改写：$nofile_out" >&2; rc=1;; esac

  # 替换目标选择的自证（纯函数，与线上同一份实现）
  BASE=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
  HEAD=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb
  OTHER=cccccccccccccccccccccccccccccccccccccccc
  MAIN=dddddddddddddddddddddddddddddddddddddddd
  printf '%s\n%s\n' "$BASE" "$HEAD" > "$t/parents"      # GitHub PR merge： [base, head]
  printf '%s\n%s\n' "$HEAD" "$MAIN" > "$t/pushmerge"     # 分支上本地 merge main： [分支侧, main]
  printf '%s\n%s\n' "$OTHER" "$HEAD" > "$t/tips"
  _sel() { choose_subst_parent "$1" "$t/parents" "$t/tips" "${2-}" "${3-}"; }
  # pull_request 事件：[base, head] → 取 last = head
  case "$(_sel head pull_request "$MAIN")" in
    "$HEAD") ;;
    *) echo "✗ v12：pull_request 下应取 head，实得「$(_sel head pull_request "$MAIN")」" >&2; rc=1 ;;
  esac
  # push 事件上的分支 merge 提交：[分支侧, main] → 取 first，绝不能落到 main（#2488 的 v11 缺陷）
  [ "$(choose_subst_parent head "$t/pushmerge" "$t/tips" push "$MAIN")" = "$HEAD" ] \
    || { echo "✗ v12：push 的 merge 提交应取分支侧父提交，实得「$(choose_subst_parent head "$t/pushmerge" "$t/tips" push "$MAIN")」" >&2; rc=1; }
  # 选中的正好是镜像 main tip 时，一律当没得替换（那是 base 侧）
  [ -z "$(choose_subst_parent head "$t/pushmerge" "$t/tips" push "$HEAD")" ] \
    || { echo "✗ v12：选中 main tip 时不得替换" >&2; rc=1; }
  [ -z "$(choose_subst_parent head "$t/parents" "$t/tips" pull_request "$HEAD")" ] \
    || { echo "✗ v12：pull_request 且 last==main tip 时不得替换" >&2; rc=1; }
  # 单 parent（不是 merge 提交）时必须拒绝替换——拿到 base 就顶树等于没测 PR
  printf '%s\n' "$BASE" > "$t/one"
  [ -z "$(choose_subst_parent head "$t/one" "$t/tips" push "$MAIN")" ] \
    || { echo "✗ v12：单 parent 时不得替换" >&2; rc=1; }
  # parents 旧行为仍然可用（只在显式 opt-in 时），且它会拿 tips 里的其它 head
  [ "$(choose_subst_parent parents "$t/parents" "$t/tips" pull_request "$MAIN")" = "$HEAD" ] \
    || { echo "✗ parents 模式应按 tips 命中挑（本用例 parents 里命中 head）" >&2; rc=1; }
  # off 一律不替换
  [ -z "$(_sel off)" ] || { echo "✗ off 模式不得替换，实得「$(_sel off)」" >&2; rc=1; }
  rm -rf "$t"
  [ $rc -eq 0 ] && echo "[git-shim] SELFTEST PASS：替换表改写 checkout / v12 head 侧按事件判序且拒绝 main tip（head|parents|off 三模式）"
  exit $rc
fi

# 真子命令：actions/checkout 以 `git -c k=v fetch …` 调用，$1 是 -c
sub=""
i=1
while [ $i -le $# ]; do
  a="${!i}"
  case "$a" in
    -c|--config-env) i=$((i+2)); continue;;
    -*) i=$((i+1)); continue;;
    *) sub="$a"; break;;
  esac
done

# v8：checkout / reset 的目标 sha 若在替换表里，换成实际取到的那个提交
case "$sub" in
  checkout|reset|branch)
    MAP="$(subst_file 2>/dev/null || true)"
    if [ -n "$MAP" ] && [ -f "$MAP" ]; then
      newargs=()
      for a in "$@"; do
        if [ "${#a}" -eq 40 ]; then
          case "$a" in
            *[!0-9a-f]*) ;;
            *) r="$(awk -v m="$a" '$1==m {print $2; exit}' "$MAP" 2>/dev/null)"
               [ -n "$r" ] && a="$r";;
          esac
        fi
        newargs+=("$a")
      done
      set -- "${newargs[@]}"
    fi
    ;;
esac

ERRF="$(mktemp 2>/dev/null || echo /tmp/git-shim.$$)"
run_with_mode mirror "" "$@" 2>"$ERRF"; rc=$?

miss=""
if [ $rc -ne 0 ]; then
  case "$sub" in
    clone|fetch|pull|ls-remote|remote)
      miss="$(grep -o 'not our ref [0-9a-f]\{7,40\}' "$ERRF" 2>/dev/null | head -1 | awk '{print $4}')"
      if [ -n "$miss" ] && [ ${#miss} -eq 40 ]; then
        sub_ok=""
        TD="$(mktemp -d 2>/dev/null || echo /tmp/git-subst.$$)"; mkdir -p "$TD"
        PF="$TD/parents"; TF="$TD/tips"
        get_parents "$miss" > "$PF"
        # 镜像 main tip：v12 用它挡住「选到 base 侧」的替换（两种 parents 顺序都要挡）
        MAINSHA="$("$REAL" ls-remote --refs "$MIRROR" refs/heads/main 2>/dev/null | awk '{print $1}')"
        if [ "$SUBST" = parents ]; then
          "$REAL" ls-remote --refs "$MIRROR" 'refs/pull/*/head' 'refs/heads/*' 2>/dev/null \
            | awk '{print $1}' | grep -vxF "${MAINSHA:-x}" | sort -u > "$TF" 2>/dev/null
        fi
        P="$(choose_subst_parent "$SUBST" "$PF" "$TF" "${GITHUB_EVENT_NAME:-}" "$MAINSHA")"
        if [ -n "$P" ]; then
          case "${GITHUB_EVENT_NAME:-}" in
            pull_request*) SLABEL="PR head" ;;
            *)             SLABEL="分支侧父提交" ;;
          esac
          echo "topems-git-shim: WARN merge sha ${miss:0:8} 镜像不可达，替换为 ${SLABEL} ${P:0:8} 重试（本 job 测 head 树，不是 merge 结果）" >&2
          echo "::warning title=git-shim 替换::本 job 将测 ${SLABEL} ${P:0:8} 的树，而非 merge 提交 ${miss:0:8}（镜像窗口内不可达）" >&2
          args=()
          for a in "$@"; do [ "$a" = "$miss" ] && a="$P"; args+=("$a"); done
          run_with_mode mirror "" "${args[@]}"; rc=$?
          if [ $rc -eq 0 ]; then
            sub_ok=1
            SUBSTTGT="$(subst_file 2>/dev/null || true)"
            [ -n "$SUBSTTGT" ] && printf '%s %s\n' "$miss" "$P" >> "$SUBSTTGT" 2>/dev/null
          fi
        else
          echo "topems-git-shim: merge sha ${miss:0:8} 镜像不可达，SUBST=${SUBST} 下没有可用替换（不拿 base/main 影子顶树），继续回退代理/直连" >&2
        fi
        rm -rf "$TD"
        [ -n "$sub_ok" ] && { rm -f "$ERRF"; exit 0; }
      fi
      # v9：代理回退链
      fb_ok=""
      OLDIFS="$IFS"; IFS=','
      for b in $FALLBACKS; do
        IFS="$OLDIFS"
        [ -n "$b" ] || continue
        echo "topems-git-shim: mirror 未命中（$sub），回退代理 $b 重试" >&2
        run_with_mode prefix "$b" "$@" 2>"$ERRF"; rc=$?
        if [ $rc -eq 0 ]; then fb_ok=1; break; fi
      done
      IFS="$OLDIFS"
      if [ -z "$fb_ok" ]; then
        echo "topems-git-shim: 代理也不可用（$sub），回退 github 直连重试" >&2
        run_with_mode none "" "$@"; rc=$?
        [ $rc -ne 0 ] && cat "$ERRF" >&2
      fi
      # v11：整条链都没拿到目标提交时，明确标成 infra，别让上游把「没测到树」当成代码结论。
      if [ $rc -ne 0 ] && [ ${#miss} -eq 40 ]; then
        echo "topems-git-shim: ERROR merge sha ${miss:0:8} 全链不可达且未做替换（SUBST=${SUBST}），本 job 未测到目标树" >&2
        echo "::error title=infra-red::[infra-red] topems-git-shim: merge sha ${miss:0:8} 不可达且拒绝用 parent 冒充（SUBST=${SUBST}），宿主侧传输问题" >&2
      fi
      ;;
  esac
fi
rm -f "$ERRF"
exit $rc
