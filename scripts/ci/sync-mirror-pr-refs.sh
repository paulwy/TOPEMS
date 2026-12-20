#!/usr/bin/env bash
# 把 GitHub 上每个 open PR 的 merge ref 搬进内网镜像（开发机当搬运工）。
#
# 为什么需要它：
#   prod 上的 refresh.sh 依赖 prod 自己的 github.com 出口，那条链路会单独坏掉
#   （见 docs/ci/lan-mirror.md「镜像自身的刷新链路会退化」）。一旦坏掉，镜像的
#   refs/pull/* 就停在旧值，而 runner 的 git shim 只能把不可达的 merge sha 换成
#   parent 重试——换的是 fetch，紧接着 actions/checkout 仍然按原 merge sha 检出，
#   对象不存在 → 25~40 秒内 `git checkout ... exit code 128`，整条 PR 全红。
#   实测：镜像补齐 refs/pull/* 后，同一条文档 PR 从 13 红降到 1 红。
#
# 用法：
#   bash scripts/ci/sync-mirror-pr-refs.sh              # 同步所有 open PR
#   bash scripts/ci/sync-mirror-pr-refs.sh -n           # 只看会做什么，不推送
#   bash scripts/ci/sync-mirror-pr-refs.sh 1569 1573    # 只同步指定 PR
#
# 退出码：0 全部就位；1 有 PR 没搬成功（或镜像上校验不到）。
set -uo pipefail

MIRROR="${TOPEMS_MIRROR_URL:-ssh://topems-prod/Users/xingzhai/mirror/TOPEMS.git}"
REMOTE="${TOPEMS_GITHUB_REMOTE:-origin}"
DRY=0
PRS=()

while [ $# -gt 0 ]; do
  case "$1" in
    -n|--dry-run) DRY=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    -*) echo "未知参数：$1" >&2; exit 2 ;;
    *) PRS+=("$1") ;;
  esac
  shift
done

command -v gh >/dev/null || { echo "缺 gh" >&2; exit 2; }
ROOT=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "不在 git 仓库里" >&2; exit 2; }
cd "$ROOT" || exit 2

if [ ${#PRS[@]} -eq 0 ]; then
  # shellcheck disable=SC2207
  PRS=($(gh pr list --state open --limit 100 --json number -q '.[].number'))
fi
[ ${#PRS[@]} -eq 0 ] && { echo "没有 open PR，无需同步"; exit 0; }

echo "镜像：$MIRROR"
echo "待同步：${PRS[*]}"

fail=0
corrupt=0
for n in "${PRS[@]}"; do
  # 先取 GitHub 侧当前的 merge sha——它可能已经被 GitHub 重算过，不能信旧值
  if ! sha=$(git fetch -q --no-tags "$REMOTE" "refs/pull/$n/merge" 2>/dev/null && git rev-parse FETCH_HEAD); then
    state=$(gh pr view "$n" --json state -q .state 2>/dev/null || echo UNKNOWN)
    if [ "$state" = "OPEN" ]; then
      echo "  #$n 是 open 但拉不到 merge ref（GitHub 尚未合成），计为失败"
      fail=$((fail + 1))
    else
      echo "  #${n} 已 ${state}，跳过"
    fi
    continue
  fi
  if [ "$DRY" = 1 ]; then
    echo "  #$n $sha -> refs/pull/$n/merge（dry-run）"
    continue
  fi
  # shim 会剥掉 workflow 注入的 insteadOf，但这里的 push 目标是 prod 的裸镜像，
  # 与仓库 hook 无关；--no-verify 是必须的（lefthook pre-push 会在这个仓里跑门禁）
  out=$(git push --no-verify -q "$MIRROR" "+$sha:refs/pull/$n/merge" 2>&1)
  if [ $? -ne 0 ]; then
    # 镜像里有对象缺口时，thin 包里的 delta 在远端找不到基对象，unpack 直接失败
    # （`unresolved deltas left after unpacking` / `Could not read <sha>`）。
    # 无薄包重推一次：整个增量按完整对象发，不依赖远端已有基对象，一次就能过。
    out=$(git push --no-verify -q --no-thin "$MIRROR" "+$sha:refs/pull/$n/merge" 2>&1)
  fi
  if [ $? -ne 0 ]; then
    echo "  #$n 推送失败：$(echo "$out" | tail -1)"
    case "$out" in
      *"unresolved deltas"*|*"Could not read"*|*"unable to parse commit"*) corrupt=1 ;;
    esac
    fail=$((fail + 1))
  else
    echo "  #$n merge $sha 已就位"
  fi
  # 分支头也要搬：门禁里 `git fetch origin <branch>` / `origin/<branch>` 这类取法
  # 命中的是 refs/heads/*，镜像缺它同样报 upload-pack: not our ref。
  head=$(gh pr view "$n" --json headRefName -q .headRefName 2>/dev/null)
  if [ -n "$head" ]; then
    if git ls-remote --exit-code "$MIRROR" "refs/heads/$head" >/dev/null 2>&1; then
      echo "     refs/heads/$head 已在镜像"
    elif git push --no-verify -q "$MIRROR" "+$sha:refs/heads/$head" >/dev/null 2>&1; then
      echo "     refs/heads/$head 已补入"
    else
      echo "     refs/heads/$head 补入失败" >&2
      fail=$((fail + 1))
    fi
  fi
done

[ "$DRY" = 1 ] && exit 0

# 收尾校验：镜像上按 ref 读一遍，避免「推了但 ref 名写错」这类静默失败
echo "校验镜像 refs/pull/*/merge："
mirror_refs=$(git ls-remote "$MIRROR" 'refs/pull/*/merge' 2>/dev/null | wc -l | tr -d ' ')
echo "  镜像现有 $mirror_refs 条 merge ref"
for n in "${PRS[@]}"; do
  # 同步期间被合并/关闭的 PR 在 GitHub 侧已无 merge ref，镜像上没有是正常的。
  # 这里重新问一次状态，别把这种时序当成搬运失败（#1586 实测踩到）。
  st=$(gh pr view "$n" --json state -q .state 2>/dev/null)
  [ "$st" != "OPEN" ] && continue
  if ! git ls-remote "$MIRROR" "refs/pull/$n/merge" 2>/dev/null | grep -q "refs/pull/$n/merge"; then
    echo "  ✗ #$n 在镜像上读不到"
    fail=$((fail + 1))
  fi
done

if [ "$corrupt" -eq 1 ]; then
  cat >&2 <<'EOS'
镜像裸库有对象缺口（不是 ref 没推上去）。就地修，两步：
  1) ssh topems-prod "cd /Users/xingzhai/mirror/TOPEMS.git && rm -f objects/pack/tmp_pack_*"
     —— 中断的推送会留下 tmp_pack_*，它们让后续 unpack 一直失败
  2) 从开发机用无薄包补齐 main（缺的基对象就在这条链上）：
     git push --no-verify --no-thin ssh://topems-prod/Users/xingzhai/mirror/TOPEMS.git +origin/main:refs/heads/main
  然后重跑本脚本。
EOS
fi

if [ "$fail" -ne 0 ]; then
  echo "FAIL：$fail 项未就位" >&2
  exit 1
fi
echo "PASS：${#PRS[@]} 个 open PR 的 merge ref 均在镜像上"