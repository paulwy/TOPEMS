#!/usr/bin/env bash
# 前端车道守望：sqchc2 只负责 apps/web、apps/mobile 的修复 PR。
#
# 定位（2026-12-23 口径更新）：sqchc2 于 2026-12-23 由 owner 做归属核实、从同人别名集
# （默认 paulwy,topmap163 —— 同一人的双账号）中剥离，成为前端车道的 code owner 之一
# （与 hbtykj 并列，见 .github/CODEOWNERS）。它的独立性依据含「本人在相关 PR 的声明」，
# 该声明缺失或与 owner 核实不一致时，本车道回到旧口径：它的批准不构成独立评审。
# 本车道本身仍只干两件事、不投票：
#   1) 车道内的 PR 落后 main（BEHIND）就变基，别让评审去分辨「这条红是不是旧基线」；
#   2) 出门道边界（改到 .github / scripts / database / 迁移等）立刻标 need-human 交人看。
#
# 并发：多台机器的 cron 会同时抓到同一个 PR。锁用 PR 标签 lock:<身份>，
# 不用本地文件锁 —— /tmp 的锁跨不了机器，两台机同时 rebase 会互相顶掉。
#
# 用法：scripts/pr-web-lane.sh [--apply] [--repo owner/name] [--limit N] [--author 登录名]
#                               [--selftest]
#   默认 dry-run，只打印将要做什么；--apply 才真的加标签 / 变基 / 留言。
#   只处理 head 仓库是本仓（非 fork）的 PR。
set -uo pipefail

REPO="paulwy/TOPEMS"
APPLY=0
LIMIT=100
AUTHOR="sqchc2"
LANE_LABEL="lane:web"
SELF="sqchc2"
LOCK="lock:${SELF}"
SELFTEST=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --apply) APPLY=1; shift ;;
    --repo) REPO="$2"; shift 2 ;;
    --limit) LIMIT="$2"; shift 2 ;;
    --author) AUTHOR="$2"; shift 2 ;;
    --selftest) SELFTEST=1; shift ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 64 ;;
  esac
done

# 路径分类：ok（车道内）/ sensitive（越权，必须人看）/ outside（出了车道）
classify_path() {
  case "$1" in
    .github/*|scripts/*|database/*|deploy/*|ops/*|secrets/*|migrations/*|\
    database*|migrations_deferred/*|docker/*|Cargo.toml|Cargo.lock)
      echo sensitive ;;
    apps/web/*|apps/mobile/*)
      echo ok ;;
    *)
      echo outside ;;
  esac
}

if [[ "$SELFTEST" -eq 1 ]]; then
  st=0
  st_case() {  # st_case <路径> <期望>
    local got
    got=$(classify_path "$1")
    if [[ "$got" == "$2" ]]; then
      printf '  ✓ %-42s → %s\n' "$1" "$got"
    else
      printf '  ✗ %-42s → %s（期望 %s）\n' "$1" "$got" "$2"
      st=1
    fi
  }
  st_case "apps/web/pages/login.tsx" ok
  st_case "apps/mobile/src/api/patrol.ts" ok
  st_case ".github/workflows/ci.yml" sensitive
  st_case "scripts/pr-merge.sh" sensitive
  st_case "database/init.sql" sensitive
  st_case "svc/core/src/main.rs" outside
  st_case "docs/README.md" outside
  if [[ "$st" -ne 0 ]]; then echo "SELFTEST FAIL：路径分类不成立" >&2; exit 1; fi
  echo "SELFTEST PASS：7 条路径分类判据（车道内 2 / 越权 3 / 车道外 2）"
  exit 0
fi

cd "$(git rev-parse --show-toplevel)" || exit 1

say() { printf '%s\n' "$*"; }
run() {  # run <说明> <命令...>：dry-run 只打印
  local desc="$1"; shift
  if [[ "$APPLY" -eq 1 ]]; then
    say "    → $desc"
    "$@" >/dev/null || { say "    ! 失败：$*"; return 1; }
  else
    printf '    · [dry-run] %s\n' "$desc"
  fi
}

ensure_labels() {
  local existing
  existing=$(gh label list --repo "$REPO" --limit 100 --json name --jq '.[].name' 2>/dev/null || true)
  local l
  for l in "$LANE_LABEL" "$LOCK" "need-human"; do
    printf '%s\n' "$existing" | grep -Fxq "$l" && continue
    [[ "$APPLY" -eq 1 ]] || { say "    · [dry-run] 建标签 $l"; continue; }
    case "$l" in
      lane:*)  gh label create "$l" --repo "$REPO" --color "1d76db" --description "车道归属" >/dev/null 2>&1 || true ;;
      lock:*)  gh label create "$l" --repo "$REPO" --color "fbca04" --description "跨机互斥锁（谁打上谁在弄）" >/dev/null 2>&1 || true ;;
      *)       gh label create "$l" --repo "$REPO" --color "d93f0b" --description "需人工决策" >/dev/null 2>&1 || true ;;
    esac
  done
}

say "车道守望：repo=$REPO author=$AUTHOR label=$LANE_LABEL apply=$APPLY"
[[ "$APPLY" -eq 1 ]] && ensure_labels

tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/pr-web-lane-XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT

gh pr list --repo "$REPO" --state open --limit "$LIMIT" \
  --json number,title,isDraft,author,labels,files,mergeStateStatus,headRepositoryOwner \
  > "$tmpdir/prs.json" || { echo "拉取 PR 列表失败" >&2; exit 1; }

handled=0; skipped=0; rebased=0; flagged=0

while IFS=$'\t' read -r num owner state draft; do
  [[ -n "$num" ]] || continue
  [[ "$owner" == "paulwy" ]] || { skipped=$((skipped+1)); continue; }   # fork PR 一律不动
  [[ "$draft" == "true" ]] && { skipped=$((skipped+1)); continue; }

  labels=$(jq -r --argjson n "$num" '.[] | select(.number==$n) | .labels[].name' "$tmpdir/prs.json" | paste -sd, -)
  case ",$labels," in
    *",$LANE_LABEL,"*) : ;;
    *) skipped=$((skipped+1)); continue ;;   # 不在本车道，不碰
  esac

  # 别的车道正持有锁 → 让路
  other_lock=$(printf '%s' "$labels" | tr ',' '\n' | grep -E '^lock:' | grep -Fxv "$LOCK" || true)
  if [[ -n "$other_lock" ]]; then
    say "#$num 跳过：$other_lock 持有锁"
    skipped=$((skipped+1)); continue
  fi

  files=$(jq -r --argjson n "$num" '.[] | select(.number==$n) | .files[].path' "$tmpdir/prs.json")
  bad=""
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    c=$(classify_path "$f")
    [[ "$c" == "ok" ]] || { bad="$c:$f"; break; }
  done <<< "$files"

  if [[ -n "$bad" ]]; then
    kind="${bad%%:*}"; path="${bad#*:}"
    if [[ "$kind" == "sensitive" ]]; then
      reason="越权改动 \`$path\`：本车道只允许 apps/web、apps/mobile"
    else
      reason="改动超出车道 \`$path\`：本车道只允许 apps/web、apps/mobile"
    fi
    say "#$num 标 need-human：${reason}"
    run "打 need-human" gh pr edit "$num" --repo "$REPO" --add-label need-human
    run "留言说明" gh pr comment "$num" --repo "$REPO" --body "车道守卫：${reason}。已转人工处理。"
    flagged=$((flagged+1)); continue
  fi

  case "$state" in
    BEHIND)
      say "#$num 落后 main，变基"
      run "打锁 $LOCK" gh pr edit "$num" --repo "$REPO" --add-label "$LOCK"
      if run "服务端 rebase（gh pr update-branch --rebase）" gh pr update-branch "$num" --repo "$REPO" --rebase; then
        rebased=$((rebased+1))
      fi
      run "释放锁 $LOCK" gh pr edit "$num" --repo "$REPO" --remove-label "$LOCK"
      ;;
    BLOCKED|DIRTY)
      say "#$num 状态 ${state}（冲突或门禁未过），标 need-human"
      run "打 need-human" gh pr edit "$num" --repo "$REPO" --add-label need-human
      flagged=$((flagged+1))
      ;;
    UNKNOWN|"")
      say "#$num 状态未知（GitHub 还在算 mergeStateStatus），本轮跳过"
      skipped=$((skipped+1))
      ;;
    *)
      say "#$num 状态 ${state}，无需动作"
      ;;
  esac
  handled=$((handled+1))
done < <(jq -r '.[] | [.number, .headRepositoryOwner.login, .mergeStateStatus, (.isDraft|tostring)] | @tsv' "$tmpdir/prs.json")

say "----"
say "车道内处理 ${handled}｜变基 ${rebased}｜转人工 ${flagged}｜跳过 ${skipped}"
[[ "$APPLY" -eq 1 ]] || say "（dry-run：以上动作均未执行，加 --apply 生效）"
