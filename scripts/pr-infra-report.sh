#!/usr/bin/env bash
# 把 PR 的失败 check 分成 infra / cascade / code 三类。
#
# 为什么需要它：ci-fast、Quality Gate 是汇总 job，runner 拉 action 超时、sccache 崩、
# runner 掉线都会让它们报 failure；守望若把这类失败当成「确定性代码红」写进 bad-shas.txt，
# 同一份代码就再也不会被重试（2026-12-13 #1663/#1664/#1665/#1680/#1687 都踩过）。
#
# 用法：scripts/pr-infra-report.sh <PR号> [--repo owner/name] [--json]
#       scripts/pr-infra-report.sh --selftest      # 判据自证（不碰网络）
# 输出：每个失败一行分类，最后一行 VERDICT=infra|code|cascade|unknown|none
# 退出码恒 0，判定只读 VERDICT（与 pr-merge.sh --ci-state 同一约定）。
#
# 判定规则：
#   infra    失败 job 命中以下任一：注解/日志含基础设施特征串（action 解析超时、sccache 连接断、
#            runner 失联、磁盘写满、artifact 上传重置、产物 0 字节映射失败）；
#            或 job 只结算了 Set up job（挂在上游 action 解析 / runner 准备），
#            或一个已结算步骤都没有，
#            或挂在 actions/checkout 的收尾（删 `.extraheader` 失败、关不上 git 自动 gc）
#            或 service 容器没起来（`One or more containers failed to start` /
#               `Failed to initialize container <image>`）
#            或 job 被取消（failure 级注解只有一条 `The operation was canceled.`，
#               且没有任何步骤的 conclusion 是 failure —— 真代码红一定有一个失败步骤）
#   cascade  汇总 job（ci-fast / Quality Gate / Heavy Verdict）的失败；它本身不产生代码结论
#   code     其余失败（注解、日志、步骤三处至少读到一处）
#   unknown  注解、日志、步骤三处全读不到（无证据，不是代码证据）
#   VERDICT=infra   仅当「至少一条 infra 且没有 code」
#   VERDICT=code    出现任意 code
#   VERDICT=cascade 只有汇总 job 失败（下游有红、这一层无结论）：动作是重跑下游，不是查 diff
#   VERDICT=unknown 只有 unknown、没有任何可判定证据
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
# [2026-12-23 #2143] actions/checkout 的收尾步骤：runner 上 git 配置写不进去时会报
#   Failed to remove 'http.https://github.com/.extraheader' from the git config
#   Unable to turn off git automatic garbage collection
# 这时 job 已经结算了若干业务步骤（不是零 step），原来一律落 code，让 ci-fast 判红、PR 卡死。
# 现场：#2143 的 158247730494 / 158247730885 / 158247730965 / 158247730971 四个 job，
# 注解只有这两串 + `/usr/bin/git` exit 255，业务步骤根本没跑出结论。
#
# 但这串**不能**直接进 INFRA_PATTERN：这两个注解在健康 job 上也常以 warning 级别出现
# （checkout 收尾清配置失败不影响业务步骤），一旦并进通用模式，一个「真代码红 + 顺带一条
# checkout 收尾 warning」的 job 就会被判成 infra 放行。所以单独成对：
#   必须在 **failure 级别**注解里同时出现「checkout 收尾特征」与「git 退出码 255」，
#   两者缺一即落 code（见 CHECKOUT_PAT / GIT255_PAT 与 decide_kind 的 co_hit 参数）。
CHECKOUT_PAT='extraheader.{0,40}from the git config|Unable to turn off git automatic garbage collection'
GIT255_PAT="The process '/usr/bin/git' failed with exit code 255"
# [2026-12-23 #2143/#2145/#2147] service 容器在 Initialize containers 阶段起不来：
#   One or more containers failed to start.
#   Failed to initialize container pgvector/pgvector:pg18
# 与代码无关（镜像拉取、宿主 disk / 内存 / 端口冲突），job 已结算若干步骤，原来落 code。
# 这两串只会出现在 failure 级（健康 job 不会带，与上面 checkout 收尾那两串 warning 不同），
# 所以直接并入通用模式；`connection ... port 5432 failed` 这种「容器起来了、代码侧连不上」
# 仍判 code，见自证反例。
INFRA_PATTERN+='|One or more containers failed to start|Failed to initialize container'
# [2026-12-29 #2309] 本仓库自己的「传输层结论」注解：baseline fetch 连续失败时打印
#   ::error title=infra-red::[infra-red] git fetch main 连续 3 次失败（宿主侧传输，不是代码结论）
# 注解 API 只回 message、不回 title，所以标记必须落进 message 正文（`[infra-red]` 前缀）。
# 这串只有我们自己那几步会打（ci-heavy 的 base fetch 重试循环），代码红跑不出来，
# 所以直接并入通用模式——否则该 job 唯一的失败证据就是紧随其后的
# `Process completed with exit code 128`，判据只能落 code（本轮就是被这样误判的）。
INFRA_PATTERN+='|\[infra-red\]'
# [2026-12-24 #2146/#2148/#2149] job 被 runner 停机 / 并发组掐掉时，GitHub 有时把它记成
# `failure` 而不是 `cancelled`，failure 级注解只剩一条取消痕迹：
#   The operation was canceled.            （#2148 Frontend Gate，ESLint 步骤 = cancelled）
#   Process completed with exit code 143.  （#2146 / #2149 Frontend Gate，143 = 128+15 SIGTERM）
# 三个现场的共同点：注解只有这一条，日志 blob 此刻还是 404（ci-fast 与失败 job 在同一 run
# 里并发，loghit 取不到），步骤又不是「空 / 只有 Set up job」——老判据落到 code，
# ci-fast 判红并在正文里让人「按内容失败去查 diff」，而 diff 里什么都没有。
#
# 这两串**不能**直接并进 INFRA_PATTERN：一个真红 job 被后来取消时，注解里除
# `Process completed with exit code N` 外也会补上取消痕迹，并进通用模式就会把真红洗成 infra。
# 因此单独成对，见 decide_kind 的 cancel_hit：
#   failure 级注解**只有一条**，且就是这两串之一。
# 不要求「没有失败步骤」：#2146 的 Install dependencies 就是被 SIGTERM 打断后记成 failure 的，
# 那是后果不是判据；143 / canceled 只会由 runner 发出，代码本身跑不出这两个结论。
CANCEL_PAT='The operation was canceled\.|Process completed with exit code 143\.'
# 汇总 job：自身失败只表示「下游某个 job 红了」，没有独立信号，一律判 cascade。
#   Heavy Verdict · 长跑汇总（2026-12-26 #2225 现场）：失败注解只有 `Process completed
#   with exit code 1`、日志只有一行 `# skipped   Rust Heavy Verdict`，失败步骤名也是空的——
#   它把两条 infra 红（Gate ST 自证、DB 集成）连坐成一条 code，报告因此说「有代码失败」，
#   而真正的红必须去那两条各自的 job 上判。名称按 `Heavy Verdict` 前缀匹配，
#   不要写成整串（job 名带 `· 长跑汇总` 后缀）。
AGGREGATORS='ci-fast|Quality Gate|quality-gate|Heavy Verdict'

# 日志通道能力探测（2026-12-23 本机 gh 2.107.0 实测）：
# `gh api .../actions/jobs/<id>/logs` 在响应**含终端转义序列**时默认 rc=1，只吐一行
# 「the response contains terminal escape sequences; pass --allow-escape-sequences」。
# cargo / clippy / sccache 这类带颜色的失败日志正好都命中——也就是本脚本最该看的那批日志，
# 于是 `loghit` 恒空：日志类判据（含 `failed to map object file`）在这些 job 上从未生效，
# 而且因为原实现是 `2>/dev/null`，连「读不到」都看不见。
# 老版本 gh 不认这个 flag（加了会 unknown flag 直接失败），所以先探 `gh api --help`。
# 纯函数便于自证：入参是 help 文本，输出要追加的 flag（不支持则输出空）。
log_api_flags() {
  local help_text="$1"
  if grep -q -- '--allow-escape-sequences' <<<"$help_text"; then
    printf -- '--allow-escape-sequences'
  fi
}

# 判据唯一的实现：主循环与 --selftest 都只调 decide_kind()，
# 否则「自证」测的就不是线上那段代码。
#   is_agg 1=汇总 job；text=注解拼串；loghit=日志命中的特征串；
#   steps 已结算步骤名用 | 连接；空串=一个已结算步骤都没有；? =读不到
#   co_hit 1=failure 级注解里同时有 checkout 收尾特征与 git exit 255（checkout 收尾崩）
#   cancel_hit 1=failure 级注解只有一条，且是取消痕迹（canceled / exit 143）
decide_kind() {
  local is_agg="$1" text="$2" loghit="$3" steps="$4" co_hit="${5:-0}" cancel_hit="${6:-0}"
  if [[ "$is_agg" -eq 1 ]]; then printf 'cascade'; return 0; fi
  if [[ "$co_hit" -eq 1 || "$cancel_hit" -eq 1 ]] \
     || grep -Eqi "$INFRA_PATTERN" <<<"$text" || [[ -n "$loghit" ]] \
     || [[ -z "$steps" || "$steps" == "Set up job" ]]; then
    printf 'infra'; return 0
  fi
  if [[ -z "$text" && -z "$loghit" && "$steps" == "?" ]]; then
    printf 'unknown'; return 0
  fi
  printf 'code'
}

run_selftest() {
  local pass=0 fail=0
  _t() { # name want is_agg text loghit steps [co_hit] [cancel_hit]
    local name="$1" want="$2" got
    got=$(decide_kind "$3" "$4" "$5" "$6" "${7:-0}" "${8:-0}")
    if [[ "$got" == "$want" ]]; then
      pass=$((pass + 1)); printf '  [ok]   %-46s %s\n' "$name" "$got"
    else
      fail=$((fail + 1)); printf '  [FAIL] %-46s %s (want %s)\n' "$name" "$got" "$want"
    fi
  }
  # 名称 → 汇总（is_agg）的映射只在主循环里做，光测 decide_kind 覆盖不到它，
  # 于是 #2225 那种「Heavy Verdict 不在 AGGREGATORS 里、被当普通 job 判 code」测不出来。
  # 这里直接拿真实 job 名断言正则：汇总名必须命中，普通 job 名必须不命中。
  _tn() { # name want(cascade|code)
    local n="$1" want="$2" got=code
    [[ "$n" =~ $AGGREGATORS ]] && got=cascade
    if [[ "$got" == "$want" ]]; then
      pass=$((pass + 1)); printf '  [ok]   %-46s %s\n' "名称判定: $n" "$got"
    else
      fail=$((fail + 1)); printf '  [FAIL] %-46s %s (want %s)\n' "名称判定: $n" "$got" "$want"
    fi
  }
  _tn 'Heavy Verdict · 长跑汇总'        cascade
  _tn 'ci-fast'                         cascade
  _tn 'Quality Gate'                    cascade
  _tn 'Rust Tests'                      code
  _tn 'Gate ST · 门禁自证（全部 --selftest + 覆盖率基线）' code
  _t '汇总 job -> cascade'                        cascade 1 'Process completed with exit code 1' '' 'Build|Test'
  _t '零已结算步骤 -> infra'                      infra   0 'Process completed with exit code 1' '' ''
  _t '只结算 Set up job -> infra'                 infra   0 '' '' 'Set up job'
  _t '既无证据又零步骤 -> infra（零步骤优先）'    infra   0 '' '' ''
  _t '注解/日志/步骤三处全读不到 -> unknown'      unknown 0 '' '' '?'
  _t '读不到步骤但有代码注解 -> code'             code    0 'src/a.ts:12 error TS2322' '' '?'
  _t '正常步骤 + 非零退出 -> code'                code    0 'Process completed with exit code 2' '' 'lint|test'
  _t '注解命中产物映射失败 -> infra'              infra   0 'failed to map object file' '' 'Build'
  _t '日志命中 CreateArtifact -> infra'           infra   0 '' 'CreateArtifact' 'build'
  _t '裸 socket hang up 不算 infra -> code'       code    0 'Error: socket hang up' '' 'mock-server'
  # 2026-12-22：判据已按上面 :43 的结论删掉「同 artifact 语境才认」的窄化。
  # 这条用例原本断言的是**已被删掉**的分支，于是恒红（Gate ST 因此常驻 failure）。
  # 改成断言现状：不做语境窄化，upload-artifact 里的 ECONNRESET 仍判 code。
  _t 'upload-artifact 语境不窄化 -> code'         code    0 'upload-artifact: ECONNRESET' '' 'build'
  _t 'runner 失联 -> infra'                       infra   0 '' 'The self-hosted runner lost communication' 'Clippy'
  # 2026-12-23 #2143：业务步骤结算了、但崩在 checkout 收尾（runner 侧 git 配置）——判 infra。
  # 反例守住边界：
  #   1) 同样 exit 255、但没有 checkout 收尾特征 -> code；
  #   2) 两串都在、但只是 warning 级注解（co_hit=0）、同一 job 还有真代码错 -> code。
  _t 'checkout 收尾删 extraheader 失败 -> infra'   infra 0 \
    "Failed to remove 'http.https://github.com/.extraheader' from the git config | The process '/usr/bin/git' failed with exit code 255" '' \
    'Run actions/checkout@v5|Clippy' 1
  _t 'git exit 255 但无 infra 特征 -> code'         code  0 \
    'error: could not write object: Permission denied (exit 255)' '' 'Clippy'
  _t 'extraheader 只是 warning + 真代码错 -> code'  code  0 \
    "Failed to remove 'http.https://github.com/.extraheader' from the git config | src/a.ts:12 error TS2322" '' \
    'Build|Clippy' 0
  # 2026-12-29 #2309：宿主 shim 短路成功（fetch 退出 0 但不写 FETCH_HEAD），
  # 步骤只剩 `Process completed with exit code 128`——workflow 侧改判据后应打 infra-red 注解。
  _t 'infra-red 注解 -> infra'                     infra 0 \
    '[infra-red] git fetch main 连续 3 次失败（宿主侧传输，不是代码结论） | Process completed with exit code 128' '' \
    'Static check — migration integrity'
  _t '裸 exit 128 无注解 -> code'                  code  0 \
    'Process completed with exit code 128' '' 'Static check — migration integrity'
  # 2026-12-23 #2143/#2145/#2147：`Gate · runtime SQL contract` 反复挂在容器初始化。
  _t 'service 容器起不来 -> infra'                infra 0 \
    'One or more containers failed to start. | Failed to initialize container pgvector/pgvector:pg18' '' \
    'Initialize containers|Run actions/checkout@v5'
  _t '容器起来了但连不上 -> code'                  code  0 \
    'connection to server at "localhost", port 5432 failed: Connection refused' '' \
    'Initialize containers|Run pytest'
  # 2026-12-23：日志通道能力探测的夹具。gh 2.107.0 在响应含终端转义序列时拒绝输出日志，
  # 不追加 --allow-escape-sequences 就等于「日志判断从未生效」；老 gh 没有该 flag，加了会红。
  _f() { # name help_text want
    local got
    got=$(log_api_flags "$2")
    if [[ "$got" == "$3" ]]; then
      pass=$((pass + 1)); printf '  [ok]   %-46s %s\n' "$1" "${got:-（空）}"
    else
      fail=$((fail + 1)); printf '  [FAIL] %-46s %s (want %s)\n' "$1" "${got:-（空）}" "${3:-（空）}"
    fi
  }
  _f 'help 里有转义序列 flag -> 追加' \
    'FLAGS
      --allow-escape-sequences[=true|false]   Allow printing terminal escape sequences' \
    '--allow-escape-sequences'
  _f 'help 里无该 flag（老 gh）-> 不追加' \
    'FLAGS
  -i, --include[=true|false]                   Include HTTP response status line' \
    ''
  # 2026-12-24 #2146/#2148/#2149：runner 停机 / 并发组掐掉，GitHub 把 job 记成 failure，
  # failure 级注解只剩一条取消痕迹 —— 判 infra。三个现场都在这条用例上：
  #   #2148 ESLint=cancelled + `The operation was canceled.`
  #   #2146 Install dependencies=failure（被 SIGTERM 打断）+ `exit code 143`
  #   #2149 步骤全 success + `exit code 143`
  # 反例守住边界：取消痕迹旁边还有一条真失败注解（真红被后来取消）-> code。
  _t '取消注解 -> infra'                            infra 0 \
    'The operation was canceled.' '' \
    'Set up job|Run actions/checkout@v5|Complete job' 0 1
  _t 'SIGTERM 143 且步骤被连带记 failure -> infra' infra 0 \
    'Process completed with exit code 143.' '' \
    'Install dependencies|Complete job' 0 1
  _t '取消痕迹 + 另一条失败注解 -> code'            code  0 \
    'The operation was canceled. | Process completed with exit code 1' '' \
    'Run pnpm lint|Complete job' 0 0
  printf '[pr-infra-report] selftest: %d 例，失败 %d\n' "$((pass + fail))" "$fail"
  [[ "$fail" -eq 0 ]]
}

# 自证必须在读 PR head 之前分派（--selftest 不碰网络）。
case "$PR" in
  --selftest) run_selftest; exit $? ;;
esac

# 只在确认当前 gh 支持时才追加该 flag（老版本加了会 unknown flag，整个日志通道变成读不到）。
LOG_API_FLAG=$(log_api_flags "$(gh api --help 2>&1 || true)")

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
  # checkout 收尾崩：warning 级注解**不能**单独当证据（健康 job 也常带那两串 warning，
  # 真代码红常常只有一条 exit code 注解，若按 warning 放行就会把红判成 infra）。
  # 因此要求三件事同时成立：
  #   1) failure 级注解**只有一条**（没有别的失败证据）；
  #   2) 这条就是 `git failed with exit code 255`；
  #   3) 注解里（任意级别）出现 checkout 收尾特征串。
  textfail=$(gh api "repos/$REPO/check-runs/$cid/annotations" \
    --jq '[.[] | select(.annotation_level == "failure") | "\(.path // "") \(.message // "")"] | join(" | ")' 2>/dev/null || true)
  nfail=$(gh api "repos/$REPO/check-runs/$cid/annotations" \
    --jq '[.[] | select(.annotation_level == "failure")] | length' 2>/dev/null || echo 0)
  co_hit=0
  if [[ "${nfail:-0}" -eq 1 ]] \
     && grep -Fq "$GIT255_PAT" <<<"$textfail" \
     && grep -Eqi "$CHECKOUT_PAT" <<<"$text"; then
    co_hit=1
  fi
  # 取消对：failure 级注解只有一条，且是取消痕迹（`The operation was canceled.` / exit 143）。
  # 真红被后来取消时，注解里会多出一条 `Process completed with exit code N`，nfail != 1，落 code。
  cancel_hit=0
  if [[ "${nfail:-0}" -eq 1 ]] \
     && grep -Eq "$CANCEL_PAT" <<<"$textfail"; then
    cancel_hit=1
  fi
  # 日志是「下载超时 / sccache 崩溃 / 产物映射失败」这类整段失败的唯一证据来源。
  # 读失败必须留 warn：原实现 `2>/dev/null | grep || true` 会把「读不到」变成「没命中」，
  # 于是 job 被静默判成 code（或 infra 靠步骤兜底），假红/漏判都无从察觉。
  # 实测（2026-12-23）：不带 --allow-escape-sequences 时，凡是带 ANSI 颜色的失败日志都会
  # rc=1 只回一行提示；追加后同样 job 能拿到完整日志。
  loghit=""
  if lograw=$(gh api "repos/$REPO/actions/jobs/$cid/logs" ${LOG_API_FLAG:+"$LOG_API_FLAG"} 2>/dev/null); then
    loghit=$(printf '%s' "$lograw" | grep -Eoi "$INFRA_PATTERN" | head -1 || true)
  else
    echo "⚠ 读不到 job ${cid}（${cname}）的日志：不按「日志无命中」处理（gh 版本过老 / 响应含转义序列 / token 缺 actions:read？）" >&2
  fi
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
  # 归类只调 decide_kind：这里不再写第二套 if，要改判据只改那个函数。
  kind=$(decide_kind 0 "$text" "$loghit" "$steps" "$co_hit" "$cancel_hit")
  case "$kind" in
    infra)   infra=$((infra + 1)) ;;
    unknown) unknown=$((unknown + 1)) ;;   # 三处全读不到：没证据，不是代码证据
    *)       code=$((code + 1)) ;;
  esac
  ROWS+="$cname"$'\t'"$kind"$'\n'
done < <(printf '%s' "$CHECKS" | jq -r '.[] | "\(.id)\t\(.name)"')

if [[ "$code" -gt 0 ]]; then verdict=code
elif [[ "$infra" -gt 0 ]]; then verdict=infra
# 只剩汇总 job 失败：没有可判定证据，但也不能算 unknown——unknown 的语义是「三处全读不到」，
# 而 cascade 的语义是「下游有红、这一层不产生结论」，动作都是「重跑下游」而不是「查 diff」。
elif [[ "$cascade" -gt 0 ]]; then verdict=cascade
else verdict=unknown; fi

if [[ "$AS_JSON" -eq 1 ]]; then
  printf '%s' "$ROWS" | jq -R -s --arg v "$verdict" --arg sha "$HEAD_SHA" \
    '{verdict:$v, head:$sha, failures: (split("\n") | map(select(length>0) | split("\t") | {name:.[0], kind:.[1]}))}'
  exit 0
fi

printf '%s' "$ROWS" | while IFS=$'\t' read -r n k; do [[ -n "$n" ]] && printf '  %-38s %s\n' "$n" "$k"; done
echo "VERDICT=$verdict (infra=$infra code=$code cascade=$cascade unknown=$unknown)"
