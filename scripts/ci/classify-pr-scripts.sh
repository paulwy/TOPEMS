#!/bin/bash
# ──────────────────────────────────────────────────────────────────────────
# PR 改动能否走「只跑 shellcheck」的降级路径（K87）。
#
# 为什么单独成脚本：这条判据判错的方向是「少跑门禁」，比多跑危险得多，必须能反证。
# 2026-12-23 评审实测：上一版把门禁脚本枚举进 ci_scripts 白名单（6 条目录模式），
# ci.yml 引用的 135 个 scripts/* 里有 28 个不在名单内，其中至少 12 个是真门禁
# （check-design-tokens.mjs、audit_permission_codes.py、generate-module-service-map.mjs …）。
# 后果是「改这个门禁的 PR 恰恰不被它校验」：frontend-gate 的门是
# `frontend || ci`，ci 被降级成 false 后整个 job 跳过。
#
# 枚举制默认「不在名单里的不算门禁」，方向就是漏；这里反过来：
# 默认所有 scripts/ 改动都算门禁，只有 OPS_ALLOW 里逐条列出的运维脚本才允许降级。
# 漏列一个运维工具只会多跑一次全量，不会漏跑门禁。
#
# 唯一判据：**本次改动的每一个文件**都在 OPS_ALLOW 里，才允许降级。任何一条不在名单内
# （门禁脚本、workflow、deny.toml、前端/后端代码、新增的未知路径）一律退回全量。
# 这样不需要维护「ci.yml 的 ci 过滤器」的第二份副本：早年版本按 ci 过滤器把无关路径
# 排除在判定之外，一旦 ci.yml 新增一条路径而脚本没同步，那条路径上的改动就会被忽略、
# 整条 PR 被误降级（评审建议 2）。现在没有副本，也就没有漂移。
#
# 白名单只收 .sh（脚本启动时校验）：降级路径的唯一校验是 shellcheck，它只覆盖 .sh。
# .py / .mjs / .cjs / .js 一律不降级，这样不存在「零校验」的路径。
#
# 条目可以是通配（如 `scripts/ci/patrol-*.sh`），但**必须加引号**：数组赋值时裸通配会当场
# 展开成当时存在的文件，等于退回逐条枚举，还会漏掉之后新增的脚本。通配条目在 selftest 里
# 逐文件校验「不被任何 workflow 执行」，只要有一个匹配文件被 workflow 调用就整条 fail。
# scripts/pr-merge.sh 刻意不在名单内：它不是「被门禁调用」的运维工具，而是合并判定本体
# （读 check-runs 的六分类决定能否合入），改它等于改「门禁怎么判绿」，只能走全量；
# 另外 run-gate-selftests.sh 里挂着它的 `--selftest`，把它放进降级名单会形成
# 「用降级判据给自己放行」的循环。
#
# 覆盖边界（评审建议 1 的答复）：light 分支只能由「base 为 main、改动只含 OPS_ALLOW
# 里的 .sh」的 PR 触发。本 PR 自身改了 .github/workflows/ci.yml，恒判 full —— 而 base
# 不是 main 的 PR 又不触发这条 workflow（on.pull_request.branches 只收 main/develop），
# 所以判据上线前在 CI 里造不出这条记录。可信的替代证据是 --selftest（分类本身）与
# decide 步骤对真实改动清单的实跑；上线后第一份「只改运维脚本」的 PR 即真实执行记录。
#
# 用法：
#   bash scripts/ci/classify-pr-scripts.sh --pr 2051 [--repo owner/name]
#   bash scripts/ci/classify-pr-scripts.sh --changed-list <文件>   # 每行一个路径，"-" 读 stdin
#   bash scripts/ci/classify-pr-scripts.sh --selftest              # 反证分类规则
#
# 输出：每个参与判定的路径一行，末行 VERDICT=light|full（只有 light 允许降级）
# 退出码：0 判定成立；2 用法/输入错误（调用方必须退回 full）
# ──────────────────────────────────────────────────────────────────────────
set -uo pipefail

OPS_ALLOW=(
  # 只剩「只被人手工执行」的开发 CLI。2026-12-26 复审后又移出两个：
  #   scripts/pr-infra-report.sh —— 被 ci.yml:3118 以 `report=$(bash scripts/pr-infra-report.sh …)`
  #     的命令替换形态执行，归类结论直接决定 infra/code 判定，属门禁本体。
  #   scripts/pr-rebase-stale.sh —— 无 workflow 引用，但会 rebase 并 force push 改写远端分支，
  #     与 pr-merge.sh 同属「改写分支状态」的机械件，改它必须走全量（复审建议 1）。
  scripts/topems.sh
  # 巡检/保活类运维脚本（2026-12-27 第二批）。这一类只被 launchd / plist / 人手工调用，
  # 不被任何 workflow 执行（下方不变量逐条校验），改它们改不动任何门禁结论；#2307 只加了
  # 一个 patrol-wsl-hold.sh 就把 spec 门排上 91m37s，成本全错付。用目录级通配而不是逐条枚举：
  # 新增一个 patrol 脚本不必再改这两处（漏枚举的代价是白跑 90 分钟，方向安全，但没必要）。
  # 必须加引号：数组赋值时裸通配会当场展开成当前存在的文件，等于又变回逐条枚举（且漏掉
  # 还没落地的新脚本 —— selftest 里 patrol-wsl-hold.sh 就因此判 full）。
  'scripts/ci/patrol-*.sh'
)

# ──────────────────────────────────────────────────────────────────────────
# [2026-12-31] 第二批白名单：**门禁元工具**（META_ALLOW）。
#
# 与 OPS_ALLOW 的差别只有一个：校验从哪来。OPS_ALLOW 只收 .sh —— 降级路径上唯一的校验是
# ShellCheck（注意：注释行不能以它为行首，否则会被当成指令）。元工具多半是 .mjs/.cjs/.py，
# ShellCheck 覆盖不到，所以这里换判据：
# **每条必须在 `scripts/ci/run-gate-selftests.sh` 注册 `--selftest`**（Gate ST 是分钟级、
# 每条 PR 都跑的作业），注册了就等于降级路径仍有真实校验；没注册一律退回 full。
#
# 准入三条（`--selftest` 逐条机器校验，不靠人眼记）：
#   1. **不被任何 workflow 步骤引用**——引用即「门禁输入」，改它必须真跑门（与 OPS_ALLOW 同口径）；
#   2. 在 `run-gate-selftests.sh` 里注册了自证（否则降级 = 零校验）；
#   3. 自证能离线跑（不连网/不连库）。
#
# 现状只收一条，理由是它踩过：2026-12-31 的 #2638 只改了 `check-merge-protection.mjs` 的注释，
# 却把 `gate_scripts` 点亮，白排 spec / runtime SQL / migration 三条长跑（45~75 分钟）。
# 而这三门**都不执行它**：它是合并保护的审计器，只在本地 preflight 与人手工调用时跑。
META_ALLOW=(
  'scripts/ci/check-merge-protection.mjs'
)

MODE=""
INPUT=""
REPO=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --pr) MODE="pr"; INPUT="${2:-}"; shift 2 ;;
    --changed-list) MODE="list"; INPUT="${2:-}"; shift 2 ;;
    --repo) REPO="${2:-}"; shift 2 ;;
    --selftest) MODE="selftest"; shift ;;
    -h|--help) sed -n '2,40p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

is_ops_allowed() {
  local f="$1" p pre
  for p in "${OPS_ALLOW[@]}"; do
    # 故意让 $p 走 glob：白名单允许 `scripts/ci/patrol-*.sh` 这类目录级模式。
    # shellcheck disable=SC2254
    case "$f" in
      $p)
        # [2026-12-27 评审阻断] case 的 `*` **可以跨 `/`**：`scripts/ci/patrol-x/evil.sh` 命中
        # `scripts/ci/patrol-*.sh`，而 expand_ops_entry 的 compgen -G 不跨目录 → 子目录脚本被判
        # light，同时逃过「白名单逐文件不被 workflow 执行」的不变量（那条只校验 expand 出来的
        # 文件）。这里补目录约束：模式静态前缀之后的部分含 `/` 就不算命中，与 compgen 口径对齐。
        pre="${p%%[*?]*}"
        [[ "${f#"$pre"}" == */* ]] && return 1
        return 0
        ;;
    esac
  done
  return 1
}

# META_ALLOW 命中判定：与 OPS_ALLOW 同一条 glob/目录约束，额外要求「已在 Gate ST 注册自证」。
# 注册校验放在运行时而不是只放 selftest：有人删掉注册行时，降级必须立刻失效，而不是等别人跑自证。
is_meta_allowed() { # $1 = 路径
  local f="$1" p pre root
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
  for p in "${META_ALLOW[@]}"; do
    # shellcheck disable=SC2254
    case "$f" in
      $p)
        pre="${p%%[*?]*}"
        [[ "${f#"$pre"}" == */* ]] && continue
        # 准入 2：必须在 run-gate-selftests.sh 注册（同一行里要出现该路径）
        if grep -q -F -- "$f" "$root/scripts/ci/run-gate-selftests.sh" 2>/dev/null; then
          return 0
        fi
        return 1
        ;;
    esac
  done
  return 1
}

# 白名单条目展开成实际文件（支持通配）。返回 1 表示一条都没匹配到——等于名单里写了不存在的路径。
expand_ops_entry() { # $1 = 条目（可能是通配）
  # 只展开 .sh：白名单的语义是「巡检/运维 **脚本**」，pattern 之外的附件（同名目录、
  # 无扩展名文件）不该借空通配混进名单。
  local root f
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
  local hit=0
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    [[ "$f" == *.sh ]] || continue
    printf '%s\n' "$f"
    hit=1
  done < <( cd "$root" && compgen -G "$1" )
  [[ "$hit" == 1 ]] || return 1
}

# 白名单只收「不被任何 workflow 引用」的纯手工运维脚本。判据取 2026-12-23 评审建议 4 的口径：
# **被任何 workflow 步骤执行 → 算门禁**。这里把它做成机器自证：只要白名单里出现
# 被 workflows 引用的脚本，判据自己退回 full（exit 2），不靠人眼记。
#
# 2026-12-26 复审阻断：上一版只认「路径出现在命令行首」，于是
# `report=$(bash scripts/pr-infra-report.sh …)`（ci.yml:3118）、`… | bash <script>`、
# `… && bash <script>` 这些形态全部漏判，而不变量号称「白名单不许收被执行的脚本」——
# 恰好在白名单里就有正在被执行的脚本。现在放宽为「任一非注释行包含该路径即算引用」：
# 过判的方向是多跑一次全量（安全），漏判的方向是改门禁不被门禁校验（危险）。
refs_in_text() { # $1 = 脚本路径；stdin = 待扫描的文本行（可带 file:line: 前缀）
  local p="$1"
  awk -v p="$p" '
    {
      line = $0
      sub(/^[^:]*:[0-9]+:/, "", line)     # 去掉 grep 的 file:line: 前缀
      sub(/^[[:space:]]+/, "", line)
      if (line ~ /^#/) next               # 纯注释不算引用
      if (index(line, p) > 0) print
    }'
}

workflow_refs() { # $1 = 脚本路径；有引用则打印引用点
  local f="$1" root
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
  [[ -d "$root/.github/workflows" ]] || return 0
  grep -rn --include='*.yml' --include='*.yaml' -H -F -- "$f" "$root/.github/workflows" 2>/dev/null \
    | refs_in_text "$f"
}

# 判定只看「每个改动路径是否在名单里」，不再复制 ci.yml 的路径过滤器：
# 副本一旦与 ci.yml 漂移，新增路径上的改动会被忽略而误降级（漏门禁方向）。
classify() { # stdin：每行一个改动路径
  local f verdict=light ops_hit=0 meta_hit=0
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    if is_ops_allowed "$f"; then
      ops_hit=1
      printf '  ops   %s\n' "$f"
    elif is_meta_allowed "$f"; then
      meta_hit=1
      printf '  meta  %s\n' "$f"
    else
      verdict=full
      printf '  gate  %s\n' "$f"
    fi
  done
  if [[ $((ops_hit + meta_hit)) -eq 0 ]]; then
    printf '  --    %s\n' "未命中白名单（运维脚本/门禁元工具），不降级"
    verdict=full
  fi
  echo "VERDICT=$verdict"
}

selftest() {
  local fails=0 total=0 tmp
  tmp="$(mktemp -d -t topems-classify-pr.XXXXXX)"

  _t() { # name want 路径...
    local name="$1" want="$2" got
    shift 2
    total=$((total + 1))
    printf '%s\n' "$@" > "$tmp/list.txt"
    got=$(bash "$0" --changed-list "$tmp/list.txt" 2>/dev/null | sed -n 's/^VERDICT=//p')
    if [[ "$got" == "$want" ]]; then
      printf '  [ok]   %-52s %s\n' "$name" "$got"
    else
      fails=$((fails + 1))
      printf '  [FAIL] %-52s %s (want %s)\n' "$name" "$got" "$want"
    fi
  }

  # 反证两侧：该降级的必须降，不该降级的必须挡住（后者才是这次评审的阻断点）。
  _t '只改运维 .sh -> light'                       light scripts/topems.sh
  _t '只改 patrol 巡检脚本 -> light（第二批）'      light scripts/ci/patrol-wsl-hold.sh
  _t 'patrol + 真门禁脚本 -> full'                  full  scripts/ci/patrol-wsl-hold.sh scripts/ci/check-shellcheck.sh
  _t 'patrol + workflow -> full'                    full  scripts/ci/patrol-wsl-hold.sh .github/workflows/ci.yml
  _t 'patrol + .github/actions -> full'             full  scripts/ci/patrol-wsl-hold.sh .github/actions/setup-rust/action.yml
  _t 'patrol 的 .md 文档 -> full（白名单只收 .sh）'  full  scripts/ci/patrol-wsl-hold.md
  # 阻断反证：case 的 `*` 可跨 /，compgen -G 不跨目录。子目录脚本必须落 full，别让它借通配混进 light。
  _t 'patrol 子目录脚本 -> full（* 不跨 /）'        full  scripts/ci/patrol-x/evil.sh
  _t 'patrol 子目录 + 顶层 patrol -> full'           full  scripts/ci/patrol-x/evil.sh scripts/ci/patrol-wsl-hold.sh
  # 评审建议 3：混合改动（白名单运维脚本 + 非白名单真门禁/输入）必须落 full——
  # 这一条断言的是「gate_scripts 不会被误降为 false」，因为 decide 只在 verdict=light 时降。
  _t 'patrol + ops/runner 真输入 -> full'            full  scripts/ci/patrol-wsl-hold.sh ops/runner/wsl-session-hold.sh
  _t 'patrol + scripts/ci 门禁脚本 -> full'          full  scripts/ci/patrol-wsl-hold.sh scripts/ci/check-shellcheck.sh
  _t '运维 .sh + 真门禁脚本 -> full（评审点 1）'    full  scripts/topems.sh scripts/check-design-tokens.mjs
  _t '只改门禁脚本 -> full'                        full  scripts/ci/check-shellcheck.sh
  _t '只改 pr-merge.sh -> full（自证挂它，评审点 2）' full  scripts/pr-merge.sh
  _t '运维 .sh + workflow -> full'                 full  scripts/topems.sh .github/workflows/ci.yml
  # [2026-12-31] META_ALLOW 一层：meta 单独改可降级，但只要掺进真门禁输入就落 full。
  _t '只改 meta 审计器 -> light'                    light scripts/ci/check-merge-protection.mjs
  _t 'meta + pr-merge.sh -> full（合并本体不降级）'  full  scripts/ci/check-merge-protection.mjs scripts/pr-merge.sh
  _t 'meta + 未知 .mjs -> full（默认算门禁）'        full  scripts/ci/check-merge-protection.mjs scripts/ci/some-new-gate.mjs
  _t 'meta + 运维 .sh -> light（两类可并存）'        light scripts/ci/check-merge-protection.mjs scripts/topems.sh
  _t '运维 .sh + 前端改动 -> full（不再复制 ci 过滤器，评审建议 2）' full scripts/topems.sh apps/web/src/a.tsx
  _t '运维 .sh + 新增的未知路径 -> full（副本漂移不再可误降级）' full scripts/topems.sh deploy/k8s/app.yaml
  _t '运维 .sh + 候选清单 -> full'                 full  scripts/topems.sh docs/database/status-vocabulary-candidates.md
  _t '运维 .sh + deny.toml -> full'                full  scripts/topems.sh deny.toml
  _t '运维 .sh + deploy/docker -> full'            full  scripts/topems.sh deploy/docker/app.Dockerfile
  # 评审点 3 的反证：白名单只收 .sh。同名的 .mjs/.py 必须落 full（降级路径只有 shellcheck）。
  _t '同名非 .sh 脚本 -> full（评审点 3）'          full  scripts/pr-infra-report.mjs
  _t '只改 python 运维脚本 -> full'                 full  scripts/audit_permission_codes.py
  # 评审阻断（2026-12-24）：改名把旧路径藏进 previous_filename 时，只读 filename 会让
  # 「门禁改名成白名单名」判 light。--pr 模式已把 (.previous_filename // empty) 一并送进来，
  # 这里用两条路径等价复现该模式：旧门禁名 + 新白名单名 → 必须 full。
  _t '改名对（门禁旧名 + 白名单新名）-> full'        full  scripts/check-design-tokens.mjs scripts/topems.sh
  _t '空清单 -> full（读不到改动不降级）'           full  ""

  # 统一识别形态的反证（2026-12-26 复审阻断）：只认「路径在行首」会漏掉命令替换与管道，
  # ci.yml:3118 就是 `report=$(bash scripts/pr-infra-report.sh …)` 这种形态。
  _r() { # name want_hit 文本行
    local name="$1" want="$2" text="$3" got="miss"
    total=$((total + 1))
    [[ -n "$(printf '%s\n' "$text" | refs_in_text scripts/pr-infra-report.sh)" ]] && got=hit
    if [[ "$got" == "$want" ]]; then
      printf '  [ok]   %-52s %s\n' "$name" "${got:-miss}"
    else
      fails=$((fails + 1))
      printf '  [FAIL] %-52s %s (want %s)\n' "$name" "${got:-miss}" "$want"
    fi
  }
  # shellcheck disable=SC2016  # 故意保留字面量 $() 形态用于被测文本
  _r '识别: 命令替换 report=$(bash …)'   hit 'report=$(bash scripts/pr-infra-report.sh "$PR" --json 2>/dev/null)'
  _r '识别: 管道 … | bash …'             hit 'gh pr view 1 --json x | bash scripts/pr-infra-report.sh 1'
  _r '识别: 串接 … && bash …'            hit 'cd repo && bash scripts/pr-infra-report.sh 1'
  _r '不误报: 纯注释行'                  miss '# 见 scripts/pr-infra-report.sh 的归类口径'
  _r '不误报: 完全无关的行'              miss 'run: cargo test --all'

  # 白名单自身的两条不变量（评审建议 3/4 的机器化）：每一条都得存在，且不得被 workflow 引用。
  local p hits expanded f
  for p in "${OPS_ALLOW[@]}"; do
    total=$((total + 1))
    if expanded=$(expand_ops_entry "$p"); then
      printf '  [ok]   %-52s %s\n' "白名单条目存在: $p" "$(printf '%s\n' "$expanded" | wc -l | tr -d ' ') 个"
    else
      fails=$((fails + 1)); printf '  [FAIL] %-52s 文件不存在\n' "白名单条目存在: $p"
      continue
    fi
    # 通配条目要逐文件校验：只要有一个匹配文件被 workflow 执行，整条就不许降级。
    while IFS= read -r f; do
      [[ -n "$f" ]] || continue
      total=$((total + 1))
      if hits=$(workflow_refs "$f") && [[ -n "$hits" ]]; then
        fails=$((fails + 1)); printf '  [FAIL] %-52s 被 workflow 引用\n' "白名单不许收被执行的脚本: $f"
      else
        printf '  [ok]   %-52s ok\n' "白名单不许收被执行的脚本: $f"
      fi
    done <<< "$expanded"
  done

  # [2026-12-31] META_ALLOW 的三条不变量，逐条机器校验（不靠人眼记）：
  #   1. 条目对应的文件存在；2. 不被任何 workflow 引用；3. 已在 run-gate-selftests.sh 注册自证。
  local m hits_m
  for m in "${META_ALLOW[@]}"; do
    total=$((total + 1))
    if [[ -f "$m" ]]; then
      printf '  [ok]   %-52s ok\n' "meta 条目存在: $m"
    else
      fails=$((fails + 1)); printf '  [FAIL] %-52s 文件不存在\n' "meta 条目存在: $m"
      continue
    fi
    total=$((total + 1))
    if hits_m=$(workflow_refs "$m") && [[ -n "$hits_m" ]]; then
      fails=$((fails + 1)); printf '  [FAIL] %-52s 被 workflow 引用\n' "meta 不许收门禁输入: $m"
    else
      printf '  [ok]   %-52s ok\n' "meta 不许收门禁输入: $m"
    fi
    total=$((total + 1))
    if grep -q -F -- "$m" scripts/ci/run-gate-selftests.sh 2>/dev/null; then
      printf '  [ok]   %-52s ok\n' "meta 必须在 Gate ST 注册自证: $m"
    else
      fails=$((fails + 1)); printf '  [FAIL] %-52s 未注册（降级=零校验）\n' "meta 必须在 Gate ST 注册自证: $m"
    fi
  done

  rm -rf "$tmp"
  if [[ "$fails" -ne 0 ]]; then
    printf '[classify-pr] SELFTEST FAIL（%d/%d 项）\n' "$fails" "$total" >&2
    return 1
  fi
  printf '[classify-pr] SELFTEST PASS：%d 例（该降级降级 / 门禁脚本与非 .sh 一律 full）\n' "$total"
  return 0
}

case "$MODE" in
  selftest)
    selftest
    exit $?
    ;;
  list|pr) ;;
  *)
    echo "用法: $0 --pr <PR号> [--repo owner/name] | --changed-list <文件|-> | --selftest" >&2
    exit 2
    ;;
esac

# 白名单只许收 .sh：否则会出现「降级后零校验」的路径（shellcheck 不扫 py/mjs）。
for p in "${OPS_ALLOW[@]}"; do
  if [[ "$p" != *.sh ]]; then
    echo "OPS_ALLOW 只许收 .sh（当前 ${p}）：降级路径只有 shellcheck 覆盖" >&2
    exit 2
  fi
done

# 被 workflow 引用的脚本算门禁，不许进白名单（fail-closed：命中即退回 full）。
for p in "${OPS_ALLOW[@]}"; do
  if hits=$(workflow_refs "$p") && [[ -n "$hits" ]]; then
    echo "OPS_ALLOW 含被 workflow 引用的脚本（按评审口径算门禁，不能降级）：$p" >&2
    printf '%s\n' "$hits" | sed 's/^/  /' >&2
    echo "调用方应退回全量：$p 若是 workflow 步骤的实现，必须走 full。" >&2
    exit 2
  fi
done

if [[ "$MODE" == "pr" ]]; then
  if [[ -z "$INPUT" || ! "$INPUT" =~ ^[0-9]+$ ]]; then
    echo "--pr 需要一个 PR 号" >&2
    exit 2
  fi
  command -v gh >/dev/null 2>&1 || { echo "缺 gh 命令，读不到 PR 改动（调用方应退回 full）" >&2; exit 2; }
  api="pulls/$INPUT/files?per_page=100"
  [[ -n "$REPO" ]] && api="repos/$REPO/$api"
  # 改名必须把**旧路径**也送进判定（2026-12-24 评审阻断）：files API 的 `filename`
  # 只有新路径，被改掉的原路径在 `previous_filename`。只读 filename 时
  # `git mv scripts/check-design-tokens.mjs scripts/topems.sh` 只看得到白名单里的新名，
  # 于是判 light → 重活全跳过，而那个真门禁再也不会在自己的 PR 上被校验。
  # 旧路径几乎不可能落在 OPS_ALLOW 里，自然退回 full。
  if ! files=$(gh api --paginate "$api" --jq '.[] | .filename, (.previous_filename // empty)' 2>/dev/null); then
    echo "读取 PR #$INPUT 的改动文件失败（token 缺 pull-requests:read？调用方应退回 full）" >&2
    exit 2
  fi
  # GitHub 单个 PR 的 files API 上限 3000 条，超出部分直接不返回（不是报错）。
  # 截断意味着「没看到的那些文件」不参与判定，方向是漏——一律判 full 并告警。
  n_files=$(printf '%s\n' "$files" | grep -c . || true)
  if [[ "${n_files:-0}" -ge 3000 ]]; then
    echo "::warning::PR #$INPUT 改动文件 ≥3000（GitHub API 上限，清单可能被截断），退回全量"
    echo "  清单   取到 ${n_files} 行（含改名旧路径），被截断的改动不参与判定，宁多跑不漏跑"
    echo "VERDICT=full"
    exit 0
  fi
  printf '%s\n' "$files" | classify
  exit 0
fi

if [[ "$INPUT" == "-" ]]; then
  classify
  exit 0
fi
if [[ ! -r "$INPUT" ]]; then
  echo "改清单读不到：$INPUT" >&2
  exit 2
fi
classify < "$INPUT"
