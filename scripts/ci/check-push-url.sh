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

# 打码后输出，避免门禁自己把 token 又打印一遍
mask() { printf '%s' "$1" | sed -E 's#(://)[^@/]*@#\1***@#'; }

# 返回 0 表示 URL 里带明文凭证
url_has_credentials() {
  local url="$1"

  # 裸 token 片段（GitHub 各类前缀），无论出现在哪个位置都算
  case "$url" in
    *x-access-token* | *gho_* | *ghp_* | *ghs_* | *ghu_* | *ghr_* | *github_pat_*) return 0 ;;
  esac

  # http(s)://user[:pass]@host。ssh://git@host 与 scp 风格 git@host:path 不含口令，不拦。
  if [[ "$url" =~ ^https?://[^/@]+@ ]]; then return 0; fi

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
  local url want got
  while IFS='|' read -r url want; do
    [[ -z "$url" ]] && continue
    got=0
    url_has_credentials "$url" && got=1
    total+=1
    if [[ "$got" -eq "$want" ]]; then
      pass+=1
    else
      printf 'FAIL  %s（期望 %d，实际 %d）\n' "$url" "$want" "$got" >&2
    fi
  done <<'CASES'
https://x-access-token:gho_abc@github.com/o/r.git|1
https://gho_abc@github.com/o/r.git|1
https://user:pass@github.com/o/r.git|1
https://user@github.com/o/r.git|1
https://github.com/o/r.git|0
http://github.com/o/r.git|0
git@github.com:o/r.git|0
ssh://git@github.com/o/r.git|0
/Users/air/TOPEMS|0
CASES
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

  # pre-push 会把 ref 列表写到 stdin；读掉，避免上游收到 SIGPIPE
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
