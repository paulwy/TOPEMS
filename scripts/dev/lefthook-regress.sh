#!/usr/bin/env bash
# lefthook 版本回归复跑脚本（配合 docs/ci/lefthook-hang-diagnosis-20261229.md 的「版本回归」一节）
#
# 用途：在同一台机器上，把两个版本的 lefthook 跑同一批用例，判「挂死是否由版本升级引入」。
# 不读也不改仓库配置，只在一个临时 git 仓库里跑最小用例；可选再加一轮真实仓库 pre-commit。
#
# 用法：
#   bash scripts/dev/lefthook-regress.sh prepare            # 下载 2.1.10 到 /tmp/lh-regress/bin21
#   bash scripts/dev/lefthook-regress.sh minimal 8          # 最小仓库跑 8 轮（两版各 8）
#   bash scripts/dev/lefthook-regress.sh real 3             # 真实仓库 pre-commit 跑 3 轮（会暂存一个探针文件并复位）
#
# 前置：本机已装 lefthook（当作「新版」）；curl 可取 GitHub releases。
# 退出码：0 全部完成；1 参数/前置不满足。
set -euo pipefail

ROOT="${LEFTHOOK_REGRESS_ROOT:-/tmp/lh-regress}"
OLD_VER="${LEFTHOOK_OLD_VER:-2.1.10}"
NEW_BIN="${LEFTHOOK_NEW_BIN:-$(command -v lefthook || true)}"
OLD_BIN="$ROOT/bin21/lefthook"
LIMIT_SEC="${LEFTHOOK_REGRESS_LIMIT:-120}"

die() { printf '[ERROR] %s\n' "$1" >&2; exit 1; }

prepare() {
  [ -x "$NEW_BIN" ] || die "找不到新版 lefthook（LEFTHOOK_NEW_BIN）"
  mkdir -p "$ROOT/bin21" "$ROOT/bin22" "$ROOT/repo"
  if [ ! -x "$OLD_BIN" ]; then
    local url="https://github.com/evilmartians/lefthook/releases/download/v${OLD_VER}/lefthook_${OLD_VER}_MacOS_arm64.gz"
    curl -fsSL -o "$ROOT/lh-old.gz" "$url" || die "下载失败：$url"
    gunzip -f "$ROOT/lh-old.gz"
    mv "$ROOT/lh-old" "$OLD_BIN"
    chmod +x "$OLD_BIN"
  fi
  # 已有副本可能正被上一轮进程占用（macOS 上是 EBUSY/EPERM），先 unlink 再拷
  rm -f "$ROOT/bin22/lefthook"
  cp "$NEW_BIN" "$ROOT/bin22/lefthook" || die "拷新版 lefthook 失败（${NEW_BIN}）"
  chmod +x "$ROOT/bin22/lefthook"
  printf 'old: %s\nnew: %s\n' "$("$OLD_BIN" version)" "$("$ROOT/bin22/lefthook" version)"
}

# run_one <bin> <tag> <limit>：stdout→普通文件、stdin=/dev/null，超时即判挂死并清进程
run_one() {
  local bin="$1" tag="$2" limit="$3"
  local log="$ROOT/out-${tag}.log" pid waited=0 start end
  start=$(date +%s)
  "$bin" run pre-commit >"$log" 2>&1 </dev/null &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$waited" -ge "$limit" ]; then
      pkill -f "$bin run pre-commit" 2>/dev/null || true
      sleep 1
      pkill -9 -f "$bin run pre-commit" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      end=$(date +%s)
      printf '%s\ttimeout\t%ss\t%sB\n' "$tag" "$((end - start))" "$(wc -c <"$log" | tr -d ' ')"
      return 0
    fi
    sleep 1
    waited=$((waited + 1))
  done
  local rc=0
  wait "$pid" || rc=$?
  end=$(date +%s)
  printf '%s\trc=%s\t%ss\t%sB\n' "$tag" "$rc" "$((end - start))" "$(wc -c <"$log" | tr -d ' ')"
}

minimal() {
  local rounds="${1:-8}"
  prepare >/dev/null
  local repo="$ROOT/repo"
  cd "$repo"
  [ -d .git ] || git init -q .
  git config user.email regress@local
  git config user.name regress
  cat >lefthook.yml <<'EOF'
pre-commit:
  parallel: true
  commands:
    a:
      run: bash -c 'sleep 1; echo A-ok'
    b:
      run: bash -c 'sleep 1; echo B-ok'
    c:
      run: bash -c 'sleep 1; echo C-ok'
EOF
  echo seed >tracked.txt
  git add lefthook.yml tracked.txt
  printf 'round\tver\trc\twall\tlog\n'
  local i
  for i in $(seq 1 "$rounds"); do
    run_one "$OLD_BIN" "21-r$i" "$LIMIT_SEC"
    run_one "$ROOT/bin22/lefthook" "22-r$i" "$LIMIT_SEC"
  done
}

real() {
  local rounds="${1:-3}"
  prepare >/dev/null
  local repo="${LEFTHOOK_REGRESS_REPO:-$(git rev-parse --show-toplevel)}"
  cd "$repo"
  local probe="docs/ci/.hooks-regress-probe.md"
  printf 'probe %s\n' "$(date +%s)" >"$probe"
  git add "$probe"
  printf 'round\tver\trc\twall\tlog\n'
  local i
  for i in $(seq 1 "$rounds"); do
    run_one "$OLD_BIN" "real21-r$i" "$LIMIT_SEC"
    run_one "$ROOT/bin22/lefthook" "real22-r$i" "$LIMIT_SEC"
  done
  git rm -q --cached "$probe" >/dev/null 2>&1 || true
  rm -f "$probe"
  printf '已复位暂存区探针文件\n'
}

case "${1:-}" in
  prepare) prepare ;;
  minimal) minimal "${2:-8}" ;;
  real) real "${2:-3}" ;;
  *) die "用法：$0 {prepare|minimal [轮数]|real [轮数]}" ;;
esac
