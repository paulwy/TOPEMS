#!/usr/bin/env bash
# 把 PR 的失败 check 分成 infra / cascade / code / unknown 四类。
#
# 为什么需要它：ci-fast、Quality Gate 是汇总 job，runner 拉 action 超时、sccache 崩、
# runner 掉线都会让它们报 failure；守望若把这类失败当成「确定性代码红」写进 bad-shas.txt，
# 同一份代码就再也不会被重试（2026-12-13 #1663/#1664/#1665/#1680/#1687 都踩过）。
#
# 用法：scripts/pr-infra-report.sh <PR号> [--repo owner/name] [--json]
#       scripts/pr-infra-report.sh --selftest    # 离线自证：只跑纯函数夹具，不连网
# 输出：每个失败一行分类，最后一行 VERDICT=infra|code|unknown|none
# 退出码恒 0（--selftest 有失败时为 1），判定只读 VERDICT（与 pr-merge.sh --ci-state 同一约定）。
#
# 判定规则：
#   infra    失败 job 命中以下任一：注解/日志含基础设施特征串（action 解析超时、sccache 连接断、
#            runner 失联、磁盘写满、artifact 上传重置、产物 0 字节映射失败）；
#            或 job 只结算了 Set up job（挂在上游 action 解析 / runner 准备），
#            或一个已结算步骤都没有
#   cascade  汇总 job（ci-fast / Quality Gate）的失败；它本身不产生代码结论
#   code     注解或日志至少一处**读到了**内容（读到空 = 确实没有注解，也算读到），且不命中 infra
#   unknown  注解与日志都读不到（无证据）。不要求 steps 也读不到——steps 读不读得到，
#            跟「有没有代码证据」是两件事
#   VERDICT=infra   仅当「至少一条 infra 且没有 code」
#   VERDICT=code    出现任意 code
#   VERDICT=unknown 只有 cascade / unknown、没有任何可判定证据
#   VERDICT=none    没有失败
#
# 三处证据都用哨兵把「读不到」和「读到空」分开：`?` = 读不到（无证据），`""` = 读到但没有内容。
# 混用这两者正是历史上「没证据当成代码证据」「读失败当成 0 步」的来源。
set -uo pipefail

# 基础设施特征串。宁可漏判（落到 unknown，需要人看）也不要错判成 infra。
# 2026-12-22 补：Set up job 阶段的 action 解析超时、编译产物 0 字节写入失败、
# artifact 上传被重置，这三种都不在代码里，日志特征见 docs/ci/pr-backlog-and-gate-hygiene-2026-12-14.md。
# 通用 Node 错误串（ECONNRESET / socket hang up）**不许裸写**：前端 job 的真红同样会打
# `Error: socket hang up`（mock server 被改动弄成提前断连），裸串会把真回归判成 infra 去重跑。
# 只有和 artifact/上传语境同行出现才认；artifact 服务侧的 RPC 名 CreateArtifact 本身已够特异。
INFRA_PATTERN='download has timed out|Failed to download archive|Failed to resolve action download info|HTTP request timed out after 00:|failed to map object file|CreateArtifact|upload-artifact.*(ECONNRESET|socket hang up)|sccache.*(Connection reset|Failed to send data|server failed to start)|The runner has received a shutdown|runner lost communication|No space left on device|The self-hosted runner lost communication'
AGGREGATORS='ci-fast|Quality Gate|quality-gate'

# classify <注解> <日志命中> <已结算步骤> —— 纯函数，主流程与 --selftest 共用同一份判据。
# 入参约定：`?` = 该处读不到；空串 = 读到了但没有内容；其余为内容本身。
classify() {
  local ann="$1" loghit="$2" steps="$3"
  # 1) 特征串命中：只认「读到了」的内容，`?` 不能当命中
  if [[ "$ann" != "?" && -n "$ann" ]] && grep -Eqi "$INFRA_PATTERN" <<<"$ann"; then
    echo infra; return
  fi
  if [[ "$loghit" != "?" && -n "$loghit" ]]; then
    echo infra; return
  fi
  # 2) 步骤形态：只有 Set up job，或一个已结算步骤都没有（`?` 不参与）
  if [[ "$steps" != "?" && ( -z "$steps" || "$steps" == "Set up job" ) ]]; then
    echo infra; return
  fi
  # 3) 注解与日志都读不到 = 没有代码证据（与 steps 是否可读无关）
  if [[ "$ann" == "?" && "$loghit" == "?" ]]; then
    echo unknown; return
  fi
  echo code
}

selftest() {
  local fails=0 cases=0 name want got
  _chk() {
    name="$1"; want="$2"; shift 2
    cases=$((cases + 1))
    got=$(classify "$@")
    if [[ "$got" == "$want" ]]; then
      printf '  ✓ %-44s → %s\n' "$name" "$got"
    else
      printf '  ✗ %-44s → %s（期望 %s）\n' "$name" "$got" "$want"
      fails=$((fails + 1))
    fi
  }

  # 注解命中：Set up job 阶段 action 解析失败（#2021 / job 157348070628 实测形态）
  _chk '注解 Failed to resolve action download info' infra \
    'Set up job | Failed to resolve action download info.' '' 'Run tests'
  # 超时值不写死：action timeout 改成 30s / 2m 也要命中
  _chk '注解 HTTP request timed out after 00:01:40' infra \
    'The HTTP request timed out after 00:01:40.' '' 'Run tests'
  _chk '注解 HTTP request timed out after 00:00:30' infra \
    'The HTTP request timed out after 00:00:30.' '' 'Run tests'
  # 日志命中：产物 0 字节映射失败（#2029 / job 157373432786 日志原文）
  _chk '日志 failed to map object file' infra '' 'failed to map object file' \
    'Set up job|Run actions/checkout@v5|Run 5-service smoke tests|Complete job'
  # 步骤形态：API 里挂在 Set up job 是 steps=1 && name=Set up job，不是 0 步
  _chk '步骤只有 Set up job' infra '' '' 'Set up job'
  _chk '步骤一个都没有' infra '' '' ''
  # 普通代码红：注解读到了（exit code），不命中特征串
  _chk '代码红 exit code 101 + 8 步' code 'Process completed with exit code 101.' '' \
    'Set up job|Run actions/checkout@v5|Run tests|Complete job'
  # 裸通用错误串不许判 infra：前端 mock server 提前断连的真红就是同一句
  _chk '裸 socket hang up 不判 infra' code 'Error: socket hang up' '' 'Set up job|Run tests'
  _chk '裸 ECONNRESET 不判 infra' code '' '' 'Set up job|Run tests'
  # 带 artifact 语境才认
  _chk 'upload-artifact + ECONNRESET 判 infra' infra '' 'upload-artifact ECONNRESET' 'Set up job|Upload'
  # 注解与日志都读不到 → unknown（与 steps 是否可读解耦；旧口径这里会落 code）
  _chk '注解+日志读不到、steps 可读' unknown '?' '?' 'Set up job|Run tests'
  # 三处都读不到 → unknown
  _chk '注解+日志+步骤全读不到' unknown '?' '?' '?'
  # 注解读不到但日志读到了（无命中）→ code：仍然有证据
  _chk '注解读不到、日志读到无命中' code '?' '' 'Set up job|Run tests'
  # steps 读不到不影响注解命中
  _chk 'steps 读不到、注解命中' infra 'No space left on device' '?' '?'
  # steps=null（API 偶发不给数组）不得当成「0 步」判 infra
  _chk 'steps 读不到、注解与日志皆空' code '' '' '?'

  if [[ "$fails" -gt 0 ]]; then
    echo "[pr-infra-report selftest] FAIL：${fails}/${cases} 项"
    return 1
  fi
  echo "[pr-infra-report selftest] PASS：${cases} 条夹具（infra 8 / code 5 / unknown 2；离线，未连任何 API）"
  return 0
}

# ---- 参数 ----
PR=""
REPO="paulwy/TOPEMS"
AS_JSON=0
SELFTEST=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --selftest) SELFTEST=1; shift ;;
    --repo) REPO="${2:?--repo 需要 owner/name}"; shift 2 ;;
    --json) AS_JSON=1; shift ;;
    -h|--help) sed -n '2,31p' "$0"; exit 0 ;;
    -*) echo "未知参数: $1（-h 看用法）" >&2; exit 64 ;;
    *) PR="$1"; shift ;;
  esac
done

if [[ "$SELFTEST" -eq 1 ]]; then selftest; exit $?; fi
[[ -n "$PR" ]] || { echo "用法: scripts/pr-infra-report.sh <PR号> [--repo owner/name] [--json] | --selftest" >&2; exit 64; }

# gh ≥ 2.10x 的 `gh api` 默认拒打含终端转义序列的响应，而 job 日志正是这种响应：
# 不加该 flag 时 rc=1、只吐一行提示，日志通道会静默失效（2026-12-22 本机 gh 2.107.0 实测：
# 加 flag 后才拿到 1200 行日志并命中 `failed to map object file`）。
# 老版本没有这个 flag，加了会 unknown flag 报错，所以先探能力。
# 先落成变量再查：pipefail 下 `cmd | grep -q` 会在 grep 提前退出时给 cmd 送 SIGPIPE，
# 管道退出码可能变成 141，探测结果随机（SC2337）。
LOG_API=()
GH_API_HELP=$(gh api --help 2>&1 || true)
if grep -q -- '--allow-escape-sequences' <<<"$GH_API_HELP"; then
  LOG_API=(--allow-escape-sequences)
fi

HEAD_SHA=$(gh api "repos/$REPO/pulls/$PR" --jq '.head.sha' 2>/dev/null) || {
  echo "读不到 PR #$PR 的 head sha" >&2; exit 0;
}
[[ -n "$HEAD_SHA" && "$HEAD_SHA" != "null" ]] || { echo "VERDICT=none"; exit 0; }

if ! CHECKS=$(gh api "repos/$REPO/commits/$HEAD_SHA/check-runs?per_page=100" \
    --jq '[.check_runs[] | select(.status == "completed" and (.conclusion | test("^(success|skipped|neutral|cancelled)$") | not)) | {id, name, conclusion}]' 2>/dev/null); then
  echo "⚠ 读不到 head ${HEAD_SHA} 的 check-runs：判 VERDICT=unknown（不当成没有失败）" >&2
  echo "VERDICT=unknown"; exit 0
fi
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
  # 三处证据分开取，读失败一律留 `?`；`?` 不许被当成「读到空」参与判定。
  # 注解只带「Process completed with exit code N」，真正的 infra 特征多在 job 日志里，
  # 所以两处都查：注解用于路径类证据，日志用于下载超时 / sccache 崩溃这类整段失败。
  ann="?"
  if raw=$(gh api "repos/$REPO/check-runs/$cid/annotations" \
      --jq '[.[] | "\(.path // "") \(.message // "")"] | join(" | ")' 2>/dev/null); then
    ann="$raw"
  else
    echo "⚠ 读不到 job ${cid}（${cname}）的注解：按「无注解证据」处理（token 缺 checks:read？）" >&2
  fi

  loghit="?"
  if raw=$(gh api ${LOG_API[@]+"${LOG_API[@]}"} "repos/$REPO/actions/jobs/$cid/logs" 2>/dev/null); then
    loghit=$(printf '%s' "$raw" | grep -Eoi "$INFRA_PATTERN" | head -1 || true)
  else
    echo "⚠ 读不到 job ${cid}（${cname}）的日志：不按「日志无命中」处理（gh 版本过老或 token 缺 actions:read？）" >&2
  fi

  # 步骤判定：读不到 = "?"（无证据）；"" = 一个已结算步骤都没有；其余是已结算步骤名（`|` 连接）。
  # GitHub 把 set-up 阶段本身记成一个 step，所以「挂在 Set up job」在 API 里的形态是
  # steps == "Set up job"（实测 job 157348070628：steps=1，唯一一条 `Set up job`），
  # 按「条数 == 0」判永远不命中——这正是 #2021 那条漏判的来源。
  # `.steps` 为 null（API 偶发不给数组）同样输出 "?"，不得当成「0 步」判 infra。
  steps="?"
  if ! steps=$(gh api "repos/$REPO/actions/jobs/$cid" \
      --jq 'if (.steps == null) then "?" else ([.steps[]? | select(.conclusion != null and .conclusion != "skipped") | .name] | join("|")) end' 2>/dev/null); then
    steps="?"
    echo "⚠ 读不到 job ${cid}（${cname}）的步骤详情：不按「未跑任何步骤」判 infra（token 缺 actions:read？）" >&2
  fi

  kind=$(classify "$ann" "$loghit" "$steps")
  case "$kind" in
    infra) infra=$((infra + 1)) ;;
    unknown) unknown=$((unknown + 1)) ;;
    *) code=$((code + 1)) ;;
  esac
  ROWS+="$cname"$'\t'"$kind"$'\n'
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
