#!/usr/bin/env bash
# [Gate PUSHURL] 阻断把明文凭证拼进推送 URL。
#
# 背景：`git push origin https://x-access-token:gho_xxx@github.com/...` 这类写法会把
# token 写进进程命令行，本机任何进程（ps）都能读到，也会落进 shell 历史与 CI 日志。
# 合法路径只有两条：SSH origin（git@github.com:...），或 `gh auth setup-git` 之后的
# 裸 HTTPS URL（凭证由 keyring 交给 git，不进 argv）。
#
# pre-push 由 lefthook 调起：{1}=remote 名，{2}=远端 URL。
set -euo pipefail

usage() {
  cat <<'TXT'
用法：
  bash scripts/ci/check-push-url.sh                  # 只校验各 remote 的持久化 URL
  bash scripts/ci/check-push-url.sh <remote> <url>   # pre-push 钩子传入的实参
  bash scripts/ci/check-push-url.sh --selftest       # 判据自证
TXT
}

# 打码后输出，避免门禁自己把 token 又打印一遍。
# 两层：userinfo（://user:pass@）与裸 token 片段。只打 userinfo 会漏掉
# `...git?access_token=ghp_xxx` 这种 query 写法——那正是本门禁要防的形态之一。
mask() {
  printf '%s' "$1" \
    | sed -E 's#(://)[^@/]*@#\1***@#' \
    | sed -E 's/(gh[pousr]_|github_pat_)[A-Za-z0-9_]+/\1***/g'
}

# 返回 0 表示 URL 里带明文凭证
url_has_credentials() {
  local url="$1"

  # 1) 裸 token 片段：前缀 + 足够长的随机串（GitHub PAT 尾巴 36 位、pat 系 80+ 位）。
  #    带长度下限是为了不误伤路径里恰好含 `gho_` 字样的仓库名（如 /o/gho_kit.git）。
  if [[ "$url" =~ (gh[pousr]_|github_pat_)[A-Za-z0-9_]{20,} ]]; then return 0; fi
  case "$url" in *x-access-token*) return 0 ;; esac

  # 2) http(s)://user:pass@host。要求 userinfo 里有冒号：`https://user@host` 只带用户名，
  #    用户名不是秘密（凭证由助手/keyring 补），拦它只会挡住正常开发机。
  #    ssh://git@host 与 scp 风格 git@host:path 同样不含口令，不拦。
  if [[ "$url" =~ ^https?://[^/@]+:[^/@]*@ ]]; then return 0; fi

  return 1
}

report() {
  local url="$1"
  {
    printf '\n[Gate PUSHURL] 拒绝推送：远端 URL 内含明文凭证。\n'
    printf '  url: %s\n\n' "$(mask "$url")"
    printf '凭证一旦出现在命令行，本机任何进程（ps）都能读到，也会落进 shell 历史/CI 日志。\n'
    printf '改用下面任一方式：\n'
    printf '  1) SSH origin：   git push origin <branch>\n'
    printf '  2) HTTPS + 助手： gh auth setup-git && git push https://github.com/<owner>/<repo>.git <branch>\n'
    printf '  3) 不要在 URL 里写 user:token@，也不要拼 x-access-token\n'
  } >&2
}

selftest() {
  local -i pass=0 total=0
  # 用例里的假凭证在运行时拼出来：源码里不出现「前缀 + 36 位尾巴」的字面量，
  # 否则 gitleaks 会把自证用例当成真泄漏（仓库有 baseline，只冻结存量，新增照红）。
  local fake_tail="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" # 36 位，与真实 PAT 尾巴同长
  local fake_tok="gho_${fake_tail}" fake_pat="ghp_${fake_tail}"
  local url want got masked
  while IFS='|' read -r url want; do
    [[ -z "$url" ]] && continue
    url="${url//@TOK@/$fake_tok}"
    url="${url//@PAT@/$fake_pat}"
    got=0
    url_has_credentials "$url" && got=1
    total+=1
    if [[ "$got" -eq "$want" ]]; then
      pass+=1
    else
      printf 'FAIL  %s（期望 %d，实际 %d）\n' "$url" "$want" "$got" >&2
    fi
  done <<'CASES'
https://x-access-token:@TOK@@github.com/o/r.git|1
https://@TOK@@github.com/o/r.git|1
https://user:pass@github.com/o/r.git|1
https://github.com/o/r.git?access_token=@PAT@|1
https://user@github.com/o/r.git|0
https://github.com/o/gho_kit.git|0
https://github.com/o/r.git|0
http://github.com/o/r.git|0
git@github.com:o/r.git|0
ssh://git@github.com/o/r.git|0
/Users/air/TOPEMS|0
CASES

  # 打码自证：report 打出来的正文里不得残留 token 明文（含 query 写法）
  for probe in \
    "https://x-access-token:${fake_tok}@github.com/o/r.git" \
    "https://github.com/o/r.git?access_token=${fake_pat}" \
    'https://user:pass@github.com/o/r.git'; do
    total+=1
    masked=$(mask "$probe")
    if [[ "$masked" == *"$fake_tail"* || "$masked" == *":pass@"* ]]; then
      printf 'FAIL  打码后仍残留凭证明文：%s\n' "$masked" >&2
    else
      pass+=1
    fi
  done

  printf 'PASS  selftest %d / %d\n' "$pass" "$total"
  [[ "$pass" -eq "$total" ]]
}

main() {
  case "${1:-}" in
    -h | --help) usage; exit 0 ;;
    --selftest) selftest; exit $? ;;
  esac

  local remote="${1:-}" url="${2:-}"
  local configured="" name

  # pre-push 会把 ref 列表写到 stdin；读掉，避免上游收到 SIGPIPE。
  # 注意：本仓库当前没有 use_stdin: true 的 pre-push 步骤（且 parallel: false、本条排第一）；
  # 将来若新增要读 ref 列表的步骤，本条必须移到末尾或改读后转发。
  cat >/dev/null 2>&1 || true

  if [[ -n "$url" ]] && url_has_credentials "$url"; then
    report "$url"
    exit 1
  fi

  # 兜底：远端持久化配置里带凭证（remote set-url 写死 token）同样拦
  if [[ -n "$remote" ]]; then
    configured="$(git remote get-url --push "$remote" 2>/dev/null || true)"
    if [[ -n "$configured" ]] && url_has_credentials "$configured"; then
      report "$configured"
      exit 1
    fi
  else
    while read -r name; do
      configured="$(git remote get-url --push "$name" 2>/dev/null || true)"
      if [[ -n "$configured" ]] && url_has_credentials "$configured"; then
        report "$configured"
        exit 1
      fi
    done < <(git remote)
  fi

  exit 0
}

main "$@"
