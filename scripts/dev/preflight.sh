#!/usr/bin/env bash
# 本地提交前预检：把「分钟级、只读、不连库」的门禁先在本机跑一遍，红在本地而不是 CI。
#
# 用法：
#   bash scripts/dev/preflight.sh            # 快：按改动面挑门禁（目标 < 30s）
#   bash scripts/dev/preflight.sh --rust     # 再加 cargo fmt + 改动 crate 的 clippy
#   bash scripts/dev/preflight.sh --web      # 再加前端 typecheck（约 70s）
#   bash scripts/dev/preflight.sh --full     # 再加迁移 validate --check（约 60s）
#
# 口径：任何一步失败都继续跑完并汇总，最后非 0 退出；不做写操作（不重生派生资产）。
set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT" || exit 1

WITH_RUST=0; WITH_WEB=0; WITH_FULL=0
for a in "$@"; do
  case "$a" in
    --rust) WITH_RUST=1 ;;
    --web) WITH_WEB=1 ;;
    --full) WITH_FULL=1 ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "未知参数：$a" >&2; exit 2 ;;
  esac
done

base="$(git merge-base HEAD origin/main 2>/dev/null || git merge-base HEAD origin/HEAD 2>/dev/null || echo HEAD)"
changed="$( { git diff --name-only "$base" 2>/dev/null; git diff --name-only; git diff --name-only --cached; git ls-files --others --exclude-standard; } | sort -u)"
if [[ -z "$changed" ]]; then
  echo "改动集为空（相对 ${base}），没有需要预检的东西。"
  exit 0
fi

FAILED=()
step() { # step <标签> <命令...>
  local label="$1"; shift
  printf '  %-46s' "$label"
  if "$@" > /tmp/preflight-step.log 2>&1; then
    echo 'PASS'
  else
    echo 'FAIL'
    tail -n 20 /tmp/preflight-step.log | sed 's/^/      /'
    FAILED+=("$label")
  fi
}
hit() { [[ -n "$(printf '%s\n' "$changed" | grep -E "$1" || true)" ]]; }

echo "预检：$(printf '%s\n' "$changed" | wc -l | tr -d ' ') 个改动文件（基线 ${base}）"

# 1) 迁移与权限：只要碰了 migrations / core_permissions 就跑
if hit '^database/migrations/|core_permissions'; then
  step '迁移清单与盘面一致' bash scripts/migration/gen-manifest.sh --check
  step '台账 YAML 结构' python3 scripts/ci/check-manifest-yaml.py
  step '权限码生成物' node scripts/ci/gen-permissions.mjs --check
fi
if hit '^database/'; then
  step '破坏性 SQL / 事务块' bash -c 'node scripts/ci/check-destructive-sql.mjs && python3 scripts/ci/check-migration-txn-blocks.py'
fi
if [[ $WITH_FULL -eq 1 ]] || hit '^database/migrations/'; then
  step '迁移版本/checksums 漂移' bash scripts/migration/validate.sh --check
fi

# 2) 状态词表：status 列、catalog、registry 任意一处动了都要一致
if hit 'status-check-catalog|status-registry|status-vocab|status_vocab'; then
  step '状态词表一致' node scripts/audit-status-vocabulary.mjs --check
fi

# 3) 前端门禁：只跑被改到的面
if hit '^apps/web/|^packages/shared-'; then
  step '设计令牌' node scripts/ci/check-design-tokens.cjs
  step 'i18n 文案' node scripts/ci/check-i18n-quality.cjs
  step '图标与导航路由' bash -c 'node scripts/ci/check-icons.cjs && node scripts/ci/check-nav-route.cjs'
fi

# 4) 后端结构门禁
if hit '^apps/server/|^svc/|^lib/|^tools/'; then
  step 'Axum 层序' node scripts/ci/check-axum-layer-order.cjs
  step '错误处理口径' node scripts/ci/check-error-handling.cjs
  step '静默兜底' node scripts/ci/check-silent-fallback.mjs
fi

# 5) 需要编译的部分：默认不跑，--rust / --web 显式开
if [[ $WITH_RUST -eq 1 ]]; then
  if hit '\.rs$'; then
    step 'cargo fmt' bash scripts/ci/check-cargo-fmt.sh
    # 改动 crate：取前两段目录（svc/unified-core、lib/shared-core、tools/route-graph）。
    # 包名不能拿目录名顶替——`svc/unified-core` 的包名是 `topems-unified-core`
    # （2026-12-12 preflight 用 -p unified-core 整条报「did not match any packages」）。
    # 单一来源：scripts/lib/crate-pkg.sh（读各自 Cargo.toml 的 [package] name）。
    crates="$(printf '%s\n' "$changed" | grep -E '^svc/|^lib/|^tools/|^apps/server' | awk -F/ '{print $1"/"$2}' | sort -u)"
    # shellcheck source=/dev/null
    source scripts/lib/crate-pkg.sh
    for c in $crates; do
      if crate_is_standalone_ws "$c"; then
        manifest="$(crate_manifest_path "$c")"
        step "clippy（独立 ws）$c" bash -c "cargo clippy --manifest-path '$manifest' --all-targets -- -D warnings"
      else
        pkg="$(crate_pkg_name "$c")" || pkg="${c#*/}"
        step "clippy -p $pkg" bash -c "cargo clippy -p '$pkg' --all-targets -- -D warnings"
      fi
    done
  fi
fi
if [[ $WITH_WEB -eq 1 ]] && hit '^apps/web/|^packages/'; then
  step '前端 typecheck' pnpm --filter topems-portal typecheck
fi

# 6) 合并闸门本身：改了 pr-merge / 保护自检脚本时，顺手核对 main 的保护没被放松
#    （enforce_admins=false 时 admin 能绕过红 check 直接合，2026-12-12 就是这么漏的）
if hit '^scripts/pr-merge\.sh$|^scripts/ci/check-merge-protection\.mjs$'; then
  printf '  %-46s' '分支保护（enforce_admins / required）'
  prot_out=$(node scripts/ci/check-merge-protection.mjs 2>&1)
  prot_rc=$?
  if [[ $prot_rc -eq 0 ]]; then
    echo 'PASS'
  elif [[ $prot_rc -eq 2 ]]; then
    echo 'SKIP（当前身份无 admin，读不到保护；不算绿）'
  else
    echo 'FAIL'
    printf '%s\n' "$prot_out" | tail -n 10 | sed 's/^/      /'
    FAILED+=('分支保护')
  fi
fi

echo
if [[ ${#FAILED[@]} -gt 0 ]]; then
  echo "预检未通过（${#FAILED[@]} 项）：${FAILED[*]}"
  echo "修完后重跑；不要把 --no-verify 当常规手段（见 AGENTS.md）。"
  exit 1
fi
echo "预检通过。"
