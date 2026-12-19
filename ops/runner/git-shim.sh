#!/bin/bash
# topems-git-shim v8
# 目的：在「外网只有 ~16KB/s、CI 代码只能走局域网镜像」的前提下，让 actions/checkout 能完成。
#
# 部署：`install -m 0755 ops/runner/git-shim.sh /usr/bin/git`（真 git 必须已在 /usr/bin/git.real）。
# 关闭镜像改写：TOPEMS_GIT_MIRROR="" ；改端点：TOPEMS_GIT_MIRROR / TOPEMS_GIT_PROXY。
# 说明见 docs/ci/lan-mirror.md。
#
# v8 相对 v7：merge sha 被替换后，`checkout` 也跟着换。
#   v7 只改写 fetch 的目标 sha，`actions/checkout` 的第二步仍拿环境里的原 merge sha 去
#   `git checkout --force <原sha>`，而那个提交本地根本不存在 → `failed with exit code 128`。
#   日志里前一步明明成功、后一步 9 毫秒就崩，最容易被误判成网络或代码问题（2026-12-14 实测）。
#   现在把 `<原sha> <替换sha>` 落进 `<repo>/.git/gitshim-subst`，checkout / reset 时按表改写。
#   不造假 ref：`update-ref` 写一个任何仓库都没有的提交，会让 --prune 与 shallow 边界一起坏。
#
# v7：镜像缺对象时的「merge sha → head 替换」兜底。
#   背景：PR 事件下 GITHUB_SHA 是 GitHub 现场合成的 merge 提交。队列一长，GitHub 会重算
#   该 PR 的 merge 提交，旧 sha 变成不可达 —— 镜像永远抓不到，回退外网也拉不动 100MB。
#   此时用 API 取该 sha 的 parents，挑一个镜像里存在的（通常是 head 分支头）替换后重试，
#   并打一行 WARN 说明语义（测 head 而非 merge）。
MIRROR="${TOPEMS_GIT_MIRROR-git://192.168.110.61/TOPEMS.git}"
PROXY="${TOPEMS_GIT_PROXY-http://192.168.110.61:8898}"
REAL="${TOPEMS_GIT_REAL-/usr/bin/git.real}"

run_with() {
  local mirror_on="$1"; shift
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
  if [ "$mirror_on" = 1 ] && [ -n "$MIRROR" ]; then
    K[$j]="url.${MIRROR}.insteadOf"; V[$j]="https://github.com/paulwy/TOPEMS.git"; j=$((j+1))
    K[$j]="url.${MIRROR%.git}.insteadOf"; V[$j]="https://github.com/paulwy/TOPEMS"; j=$((j+1))
  fi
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

# 替换表：<repo>/.git/gitshim-subst，一行「<原 sha> <替换 sha>」。
# 只在仓库里存在 .git 时可用（fetch 之前 actions/checkout 已 init）。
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

# --selftest：只验「替换表改写 checkout 目标」这一条纯逻辑（不碰镜像、不碰网络）。
# 部署前在任一台宿主上跑：TOPEMS_GIT_REAL=/usr/bin/git.real ops/runner/git-shim.sh --selftest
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
  rm -rf "$t"
  [ $rc -eq 0 ] && echo "[git-shim] SELFTEST PASS：checkout 目标按替换表改写 / 无表时不改写"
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
run_with 1 "$@" 2>"$ERRF"; rc=$?

if [ $rc -ne 0 ]; then
  case "$sub" in
    clone|fetch|pull|ls-remote|remote)
      miss="$(grep -o 'not our ref [0-9a-f]\{7,40\}' "$ERRF" 2>/dev/null | head -1 | awk '{print $4}')"
      if [ -n "$miss" ]; then
        # 只对 40 位完整 sha 做替换，短 sha 交给回退逻辑
        if [ ${#miss} -eq 40 ]; then
          sub_ok=""
          parents="$(curl -s --max-time 15 "http://192.168.110.61:8891/parents/$miss")"
          TIPS="$(mktemp 2>/dev/null || echo /tmp/git-tips.$$)"
          MAINSHA="$("$REAL" ls-remote --refs "$MIRROR" refs/heads/main 2>/dev/null | awk '{print $1}')"
          "$REAL" ls-remote --refs "$MIRROR" 'refs/pull/*/head' 'refs/heads/*' 2>/dev/null \
            | awk '{print $1}' | grep -vxF "${MAINSHA:-x}" > "$TIPS" 2>/dev/null
          for p in $parents; do
            if grep -qxF "$p" "$TIPS" 2>/dev/null; then
                echo "topems-git-shim: WARN merge sha ${miss:0:8} 镜像不可达，替换为 parent ${p:0:8} 重试（本 job 测 head 而非 merge）" >&2
                args=()
                for a in "$@"; do [ "$a" = "$miss" ] && a="$p"; args+=("$a"); done
                run_with 1 "${args[@]}"; rc=$?
                if [ $rc -eq 0 ]; then
                  sub_ok=1
                  # v8：记下映射，后面那条 checkout 才知道该检哪个提交
                  SUBSTTGT="$(subst_file 2>/dev/null || true)"
                  [ -n "$SUBSTTGT" ] && printf '%s %s\n' "$miss" "$p" >> "$SUBSTTGT" 2>/dev/null
                fi
                break
            fi
          done
          rm -f "$TIPS"
          [ -n "$sub_ok" ] && { rm -f "$ERRF"; exit 0; }
        fi
      fi
      echo "topems-git-shim: mirror 未命中（${sub}），回退 github 直连重试" >&2
      run_with 0 "$@"; rc=$?
      [ $rc -ne 0 ] && cat "$ERRF" >&2
      ;;
  esac
fi
rm -f "$ERRF"
exit $rc