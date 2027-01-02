#!/usr/bin/env bash
# 长跑门禁「失败作业归因」——把 Heavy Verdict 里那段内联逻辑抽出来，可离线自证。
#
# 背景（2027-01-02 #2745）：`Heavy Verdict · 长跑汇总` 是必过 check，它在 `FAILED=true` 时要回答
# 一个问题：这些红里有没有「不是代码结论」的（容器起不来、基准树拉不下来、作业初始化/收尾失败）？
# 判定靠 GitHub 的失败明细。原实现有四个毛病，全部在 #2745 的实测日志里现形：
#
#   1) 读不到明细时**按代码红处理**且不打任何注解 —— 日志只有一行
#      `- 读不到作业列表，无法分类，按代码红处理`，运维看不出这是 API 事件还是真红；
#   2) **同一个接口连调三次**（JOBS_JSON / FAIL_STEPS / NO_STEP 各一次），限流与瞬时抖动下
#      三次结果可能互相矛盾，还都是**零重试**；
#   3) `NO_STEP` 取不到时 `${NO_STEP:-0} != 0` 依然成立（空串 ≠ "0"），于是打出
#      「有 个作业失败但没有失败 step」这种缺数字的残缺原因；
#   4) 一个作业有多个失败 step 时逐行 `while read` 只处理到一行，归因不完整。
#
# 现在的做法：**一次调用**取全部失败明细（job 名 + 失败 step 名用 `|` 连接），带退避重试，
# 用退出码把三种结论分开，让 workflow 侧只需 case 分派：
#
#   rc=0  全部失败都落在基础设施白名单 → 应判绿（打 `::warning title=infra-red::`，下游降级+rerun）
#   rc=1  至少一条不是基础设施，或有作业失败但没有失败 step → 真红（明细写 stderr）
#   rc=2  取不到失败明细（重试仍失败 / 返回 0 条）→ 不可归因：打 `::error title=infra-red::`，
#        workflow 侧仍 exit 1（不掩盖），但语义明确是「API 事件，不是代码结论」，别按它改代码
#
# 用法：
#   RUN_ID=<run id> REPO_SLUG=<owner/repo> bash scripts/ci/heavy-failure-attribution.sh
#   可选 SUMMARY_FILE=$GITHUB_STEP_SUMMARY（存在且全 infra 时追加人类可读段落）
#   bash scripts/ci/heavy-failure-attribution.sh --selftest
#
# 维护规则：workflow 里任何长跑作业新增/改名「基础设施型」step 时，同步改下面的 INFRA_RE。
set -uo pipefail

# 白名单刻意极窄：只认这 5 个 step，且必须**每个**失败作业都命中，一个没命中就整体判红
# —— 宁可多跑一次，也不能让真红借 infra 的口子放行。
INFRA_RE='^(Initialize containers|Start containers|Fetch base branch for migration gate|Set up job|Complete job)$'

ATTEMPTS="${ATTR_ATTEMPTS:-3}"
BACKOFF="${ATTR_BACKOFF_BASE:-2}"

warn() { printf '::warning::%s\n' "$*"; }
warn_infra() { printf '::warning title=infra-red::%s\n' "$*"; }
err_infra() { printf '::error title=infra-red::%s\n' "$*"; }
err_plain() { printf '%s\n' "$*" >&2; }

# 一次调用取「失败作业 → 失败 step 列表」。step 用 | 连接，空串表示「没有失败 step」。
# 过程性 warning 一律走 stderr，避免污染命令替换捕获的返回值。
fetch_failures() {
    local attempt=1 out rc sleep_s
    while :; do
        out="$(gh api "repos/${REPO_SLUG}/actions/runs/${RUN_ID}/jobs?per_page=100" \
            --jq '.jobs[] | select(.conclusion=="failure") | .name as $n
                  | "\($n)\t\(([.steps[]? | select(.conclusion=="failure") | .name] | join("|")))"' 2>/dev/null)"
        rc=$?
        if [ "$rc" -eq 0 ]; then
            printf '%s' "$out"
            return 0
        fi
        if [ "$attempt" -ge "$ATTEMPTS" ]; then
            return 1
        fi
        sleep_s=$(( BACKOFF ** attempt ))
        printf '::warning::取失败明细第 %d/%d 次失败（rc=%d），%ds 后重试\n' \
            "$attempt" "$ATTEMPTS" "$rc" "$sleep_s" >&2
        sleep "$sleep_s"
        attempt=$((attempt + 1))
    done
}

attribute() {
    local rows total=0 infra=0 non_infra=0 nostep=0
    local jn sn detail="" joined part
    rows="$(fetch_failures)" || rows="@@FETCH_FAILED@@"

    if [ "$rows" = "@@FETCH_FAILED@@" ]; then
        err_infra "读不到失败明细（${ATTEMPTS} 次重试全部失败）：无法区分基础设施红与代码红，按 infra-red 处理，走 rerun；不要据此改代码"
        return 2
    fi

    if [ -z "$(printf '%s' "$rows" | tr -d '[:space:]')" ]; then
        err_infra "失败明细为空：needs 判定有作业失败，但 API 返回 0 条失败作业（run 可能仍在收尾），按 infra-red 处理，走 rerun"
        return 2
    fi

    while IFS=$'\t' read -r jn sn; do
        [ -n "$jn" ] || continue
        total=$((total + 1))
        if [ -z "$sn" ]; then
            nostep=$((nostep + 1))
            detail="${detail}- ${jn} → 无失败 step（疑似 runner 掉线），无法归因"$'\n'
            continue
        fi
        joined=""
        IFS='|' read -ra parts <<< "$sn"
        for part in "${parts[@]}"; do
            if printf '%s' "$part" | grep -Eq "$INFRA_RE"; then
                infra=$((infra + 1))
                joined="${joined}${joined:+、}${part}（基础设施）"
            else
                non_infra=$((non_infra + 1))
                joined="${joined}${joined:+、}${part}（**不是**基础设施）"
            fi
        done
        detail="${detail}- ${jn} → \`${joined}\`"$'\n'
    done <<< "$rows"

    if [ -n "${SUMMARY_FILE:-}" ] && [ "$non_infra" -eq 0 ] && [ "$nostep" -eq 0 ] && [ "$infra" -gt 0 ]; then
        {
            echo ""
            echo "### 基础设施红（不计代码结论）"
            echo ""
            printf '%s' "$detail"
            echo ""
            echo "→ 处置：rerun 该作业；不要按代码红改代码。"
        } >> "$SUMMARY_FILE"
    fi

    if [ "$non_infra" -eq 0 ] && [ "$nostep" -eq 0 ] && [ "$infra" -gt 0 ]; then
        warn_infra "本轮长跑的红全部落在基础设施，不是代码结论：$(printf '%s' "$detail" | tr '\n' ';')"
        return 0
    fi

    err_plain "失败作业归因（共 ${total} 个失败作业，基础设施 ${infra} 条 / 非基础设施 ${non_infra} 条 / 无失败 step ${nostep} 条）："
    printf '%s' "$detail" >&2
    return 1
}

selftest() {
    local fakebin fails=0 bad out rc
    tmp="$(mktemp -d)"   # 故意不 local：EXIT trap 里还要用它
    fakebin="$tmp/bin"
    mkdir -p "$fakebin"
    trap 'rm -rf "$tmp"' EXIT

    cat > "$fakebin/gh" <<'FAKE'
#!/usr/bin/env bash
mode="${FAKE_MODE:-ok_infra}"
count_file="${FAKE_COUNT_FILE:-/dev/null}"
n=$(( $(cat "$count_file" 2>/dev/null || echo 0) + 1 ))
printf '%s' "$n" > "$count_file" 2>/dev/null || true
case "$mode" in
  ok_infra) printf 'Rust Tests\tInitialize containers\n' ; exit 0 ;;
  ok_mixed) printf 'Rust Tests\tInitialize containers\nGate · runtime SQL contract\tcargo build\n' ; exit 0 ;;
  nostep)   printf 'Frontend Build & Bundle Check\t\n' ; exit 0 ;;
  apifail)  printf 'gh: HTTP 502\n' >&2 ; exit 1 ;;
  empty)    exit 0 ;;
  flaky)    if [ "$n" -ge 3 ]; then printf 'Rust Audit\tSet up job\n'; exit 0; fi; exit 1 ;;
  *)        exit 1 ;;
esac
FAKE
    chmod +x "$fakebin/gh"

    run_case() {  # $1=标签 $2=mode $3=期望 rc $4=输出里必须出现的片段
        local o r
        rm -f "$tmp/c.$2"
        o="$(PATH="$fakebin:$PATH" FAKE_MODE="$2" FAKE_COUNT_FILE="$tmp/c.$2" \
             ATTR_BACKOFF_BASE=1 ATTR_ATTEMPTS=3 RUN_ID=1 REPO_SLUG=o/r \
             bash "$self_script" 2>&1)"
        r=$?
        if [ "$r" != "$3" ]; then
            echo "[attrib-selftest] FAIL $1：rc=${r} 期望 $3" >&2
            printf '%s\n' "$o" >&2
            fails=$((fails + 1)); return
        fi
        if ! grep -qF "$4" <<< "$o"; then
            echo "[attrib-selftest] FAIL $1：输出缺『$4』" >&2
            printf '%s\n' "$o" >&2
            fails=$((fails + 1)); return
        fi
    }

    # 断的是**注解格式**而不是正文关键词：正文里本来就写着「按 infra-red 处理」，
    # 只看 'infra-red' 的话，把 err_infra 换成裸 echo 也能过 —— 注入自证立刻就能发现这一点。
    run_case "全基础设施"         ok_infra 0 '::warning title=infra-red::'
    run_case "含非基础设施"       ok_mixed 1 '**不是**基础设施'
    run_case "无失败 step"        nostep   1 '无失败 step'
    run_case "读不到明细"         apifail  2 '::error title=infra-red::'
    run_case "明细为空"           empty    2 '::error title=infra-red::'
    run_case "重试后成功"         flaky    0 '::warning title=infra-red::'

    # 反面 1：把白名单退化成「永远 infra」（INFRA_RE=.*）后，同一个 ok_mixed 输入必须**翻成绿**
    #         —— 翻了才证明正例确实吃 INFRA_RE（不是空转）；没翻说明白名单没被真正读取。
    bad="$tmp/bad_re.sh"
    sed 's#^INFRA_RE=.*#INFRA_RE=".*"#' "$self_script" > "$bad"
    rm -f "$tmp/c.badre"
    out="$(PATH="$fakebin:$PATH" FAKE_MODE=ok_mixed FAKE_COUNT_FILE="$tmp/c.badre" \
           RUN_ID=1 REPO_SLUG=o/r bash "$bad" 2>&1)"
    rc=$?
    if [ "$rc" != "0" ]; then
        echo "[attrib-selftest] FAIL 白名单退化注入未生效：ok_mixed 仍判红（rc=${rc}），正例对 INFRA_RE 不敏感" >&2
        fails=$((fails + 1))
    fi

    # 反面 2：把重试短接成 1 次 → 「重试后成功」必须失败（证明重试真的在起作用）
    bad="$tmp/bad_retry.sh"
    sed 's#^ATTEMPTS=.*#ATTEMPTS=1#' "$self_script" > "$bad"
    rm -f "$tmp/c.badretry"
    out="$(PATH="$fakebin:$PATH" FAKE_MODE=flaky FAKE_COUNT_FILE="$tmp/c.badretry" \
           ATTR_BACKOFF_BASE=1 RUN_ID=1 REPO_SLUG=o/r bash "$bad" 2>&1)"
    rc=$?
    if [ "$rc" != "2" ]; then
        echo "[attrib-selftest] FAIL 重试短接注入：期望 rc=2，实得 rc=${rc}" >&2
        fails=$((fails + 1))
    fi

    if [ "$fails" -ne 0 ]; then
        echo "[attrib-selftest] SELFTEST FAIL（${fails} 项）" >&2
        return 1
    fi
    echo "[attrib-selftest] SELFTEST PASS：全基础设施 / 含非基础设施 / 无失败 step / 读不到明细 / 明细为空 / 重试后成功 六条正例 + 白名单退化、重试短接 两条反例，全部按判据判红或放行"
    return 0
}

self_script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"

if [ "${1:-}" = "--selftest" ]; then
    selftest
    exit $?
fi

if [ -z "${RUN_ID:-}" ] || [ -z "${REPO_SLUG:-}" ]; then
    err_plain "[attrib] 需要 RUN_ID 与 REPO_SLUG 环境变量（当前 RUN_ID='${RUN_ID:-}' REPO_SLUG='${REPO_SLUG:-}'）"
    exit 2
fi

attribute
exit $?
