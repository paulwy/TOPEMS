#!/usr/bin/env bash
# 部署副本：/Users/xingzhai/bin/b3-archive-watch.sh（两处内容须一致：本文件仅比部署副本多本行与上一行头注）
# b3-archive-watch.sh —— B3 分支归档守望（幂等，可重复跑）
# 退出码：0=已完成或已无需处理；3=工作区仍脏（静默）；2=快照 tag 缺失（报警，绝不删）；4=执行失败
set -uo pipefail
REPO="${REPO:-/Users/xingzhai/topems}"
BRANCH="rebase/b3-2026-12-04"
TAG="archive/b3-rebase-snapshot-2026-12-04"
OLDHEAD="97014d52c"
NOTICE="$HOME/NOTICE-MAIN-PROTECT-2026-12-04.md"
FALLBACK="$HOME/B3-ARCHIVED-CONFIRM-2026-12-04.md"
DOCS=("docs/deploy/notice-b3-archive-2026-12-04.md" "docs/deploy/reply-b3-archive-ack-2026-12-04.md")

cd "$REPO" 2>/dev/null || { echo "FAIL repo-missing $REPO"; exit 4; }

# 互斥：同一时刻只允许一个实例做 git/留痕动作（macOS 无 flock，用 mkdir 原子目录）
LOCKDIR="$HOME/.locks"; LOCK="$LOCKDIR/b3-archive-watch.lock.d"
mkdir -p "$LOCKDIR" 2>/dev/null
if ! mkdir "$LOCK" 2>/dev/null; then
  if [ -d "$LOCK" ] && [ -n "$(find "$LOCK" -maxdepth 0 -mmin +180 2>/dev/null)" ]; then rm -rf "$LOCK"; fi
  mkdir "$LOCK" 2>/dev/null || { echo "SKIP lock-busy"; exit 3; }
fi
trap 'rmdir "$LOCK" 2>/dev/null' EXIT

# 0) 幂等：分支已不在则直接成功
git show-ref --verify --quiet "refs/heads/$BRANCH" || { echo "SKIP branch-already-gone"; exit 0; }

# 1) 快照 tag 缺失只报警，绝不删除
git rev-parse --verify --quiet "refs/tags/$TAG" >/dev/null || { echo "ALERT tag-missing $TAG"; exit 2; }

# 2) 取远端最新，供同内容校验与 ff 对齐
git fetch origin main -q 2>/dev/null || { echo "FAIL fetch"; exit 4; }

# 2b) 分支独有提交闸门：不在"已等价存量清单"里的 patch 一律拒绝删除（防丢新功能）
#     git cherry 按 patch-id 判等，rebase 重排后功能等价的提交永远对不上，计数不可能归零；
#     故以 main 上的 scripts/ops/b3-unique-allowlist.txt 显式放行（该清单只能随 PR 合入）。
ALLOW_SRC="scripts/ops/b3-unique-allowlist.txt"
ALLOW_SHA=$(git show "origin/main:$ALLOW_SRC" 2>/dev/null | grep -oE '^[0-9a-f]{40}' || true)
UNIQ_LIST=$(git cherry origin/main "refs/heads/$BRANCH" 2>/dev/null | awk '$1=="+"{print $2}')
UNIQ=$(printf '%s\n' "$UNIQ_LIST" | grep -c . || true)
ALLOWED=0; REMAIN=0
for s in $UNIQ_LIST; do
  case " $(printf '%s' "$ALLOW_SHA" | tr '\n' ' ') " in
    *" $s "*) ALLOWED=$((ALLOWED + 1)) ;;
    *) REMAIN=$((REMAIN + 1)) ;;
  esac
done
if [ "$REMAIN" -gt 0 ]; then
  echo "ALERT branch-unique-commits n=$REMAIN allowlisted=$ALLOWED/$UNIQ 未落 main，拒绝删除"
  git cherry -v origin/main "refs/heads/$BRANCH" 2>/dev/null | awk '$1=="+"' | head -10
  exit 2
fi
echo "INFO unique-commits all-allowlisted n=$ALLOWED"

# 3) 脏判据：排除运行态产物，以及"与 origin/main 逐字节相同的未跟踪副本"
RMLIST=()
for f in "${DOCS[@]}"; do
  if [ -f "$f" ] && ! git cat-file -e "HEAD:$f" 2>/dev/null; then
    L=$(shasum -a 1 "$f" | cut -d' ' -f1)
    R=$(git show "origin/main:$f" 2>/dev/null | shasum -a 1 | cut -d' ' -f1)
    if [ -n "$R" ] && [ "$L" = "$R" ]; then RMLIST+=("$f"); fi
  fi
done
FILTER="ops/tc-mount\.(root|state)"
for f in "${RMLIST[@]:-}"; do [ -n "$f" ] && FILTER="$FILTER|$(printf '%s' "$f" | sed 's/\./\\./g')"; done
DIRTY=$(git status --porcelain | grep -vE "$FILTER" | wc -l | tr -d ' ')
if [ "$DIRTY" -gt 0 ]; then echo "DIRTY n=$DIRTY"; exit 3; fi

# 4) 清掉同内容副本 -> 切 main -> ff 对齐
for f in "${RMLIST[@]:-}"; do [ -n "$f" ] && rm -f "$f" && echo "RM identical $f"; done
git switch main >/dev/null 2>&1 || { echo "FAIL switch-main"; exit 4; }
git merge --ff-only origin/main -q >/dev/null 2>&1 || { echo "FAIL ff-only"; exit 4; }

# 5) 删分支前再验一次 tag
git rev-parse --verify --quiet "refs/tags/$TAG" >/dev/null || { echo "ALERT tag-lost-before-delete"; exit 2; }
git branch -D "$BRANCH" >/dev/null 2>&1 || { echo "FAIL branch-delete"; exit 4; }
git show-ref --verify --quiet "refs/heads/$BRANCH" && { echo "FAIL branch-still-there"; exit 4; }
git rev-parse --verify --quiet "refs/tags/$TAG" >/dev/null || { echo "ALERT tag-lost-after-delete"; exit 2; }

# 6) 家目录留痕（只追加，幂等靠去重键）
HEAD9=$(git rev-parse --short=9 HEAD)
STAMP=$(date '+%Y-%m-%d %H:%M')
LINE="- $STAMP 已删除 \`$BRANCH\`（原 HEAD \`$OLDHEAD\`；快照 \`$TAG\`=\`9cd7c5d12\` 保留；main 对齐 \`$HEAD9\`）"
[ -f "$NOTICE" ] || : > "$FALLBACK"
TARGET=$([ -f "$NOTICE" ] && echo "$NOTICE" || echo "$FALLBACK")
grep -qF "已删除 \`$BRANCH\`" "$TARGET" 2>/dev/null || printf '%s\n' "$LINE" >> "$TARGET"
echo "DONE head=$HEAD9 stamp=$STAMP line=$LINE notice=$TARGET"
exit 0
