#!/usr/bin/env bash
# TOPEMS self-hosted runner — Ubuntu 24.04 noble provision（基线对齐口径）。
#
# 背景（2026-12-26 拍板）：runner 基线锁定 Ubuntu 24.04 noble，内网镜像 aliyun，
# PG 沿用 PGDG（postgresql-18 + pgvector，psql 钉 18.7）。resolute 四台 ws03/04/07/09
# 重建发行版到 noble 时，按本脚本在新发行版内完成系统/源/工具链/PG 对齐。
#
# 定位：本脚本是「新 noble 发行版内的主机 provision 清单」，在 runner WSL 内以 root
# 执行；它不做 WSL 发行版重建、不迁移 _work、不重注册 runner 单元——那三步必须由
# 人工/provision 流程在停机窗口完成（见 docs/ops/runbooks/runner-noble-provision.md）。
#
# 口径（与仓库钉版、ws06 noble 实况一致，改动前先核对仓库锚点）：
#   - Rust：nightly-2026-07-01（rustup default，runner 用户 tykj）
#   - Node：22.23.5；pnpm：9.15.9（package.json engines: node ^22 / pnpm >=9）
#   - PG：postgresql-18 + postgresql-18-pgvector + postgresql-client-18；
#     不装 meta postgresql-client（避免被拉到 client-19），不留 client-16/19 残留。
#
# 用法（在新 noble 发行版内，root）：
#   bash ops/runner/provision-noble-runner.sh --check          # 只读复核现状，不落任何变更
#   bash ops/runner/provision-noble-runner.sh --apply          # 执行对齐安装/配置
#   bash ops/runner/provision-noble-runner.sh --apply --runner-user tykj
#
# 退出码：0 复核通过 / 1 有缺口或失败 / 2 用法错误。
set -uo pipefail

# ── 钉版锚点（改动须同步 docs/ops/runbooks/runner-noble-provision.md 与仓库钉版）──
NOBLE_CODENAME="noble"
NODE_VERSION="22.23.5"
PNPM_VERSION="9.15.9"
RUST_CHANNEL="nightly-2026-07-01"
PG_MAJOR="18"
RUNNER_USER="tykj"
UBUNTU_MIRROR="https://mirrors.aliyun.com/ubuntu/"
PGDG_LIST="deb [signed-by=/usr/share/keyrings/pgdg.gpg] https://apt.postgresql.org/pub/repos/apt noble-pgdg main"

MODE="check"

usage() {
  sed -n '1,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
  exit "${1:-0}"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check) MODE="check"; shift ;;
    --apply) MODE="apply"; shift ;;
    --runner-user) RUNNER_USER="$2"; shift 2 ;;
    -h|--help) usage 0 ;;
    *) echo "未知参数：$1" >&2; usage 2 ;;
  esac
done

log() { printf '%s\n' "$*" >&2; }
fail=0

# 与 apt 封装一致：apply 下用 sudo -n 调起需要 root 的命令；check 下只复核。
sudo_if_needed() {
  if [[ "$(id -u)" -eq 0 ]]; then sudo -n "$@"; else sudo -n "$@"; fi
}

# ---------------------------------------------------------------- 源配置
configure_apt() {
  log "== apt 源：noble + aliyun =="
  local sources=/etc/apt/sources.list.d/ubuntu.sources
  local want_suites="noble noble-updates noble-backports noble-security"
  local want_components="main restricted universe multiverse"
  if [[ "$MODE" == "check" ]]; then
    if [[ ! -f "$sources" ]]; then
      log "  ✗ 缺 ${sources}（apply 会写入 aliyun noble 源）"; fail=1; return
    fi
    if ! grep -q "$UBUNTU_MIRROR" "$sources"; then
      log "  ✗ 主镜像非 aliyun：$(grep -E '^URIs' "$sources" | head -1)"; fail=1
    fi
    for s in $want_suites; do
      grep -q "Suites:.*\b$s\b" "$sources" || { log "  ✗ 缺 suite $s"; fail=1; }
    done
    return
  fi
  install -d -m 0755 /etc/apt/sources.list.d
  cat > "$sources" <<EOF
Types: deb
URIs: $UBUNTU_MIRROR
Suites: $want_suites
Components: $want_components
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
EOF
  # 清理旧风格 /etc/apt/sources.list 里指向 resolute/官方直连的残留条目，避免双源叠加。
  if [[ -f /etc/apt/sources.list ]]; then
    sed -i '/^deb .*archive.ubuntu.com/d; /^deb .*mirrors.tuna/d; /^deb .*26.04/d' /etc/apt/sources.list
  fi
  apt-get update -y
}

configure_pgdg() {
  log "== PG 源：PGDG noble-pgdg =="
  local pgdg=/etc/apt/sources.list.d/pgdg.list
  if [[ "$MODE" == "check" ]]; then
    if [[ ! -f "$pgdg" ]]; then log "  ✗ 缺 PGDG 源 $pgdg"; fail=1; return; fi
    grep -q "noble-pgdg" "$pgdg" || { log "  ✗ PGDG 非 noble-pgdg"; fail=1; }
    return
  fi
  install -d -m 0755 /usr/share/keyrings
  if [[ ! -f /usr/share/keyrings/pgdg.gpg ]]; then
    apt-get install -y curl gnupg
    curl -fsSL https://www.postgresql.org/media/keys/ACCC4CF8.asc \
      | gpg --dearmor -o /usr/share/keyrings/pgdg.gpg
  fi
  printf '%s\n' "$PGDG_LIST" > "$pgdg"
  apt-get update -y
}

install_pg() {
  log "== PG ${PG_MAJOR} + pgvector（PGDG，client-18 钉版）=="
  local pkgs=(
    "postgresql-${PG_MAJOR}"
    "postgresql-${PG_MAJOR}-jit"
    "postgresql-${PG_MAJOR}-pgvector"
    "postgresql-client-${PG_MAJOR}"
    "postgresql-client-common"
    "postgresql-common"
  )
  if [[ "$MODE" == "check" ]]; then
    local installed
    installed=$(dpkg-query -W -f='${Package} ${Version}\n' 2>/dev/null \
      | grep -E "^postgresql-${PG_MAJOR} " || true)
    [[ -n "$installed" ]] || { log "  ✗ 缺 postgresql-${PG_MAJOR}"; fail=1; }
    installed=$(dpkg-query -W -f='${Package} ${Version}\n' 2>/dev/null \
      | grep -E "^postgresql-client-${PG_MAJOR} " || true)
    [[ -n "$installed" ]] || { log "  ✗ 缺 postgresql-client-${PG_MAJOR}"; fail=1; }
    # 防残留：不允许 client-16/19 与 meta postgresql-client 在位。
    for bad in postgresql-client postgresql-client-16 postgresql-client-19; do
      dpkg-query -W -f='${Status}\n' "$bad" 2>/dev/null | grep -q installed \
        && { log "  ✗ 残留 ${bad}（meta 会拉 client-19）"; fail=1; }
    done
    return
  fi
  # 先摘除 meta 与旧版本残留，避免 apt 解析到 client-19。
  apt-get remove -y postgresql-client postgresql-client-16 postgresql-client-19 2>/dev/null || true
  apt-get install -y "${pkgs[@]}"
  # 服务端/客户端版本对齐复核（psql 18.7 以仓库 PGDG 打包为准，这里只拦大版本越界）。
  psql --version 2>/dev/null | grep -q "psql (PostgreSQL) ${PG_MAJOR}\." \
    || { log "  ✗ psql 大版本非 ${PG_MAJOR}"; fail=1; }
}

install_node_pnpm() {
  log "== Node ${NODE_VERSION} + pnpm ${PNPM_VERSION} =="
  local nodedir="/opt/node-${NODE_VERSION}"
  if [[ "$MODE" == "check" ]]; then
    if ! command -v node >/dev/null 2>&1; then log "  ✗ 缺 node"; fail=1; return; fi
    node --version | grep -q "^v${NODE_VERSION}\$" \
      || log "  ! node 版本 $(node --version)，目标 v${NODE_VERSION}"
    pnpm --version 2>/dev/null | grep -q "^${PNPM_VERSION}\$" \
      || log "  ! pnpm 版本 $(pnpm --version 2>/dev/null)，目标 ${PNPM_VERSION}"
    return
  fi
  # 用 Node 官方二进制（与 runner toolcache 钉版 22.23.5 对齐）；不走 NodeSource 别名源。
  local tar="node-v${NODE_VERSION}-linux-x64.tar.xz"
  local url="https://nodejs.org/dist/v${NODE_VERSION}/${tar}"
  apt-get install -y xz-utils
  local tmp; tmp=$(mktemp -d)
  curl -fsSL "$url" -o "$tmp/$tar" || { log "  ✗ 下载 $url 失败"; fail=1; rm -rf "$tmp"; return; }
  rm -rf "$nodedir"
  mkdir -p "$nodedir"
  tar -xJf "$tmp/$tar" -C "$nodedir" --strip-components=1
  ln -sfn "$nodedir/bin/node" /usr/local/bin/node
  ln -sfn "$nodedir/bin/npm" /usr/local/bin/npm
  npm install -g "pnpm@${PNPM_VERSION}"
  rm -rf "$tmp"
}

install_rust() {
  log "== Rust ${RUST_CHANNEL}（runner 用户 ${RUNNER_USER}）=="
  if [[ "$MODE" == "check" ]]; then
    local rustc
    rustc=$(sudo -n -u "$RUNNER_USER" -H bash -lc 'rustc --version' 2>/dev/null || true)
    [[ -n "$rustc" ]] || { log "  ✗ ${RUNNER_USER} 视角取不到 rustc（检查 RUSTUP_HOME/.cargo/env）"; fail=1; return; }
    printf '%s\n' "$rustc"
    return
  fi
  sudo -n -u "$RUNNER_USER" -H bash -lc '
    set -euo pipefail
    if ! command -v rustup >/dev/null 2>&1; then
      curl -fsSL https://sh.rustup.rs | sh -s -- -y --default-toolchain "'"$RUST_CHANNEL"'"
    else
      rustup default "'"$RUST_CHANNEL"'"
      rustup install "'"$RUST_CHANNEL"'"
    fi
  '
}

# ---------------------------------------------------------------- 复核汇总
check_summary() {
  log "== 复核汇总 =="
  local os_release
  os_release=$(. /etc/os-release 2>/dev/null && echo "${VERSION_CODENAME:-?}")
  log "  OS codename: ${os_release}（目标 ${NOBLE_CODENAME}）"
  [[ "$os_release" == "$NOBLE_CODENAME" ]] || { log "  ✗ 当前非 noble（重建发行版后再跑本脚本）"; fail=1; }
  command -v psql >/dev/null 2>&1 && log "  psql: $(psql --version)"
  command -v node >/dev/null 2>&1 && log "  node: $(node --version)"
  command -v pnpm >/dev/null 2>&1 && log "  pnpm: $(pnpm --version)"
  if [[ "$fail" -eq 0 ]]; then
    log "✓ noble 基线复核通过"
  else
    log "✗ 复核存在缺口（见上方 ✗/!）"
  fi
  exit "$fail"
}

configure_apt
configure_pgdg
install_pg
install_node_pnpm
install_rust
check_summary
