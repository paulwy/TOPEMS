#!/usr/bin/env bash
# =============================================================================
# IM 实时通道端到端联调栈：communication(8084) + unified-core(8000)
#
# 仅作用于本机 scratch 库 topems_im_test；不改动 .env，连接/密钥由本脚本进程
# 环境注入（dotenv 不覆盖已有进程 env）。
#
# 用法：
#   ./scripts/dev/im-e2e/start-im-e2e.sh up      # 起双服务 + 健康校验
#   ./scripts/dev/im-e2e/start-im-e2e.sh stop    # 停双服务
#   ./scripts/dev/im-e2e/start-im-e2e.sh status  # 查看端口/进程
# =============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$(dirname "$(dirname "$SCRIPT_DIR")")")"
cd "$PROJECT_ROOT"

COMM_PORT="${COMMUNICATION_PORT:-8084}"
CORE_PORT="${CORE_PORT:-8000}"
DB_NAME="${DB_NAME:-topems_im_test}"
DB_DSN="${DATABASE_URL:-postgres:///${DB_NAME}?host=/tmp&user=xingzhai}"
# 联调内部共享密钥（core 回调 communication 内部成员校验端点用），两边必须一致。
INTERNAL_TOKEN="${INTERNAL_API_TOKEN:-topems-im-e2e-internal-token-0001-32chars}"
COMM_URL="http://localhost:${COMM_PORT}"
CORE_URL="http://localhost:${CORE_PORT}"
LOG_DIR="${LOG_DIR:-/tmp}"
COMM_LOG="${LOG_DIR}/topems-im-e2e-communication.log"
CORE_LOG="${LOG_DIR}/topems-im-e2e-core.log"

info() { echo -e "\033[0;36m[im-e2e]\033[0m $*"; }
ok()   { echo -e "\033[0;32m[✓]\033[0m $*"; }
warn() { echo -e "\033[0;33m[!]\033[0m $*"; }
die()  { echo -e "\033[0;31m[✗]\033[0m $*" >&2; exit 1; }

check_port() { lsof -Pi ":$1" -sTCP:LISTEN -t >/dev/null 2>&1; }

wait_health() {
  local url="$1" tries="${2:-60}"
  info "等待 ${url}/health ..."
  for ((i = 1; i <= tries; i++)); do
    if curl -sf "${url}/health" >/dev/null 2>&1; then
      ok "${url} 健康（${i}/${tries}）"
      return 0
    fi
    sleep 2
  done
  die "${url} 未就绪。日志：${COMM_LOG} / ${CORE_LOG}"
}

export DATABASE_URL="$DB_DSN"
export INTERNAL_API_TOKEN="$INTERNAL_TOKEN"
# core 回调 communication 内部端点（覆盖 .env 错指的 8099）。
export COMMUNICATION_SERVICE_URL="$COMM_URL"
export CORE_URL="$CORE_URL"
export REDIS_URL="${REDIS_URL:-redis://localhost:6379}"
export SQLX_OFFLINE=true
export TOPEMS_RLS_CTX=1

up() {
  if check_port "$COMM_PORT"; then ok "communication :${COMM_PORT} 已在运行"; else
    [ -x target/debug/topems-communication ] || die "缺少 target/debug/topems-communication，先 cargo build"
    info "启动 communication :${COMM_PORT}（日志 ${COMM_LOG}）"
    nohup ./target/debug/topems-communication >"${COMM_LOG}" 2>&1 &
  fi
  if check_port "$CORE_PORT"; then ok "core :${CORE_PORT} 已在运行"; else
    [ -x target/debug/topems-unified-core ] || die "缺少 target/debug/topems-unified-core，先 cargo build"
    info "启动 unified-core :${CORE_PORT}（日志 ${CORE_LOG}）"
    nohup ./target/debug/topems-unified-core >"${CORE_LOG}" 2>&1 &
  fi
  wait_health "$COMM_URL" 90
  wait_health "$CORE_URL" 90
  ok "联调栈就绪：communication=${COMM_URL} core=${CORE_URL}"
  info "内部密钥 INTERNAL_API_TOKEN 已注入（两服务一致）"
}

stop() {
  for p in "$COMM_PORT" "$CORE_PORT"; do
    if check_port "$p"; then
      local pid; pid="$(lsof -Pi ":$p" -sTCP:LISTEN -t | head -1)"
      info "停止 :${p} PID=${pid}"; kill "${pid}" 2>/dev/null || true
    else
      info ":${p} 未运行"
    fi
  done
}

status() {
  for p in "$COMM_PORT" "$CORE_PORT"; do
    if check_port "$p"; then ok ":${p} LISTEN (PID $(lsof -Pi ":$p" -sTCP:LISTEN -t | head -1))"; else warn ":${p} 未监听"; fi
  done
}

case "${1:-up}" in
  up) up ;;
  stop) stop ;;
  status) status ;;
  *) die "未知命令: $1（up|stop|status）" ;;
esac
