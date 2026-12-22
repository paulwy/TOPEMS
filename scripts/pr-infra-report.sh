#!/usr/bin/env bash
# 把 PR 的失败 check 分成 infra / cascade / code 三类。
#
# 为什么需要它：ci-fast、Quality Gate 是汇总 job，runner 拉 action 超时、sccache 崩、
# runner 掉线都会让它们报 failure；守望若把这类失败当成「确定性代码红」写进 bad-shas.txt，
# 同一份代码就再也不会被重试（2026-12-13 #1663/#1664/#1665/#1680/#1687 都踩过）。
#
# 用法：scripts/pr-infra-report.sh <PR号> [--repo owner/name] [--json]
# 输出：每个失败一行分类，最后一行 VERDICT=infra|code|unknown|none
# 退出码恒 0，判定只读 VERDICT（与 pr-merge.sh --ci-state 同一约定）。
#
# 判定规则：
#   infra    失败 job 命中以下任一：注解/日志含基础设施特征串（action 解析超时、sccache 连接断、
#            runner 失联、磁盘写满、artifact 上传重置、产物 0 字节映射失败）；
#            或 job 只结算了 Set up job（挂在上游 action 解析 / runner 准备），
#            或一个已结算步骤都没有
#   cascade  汇总 job（ci-fast / Quality Gate）的失败；它本身不产生代码结论
#   code     其余失败（注解、日志、步骤三处至少读到一处）
#   unknown  注解、日志、步骤三处全读不到（无证据，不是代码证据）
#   VERDICT=infra   仅当「至少一条 infra 且没有 code」
#   VERDICT=code    出现任意 code
#   VERDICT=unknown 只有 cascade / unknown、没有任何可判定证据
#   VERDICT=none    没有失败
set -uo pipefail

PR="${1:?用法: scripts/pr-infra-report.sh <PR号> [--repo owner/name] [--json]}"; shift || true
REPO="paulwy/TOPEMS"
AS_JSON=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --json) AS_JSON=1; shift ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 64 ;;
  esac
done

# 基础设施特征串。宁可漏判（落到 unknown，需要人看）也不要错判成 infra。
# 2026-12-22 补：Set up job 阶段的 action 解析超时（`Failed to resolve action download info`）、
# 编译产物 0 字节写入失败（`failed to map object file`），这两类都不在代码里，
# 日志特征见 docs/ci/pr-backlog-and-gate-hygiene-2026-12-14.md。
# 通用 Node 错误串（ECONNRESET / socket hang up）**不许写**，也不做「同 artifact 语境才认」的窄化：
# 前端 job 的真红同样会打 `Error: socket hang up`（mock server 被改动弄成提前断连），
# 而且 upload-artifact 那条分支至今没有实测样本——没有样本兜底的正则就是下次误判的第一个嫌疑人。
# artifact 服务侧的 RPC 名 CreateArtifact 本身已够特异，足以覆盖这一类。
# 同理删掉过宽的 `HTTP request timed out after 00:`：它与 `Failed to resolve action download info`
# 是同一次失败的两条注解，单独留着会把前端测试里真打出来的 .NET / Azure SDK 形态超时判成 infra。
INFRA_PATTERN='download has timed out|Failed to download archive|Failed to resolve action download info|failed to map object file|CreateArtifact|sccache.*(Connection reset|Failed to send data|server failed to start)|The runner has received a shutdown|runner lost communication|No space left on device|The self-hosted runner lost communication'
AGGREGATORS='ci-fast|Quality Gate|quality-gate'

HEAD_SHA=$(gh api "repos/$REPO/pulls/$PR" --jq '.head.sha' 2>/dev/null) || {
  echo "读不到 PR #$PR 的 head sha" >&2; exit 0;
}
[[ -n "$HEAD_SHA" && "$HEAD_SHA" != "null" ]] || { echo "VERDICT=none"; exit 0; }

CHECKS=$(gh api "repos/$REPO/commits/$HEAD_SHA/check-runs?per_page=100" \
  --jq '[.check_runs[] | select(.status == "completed" and (.conclusion | test("^(success|skipped|neutral|cancelled)$") | not)) | {id, name, conclusion}]' 2>/dev/null)
[[ -n "$CHECKS" ]] || { echo "VERDICT=unknown"; exit 0; }

FAILED=$(printf '%s' "$CHECKS" | jq -r 'length')
if [[ "$FAILED" -eq 0 ]]; then
  if [[ "$AS_JSON" -eq 1 ]]; then printf '{"verdict":"none","failures":[]}\n'; else echo "VERDICT=none"; fi
  exit 0
fi

infra=0; code=0; cascade=0; unknown=0
ROWS=""
while IFS=$'\t' read -r cid cname; do
  [[ -n "$cid" ]] || continue
  if [[ "$cname" =~ $AGGREGATORS ]]; then
    cascade=$((cascade + 1)); ROWS+="$cname"$'\t'"cascade"$'\n'; continue
  fi
  # 注解只带「Process completed with exit code N」，真正的 infra 特征在 job 日志里，
  # 所以两处都查：注解用于路径类证据，日志用于下载超时 / sccache 崩溃这类整段失败。
  text=$(gh api "repos/$REPO/check-runs/$cid/annotations" \
    --jq '[.[] | "\(.path // "") \(.message // "")"] | join(" | ")' 2>/dev/null || true)
  loghit=$(gh api "repos/$REPO/actions/jobs/$cid/logs" 2>/dev/null | grep -Eoi "$INFRA_PATTERN" | head -1 || true)
  # 步骤判定：读不到 = "?"（无证据）；"" = 一个已结算步骤都没有；其余是已结算步骤名（`|` 连接）。
  # GitHub 把 set-up 阶段本身记成一个 step，所以「挂在 Set up job」在 API 里的形态是
  # steps == "Set up job"（实测 job 157348070628：steps=1，唯一一条 `Set up job`），
  # 按「条数 == 0」判永远不命中——这正是 #2021 那条漏判的来源。
  # 读不到（token 缺 actions:read 会 401）必须留 warn：否则「没读到」会被当成「读到 0 步」去判 infra。
  steps="?"
  if ! steps=$(gh api "repos/$REPO/actions/jobs/$cid" \
      --jq '[.steps[]? | select(.conclusion != null and .conclusion != "skipped") | .name] | join("|")' 2>/dev/null); then
    steps="?"
    echo "⚠ 读不到 job ${cid}（${cname}）的步骤详情：不按「未跑任何步骤」判 infra（token 缺 actions:read？）" >&2
  fi
  if printf '%s' "$text" | grep -Eqi "$INFRA_PATTERN" || [[ -n "$loghit" ]] \
     || [[ -z "$steps" || "$steps" == "Set up job" ]]; then
    infra=$((infra + 1)); ROWS+="$cname"$'\t'"infra"$'\n'
  elif [[ -z "$text" && -z "$loghit" && "$steps" == "?" ]]; then
    # 注解、日志、步骤三处都读不到：这是「没证据」，不是「有代码证据」。
    unknown=$((unknown + 1)); ROWS+="$cname"$'\t'"unknown"$'\n'
  else
    code=$((code + 1)); ROWS+="$cname"$'\t'"code"$'\n'
  fi
done < <(printf '%s' "$CHECKS" | jq -r '.[] | "\(.id)\t\(.name)"')

if [[ "$code" -gt 0 ]]; then verdict=code
elif [[ "$infra" -gt 0 ]]; then verdict=infra
else verdict=unknown; fi

if [[ "$AS_JSON" -eq 1 ]]; then
  printf '%s' "$ROWS" | jq -R -s --arg v "$verdict" --arg sha "$HEAD_SHA" \
    '{verdict:$v, head:$sha, failures: (split("\n") | map(select(length>0) | split("\t") | {name:.[0], kind:.[1]}))}'
  exit 0
fi

printf '%s' "$ROWS" | while IFS=$'\t' read -r n k; do [[ -n "$n" ]] && printf '  %-38s %s\n' "$n" "$k"; done
echo "VERDICT=$verdict (infra=$infra code=$code cascade=$cascade unknown=$unknown)"
