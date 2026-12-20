#!/usr/bin/env bash
# launch-dev-with-keychain.sh — dev 单元的密钥注入垫片（仓库权威源；部署时复制到 ~/topems/bin/）
#
# 为什么要单独一份：scripts/deploy/launch-with-keychain.sh 只认单一前缀
# （TOPEMS_KEYCHAIN_PREFIX），dev 需要 DATABASE_URL / MIGRATE_URL 指向 topems_dev，
# 其余密钥（JWT、加密、SMTP、内部 token）与生产共用。改生产脚本会碰共享路径，故在 dev 侧做映射。
#
# 约定：
#   DSN      → topems-dev-database-url / topems-dev-migrate-url（库名为 topems_dev）
#   其他密钥 → topems-<变量名小写短横线>，与生产同一份
#   取值顺序 → System 钥匙串优先，回退登录钥匙串（与生产垫片一致）
#   环境里已有值不覆盖
#
# 注意：本脚本只做注入，不打印任何密钥值；dev plist 不应内联这些键（见
# docs/ops/runbooks/secret-rotation.md 第 6 节）。

set -uo pipefail

inject() {
  local key="$1" svc="$2" kc value=""
  [ -n "${!key:-}" ] && return 0
  for kc in /Library/Keychains/System.keychain ""; do
    if value="$(security find-generic-password -s "$svc" -w ${kc:+"$kc"} 2>/dev/null)" && [ -n "$value" ]; then
      break
    fi
    value=""
  done
  if [ -n "$value" ]; then
    export "${key}=${value}"
    echo "[dev-keychain] 已注入 ${key}（来源 ${svc}）"
  else
    echo "[dev-keychain] 未取到 ${svc}，跳过 ${key}"
  fi
  unset value
}

# dev 专属 DSN
inject DATABASE_URL topems-dev-database-url
inject MIGRATE_URL topems-dev-migrate-url

# 与生产共用的其他密钥
for key in JWT_SECRET JWT_REFRESH_SECRET ENCRYPTION_KEY ENCRYPTION_MASTER_KEY SMTP_PASSWORD INTERNAL_API_TOKEN; do
  inject "$key" "topems-$(printf '%s' "$key" | tr '[:upper:]_' '[:lower:]-')"
done

if [ "$#" -eq 0 ]; then
  echo "用法: $0 <command> [args...]" >&2
  exit 64
fi

exec "$@"
