#!/usr/bin/env bash
# 自建 runner 的 action 预置（离线化）：让 `uses:` 不再每次去 codeload 拉包。
#
# 为什么需要：自建 lane 的出口访问 codeload.github.com 不稳，runner 在 `Set up job`
# 阶段拉 action 包 100s 超时 ×3 次直接判红，与改动内容无关（K50/K58）。runner 只在
# 「`_actions` 里没有该 action」时才下载，所以把 action 提前铺进每个 `_work-*/_actions`
# 就能彻底绕开这条链路。
#
# 口径（K50 实测，勿凭直觉改）：
#   1. 缓存键是 `uses:` 里的**字面量**（`actions/checkout@v5` → 键 `v5`），不是解析后的 sha；
#      sha 钉住的 action 才用 sha 作键。两种都铺，缺一种就有一半不命中。
#   2. 完成标记是同级的**文件** `<key>.completed`（`_actions/actions/checkout/v5.completed`），
#      里面必须是 `MM/DD/YYYY HH:MM:SS-`（`date "+%m/%d/%Y %H:%M:%S"` 再接一个 `-`）。
#      写空文件或 `instant` 之类占位，runner 解析失败 == 没缓存，照旧下载。
#   3. 扫 `_work-*` 目录（`_work`、`_work-2`……）逐个铺；新 runner 的 `_actions` 可能还不存在。
#   4. 从 macOS 打出来的 tar 带 `._*` AppleDouble，会触发 runner 的 `Access denied`（K46），铺完删掉。
#
# 用法（在 runner 宿主上执行，通常 root 或与 `_work` 同属主）：
#   ops/runner/preseed-actions.sh --list                     # 列出本仓 workflow 需要的 action
#   ops/runner/preseed-actions.sh --check                    # 只读核对：哪些没铺 / 标记不合格
#   ops/runner/preseed-actions.sh --apply                    # 补齐（可重复执行，已铺的跳过）
#   ops/runner/preseed-actions.sh --apply --bundle /data/act # 离线：从本地 tar 包铺，不联网
#   ops/runner/preseed-actions.sh --selftest                 # 自证（不需要 runner，也不需要网络）
#
# 退出码：0 通过 / 1 有缺口（--check 时）/ 2 用法错误
set -uo pipefail

REPO_ROOT="${TOPEMS_REPO_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
ROOTS=()
MIRRORS=("${TOPEMS_ACTION_MIRROR:-https://ghfast.top/https://github.com}")
BUNDLE=""
MODE=""
DRY=0
WITH_SHA=1

usage() { sed -n '2,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit "${1:-0}"; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --list|--check|--apply|--selftest) MODE="${1#--}"; shift ;;
    --root) ROOTS+=("$2"); shift 2 ;;
    --mirror) MIRRORS=("$2"); shift 2 ;;
    --bundle) BUNDLE="$2"; shift 2 ;;
    --no-sha) WITH_SHA=0; shift ;;
    --dry-run) DRY=1; shift ;;
    -h|--help) usage 0 ;;
    *) echo "未知参数：$1" >&2; usage 2 ;;
  esac
done

[[ -n "$MODE" ]] || usage 2

# ---------------------------------------------------------------- 采集 uses:
# 只扫仓内 workflow 与复合 action：`workflows/*.yml` 会漏 `.github/actions/*/action.yml`
# 里嵌的 `uses:`（`Swatinem/rust-cache@v2` 就在 setup-rust 里，正是 Migration/Rust Lint 的真凶）。
collect_actions() {
  local files=()
  local f
  while IFS= read -r f; do files+=("$f"); done < <(
    { find "$REPO_ROOT/.github/workflows" -maxdepth 1 -name '*.yml' -o -maxdepth 1 -name '*.yaml'
      find "$REPO_ROOT/.github/actions" -name 'action.yml' -o -name 'action.yaml'
    } 2>/dev/null | sort -u)
  local ref
  for f in ${files[@]+"${files[@]}"}; do
    # 去掉注释行；抓 uses: 后面的 token；动态表达式（含 ${{ }}）跳过并提示
    sed -e 's/#.*$//' "$f" \
      | grep -oE '^[[:space:]]*(-[[:space:]]+)?uses:[[:space:]]*[^[:space:]]+' \
      | sed -E 's/.*uses:[[:space:]]*//; s/["'\'']//g' \
      | while IFS= read -r ref; do
          case "$ref" in
            ./*|.|docker://*) continue ;;
            *'${{'*) echo "WARN: 动态 uses 无法预置：$ref（$f）" >&2; continue ;;
          esac
          [[ "$ref" == *@* ]] || { echo "WARN: uses 缺 @ref：$ref（$f）" >&2; continue; }
          printf '%s\n' "$ref"
        done
  done
}

# 把 owner/repo@ref 解析成 owner<TAB>repo<TAB>ref
parse_uses() { # parse_uses owner/repo@ref
  local full="$1" path ref
  path="${full%@*}"; ref="${full##*@}"
  printf '%s\t%s\t%s\n' "${path%%/*}" "${path#*/}" "$ref"
}

# ref → sha（只读，失败就跳过 sha 键，不影响 ref 键）
resolve_sha() { # resolve_sha owner repo ref
  local o="$1" r="$2" ref="$3" sha=""
  if command -v gh >/dev/null 2>&1; then
    sha=$(gh api "repos/$o/$r/commits/$ref" --jq .sha 2>/dev/null || true)
  fi
  if [[ -z "$sha" ]] && command -v git >/dev/null 2>&1; then
    sha=$(git ls-remote "https://github.com/$o/$r" "$ref" 2>/dev/null | awk '{print $1}' | head -1)
  fi
  printf '%s' "$sha"
}

marker_value() { printf '%s-' "$(date '+%m/%d/%Y %H:%M:%S')"; }

marker_ok() { # marker_ok <file>
  [[ -f "$1" ]] || return 1
  grep -qE '^[0-9]{2}/[0-9]{2}/[0-9]{4} [0-9]{2}:[0-9]{2}:[0-9]{2}-$' "$1"
}

action_ok() { # action_ok <_actions/owner/repo> <key>
  local base="$1" key="$2"
  [[ -d "$base/$key" ]] || return 1
  [[ -f "$base/$key/action.yml" || -f "$base/$key/action.yaml" || -f "$base/$key/Dockerfile" ]] || return 1
  marker_ok "$base/$key.completed"
}

# 一个 action 包落到 <base>/<key>/ + <base>/<key>.completed
install_one() { # install_one <_actions> <owner> <repo> <key>
  local root="$1" o="$2" r="$3" key="$4"
  local base="$root/$o/$r"
  action_ok "$base" "$key" && return 0
  if [[ "$DRY" -eq 1 ]]; then echo "  [dry-run] 需要铺：$base/$key"; return 0; fi
  local tmp tgz url ok=0 m
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/preseed-XXXXXX") || return 1
  tgz="$tmp/pkg.tar.gz"
  if [[ -n "$BUNDLE" ]]; then
    local b
    for b in "$BUNDLE/$o-$r-$key.tar.gz" "$BUNDLE/$o-$r-${key//\//_}.tar.gz"; do
      [[ -f "$b" ]] && { cp "$b" "$tgz"; ok=1; break; }
    done
    [[ "$ok" -eq 1 ]] || echo "WARN: 本地包缺 $o/$r@$key（找 $BUNDLE/$o-$r-$key.tar.gz）" >&2
  fi
  if [[ "$ok" -ne 1 ]]; then
    for m in ${MIRRORS[@]+"${MIRRORS[@]}"}; do
      url="${m%/}/https://codeload.github.com/$o/$r/tar.gz/$key"
      if curl -fsSL --connect-timeout 8 --max-time 120 -o "$tgz" "$url"; then ok=1; break; fi
      echo "  源不可用：$url" >&2
    done
  fi
  if [[ "$ok" -ne 1 ]]; then
    rm -rf "$tmp"; echo "✗ 拉不到 $o/$r@$key（镜像与直连都失败）" >&2; return 1
  fi
  mkdir -p "$tmp/x" "$base/$key"
  if ! tar -xzf "$tgz" -C "$tmp/x" --strip-components=1 2>/dev/null; then
    rm -rf "$tmp"; echo "✗ 解包失败 $o/$r@$key" >&2; return 1
  fi
  # 先清空目标再拷，避免上一版残留文件混进新版本
  find "$base/$key" -mindepth 1 -maxdepth 1 -exec rm -rf {} + 2>/dev/null
  cp -R "$tmp/x/." "$base/$key/" 2>/dev/null
  # macOS 打出来的 AppleDouble 会触发 runner 的 Access denied（K46）
  find "$base/$key" -name '._*' -delete 2>/dev/null
  marker_value > "$base/$key.completed"
  rm -rf "$tmp"
  echo "  ✓ 铺好 $o/$r@$key"
  return 0
}

discover_work_dirs() {
  local root
  local roots=(${ROOTS[@]+"${ROOTS[@]}"})
  if [[ ${#roots[@]} -eq 0 ]]; then
    roots=("$HOME" /opt/gh /home)
  fi
  for root in "${roots[@]}"; do
    [[ -d "$root" ]] || continue
    find "$root" -maxdepth 6 -type d -name '_work*' 2>/dev/null
  done | sort -u
}

fix_owner() { # fix_owner <path> <workdir>
  local p="$1" w="$2" owner
  [[ "$(id -un)" == "root" ]] || return 0
  owner=$(stat -c '%U' "$w" 2>/dev/null || stat -f '%Su' "$w" 2>/dev/null || echo "")
  [[ -n "$owner" ]] || return 0
  group=$(stat -c '%G' "$w" 2>/dev/null || echo "")
  if [[ -n "$group" ]]; then chown -R "$owner:$group" "$p" 2>/dev/null || true
  else chown -R "$owner" "$p" 2>/dev/null || true; fi
}

# ---------------------------------------------------------------- 主流程
actions_file=$(mktemp "${TMPDIR:-/tmp}/preseed-list-XXXXXX")
trap 'rm -f "$actions_file"' EXIT
collect_actions | sort -u > "$actions_file"

if [[ ! -s "$actions_file" ]]; then
  echo "✗ 没从 $REPO_ROOT/.github 里采集到任何 uses:（路径不对？）" >&2
  exit 1
fi

if [[ "$MODE" == "list" ]]; then
  # 输出 owner/repo@ref，并按 ref/sha 双键提示
  while IFS= read -r u; do
    IFS=$'\t' read -r o r k < <(parse_uses "$u")
    if [[ "$WITH_SHA" -eq 1 ]]; then
      sha=$(resolve_sha "$o" "$r" "$k")
      printf '%s\t%s\n' "$u" "${sha:-（sha 未解析）}"
    else
      printf '%s\n' "$u"
    fi
  done < "$actions_file"
  exit 0
fi

if [[ "$MODE" == "selftest" ]]; then
  st=$(mktemp -d "${TMPDIR:-/tmp}/preseed-selftest-XXXXXX") || exit 1
  trap 'rm -rf "$st"' EXIT
  # 造一个假 action 包与假 work 目录，走 --bundle 分支，不联网
  mkdir -p "$st/bundle" "$st/pkg" "$st/host/actions-runner/_work"
  printf 'name: fake\nruns:\n  using: composite\n  steps: []\n' > "$st/pkg/action.yml"
  tar -czf "$st/bundle/acme-widget-v1.tar.gz" -C "$st/pkg" .
  fail=0
  out=$(REPO_ROOT="$st/repo" bash -c '
    set -e
    mkdir -p "$1/repo/.github/workflows"
    printf "jobs:\n  a:\n    steps:\n      - uses: acme/widget@v1\n      - uses: ./.github/actions/local\n" > "$1/repo/.github/workflows/w.yml"
  ' _ "$st" 2>&1) || { echo "✗ 夹具准备失败：$out"; fail=1; }

  # 1) 采集只认远程 action
  collected=$(TOPEMS_REPO_ROOT="$st/repo" "$0" --list --no-sha --root "$st/host" 2>/dev/null < /dev/null || true)
  if [[ "$collected" == "acme/widget@v1" ]]; then echo "  ✓ 采集：外部 uses 命中、本地 ./* 被跳过"; else echo "  ✗ 采集异常：[$collected]"; fail=1; fi

  # 2) 空目录 → --check 必须报缺口
  if TOPEMS_REPO_ROOT="$st/repo" "$0" --check --root "$st/host" --no-sha >/dev/null 2>&1; then
    echo "  ✗ 空 _actions 竟然判通过"; fail=1
  else
    echo "  ✓ 缺口识别：未铺时 --check 非 0"
  fi

  # 3) --apply 从本地包铺 → --check 通过
  if TOPEMS_REPO_ROOT="$st/repo" "$0" --apply --bundle "$st/bundle" --root "$st/host" --no-sha >/dev/null 2>&1; then :; else
    echo "  ✗ --apply 失败"; fail=1
  fi
  wd=$(find "$st/host" -type d -name '_work' | head -1)
  if [[ -f "$wd/_actions/acme/widget/v1/action.yml" ]] && marker_ok "$wd/_actions/acme/widget/v1.completed"; then
    echo "  ✓ 落盘：目录 + <key>.completed（时间戳格式合格）"
  else
    echo "  ✗ 落盘结构或标记不合格"; fail=1
  fi
  if TOPEMS_REPO_ROOT="$st/repo" "$0" --check --root "$st/host" --no-sha >/dev/null 2>&1; then
    echo "  ✓ 铺好后 --check 通过"
  else
    echo "  ✗ 铺好后 --check 仍失败"; fail=1
  fi

  # 4) 标记被写坏（占位内容）→ 必须判不合格，否则 runner 仍会下载
  printf 'instant' > "$wd/_actions/acme/widget/v1.completed"
  if TOPEMS_REPO_ROOT="$st/repo" "$0" --check --root "$st/host" --no-sha >/dev/null 2>&1; then
    echo "  ✗ 占位标记竟判通过（runner 会重新下载）"; fail=1
  else
    echo "  ✓ 占位标记被识别为不合格"
  fi

  # 5) 重复 --apply 幂等
  TOPEMS_REPO_ROOT="$st/repo" "$0" --apply --bundle "$st/bundle" --root "$st/host" --no-sha >/dev/null 2>&1
  if TOPEMS_REPO_ROOT="$st/repo" "$0" --check --root "$st/host" --no-sha >/dev/null 2>&1; then
    echo "  ✓ 重复执行幂等（坏标记被重铺）"
  else
    echo "  ✗ 重复执行未修复坏标记"; fail=1
  fi

  [[ "$fail" -eq 0 ]] || { echo "SELFTEST FAIL" >&2; exit 1; }
  echo "SELFTEST PASS：5 条判据（采集/缺口/落盘格式/坏标记/幂等）"
  exit 0
fi

# --check / --apply
work_dirs=$(discover_work_dirs)
if [[ -z "$work_dirs" ]]; then
  echo "✗ 没找到任何 _work* 目录（用 --root 指定 runner 根目录）" >&2
  exit 1
fi
echo "runner work 目录：$(printf '%s\n' "$work_dirs" | wc -l | tr -d ' ') 个"

missing=0; total=0
while IFS= read -r wd; do
  base="$wd/_actions"
  if [[ "$MODE" == "apply" ]]; then mkdir -p "$base"; fi
  while IFS= read -r u; do
    IFS=$'\t' read -r o r k < <(parse_uses "$u")
    keys=("$k")
    if [[ "$WITH_SHA" -eq 1 ]]; then
      sha=$(resolve_sha "$o" "$r" "$k")
      # 字面量本来就是 sha 时不必再铺一次
      [[ -n "$sha" && "$sha" != "$k" ]] && keys+=("$sha")
    fi
    for key in "${keys[@]}"; do
      total=$((total+1))
      if action_ok "$base/$o/$r" "$key"; then continue; fi
      if [[ "$MODE" == "check" ]]; then
        echo "  ✗ 缺 $o/$r@$key  →  $base/$key"
        missing=$((missing+1))
      else
        if install_one "$base" "$o" "$r" "$key"; then
          fix_owner "$base/$o/$r" "$wd"
        else
          missing=$((missing+1))
        fi
      fi
    done
  done < "$actions_file"
done <<< "$work_dirs"

if [[ "$MODE" == "check" ]]; then
  if [[ "$missing" -gt 0 ]]; then
    echo "✗ action 预置缺口：$missing / $total 处（补法：--apply，或 --apply --bundle <离线包目录>）" >&2
    exit 1
  fi
  echo "✓ action 预置完整（$total 处键位）"
  exit 0
fi

if [[ "$missing" -gt 0 ]]; then
  echo "✗ 仍有 $missing 处铺不上（看上面的 WARN）" >&2
  exit 1
fi
echo "✓ 预置完成：$total 处键位"