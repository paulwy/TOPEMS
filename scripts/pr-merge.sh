#!/usr/bin/env bash
# 合并闸门：拒绝「零审批」「存在未解决 CHANGES_REQUESTED」「CI 红」「CI 未完成且本地等价门禁未过」的 PR 进入 main。
# 用法：scripts/pr-merge.sh <PR号> [--squash|--merge|--rebase] [--repo owner/name] [--require-ci] [--allow-local-gates] [--check-only]
#       scripts/pr-merge.sh <PR号> --ci-state [--from-file <check-runs.json>]   # 只输出 CI 判定，不做任何合并动作
#       scripts/pr-merge.sh 0 --selftest   # 离线夹具自证：PR 号位必须先传占位 0，--selftest 不能放首位
#                                          # （首位会被 $1 当 PR 号消费，裸跑 --selftest 会走进联网分支 404）
# 紧急放行（三道闸缺一不可）：
#   TOPEMS_MERGE_BYPASS="原因（≥10 字）" TOPEMS_ALLOW_RULESET_BYPASS=1 scripts/pr-merge.sh <PR号> --admin
#   1) 规则集豁免通路默认关闭，必须显式 TOPEMS_ALLOW_RULESET_BYPASS=1；
#   2) PR 作者必须 ≠ 当前 token 用户（自己作者的 PR 一律拒绝放行，见 #2005/#2006）；
#   3) 脚本临时关 legacy 的 enforce_admins、临时加回规则集 main-protect 的 admin 豁免，
#      合并后无论成败都把 bypass_actors 写回开跑前快照；成功后自动回填台账 commit。
#
# CI 语义（四分类，`--ci-state` 打印同一判定，供守望等自动化直接用，不要再用 `gh pr checks` 的文本猜）：
#   - red       有 completed 且 conclusion ∉ {success, skipped, neutral, cancelled} → 拒绝
#   - empty     该 head 无任何 check-run → 未验证，走本地等价门禁（--require-ci 时拒绝）
#   - pending   有 queued/in_progress → 未判定，走本地等价门禁
#   - cancelled 全部已完成、无红，但存在 conclusion=cancelled → **未判定，不是红**
#               （runner 掉线/重启/被并发组掐掉整轮时，GitHub 把整轮记成 cancelled，
#                `gh pr checks` 把它显示成 fail；据此判红会让同一 sha 永久卡在「已判不合入」）
#   - green     全部完成且绿，且 required context（默认 ci-fast + Heavy Verdict，可被 TOPEMS_REQUIRED_CONTEXTS 覆盖）
#               真的跑过并成功 → 放行
#   - infra-red 全绿，但 required context（默认 ci-fast + Heavy Verdict · 长跑汇总）上挂着 title=infra-red 的注解：
#              那是「因基础设施故障放行、门禁在本 commit 上没有结论」的自述。绿 ≠ 跑过，
#              按未判定处理（#2043 / #2066）。
#   - incomplete 无失败、无未完成，但缺 required context，且该 head 上**没有任何未完成的 run**
#               可能产出它（最常见：ci.yml 因 paths 过滤没触发，只剩 Gitleaks/Glossary 几条旁路检查）。
#               分支保护会以 BLOCKED 拒绝合并，所以它和 empty 一样是「未判定」，不许当绿
#               （#1468 就曾被判成 green 却合不了）
#   - pending-missing
#               同上「必过 context 没出结论」，但该 head 上**还有 run 未完成**（queued/pending/
#               in_progress），说明是池子排队、job 还没起跑，不是触发链断了。2027-01-02 #2768
#               现场：`CI Heavy` run 03:32Z 创建、37 分钟仍 pending（jobs 数 0），GitHub 侧
#               BLOCKED，而旧脚本把它报成「触发面问题」。两种都拒绝合并，但处置完全不同：
#               pending-missing 只能等（别动 workflow、别本地替代），incomplete 才去查触发面。
#               证据：① 该 head 未完成 run 的 job 名里就有它；② 按本地 .github/workflows 把
#               context 反解成 workflow 显示名，与该 run 的 name 对上（run 还在队列里时 jobs=0，
#               只能走 ②）。两条都不成立仍按 incomplete。
#   - error     读不到 check-run（网络/鉴权失败）或返回非 JSON → 状态未知，拒绝；
#               **不能并进 empty**：empty 是「确实没有检查」，error 是「不知道有没有」
#   - --require-ci      → 不允许本地替代，CI 没跑完（pending/cancelled/empty）就拒绝
#   - 默认（不带 --allow-local-gates）：pending/cancelled/empty 一律拒绝。
#     这是 2026-12-12 的收紧：脚本原先默认在 pending 时立刻改跑本地门禁，与 git-workflow.md
#     写的「同一 head 连续两轮（≥60 分钟）才允许替代」不一致，#1535/#1553 就是这样在 ci-fast
#     未出结论时被合进 main 的。现在只有 --allow-local-gates 且该 head 最近一条 check-run
#     已满 60 分钟（TOPEMS_LOCAL_GATE_MINUTES 可调）才走本地替代，并强制在 PR 留证据评论。
#   --ci-state 只输出一行 state=/source=/…，退出码恒 0：判定一律读 state 字段，不要看退出码。
# 本地等价门禁只覆盖能真出结论的面：文档 / 迁移台账 / i18n 资源 / Rust crate。
# 越界路径（apps/web 业务代码、packages、scripts、.github、Cargo.toml 等）一律拒绝替代。
set -euo pipefail

PR="${1:?用法: scripts/pr-merge.sh <PR号> [--squash] [-repo o/n]}"; shift || true
METHOD="--squash"
REPO_ARGS=()
ADMIN=0
CHECK_ONLY=0
REQUIRE_CI=0
ALLOW_LOCAL=0
CI_STATE_ONLY=0
SELFTEST=0
CI_FROM_FILE=""
# 本地替代的等待门槛（分钟）：对齐 git-workflow.md 的「连续两轮、间隔 ≥60 分钟」
LOCAL_GATE_MIN=${TOPEMS_LOCAL_GATE_MINUTES:-60}
# 注意：bash 3.2 + set -u 下空数组直接展开会报 unbound，凡用到都写成 ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
while [[ $# -gt 0 ]]; do
  case "$1" in
    --squash|--merge|--rebase) METHOD="$1"; shift ;;
    --admin) ADMIN=1; shift ;;
    --check-only) CHECK_ONLY=1; shift ;;
    --require-ci) REQUIRE_CI=1; shift ;;
    --allow-local-gates) ALLOW_LOCAL=1; shift ;;
    --ci-state) CI_STATE_ONLY=1; shift ;;
    --selftest) SELFTEST=1; shift ;;
    --from-file) CI_FROM_FILE="${2:-}"; shift 2 ;;
    --repo) REPO_ARGS=(--repo "$2"); shift 2 ;;
    *) echo "未知参数: $1" >&2; exit 64 ;;
  esac
done

if [[ -n "$CI_FROM_FILE" || "$SELFTEST" -eq 1 ]]; then
  # 离线夹具模式：只做判定，不碰 GitHub（供 --ci-state 自证与回归测试）
  REPO="fixture"
  HEAD_SHA="fixture"
  PR_STATE="fixture"
  BASE_REF="${TOPEMS_BASE_REF:-main}"
else
  REPO=$(gh repo view --json nameWithOwner --jq .nameWithOwner ${REPO_ARGS[@]+"${REPO_ARGS[@]}"})
  HEAD_SHA=$(gh api "repos/$REPO/pulls/$PR" --jq .head.sha)
  PR_STATE=$(gh api "repos/$REPO/pulls/$PR" --jq .state)
  BASE_REF=$(gh api "repos/$REPO/pulls/$PR" --jq .base.ref)
fi

# 必过集合的平台来源：ruleset（2026-12-30 起 legacy 分支保护已整体移除，
# `GET /branches/<ref>/protection` 返回 404，只剩 ruleset 一条读法）。
# 读失败（404/权限/网络/没有该规则集）一律当「没有」——不能让 gh 的错误 JSON 变成 context 名。
# 这里不用文件后面的 ruleset_fetch：本函数在它定义之前就会被调用（bash 逐行执行函数定义）。
ruleset_required_contexts() {
  local rn="${TOPEMS_MAIN_RULESET:-main-protect}"
  local list id json
  list=$(gh api "repos/$REPO/rulesets" 2>/dev/null || true)
  [[ -n "$list" ]] || return 1
  id=$(jq -r --arg n "$rn" '[.[] | select(.name == $n and .target == "branch")][0].id // ""' <<<"$list" 2>/dev/null || true)
  [[ -n "$id" && "$id" != "null" ]] || return 1
  json=$(gh api "repos/$REPO/rulesets/$id" 2>/dev/null || true)
  [[ -n "$json" ]] || return 1
  jq -r '.rules[]? | select(.type == "required_status_checks") | .parameters.required_status_checks[]?.context' \
    <<<"$json" 2>/dev/null | sed '/^[[:space:]]*$/d'
}

# required context 清单：优先 TOPEMS_REQUIRED_CONTEXTS（逗号分隔，自测与临时排查用），
# 其次读 ruleset 的 required_status_checks，读不到就回落到下面的本地清单。
required_contexts() {
  local prot=""
  if [[ -n "${TOPEMS_REQUIRED_CONTEXTS:-}" ]]; then
    printf '%s\n' "$TOPEMS_REQUIRED_CONTEXTS" | tr ',' '\n' | sed '/^[[:space:]]*$/d'
    return 0
  fi
  if [[ "$REPO" != "fixture" ]] && command -v jq >/dev/null 2>&1; then
    prot=$(ruleset_required_contexts || true)
  fi
  if [[ -z "$prot" ]]; then
    # 回落清单：读不到 ruleset（无网/无权限/topmap163 读 rulesets 403 等）时用。
    # 现值与平台一致：2026-12-31 起 ruleset `main-protect`(28758341) 的 required 是这两条
    # （同日把 `Heavy Verdict · 长跑汇总` 设回 required，此前 12-30~12-31 只有 `ci-fast`）。
    # 记住 2026-12-27 #2273 的教训：脚本比平台**宽**时，闸门过了仍会被合并 API 以
    # `the base branch policy prohibits the merge` 拒。平台若再变，以 ruleset 实读为准，
    # 本清单只做无网兜底；要临时按别的集合判，用 `TOPEMS_REQUIRED_CONTEXTS`。
    printf '%s\n' "ci-fast" "Heavy Verdict · 长跑汇总"
  else
    printf '%s\n' "$prot"
  fi
}

# CI 判定：green / red / pending / cancelled / empty / error （口径见文件头）
CI_STATE=""
CI_FAILS=""
CI_TOTAL=0
CI_PENDING=0
CI_CANCELLED=0
CI_SOURCE="api"
CI_MISSING=""
CI_WAITING=""
CI_GONE=""
CI_QUEUED_RUNS=0
CI_QUEUED_RUN_LIST=""
CI_QUEUED_JOB_NAMES=""
CI_INFRA=""
CI_AGE_MIN=-1

# [K82 #2066] ci-fast 因 infra 放行时会打一条 title=infra-red 的 warning 注解
# （见 .github/workflows/ci.yml 的「汇总上游轻量门禁结论」与 docs/ci/runner-policy.md §5.8）。
# 那条注解的含义是「ci-fast 绿了，但它放行的理由是本轮的红全是基础设施故障」——
# 绿 ≠ 跑过。自动合并必须在这里停一步，逼出一次 rerun，否则「没跑过的门禁」直接换到绿。
# 注解只能按 check-run id 读（run/job id 都不行），读不到按状态未知处理，fail-closed。
ANNOTATION_FIXTURE_DIR="${TOPEMS_ANNOTATION_FIXTURE_DIR:-}"
annotation_titles() { # <check_run_id> → 注解 title，一行一条；读不到返回 1
  local id="$1"
  if [[ -n "$ANNOTATION_FIXTURE_DIR" ]]; then
    cat "$ANNOTATION_FIXTURE_DIR/$id.titles" 2>/dev/null || return 1
    return 0
  fi
  gh api "repos/$REPO/check-runs/$id/annotations?per_page=100" \
    --jq '[.[] | .title // ""] | .[]' 2>/dev/null || return 1
}

# pending-missing / incomplete 的分界取证：该 head 上是否还有「未完成的 run」可能产出必过 context。
# ① 强证据：未完成 run 的 job 名里就有该 context（run 已展开 job 时才有）；
# ② 弱证据：run 还在 GitHub 队列里（pending，jobs 恒为 0），用本地 .github/workflows 把 context
#    反解成 workflow 显示名，再与 run 的 name 比对（2027-01-02 #2768 就是这种：CI Heavy pending）。
# 离线自证用 TOPEMS_QUEUED_RUNS_FIXTURE / TOPEMS_QUEUED_RUN_NAMES_FIXTURE / TOPEMS_QUEUED_JOBS_FIXTURE。
CI_QUEUED_RUN_NAMES=""   # 未完成 run 的显示名，逐行一条（比对用）
queued_runs_and_jobs() {
  CI_QUEUED_RUNS=0
  CI_QUEUED_RUN_LIST=""
  CI_QUEUED_RUN_NAMES=""
  CI_QUEUED_JOB_NAMES=""
  if [[ -n "${TOPEMS_QUEUED_RUNS_FIXTURE:-}" || -n "${TOPEMS_QUEUED_JOBS_FIXTURE:-}" ]]; then
    CI_QUEUED_RUNS="${TOPEMS_QUEUED_RUNS_FIXTURE:-0}"
    CI_QUEUED_RUN_LIST="${TOPEMS_QUEUED_RUN_NAMES_FIXTURE:-fixture}"
    CI_QUEUED_RUN_NAMES="${TOPEMS_QUEUED_RUN_NAMES_FIXTURE:-}"
    CI_QUEUED_JOB_NAMES="${TOPEMS_QUEUED_JOBS_FIXTURE:-}"
    return 0
  fi
  # --from-file 离线复核、或没有 head sha 时不联网：一律按「没有排队」处理（宁严不宽）
  [[ -n "${HEAD_SHA:-}" && "$REPO" != "fixture" ]] || return 0
  local list ids id
  list=$(gh api "repos/$REPO/actions/runs?head_sha=$HEAD_SHA&per_page=50" \
    --jq '[.workflow_runs[]
           | select(.status == "queued" or .status == "pending"
                 or .status == "in_progress" or .status == "waiting")
           | {id: .id, name: .name, status: .status}]' 2>/dev/null || true)
  [[ -n "$list" ]] || return 0
  CI_QUEUED_RUNS=$(jq -r 'length' <<<"$list" 2>/dev/null || echo 0)
  CI_QUEUED_RUN_LIST=$(jq -r '[.[] | "\(.name)(\(.status))"] | join("，")' <<<"$list" 2>/dev/null || true)
  CI_QUEUED_RUN_NAMES=$(jq -r '.[].name' <<<"$list" 2>/dev/null || true)
  # 只对最近 3 条取 job：够用且不把 API 配额打满
  ids=$(jq -r '[.[].id] | .[0:3] | .[]' <<<"$list" 2>/dev/null || true)
  for id in $ids; do
    CI_QUEUED_JOB_NAMES+=$(gh api "repos/$REPO/actions/runs/$id/jobs?per_page=100" \
      --jq '[.jobs[] | select(.status != "completed") | .name] | .[]' 2>/dev/null || true)$'\n'
  done
}

# context → workflow 显示名：读本地克隆的 .github/workflows/*.yml（main 侧视角，够用；
# 取不到就返回空，此时不会凭猜测判 pending-missing）
context_workflow_name() { # <context> -> workflow 显示名，可能为空
  local ctx="$1" f
  [[ -d .github/workflows ]] || return 0
  # 必过 context 是「job 显示名」，与 job id 常不同（Heavy Verdict 的 job id 是 heavy-verdict），
  # 三种写法都要认：job 键整行、job 的 name: 整行、矩阵作业 name: 前缀（"X (${{ matrix.* }})"）。
  f=$(awk -v k="  $ctx:" '$0 == k { print FILENAME; exit }' .github/workflows/*.yml 2>/dev/null | head -1 || true)
  if [[ -z "$f" ]]; then
    f=$(awk -v ctx="$ctx" '
      /^    name: / {
        v = $0; sub(/^    name:[ ]*/, "", v); sub(/[ ]+$/, "", v); gsub(/"/, "", v)
        if (v == ctx) { print FILENAME; exit }
        if (substr(v, 1, length(ctx) + 2) == ctx " (") { print FILENAME; exit }
      }' .github/workflows/*.yml 2>/dev/null | head -1 || true)
  fi
  [[ -n "$f" ]] || return 0
  awk 'NR <= 8 && /^name:/{ sub(/^name:[[:space:]]*/, ""); gsub(/"/, ""); print; exit }' "$f"
}

ci_load() {
  CI_FAILS=""
  CI_TOTAL=0
  CI_PENDING=0
  CI_CANCELLED=0
  CI_MISSING=""
  CI_WAITING=""
  CI_GONE=""
  CI_INFRA=""
  if [[ -n "$CI_FROM_FILE" ]]; then
    CI_SOURCE="fixture"
    [[ -f "$CI_FROM_FILE" ]] || { echo "✗ --from-file 不存在: $CI_FROM_FILE" >&2; exit 64; }
    CI_JSON=$(cat "$CI_FROM_FILE")
  else
    CI_SOURCE="api"
    # 查询失败必须与「真的没有 check-run」区分开：前者是状态未知，不能当成 empty 继续走本地门禁
    #
    # [2026-12-31] 取时间戳的优先级必须是 started_at 优先于 created_at：
    # `GET /commits/<sha>/check-runs` 在真实响应里**不含 `created_at` 字段**
    # （实测 61 条 check-run 全为 null，只有 started_at / completed_at），
    # 原来只取 created_at 导致 CI_AGE_MIN 恒为 -1，`--allow-local-gates` 永远
    # 报「该 head 没有任何 check-run 时间戳」而拒绝 —— 本地替代通道事实上已失效。
    # started_at 语义上更贴「这条检查从什么时候开始等」：排队中的 job started_at
    # 是它入队时间，等于「已经卡了多久」，正是 60 分钟门槛要衡量的东西。
    if ! CI_JSON=$(gh api "repos/$REPO/commits/$HEAD_SHA/check-runs?per_page=100" \
      --jq '[.check_runs[] | {id:(.id // null), name:.name, status:.status, conclusion:(.conclusion // ""), created_at:(.started_at // .created_at // .completed_at // null)}]' 2>/dev/null); then
      CI_STATE="error"
      CI_SOURCE="api-error"
      return 0
    fi
  fi
  if ! printf '%s' "$CI_JSON" | jq -e 'type == "array"' >/dev/null 2>&1; then
    CI_STATE="error"
    CI_SOURCE="${CI_SOURCE}-unparsable"
    return 0
  fi
  CI_TOTAL=$(printf '%s' "$CI_JSON" | jq -r 'length')
  # 该 head 最近一条 check-run 距今多少分钟：本地替代的 60 分钟门槛依据（没有检查记 -1）
  CI_AGE_MIN=$(printf '%s' "$CI_JSON" | jq -r '([.[] | select(.created_at != null) | .created_at | fromdateiso8601] | max // 0) as $t | if $t == 0 then -1 else ((now - $t) / 60 | floor) end' 2>/dev/null || echo -1)
  CI_PENDING=$(printf '%s' "$CI_JSON" | jq -r '[.[] | select(.status != "completed")] | length')
  CI_CANCELLED=$(printf '%s' "$CI_JSON" | jq -r '[.[] | select(.status == "completed" and .conclusion == "cancelled")] | length')
  # cancelled 单列，不进 red：整轮被 runner 终止/并发取消时所有 job 都会是 cancelled
  CI_FAILS=$(printf '%s' "$CI_JSON" | jq -r '[.[] | select(.status == "completed" and (.conclusion | test("^(success|skipped|neutral|cancelled)$") | not)) | "\(.name)[\(.conclusion)]"] | join("，")')
  if [[ "$CI_TOTAL" -eq 0 ]]; then
    CI_STATE="empty"
  elif [[ -n "$CI_FAILS" ]]; then
    CI_STATE="red"
  elif [[ "$CI_PENDING" -gt 0 ]]; then
    CI_STATE="pending"
  elif [[ "$CI_CANCELLED" -gt 0 ]]; then
    CI_STATE="cancelled"
  else
    # 「无失败」不等于「可合」：required context 没跑过时分支保护照样 BLOCKED。
    # 只认 completed 且 success/neutral；skipped 不算过（GitHub 对 required 的 skipped 也卡）。
    local ctx
    while IFS= read -r ctx; do
      if [[ -z "$ctx" ]]; then continue; fi
      if ! printf '%s' "$CI_JSON" | jq -e --arg n "$ctx" \
        '[.[] | select(.name == $n and .status == "completed" and (.conclusion == "success" or .conclusion == "neutral"))] | length > 0' \
        >/dev/null 2>&1; then
        CI_MISSING="${CI_MISSING:+$CI_MISSING,}$ctx"
      fi
    done < <(required_contexts)
    if [[ -n "$CI_MISSING" ]]; then
      # 缺必过 context 分两种：该 head 还有 run 在排队（等它跑完）vs 压根没 run（触发面断了）
      queued_runs_and_jobs
      local m wf
      CI_WAITING=""
      CI_GONE=""
      if [[ "${CI_QUEUED_RUNS:-0}" -gt 0 ]]; then
        while IFS= read -r m; do
          [[ -n "$m" ]] || continue
          if grep -Fxq -- "$m" <<<"$CI_QUEUED_JOB_NAMES"; then
            CI_WAITING="${CI_WAITING:+$CI_WAITING,}$m"; continue
          fi
          wf=$(context_workflow_name "$m")
          if [[ -n "$wf" ]] && grep -Fxq -- "$wf" <<<"$CI_QUEUED_RUN_NAMES"; then
            CI_WAITING="${CI_WAITING:+$CI_WAITING,}$m"; continue
          fi
          CI_GONE="${CI_GONE:+$CI_GONE,}$m"
        done <<< "$(printf '%s' "$CI_MISSING" | tr ',' '\n')"
      else
        CI_GONE="$CI_MISSING"
      fi
      if [[ -z "$CI_GONE" ]]; then
        CI_STATE="pending-missing"
      else
        CI_STATE="incomplete"
      fi
    else
      CI_STATE="green"
      # 绿了不等于跑过：required context 上挂着 infra-red 注解时降级成 infra-red。
      # --from-file 且没给注解 fixture 时不联网（离线复核要能离线），此时不做这一步。
      if [[ -z "$CI_FROM_FILE" || -n "$ANNOTATION_FIXTURE_DIR" ]]; then
        local c id titles
        while IFS= read -r c; do
          [[ -n "$c" ]] || continue
          id=$(printf '%s' "$CI_JSON" | jq -r --arg n "$c" '[.[] | select(.name == $n)] | last | .id // empty' 2>/dev/null)
          [[ -n "$id" && "$id" != "null" ]] || continue
          if ! titles=$(annotation_titles "$id"); then
            echo "✗ 读不到 check-run ${id}（${c}）的注解：无法判定是否 infra-red 放行，按状态未知处理" >&2
            CI_STATE="error"; CI_SOURCE="${CI_SOURCE}-annotations"; return 0
          fi
          # 不用 `printf | grep -q`：pipefail 下 grep 命中即退出会给 printf 送 SIGPIPE（SC2337）
          if grep -qx 'infra-red' <<<"$titles"; then
            CI_INFRA="${CI_INFRA:+$CI_INFRA,}$c"
          fi
        done < <(required_contexts)
        if [[ -n "$CI_INFRA" ]]; then CI_STATE="infra-red"; fi
      fi
    fi
  fi
}

# 本地门禁替代的唯一入口：必须显式 --allow-local-gates，且该 head 最近一条 check-run
# 已满 N 分钟（默认 60，对齐 git-workflow.md 的「连续两轮、间隔 ≥60 分钟」）。
# 不满足就拒绝——「CI 没出结论」既不是「CI 过了」，也不是「CI 红了」。
local_gate_allowed() { # local_gate_allowed <场景说明>
  local why="$1"
  if [[ "$REQUIRE_CI" -eq 1 ]]; then
    echo "✗ --require-ci：拒绝在 CI 未判定时合并（${why}）" >&2; return 1
  fi
  if [[ "$ALLOW_LOCAL" -ne 1 ]]; then
    echo "✗ CI 未判定（${why}）：默认不合并，等 CI 出结论" >&2
    echo "  该 head 最近一条 check-run 距今 ${CI_AGE_MIN} 分钟；确认是排队/取消而非代码问题后才可以：" >&2
    echo "  scripts/pr-merge.sh $PR --allow-local-gates   # 需满 ${LOCAL_GATE_MIN} 分钟，合并后自动留证据评论" >&2
    return 1
  fi
  if [[ "$CI_AGE_MIN" -lt 0 ]]; then
    echo "✗ 该 head 没有任何 check-run 时间戳，无法证明「等满 ${LOCAL_GATE_MIN} 分钟」，拒绝本地替代" >&2
    return 1
  fi
  if [[ "$CI_AGE_MIN" -lt "$LOCAL_GATE_MIN" ]]; then
    echo "✗ 该 head 最近一条 check-run 才 ${CI_AGE_MIN} 分钟，未满 ${LOCAL_GATE_MIN} 分钟门槛" >&2
    echo "  「刚推上去还没跑」不是「CI 卡住」；等满门槛再重判，不要现在就改跑本地门禁" >&2
    return 1
  fi
  return 0
}

# 同人别名集：2026-12-23 经 owner 拍板，本仓四个 GitHub 账号确认为四个独立自然人，
# 互不为同人——
#   paulwy     = xingzhai（库所有人 / 第一人，admin）
#   topmap163  = air（MacBook Air 移动开发）
#   hbtykj     = runner 8 台机器侧
#   sqchc2     = CHI 个人机
# 因此别名集当前为空：不存在「集内互批不计」的同人账号，任一非作者、非末推者的
# 批准都是独立评审。
#
# 语义：将来若再次出现同一自然人的多账号（双钥匙 / 多设备），把登录名登记进
# SELF_ALIAS（或用 TOPEMS_SELF_ACCOUNTS 覆盖），集内互批即不计入审批、只作留痕；
# 判定「有无独立评审」时跳过集内账号。机制保留，默认空。
#
# 作者本人自批与别名集无关，由下方 SELF_APPROVE 单独拦截；平台侧
# require_code_owner_reviews 仍按 .github/CODEOWNERS 的路径 owner 集合兜。
#
# 可用 TOPEMS_SELF_ACCOUNTS 覆盖（逗号分隔）。
SELF_ALIAS="${TOPEMS_SELF_ACCOUNTS:-}"
in_alias() { local __list; __list=$(tr ',' '\n' <<<"$SELF_ALIAS"); grep -Fxq "$1" <<<"$__list"; }

# 找出「集内审批人」中的第一个；没有就输出空。恒返回 0 ——
# 2026-12-21 踩过：原来写成 `$(… while read …; do in_alias && {…}; done)`，
# while 的最后一个 body 命令未命中时返回 1，配合 set -e 会让整个脚本**静默 exit 1**
# （只打了「✓ 审批人: hbtykj」就退出，什么错都不报），正常被集外评审人批准的 PR 全合不了。
alias_approver() {
  local a
  local IFS=','
  for a in $1; do
    if in_alias "$a"; then echo "$a"; return 0; fi
  done
  return 0
}

# 集外独立审批人（逗号分隔）。恒返回 0，理由同上：命令替换里返回 1 会被 set -e
# 吞成静默退出，得到「没批也算批」的反向事故。
independent_approvers() {  # independent_approvers <审批人csv>
  local a out=""
  local IFS=','
  for a in $1; do
    [[ -n "$a" ]] || continue
    if in_alias "$a"; then continue; fi
    out="${out:+$out,}$a"
  done
  echo "$out"
  return 0
}

# 规则集通路的两个纯函数放在 --selftest 之前，自证直接用 fixture 反证（不碰网络/不碰 gh）
ruleset_put_body() { # stdin=规则集 GET json；$1=要写入的 bypass_actors json
  jq --argjson a "$1" '{
    name: .name,
    target: .target,
    enforcement: .enforcement,
    conditions: .conditions,
    rules: .rules,
    bypass_actors: $a
  }'
}

ruleset_next_actors() { # ruleset_next_actors on|off <current_actors_json> [<snapshot_json>]
  # 退出码：0=ok（stdout 为新 actors）；2=on 时原值非空（拒绝叠加）；3=off 时无快照（拒绝写空）
  local mode="$1" current="$2" snapshot="${3-}"
  case "$mode" in
    on)
      if [[ -n "$current" && "$current" != "[]" && "$current" != "null" ]]; then
        return 2
      fi
      printf '%s' '[{"actor_id":5,"actor_type":"RepositoryRole","bypass_mode":"always"}]'
      ;;
    off)
      if [[ -z "$snapshot" ]]; then
        return 3
      fi
      printf '%s' "$snapshot"
      ;;
    *) return 4 ;;
  esac
}

# 逐账号取「最后一条实质评审」的 jq 口径（live 路径与 --selftest 共用同一份，避免自证测的不是线上那段）。
# 关键点：**COMMENTED 不是撤销信号**。GitHub 的 reviewDecision 里一条评论不撤销更早的 APPROVED，
# 但「取最后一条 review」的写法会让任何后续评论把审批清空——2026-12-26 #2194 现场：
# topmap163 23:31 APPROVED，23:59 车道守望自动评论（COMMENTED），PR 页面仍是 APPROVED、
# 43 项全绿、mergeable=MERGEABLE，脚本却判「零审批」拒绝合并。撤销审批只能靠
# CHANGES_REQUESTED 或 dismiss，评论不算。因此先剔除 COMMENTED 再取最后一条。
REVIEW_LAST_JQ='[.[] | select(.state != "COMMENTED") | {login:.user.login, state:.state, at:.submitted_at}] | group_by(.login) | map(sort_by(.at) | last)'

if [[ "$SELFTEST" -eq 1 ]]; then
  # 反证九条：cancelled 不得判红、真红不得被 cancelled 掩盖、pending 优先于 cancelled、超时算红、
  # 空集不算绿、全绿放行、读不到 check-run 算 error 而非 empty、
  # 缺 required context 不算绿（incomplete）、required 为 skipped 也不算过
  TOPEMS_REQUIRED_CONTEXTS="ci-fast"
  st_tmp=$(mktemp -d "${TMPDIR:-/tmp}/pr-merge-selftest-XXXXXX")
  trap 'rm -rf "$st_tmp"' EXIT
  ST_FAIL=0
  st_case() {  # st_case <名称> <期望 state> <check-runs json> [期望 missing]
    printf '%s' "$3" > "$st_tmp/case.json"
    CI_FROM_FILE="$st_tmp/case.json"
    ci_load
    local want_missing="${4-__any__}"
    local m="${CI_MISSING-}"
    local suffix=""
    if [[ -n "$m" ]]; then suffix="（缺 ${m}）"; fi
    if [[ "$CI_STATE" == "$2" && ( "$want_missing" == "__any__" || "$m" == "$want_missing" ) ]]; then
      printf '  ✓ %-28s → %s%s\n' "$1" "$CI_STATE" "$suffix"
    else
      printf '  ✗ %-28s → %s missing=%s（期望 %s missing=%s）\n' "$1" "$CI_STATE" "$m" "$2" "$want_missing"
      ST_FAIL=1
    fi
  }
  st_case "整轮被取消（cancelled≠红）" cancelled \
    '[{"name":"CI","status":"completed","conclusion":"cancelled"},{"name":"Glossary","status":"completed","conclusion":"success"},{"name":"E2E","status":"completed","conclusion":"skipped"}]'
  st_case "真红不得被 cancelled 掩盖" red \
    '[{"name":"Gate ST","status":"completed","conclusion":"cancelled"},{"name":"Lint","status":"completed","conclusion":"failure"}]'
  st_case "pending 优先于 cancelled" pending \
    '[{"name":"CI","status":"in_progress","conclusion":""},{"name":"E2E","status":"completed","conclusion":"cancelled"}]'
  st_case "超时算红" red \
    '[{"name":"Rust Tests","status":"completed","conclusion":"timed_out"}]'
  st_case "无 check-run 不算绿" empty \
    '[]'
  st_case "全绿" green \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"E2E","status":"completed","conclusion":"skipped"},{"name":"Lint","status":"completed","conclusion":"neutral"}]'
  st_case "全绿但缺 ci-fast" incomplete \
    '[{"name":"Gitleaks Scan","status":"completed","conclusion":"success"},{"name":"Glossary Gate","status":"completed","conclusion":"success"}]' \
    "ci-fast"
  st_case "ci-fast 被 skipped 不算过" incomplete \
    '[{"name":"ci-fast","status":"completed","conclusion":"skipped"}]' \
    "ci-fast"
  st_case "读不到/非 JSON 算 error" error \
    'not-a-json'
  # [K82 #2066] infra-red 注解：绿 ≠ 跑过
  mkdir -p "$st_tmp/ann"
  printf 'infra-red\n' > "$st_tmp/ann/4242.titles"
  printf 'nothing\n' > "$st_tmp/ann/4243.titles"
  ANNOTATION_FIXTURE_DIR="$st_tmp/ann"
  st_case "ci-fast 挂着 infra-red 注解" infra-red \
    '[{"id":4242,"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"E2E","status":"completed","conclusion":"skipped"}]'
  st_case "ci-fast 无 infra-red 注解" green \
    '[{"id":4243,"name":"ci-fast","status":"completed","conclusion":"success"}]'
  st_case "注解读不到算 error" error \
    '[{"id":9999,"name":"ci-fast","status":"completed","conclusion":"success"}]'
  # 2026-12-26 #2194 现场：GitHub 侧 required 除 ci-fast 还有 Heavy Verdict，脚本侧要同口径，
  # 否则「闸门通过」之后被合并 API 拒（脚本与平台判定必须一致，不能靠人肉再试一次）。
  TOPEMS_REQUIRED_CONTEXTS="ci-fast,Heavy Verdict · 长跑汇总"
  st_case "缺 Heavy Verdict 不算绿" incomplete \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"Rust Tests","status":"completed","conclusion":"success"}]' \
    "Heavy Verdict · 长跑汇总"
  st_case "Heavy Verdict 绿才放行" green \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"Heavy Verdict · 长跑汇总","status":"completed","conclusion":"success"}]'
  TOPEMS_REQUIRED_CONTEXTS="ci-fast"
  # 读不到保护规则时的回落清单（本机 topmap163 读 legacy protection 恒 404）
  unset TOPEMS_REQUIRED_CONTEXTS
  st_dflt=$(REPO=fixture required_contexts | paste -sd, -)
  if [[ "$st_dflt" == "ci-fast,Heavy Verdict · 长跑汇总" ]]; then
    printf '  ✓ %-28s → %s\n' "回落清单两条（与平台现值一致）" "$st_dflt"
  else
    printf '  ✗ %-28s → %s（期望 ci-fast,Heavy Verdict · 长跑汇总）\n' "回落清单两条（与平台现值一致）" "$st_dflt"; ST_FAIL=1
  fi
  # legacy 保护 2026-12-30 起 404，必过集合只来自 ruleset（现值两条）；
  # 「全绿但缺 Heavy Verdict」必须判 incomplete（脚本不许比平台宽，#2273）。
  TOPEMS_REQUIRED_CONTEXTS="ci-fast,Heavy Verdict · 长跑汇总"
  st_case "全绿但缺 Heavy Verdict" incomplete \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"E2E","status":"completed","conclusion":"skipped"}]' \
    "Heavy Verdict · 长跑汇总"
  st_case "ci-fast 与 Heavy Verdict 齐且绿" green \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"Heavy Verdict · 长跑汇总","status":"completed","conclusion":"success"}]'
  TOPEMS_REQUIRED_CONTEXTS="ci-fast"
  # 2027-01-02 #2768：必过 context 缺失要分「排队等待」与「触发面断链」，否则处置会走错方向
  TOPEMS_REQUIRED_CONTEXTS="ci-fast,Heavy Verdict · 长跑汇总"
  TOPEMS_QUEUED_RUNS_FIXTURE=1 TOPEMS_QUEUED_RUN_NAMES_FIXTURE="CI Heavy" \
  st_case "缺 Heavy 但 CI Heavy 在排队" pending-missing \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"},{"name":"E2E","status":"completed","conclusion":"skipped"}]' \
    "Heavy Verdict · 长跑汇总"
  TOPEMS_QUEUED_RUNS_FIXTURE=0 TOPEMS_QUEUED_RUN_NAMES_FIXTURE="" \
  TOPEMS_QUEUED_JOBS_FIXTURE="" \
  st_case "缺 Heavy 且无任何排队 run" incomplete \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"}]' \
    "Heavy Verdict · 长跑汇总"
  TOPEMS_REQUIRED_CONTEXTS="ci-fast,Heavy Verdict · 长跑汇总" \
  TOPEMS_QUEUED_RUNS_FIXTURE=1 TOPEMS_QUEUED_RUN_NAMES_FIXTURE="Glossary Gate" \
  TOPEMS_QUEUED_JOBS_FIXTURE="Glossary Gate" \
  st_case "排队的是别的 workflow 仍判断链" incomplete \
    '[{"name":"ci-fast","status":"completed","conclusion":"success"}]' \
    "Heavy Verdict · 长跑汇总"
  unset TOPEMS_QUEUED_RUNS_FIXTURE TOPEMS_QUEUED_RUN_NAMES_FIXTURE TOPEMS_QUEUED_JOBS_FIXTURE
  TOPEMS_REQUIRED_CONTEXTS="ci-fast"
  # 放行门禁的收紧判据（非绿态默认拒绝，本地替代要显式开关 + 满 60 分钟）
  st_gate() {  # st_gate <名称> <期望 pass|deny> <ALLOW_LOCAL> <AGE_MIN> [REQUIRE_CI]
    ALLOW_LOCAL="$3"; CI_AGE_MIN="$4"; REQUIRE_CI="${5:-0}"
    if local_gate_allowed "fixture" >/dev/null 2>&1; then got=pass; else got=deny; fi
    if [[ "$got" == "$2" ]]; then
      printf '  ✓ %-28s → %s\n' "$1" "$got"
    else
      printf '  ✗ %-28s → %s（期望 %s）\n' "$1" "$got" "$2"; ST_FAIL=1
    fi
  }
  st_gate "非绿态默认拒绝（无开关）" deny 0 120
  st_gate "显式开关但未满 60 分钟" deny 1 30
  st_gate "显式开关且满 60 分钟才放行" pass 1 61
  st_gate "无 check-run 时间戳不放行" deny 1 -1
  st_gate "--require-ci 一律拒绝替代" deny 1 300 1
  ALLOW_LOCAL=0; REQUIRE_CI=0; CI_AGE_MIN=-1
  # 审批别名集：集外评审人批准是**正常路径**，不得因未命中而静默退出（2026-12-21 事故）
  st_alias() {  # st_alias <名称> <审批人csv> <期望输出>
    local got rc_ok=1
    got=$(alias_approver "$2") || rc_ok=0
    if [[ "$got" == "$3" && "$rc_ok" -eq 1 ]]; then
      printf '  ✓ %-28s → 「%s」\n' "$1" "$got"
    else
      printf '  ✗ %-28s → 「%s」rc_ok=%s（期望「%s」且 rc=0）\n' "$1" "$got" "$rc_ok" "$3"
      ST_FAIL=1
    fi
  }
  st_alias "单人不在集内 → 不报集内" "hbtykj" ""
  st_alias "多人均不在集内" "hbtykj,topmap163" ""
  st_alias "空审批人" "" ""
  # 独立评审集：别名集为空，所有非空审批人都计入独立评审
  st_indep() {  # st_indep <名称> <审批人csv> <期望独立人csv>
    local got rc_ok=1
    got=$(independent_approvers "$2") || rc_ok=0
    if [[ "$got" == "$3" && "$rc_ok" -eq 1 ]]; then
      printf '  ✓ %-28s → 「%s」\n' "$1" "$got"
    else
      printf '  ✗ %-28s → 「%s」rc_ok=%s（期望「%s」且 rc=0）\n' "$1" "$got" "$rc_ok" "$3"
      ST_FAIL=1
    fi
  }
  st_indep "单人计入独立" "hbtykj" "hbtykj"
  st_indep "混排全部计入独立" "topmap163,hbtykj" "topmap163,hbtykj"
  st_indep "四账号皆独立" "sqchc2,paulwy" "sqchc2,paulwy"
  # 非空别名集回归（#2145 评审）：口径改成空集后不能把旧用例整体删掉——将来有人用
  # TOPEMS_SELF_ACCOUNTS 登记同人、或把 in_alias 改坏时，这四条是唯一的回归防线。
  # 用行内覆盖模拟非空集，跑完还原，不影响上面的空集口径。
  __sa_saved="$SELF_ALIAS"; SELF_ALIAS="paulwy,topmap163,sqchc2"
  st_alias "非空集·集内评审人 → 报出来" "paulwy" "paulwy"
  st_alias "非空集·混排只取集内" "hbtykj,topmap163" "topmap163"
  st_indep "非空集·集内全不计数（应拒）" "paulwy,topmap163" ""
  st_indep "非空集·混排只留集外" "topmap163,hbtykj" "hbtykj"
  SELF_ALIAS="$__sa_saved"

  # 规则集通路反证（#2010 评审三点）：白名单体 / 快照写回 / 非空拒绝 / 无快照拒绝
  st_rs() {  # st_rs <名称> <ok|fail> <实际> <期望>
    if [[ "$2" == "ok" && "$3" == "$4" ]] || [[ "$2" == "fail" && "$3" != "0" ]]; then
      printf '  ✓ %-30s → %s\n' "$1" "$3"
    else
      printf '  ✗ %-30s → %s（期望 %s）\n' "$1" "$3" "$4"
      ST_FAIL=1
    fi
  }
  rs_fixture='{"id":28758341,"node_id":"RRS_x","source":"paulwy/TOPEMS","source_type":"Repository","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z","current_user_can_bypass":"never","_links":{"self":{"href":"u"}},"name":"main-protect","target":"branch","enforcement":"active","conditions":{"ref_name":{"include":["refs/heads/main"],"exclude":[]}},"rules":[{"type":"pull_request"}],"bypass_actors":[]}'
  rs_keys=$(printf '%s' "$rs_fixture" | ruleset_put_body '[]' | jq -r 'keys | sort | join(",")')
  st_rs "PUT body 只带白名单字段" ok "$rs_keys" "bypass_actors,conditions,enforcement,name,rules,target"
  rs_on=$(ruleset_next_actors on '[]' '')
  st_rs "on 写入 admin always 豁免" ok "$(jq -r '.[0]|[.actor_id,.actor_type,.bypass_mode]|join("/")' <<<"$rs_on")" "5/RepositoryRole/always"
  if ruleset_next_actors on '[{"actor_id":7,"actor_type":"Team"}]' '' >/dev/null 2>&1; then rc_busy=0; else rc_busy=$?; fi
  st_rs "on 遇既有豁免必须拒绝" fail "$rc_busy" "2"
  rs_off=$(ruleset_next_actors off '[]' '[{"actor_id":7,"actor_type":"Team"}]')
  st_rs "off 写回开跑前快照" ok "$rs_off" '[{"actor_id":7,"actor_type":"Team"}]'
  if ruleset_next_actors off '[]' '' >/dev/null 2>&1; then rc_nosnap=0; else rc_nosnap=$?; fi
  st_rs "off 无快照必须拒绝" fail "$rc_nosnap" "3"

  # 评审口径自证：COMMENTED 不得撤销审批，CHANGES_REQUESTED 必须保留阻塞语义。
  # 夹具直接过线上那段 REVIEW_LAST_JQ，输出固定成 "A=<审批人> B=<阻塞人>" 再比对。
  st_rv() { # st_rv <名称> <期望> <reviews json>
    local name="$1" want="$2" got
    got=$(printf '%s' "$3" | jq -rc "$REVIEW_LAST_JQ"' | "A=\(map(select(.state=="APPROVED")|.login)|sort|join(",")) B=\(map(select(.state=="CHANGES_REQUESTED")|.login)|sort|join(","))"')
    if [[ "$got" == "$want" ]]; then
      echo "  [ok]   ${name}：$got"
    else
      echo "  [FAIL] ${name}：${got}（期望 ${want}）" >&2; ST_FAIL=1
    fi
  }
  st_rv "批准后被自动评论 -> 审批保留" "A=topmap163 B=" \
    '[{"user":{"login":"topmap163"},"state":"APPROVED","submitted_at":"2026-12-26T00:31:19Z"},{"user":{"login":"topmap163"},"state":"COMMENTED","submitted_at":"2026-12-26T00:59:38Z"}]'
  st_rv "同一人批准后 CR -> 审批撤销、阻塞生效" "A= B=topmap163" \
    '[{"user":{"login":"topmap163"},"state":"APPROVED","submitted_at":"2026-12-26T00:31:19Z"},{"user":{"login":"topmap163"},"state":"CHANGES_REQUESTED","submitted_at":"2026-12-26T00:40:00Z"}]'
  st_rv "一人批准、另一人 CR -> 两者各自成立" "A=topmap163 B=hbtykj" \
    '[{"user":{"login":"topmap163"},"state":"APPROVED","submitted_at":"2026-12-26T00:31:19Z"},{"user":{"login":"hbtykj"},"state":"CHANGES_REQUESTED","submitted_at":"2026-12-26T00:40:00Z"}]'
  st_rv "先 CR 后批准 -> 审批（CR 已解除）" "A=topmap163 B=" \
    '[{"user":{"login":"topmap163"},"state":"CHANGES_REQUESTED","submitted_at":"2026-12-26T00:10:00Z"},{"user":{"login":"topmap163"},"state":"APPROVED","submitted_at":"2026-12-26T00:20:00Z"}]'
  st_rv "只有评论 -> 零审批" "A= B=" \
    '[{"user":{"login":"topmap163"},"state":"COMMENTED","submitted_at":"2026-12-26T00:59:38Z"}]'
  st_rv "一人批准另一人评论 -> 审批保留" "A=topmap163 B=" \
    '[{"user":{"login":"topmap163"},"state":"APPROVED","submitted_at":"2026-12-26T00:11:00Z"},{"user":{"login":"sqchc2"},"state":"COMMENTED","submitted_at":"2026-12-26T00:20:00Z"}]'

  if [[ "$ST_FAIL" -ne 0 ]]; then
    echo "SELFTEST FAIL：CI 判据、放行门禁、审批别名集、独立评审集、评审口径或规则集通路不成立" >&2
    exit 1
  fi
  echo "SELFTEST PASS：45 条判据（cancelled / 真红 / pending / 超时 / 空集 / 全绿 / 缺 required / required skipped / error / infra-red 3 条 + 放行门禁 5 条 + 审批别名集 6 条（3 空集 + 3 非空集回归） + 独立评审集 5 条（3 空集 + 2 非空集回归） + 评审口径 6 条（评论不撤审批 / 同人 CR 撤销 / 双人各自成立 / CR 后批准 / 只有评论 / 他人评论） + required 回落清单 3 条（缺 Heavy Verdict / 齐了放行 / 回落口径） + 规则集通路 5 条）"
  exit 0
fi

if [[ "$CI_STATE_ONLY" -eq 1 ]]; then
  ci_load
  # 只读 state= 字段：退出码恒 0（green/red/pending/cancelled/empty/incomplete/error 一律 0），不要拿退出码当结论
  printf 'state=%s source=%s total=%s pending=%s cancelled=%s missing=%s fails=%s queued_runs=%s waiting=%s gone=%s\n' \
    "$CI_STATE" "$CI_SOURCE" "$CI_TOTAL" "$CI_PENDING" "$CI_CANCELLED" "${CI_MISSING:-none}" "${CI_FAILS:-none}" \
    "${CI_QUEUED_RUNS:-0}" "${CI_WAITING:-none}" "${CI_GONE:-none}"
  exit 0
fi

if [[ "$PR_STATE" != "open" ]]; then
  echo "PR #$PR 状态为 ${PR_STATE}，无需合并" >&2
  exit 0
fi

# 按登录名取各自最新一条**实质**评审（跳过 COMMENTED），判断是否存在「有审批、且无更晚的 CHANGES_REQUESTED」
# [2027-01-02] 必须翻页：`/reviews` 按时间正序返回，只取第一页（100 条）时，
# 评审条数超过 100 的 PR（本仓自动审批/自动评论常到 150+）最新那条永远读不到，
# 于是「零审批」误判、PR 永久 cannot-merge（#2271 实测 174 条、#2791 同类）。
# gh --paginate 对数组型响应会把多页拼成多个 JSON 文档，这里统一 jq -s add 归一成一条数组。
REVIEWS_JSON=$(gh api --paginate "repos/$REPO/pulls/$PR/reviews?per_page=100" | jq -s 'add // []')
[[ -n "$REVIEWS_JSON" ]] || REVIEWS_JSON='[]'
VERDICT=$(printf '%s' "$REVIEWS_JSON" | jq -c "$REVIEW_LAST_JQ")

APPROVERS=$(echo "$VERDICT" | jq -r '[.[] | select(.state=="APPROVED") | .login] | join(",")')
BLOCKERS=$(echo "$VERDICT" | jq -r '[.[] | select(.state=="CHANGES_REQUESTED") | .login] | join(",")')
AUTHOR=$(gh api "repos/$REPO/pulls/$PR" --jq .user.login)

FAIL=0
# FAIL 来源分类：review=评审/审批缺口（零审批、CR、自批、无独立评审）；ci=CI 红/未完成/缺 context。
# 台账双锁前缀按此区分：评审类可被审计侧认作豁免，CI 类只留痕、不替评审缺口免单（#2033 CR）。
FAIL_KIND=""
if [[ -z "$APPROVERS" ]]; then
  echo "✗ 零审批：该 PR 从未有过 APPROVED，禁止合并" >&2; FAIL=1; FAIL_KIND=review
  # [2026-12-31] #2400 现场：10:02:54 与 10:25:52 两次 APPROVED 都在提交后 2~3 秒被平台撤销，
  # timeline 的 dismissal_message 是「The merge-base changed after approval.」，reviewDecision
  # 停在 REVIEW_REQUIRED。ruleset 28758341 实测 require_last_push_approval=false，所以这**不是**
  # 「推送人=批准人」问题（旧文案曾这么归因，把人引去重推空提交，没用）：PR 处于 CONFLICTING
  # 时，平台会把新提交的批准即刻判为 base 已变并撤销。这里给一条能直接照做的诊断，别让人再猜。
  _ms=$(gh api "repos/$REPO/pulls/$PR" --jq '.mergeable_state // "unknown"' 2>/dev/null || echo unknown)
  if [[ "$_ms" == "dirty" ]]; then
    echo "  诊断：mergeable_state=dirty（与 base 冲突）。该状态下每次 APPROVE 都会被平台立即判为 merge-base changed 而撤销，reviewDecision 永远停在 REVIEW_REQUIRED。" >&2
    echo "  处置：先把分支 rebase/合并到最新 main 解掉冲突 → 再 approve → 立刻 merge。重推空提交绕不过去。" >&2
  else
    echo "  诊断：mergeable_state=${_ms}。若刚才确实 APPROVE 过，看 timeline 里 review_dismissed 的 dismissal_message（多为 merge-base changed，或 push 后 stale）。" >&2
    echo "  处置：确认分支 base 是否落后 main；落后先更新分支，再 approve + merge（两者不要隔太久）。" >&2
  fi
else
  echo "✓ 审批人: $APPROVERS"
fi
if [[ -n "$BLOCKERS" ]]; then
  echo "✗ 存在未解决的 CHANGES_REQUESTED: ${BLOCKERS}（需作者推送新提交或评审人再次 APPROVE）" >&2; FAIL=1; FAIL_KIND=review
fi
# 同人别名集的定义与 alias_approver() 已上移到 selftest 之前（自证要用）。
SELF_APPROVE=$(echo "$APPROVERS" | tr ',' '\n' | grep -Fx "$AUTHOR" || true)
if [[ -n "$SELF_APPROVE" ]]; then
  echo "✗ 作者本人审批（${AUTHOR}），不得自审自合" >&2; FAIL=1; FAIL_KIND=review
fi
# 本段只在「作者属同人别名集」时执行。当前别名集为空（四账号皆独立），本段不触发；
# 将来用 TOPEMS_SELF_ACCOUNTS 登记同人账号后才生效。
#
# 2026-12-26 明确边界（#2033 TODO 的收口口径）：非别名集作者不是「免检」——
#   上面的零审批（APPROVERS 为空）、未解决 CHANGES_REQUESTED、作者自批三条判据**无条件**判，
#   集外作者一样适用（sqchc2 有写权限，自批仍会被 self-approve 拦下）。
#   本段缺的只是「独立评审」这一维，而它在别名集为空时语义为空：作者自己不是批准人时，
#   任何批准人都相对作者独立，无需再判。集外作者与台账/审计的关系由
#   scripts/ci/merge-audit-criteria.mjs 的 zero-approval / self-only 分支兜（夹具
#   「空集 · 集外作者零审批」「空集 · 集外作者自批」已覆盖）。
# 走 §bypass 双锁并回填台账时，不要因为这里没报错就认为评审已满足。
if in_alias "$AUTHOR"; then
  ALIAS_APPROVER=$(alias_approver "$APPROVERS")
  if [[ -n "$ALIAS_APPROVER" ]]; then
    echo "· 集内批准（不计入审批，仅留痕）: ${ALIAS_APPROVER}（别名集 ${SELF_ALIAS}）"
  fi
  INDEPENDENT=$(independent_approvers "$APPROVERS")
  if [[ -z "$INDEPENDENT" ]]; then
    echo "✗ 无独立评审：作者 ${AUTHOR} 属同人别名集（${SELF_ALIAS}），集内互批不计数，须由改动路径的 code owner（见 .github/CODEOWNERS）批准" >&2
    FAIL=1; FAIL_KIND=review
  else
    echo "✓ 独立评审人: ${INDEPENDENT}"
  fi
fi

# ─────────────────────────────────────────────────────────────────────────────
# 本地等价门禁
# ─────────────────────────────────────────────────────────────────────────────
ROOT=$(git rev-parse --show-toplevel)
WORKTREE=""
GATE_FAILED=0
LOCAL_GATES_USED=0
GATE_LOG=()
COMMENT_FILE=""

cleanup() {
  if [[ -n "$COMMENT_FILE" && -f "$COMMENT_FILE" ]]; then rm -f "$COMMENT_FILE"; fi
  if [[ -n "$WORKTREE" && -d "$WORKTREE" ]]; then
    cd "$ROOT" >/dev/null 2>&1 || true
    git -C "$ROOT" worktree remove --force "$WORKTREE" >/dev/null 2>&1 || rm -rf "$WORKTREE"
  fi
  WORKTREE=""
}

run_gate() {  # run_gate <显示名> <命令...>
  local name="$1"; shift
  local log
  log=$(mktemp "${TMPDIR:-/tmp}/topems-gate-XXXXXX")
  printf '  · %s ... ' "$name"
  if "$@" >"$log" 2>&1; then
    echo "PASS"
    GATE_LOG+=("$name: PASS")
  else
    echo "FAIL"
    tail -25 "$log" | sed 's/^/      /' >&2
    GATE_FAILED=1
    GATE_LOG+=("$name: FAIL")
  fi
  rm -f "$log"
}

resolve_python() {
  local cand
  for cand in "${TOPEMS_PYTHON:-}" python3 python; do
    if [[ -z "$cand" ]]; then continue; fi
    if ! command -v "$cand" >/dev/null 2>&1; then continue; fi
    if "$cand" -c 'import yaml' >/dev/null 2>&1; then echo "$cand"; return 0; fi
  done
  return 1
}

dedupe() {  # 参数去重后逐行输出（bash 3.2 无关联数组）
  local x y seen
  for x in "$@"; do
    seen=0
    for y in "${DEDUPED[@]+"${DEDUPED[@]}"}"; do
      if [[ "$y" == "$x" ]]; then seen=1; fi
    done
    if [[ "$seen" -eq 0 ]]; then DEDUPED+=("$x"); echo "$x"; fi
  done
}

run_local_gates() {
  local files="" f need_migration=0 need_i18n=0 c
  local -a uncovered=() crates=() uniq_crates=()
  files=$(gh api "repos/$REPO/pulls/$PR/files?per_page=100" --paginate --jq '.[].filename' 2>/dev/null || echo "")

  while IFS= read -r f; do
    if [[ -z "$f" ]]; then continue; fi
    case "$f" in
      database/migrations/*|database/rollback/*|database/migration_manifest.yaml|database/checksums.txt) need_migration=1 ;;
      apps/web/src/i18n/*) need_i18n=1 ;;
      svc/*/*) crates+=("topems-$(printf '%s' "${f#svc/}" | cut -d/ -f1)") ;;
      lib/*/*) crates+=("topems-$(printf '%s' "${f#lib/}" | cut -d/ -f1)") ;;
      docs/*|*.md|*.mdx) ;;
      *) uncovered+=("$f") ;;
    esac
  done <<< "$files"

  if [[ ${#uncovered[@]} -gt 0 ]]; then
    echo "✗ 改动面超出本地门禁覆盖范围，CI 未完成前不允许替代：" >&2
    printf '    %s\n' "${uncovered[@]:0:8}" >&2
    if [[ ${#uncovered[@]} -gt 8 ]]; then
      echo "    …（共 ${#uncovered[@]} 个文件）" >&2
    fi
    echo "  覆盖范围：docs / database 迁移台账 / apps/web/src/i18n / svc|lib 的 Rust 源码。" >&2
    return 1
  fi

  if [[ ${#crates[@]} -gt 0 ]]; then
    DEDUPED=()
    while IFS= read -r c; do uniq_crates+=("$c"); done < <(dedupe "${crates[@]}")
  fi

  if [[ "$need_migration" -eq 0 && "$need_i18n" -eq 0 && ${#uniq_crates[@]} -eq 0 ]]; then
    echo "  · 改动面只有文档，无可执行门禁"
    LOCAL_GATES_USED=1
    return 0
  fi

  echo "→ 建立干净 worktree（head ${HEAD_SHA:0:9}）执行本地等价门禁"
  WORKTREE=$(mktemp -d "${TMPDIR:-/tmp}/topems-merge-XXXXXX")
  # [2026-12-22] INT/TERM 的 handler 返回后 bash 会继续往下执行：先 cleanup 再照常跑门禁，
  # 等于在已删除的 worktree 里继续执行，失败会被误读成「门禁红」。两类信号改为「清理 → 解除
  # EXIT 陷阱 → 退出」，既不会双清理，也不会在被删目录里继续跑。
  trap cleanup EXIT
  trap 'cleanup; trap - EXIT; exit 130' INT
  trap 'cleanup; trap - EXIT; exit 143' TERM
  git -C "$ROOT" fetch --no-tags --quiet origin "refs/pull/$PR/head" >/dev/null 2>&1 || true
  local wt_err=""
  if ! wt_err=$(git -C "$ROOT" worktree add --detach --quiet "$WORKTREE" "$HEAD_SHA" 2>&1); then
    # 钩子（如 Git LFS）失败会让 worktree add 返回非 0，但只要 HEAD 已就位就继续
    if [[ "$(git -C "$WORKTREE" rev-parse HEAD 2>/dev/null || true)" != "$HEAD_SHA" ]]; then
      echo "✗ 无法为 head $HEAD_SHA 建立 worktree：$wt_err" >&2
      return 1
    fi
    echo "  · worktree add 退出码非 0（钩子失败），但 HEAD 已就位，继续：$(printf '%s' "$wt_err" | tr '\n' ' ')"
  fi
  cd "$WORKTREE"
  export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

  run_gate "glossary 术语一致性" node scripts/ci/verify-glossary.cjs --strict

  if [[ "$need_migration" -eq 1 ]]; then
    local py=""
    if py=$(resolve_python); then
      run_gate "migration validate --check" bash scripts/migration/validate.sh --check
      run_gate "manifest yaml" "$py" scripts/ci/check-manifest-yaml.py
      run_gate "migration txn blocks" "$py" scripts/ci/check-migration-txn-blocks.py
    else
      echo "  · 迁移类门禁 ... FAIL（找不到带 PyYAML 的 python；可用 TOPEMS_PYTHON 指定解释器）" >&2
      GATE_FAILED=1
      GATE_LOG+=("migration 类门禁: FAIL(缺 PyYAML)")
    fi
  fi

  if [[ "$need_i18n" -eq 1 ]]; then
    run_gate "i18n 7-in-1" node scripts/ci/check-i18n.cjs --mode=quality --strict
  fi

  for c in "${uniq_crates[@]+"${uniq_crates[@]}"}"; do
    run_gate "cargo check -p $c" cargo check -p "$c"
  done

  LOCAL_GATES_USED=1
  [[ "$GATE_FAILED" -eq 0 ]]
}

# ─────────────────────────────────────────────────────────────────────────────
# CI 状态判定
# ─────────────────────────────────────────────────────────────────────────────
# 分支保护的 enforce_admins 开关：--admin 放行必须临时关掉再恢复，
# 否则 2026-12-12 起 main 上 enforce_admins=true 会让 `gh pr merge --admin` 直接报错。
# 2026-12-22 起两道锁并存：legacy 保护（enforce_admins=true）+ 规则集 main-protect。
# 规则集的 bypass_actors 已清空，Repository admin 不再拥有 always 豁免；
# 只关 legacy 的 enforce_admins 已经不够，必须同时临时加回规则集豁免（见 ruleset_set_admin_bypass）。
protection_enforce_admins() {
  gh api "repos/$REPO/branches/$BASE_REF/protection" --jq '.enforce_admins.enabled' 2>/dev/null || echo "unknown"
}
protection_set_enforce_admins() { # protection_set_enforce_admins true|false
  # 这个子资源是 POST（开启）/ DELETE（关闭），没有 PATCH —— 用 PATCH 会 404，
  # 而 --admin 路径会把 404 当成「关不掉」直接拒绝放行（2026-12-13 实测）。
  if [[ "$1" == "true" ]]; then
    gh api -X POST "repos/$REPO/branches/$BASE_REF/protection/enforce_admins" >/dev/null 2>&1
  else
    gh api -X DELETE "repos/$REPO/branches/$BASE_REF/protection/enforce_admins" >/dev/null 2>&1
  fi
}

# 规则集豁免开关：2026-12-22 清空 main-protect 的 bypass_actors 之后，
# Repository admin 不再拥有 always 豁免，`gh pr merge --admin` 会被规则集直接拒绝。
# 所以紧急放行的语义和 legacy 的 enforce_admins 一样：临时加回 → 合并 → 无论成败都移除。
# 读—改—写必须整包回写（PUT 是整体替换），只动 bypass_actors，其余字段原样带回。
RULESET_NAME="${TOPEMS_MAIN_RULESET:-main-protect}"
RULESET_ID_LOCK="${TOPEMS_MAIN_RULESET_ID:-}"
RULESET_ID=""
RULESET_JSON=""
RULESET_ACTORS_BEFORE=""

ruleset_fetch() { # 读规则集详情并缓存；name + target=branch 双校验
  local list_json id json name target
  if [[ -n "$RULESET_ID_LOCK" ]]; then
    json=$(gh api "repos/$REPO/rulesets/${RULESET_ID_LOCK}" 2>/dev/null || true)
    # 读规则集对 write 身份通常是 200（2026-12-22 实测），只有写才是 admin；
    # 真正「非 admin 读会 404」的是 legacy GET /branches/main/protection（见 K81 的 404 坑）。
    [[ -n "$json" ]] || { echo "✗ 读不到规则集 id=${RULESET_ID_LOCK}（写需要 admin；读一般可读，此处多为权限或网络异常，勿据此断言无规则集）" >&2; return 1; }
    name=$(jq -r '.name // ""' <<<"$json")
    target=$(jq -r '.target // ""' <<<"$json")
    if [[ "$name" != "$RULESET_NAME" || "$target" != "branch" ]]; then
      echo "✗ 规则集 id=${RULESET_ID_LOCK} 实测 name=${name} target=${target}，与期望 ${RULESET_NAME}/branch 不符，拒绝改动" >&2
      return 1
    fi
    RULESET_ID="$RULESET_ID_LOCK"; RULESET_JSON="$json"; return 0
  fi
  list_json=$(gh api "repos/$REPO/rulesets" 2>/dev/null || true)
  [[ -n "$list_json" ]] || { echo "✗ 读不到规则集列表（读一般可读，此处多为权限或网络异常，勿据此断言规则集不存在）" >&2; return 1; }
  id=$(jq -r --arg n "$RULESET_NAME" '[.[] | select(.name == $n and .target == "branch")][0].id // ""' <<<"$list_json")
  if [[ -z "$id" || "$id" == "null" ]]; then
    echo "✗ 找不到名为 ${RULESET_NAME} 且 target=branch 的规则集，拒绝改动" >&2
    return 1
  fi
  json=$(gh api "repos/$REPO/rulesets/${id}" 2>/dev/null || true)
  name=$(jq -r '.name // ""' <<<"${json:-{}}")
  target=$(jq -r '.target // ""' <<<"${json:-{}}")
  if [[ "$name" != "$RULESET_NAME" || "$target" != "branch" ]]; then
    echo "✗ 规则集 id=${id} 实测 name=${name} target=${target}，与期望 ${RULESET_NAME}/branch 不符，拒绝改动" >&2
    return 1
  fi
  RULESET_ID="$id"; RULESET_JSON="$json"; return 0
}

ruleset_set_admin_bypass() { # ruleset_set_admin_bypass on|off
  local mode="$1" current actors body rc
  ruleset_fetch || return 1
  current=$(jq -c '.bypass_actors // []' <<<"$RULESET_JSON")
  if ! actors=$(ruleset_next_actors "$mode" "$current" "$RULESET_ACTORS_BEFORE"); then
    case "$?" in
      2) echo "✗ 规则集 ${RULESET_ID} 现存 bypass_actors 非空：${current}" >&2
         echo "  拒绝叠加临时豁免（会与既有 Team/DeployKey 语义混淆）；请先人工确认应保留哪一份" >&2 ;;
      3) echo "✗ 没有开跑前的 bypass_actors 快照，拒绝写回（防止把原有豁免清成 []）" >&2 ;;
      *) echo "✗ 非法模式：${mode}（只接受 on|off）" >&2 ;;
    esac
    return 1
  fi
  if [[ "$mode" == "on" ]]; then RULESET_ACTORS_BEFORE="$current"; fi
  body=$(mktemp "${TMPDIR:-/tmp}/topems-ruleset-XXXXXX")
  # 白名单构造：只保留 PUT 接受的字段，GitHub 以后新增只读字段也不会把这条通路再打挂
  if ! ruleset_put_body "$actors" <<<"$RULESET_JSON" > "$body"; then
    echo "✗ 构造规则集请求体失败" >&2; rm -f "$body"; return 1
  fi
  rc=0
  gh api -X PUT "repos/$REPO/rulesets/${RULESET_ID}" --input "$body" >/dev/null 2>&1 || rc=$?
  rm -f "$body"
  if [[ "$rc" -ne 0 ]]; then
    echo "✗ 更新规则集 ${RULESET_ID} 失败（rc=${rc}），配置未改动" >&2
    return 1
  fi
  return 0
}

ci_load

case "$CI_STATE" in
  red)
    echo "✗ CI 存在失败检查：$CI_FAILS" >&2; FAIL=1
    ;;
  empty)
    echo "⚠ 该 head 没有任何 CI 检查记录，按未验证处理" >&2
    if local_gate_allowed "empty：该 head 无 check-run"; then
      if ! run_local_gates; then FAIL=1; fi
    else
      FAIL=1
    fi
    ;;
  infra-red)
    echo "⚠ ${CI_INFRA} 全绿，但挂着 infra-red 注解：本轮的红全是基础设施故障，这些门禁在本 commit 上没有结论" >&2
    echo "  绿 ≠ 跑过。按 K82 轨二先补一轮：gh run rerun --failed，rerun 绿了才算真的跑过" >&2
    echo "  确属需要立即放行，才走上面 §紧急放行（--admin + TOPEMS_MERGE_BYPASS 双锁）" >&2
    FAIL=1
    ;;
  pending-missing)
    echo "⚠ CI 检查全绿，但必过 context 还没出结论：$CI_MISSING" >&2
    echo "  该 head 上还有 $CI_QUEUED_RUNS 条 run 未完成（${CI_QUEUED_RUN_LIST}）：它在排队/运行，job 还没起跑" >&2
    echo "  这是池子排队（heavy 单条 45~120 分钟），不是触发面缺失：等它跑完重判，别改 workflow、别走本地替代" >&2
    FAIL=1
    ;;
  incomplete)
    echo "✗ CI 检查全绿，但缺 required context：$CI_MISSING" >&2
    echo "  该 head 上没有任何未完成的 run 会产出它（排除排队等待），按触发面排查" >&2
    echo "  常见原因：ci.yml / ci-heavy.yml 的 paths 过滤没命中，或触发链断掉（workflow 改动后 on: 失效）" >&2
    echo "  不用本地门禁替代：required context 缺失是触发器问题，本地再绿也过不了保护规则" >&2
    if [[ -n "$CI_WAITING" ]]; then
      echo "  另有这些 context 仍在排队中：${CI_WAITING}（它们不是断链，等即可）" >&2
    fi
    FAIL=1
    ;;
  error)
    echo "✗ 无法读取该 head 的 check-run（${CI_SOURCE}）：状态未知，不等于未验证，拒绝合并" >&2
    echo "  先修网络/鉴权，或显式用 gh 复核该 sha；不要把它当 empty 走本地替代" >&2
    FAIL=1
    ;;
  pending)
    echo "⚠ CI 未完成（$CI_PENDING/$CI_TOTAL 项 queued/in_progress，另有 ${CI_CANCELLED} 项 cancelled）" >&2
    if local_gate_allowed "pending：还有 $CI_PENDING 项没跑完"; then
      if ! run_local_gates; then FAIL=1; fi
    else
      FAIL=1
    fi
    ;;
  cancelled)
    echo "⚠ CI 无失败项，但有 $CI_CANCELLED/$CI_TOTAL 项被 cancelled（runner 掉线/重启或并发取消整轮，非代码问题）；按未判定处理" >&2
    if local_gate_allowed "cancelled：整轮被取消，未取得结论"; then
      if ! run_local_gates; then FAIL=1; fi
    else
      FAIL=1
    fi
    ;;
  *)
    echo "✓ CI 全绿（$CI_TOTAL 项）"
    ;;
esac

# CI 来源兜底：审批段已标 review 的不覆盖；其余 FAIL=1 归 CI 类（红/未完成/缺 context/本地门禁）。
if [[ "$FAIL" -ne 0 && -z "$FAIL_KIND" ]]; then
  FAIL_KIND=ci
fi

if [[ "$FAIL" -ne 0 ]]; then
  REASON="${TOPEMS_MERGE_BYPASS:-}"
  if [[ "$ADMIN" -eq 1 && ${#REASON} -ge 10 ]]; then
    # 闸门 A：规则集豁免通路默认关闭，必须显式开
    if [[ "${TOPEMS_ALLOW_RULESET_BYPASS:-0}" != "1" ]]; then
      echo "✗ --admin 需要临时加回规则集豁免，该通路默认关闭。" >&2
      echo "  确属基础设施阻塞且已人工拍板时，显式设 TOPEMS_ALLOW_RULESET_BYPASS=1 再执行。" >&2
      exit 65
    fi
    # 闸门 B：禁止给「自己作者的 PR」放行（#2005/#2006 的形态）
    BYPASS_ME=$(gh api user --jq .login 2>/dev/null || true)
    BYPASS_AUTHOR=$(gh pr view "$PR" --json author --jq .author.login ${REPO_ARGS[@]+"${REPO_ARGS[@]}"} 2>/dev/null || true)
    if [[ -z "$BYPASS_ME" || -z "$BYPASS_AUTHOR" ]]; then
      echo "✗ 读不到当前身份或 PR 作者，无法判定是否自审自合，拒绝放行" >&2
      exit 65
    fi
    if [[ "$BYPASS_ME" == "$BYPASS_AUTHOR" ]]; then
      echo "✗ 拒绝放行：PR 作者与当前身份同为 ${BYPASS_ME}（自审自合）。请换他人复核后再合。" >&2
      exit 65
    fi
    echo "⚠ 走紧急放行，原因: ${REASON}（作者 ${BYPASS_AUTHOR} ≠ 放行人 ${BYPASS_ME}）" >&2
    # [2026-12-22] 必须用 $ROOT 拼绝对路径。--allow-local-gates 路径在 :559 `cd "$WORKTREE"`
    # 之后不再回到仓库根，相对路径会把台账整行写进临时 worktree，退出时随
    # `git worktree remove --force` 一起消失——豁免已临时开过、PR 也合了，却查不到留痕。
    LEDGER="$ROOT/docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md"
    [[ -f "$LEDGER" ]] || { echo "# 合并放行留痕（2026-12）" > "$LEDGER"; echo "" >> "$LEDGER"; echo "| 时间 | PR | 身份 | 原因 | 合并 commit |" >> "$LEDGER"; echo "| --- | --- | --- | --- | --- |" >> "$LEDGER"; }
    # 原因列 §bypass 双锁标记按 FAIL 来源分类（#2033 CR 待补 1）：
    #   评审类（零审批/CR/自批/无独立评审）→ `§bypass 双锁（评审）：`，审计侧认作豁免；
    #   CI 类（红/未完成/缺 context）→ `§bypass 双锁（CI）：`，只留痕，不替缺独立评审免单。
    # 审计侧只认评审类标记，两类前缀同属 §bypass 家族以便人工辨识。
    if [[ "$FAIL_KIND" == "review" ]]; then
      BYPASS_PREFIX="§bypass 双锁（评审）"
    else
      BYPASS_PREFIX="§bypass 双锁（CI）"
    fi
    echo "| $(date -u +%Y-%m-%dT%H:%M:%SZ) | #$PR | $(gh api user --jq .login) | ${BYPASS_PREFIX}：$REASON | 待补 |" >> "$LEDGER"
    echo "→ 已写入 ${LEDGER}，合完请补 commit 并提交该文件" >&2
    # 两道锁必须同时临时打开：legacy 的 enforce_admins=true 会让 --admin 报
    # 「admin enforcement is enabled」；规则集无豁免则直接被拒。任一步失败都不合并。
    prot_was=$(protection_enforce_admins)
    if [[ "$prot_was" == "unknown" ]]; then
      echo "✗ 读不到 $REPO 的分支保护（无 admin 权限？），拒绝放行" >&2; exit 65
    fi
    RESTORE_PROT=0
    RESTORE_RULESET=0
    restore_admin_hatch() {
      local bad=0
      if [[ "${RESTORE_RULESET}" -eq 1 ]]; then
        if ruleset_set_admin_bypass off; then
          RESTORE_RULESET=0
          echo "→ 规则集 bypass_actors 已写回开跑前快照（${RULESET_ACTORS_BEFORE}）" >&2
        else
          echo "✗ 规则集 bypass_actors 写回失败！立即手工恢复为 ${RULESET_ACTORS_BEFORE} 并记进台账" >&2
          bad=1
        fi
      fi
      if [[ "${RESTORE_PROT}" -eq 1 ]]; then
        if protection_set_enforce_admins true; then
          RESTORE_PROT=0
          echo "→ enforce_admins 已恢复为 true" >&2
        else
          echo "✗ enforce_admins 未恢复为 true，立即手工恢复并记进台账" >&2
          bad=1
        fi
      fi
      return "$bad"
    }
    # [2026-12-22] 原来一行 `trap 'restore_admin_hatch' EXIT INT TERM` 有个洞：bash 的
    # INT/TERM handler 返回后**不会退出**，而是从被中断处继续。于是 Ctrl-C / kill 的形态是
    # 「先把 enforce_admins 与 bypass_actors 复原，然后照样执行 gh pr merge」——台账里已经写了
    # 一行「临时开豁免」，但豁免其实已被撤掉，落下的是假痕迹（比缺行更危险）。
    # 现在：EXIT 只负责正常收尾；INT/TERM 走 admin_hatch_abort，复原后显式退出，并解除 EXIT
    # 陷阱避免二次复原。
    admin_hatch_abort() { # $1=信号对应的退出码（130=INT 143=TERM）
      trap - INT TERM
      if ! restore_admin_hatch; then
        trap - EXIT
        echo "✗ 被中断且收尾失败：权限或豁免未完全复原，务必人工核对后再继续" >&2
        exit 66
      fi
      trap - EXIT
      echo "✗ 被中断，已复原权限与豁免后退出（未合并）" >&2
      exit "$1"
    }
    trap 'restore_admin_hatch' EXIT
    trap 'admin_hatch_abort 130' INT
    trap 'admin_hatch_abort 143' TERM
    if [[ "$prot_was" == "true" ]]; then
      protection_set_enforce_admins false || { echo "✗ 临时关闭 enforce_admins 失败，未合并" >&2; exit 65; }
      RESTORE_PROT=1
      echo "⚠ 已临时关闭 enforce_admins（合并后自动恢复）" >&2
    fi
    ruleset_set_admin_bypass on || { echo "✗ 临时加回规则集 admin 豁免失败，未合并" >&2; exit 65; }
    RESTORE_RULESET=1
    echo "⚠ 已临时加回规则集 admin 豁免（合并后自动移除）" >&2
    set +e
    gh pr merge "$PR" "$METHOD" --admin --delete-branch=false ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
    MERGE_RC=$?
    set -e
    if ! restore_admin_hatch; then
      trap - EXIT INT TERM
      echo "✗ 收尾失败：合并 rc=${MERGE_RC}，但权限或豁免未完全复原，务必人工核对后再继续" >&2
      exit 66
    fi
    trap - EXIT INT TERM
    # 合并成功就把台账本行的「待补」换成真实 sha，少一步人工回填就少一次漏记
    if [[ "$MERGE_RC" -eq 0 ]]; then
      MERGED_SHA=$(gh pr view "$PR" --json mergeCommit --jq '.mergeCommit.oid // ""' ${REPO_ARGS[@]+"${REPO_ARGS[@]}"} 2>/dev/null || true)
      if [[ -n "$MERGED_SHA" ]]; then
        awk -v pr="#$PR" -v sha="$MERGED_SHA" '
          index($0, "| " pr " |") > 0 && $0 ~ /待补/ {
            n = split($0, f, "|"); f[n-1] = " " sha " ";
            line = f[1]; for (i = 2; i <= n; i++) line = line "|" f[i]; $0 = line
          }
          { print }
        ' "$LEDGER" > "${LEDGER}.tmp" && mv "${LEDGER}.tmp" "$LEDGER"
        echo "→ 台账已回填合并 commit ${MERGED_SHA:0:9}，请连同 ${LEDGER} 一起提交" >&2
      else
        echo "⚠ 读不到合并 commit，台账仍是「待补」，请手工回填" >&2
      fi
    fi
    exit "$MERGE_RC"
  fi
  echo "拒绝合并（审批或门禁未过）。若确属基础设施阻塞，使用：TOPEMS_MERGE_BYPASS=\"原因\" scripts/pr-merge.sh $PR --admin" >&2
  exit 65
fi

echo "→ 闸门通过，head=${HEAD_SHA:0:9}"
if [[ "$CHECK_ONLY" -eq 1 ]]; then
  if [[ "$LOCAL_GATES_USED" -eq 1 ]]; then
    for l in "${GATE_LOG[@]+"${GATE_LOG[@]}"}"; do echo "  本地门禁 $l"; done
  fi
  echo "（--check-only，不执行合并）"
  exit 0
fi

gh pr merge "$PR" "$METHOD" --delete-branch=false ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}

# CI 卡住时靠本地门禁放的，把证据留在 PR 上，避免「合并即无门禁」无据可查
if [[ "$LOCAL_GATES_USED" -eq 1 && ${#GATE_LOG[@]} -gt 0 ]]; then
  COMMENT_FILE=$(mktemp "${TMPDIR:-/tmp}/topems-merge-comment-XXXXXX")
  {
    echo "## 合并前门禁（CI 未完成，本地等价执行）"
    echo ""
    echo "- head: \`$HEAD_SHA\`"
    echo "- 执行人: $(gh api user --jq .login)"
    echo "- 环境: 干净 worktree（\`git worktree add\` 到该 head），非评审人工作区"
    echo ""
    for l in "${GATE_LOG[@]+"${GATE_LOG[@]}"}"; do echo "- $l"; done
  } > "$COMMENT_FILE"
  gh pr comment "$PR" --body-file "$COMMENT_FILE" ${REPO_ARGS[@]+"${REPO_ARGS[@]}"} >/dev/null 2>&1 || true
fi