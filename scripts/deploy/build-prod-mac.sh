#!/usr/bin/env bash
# build-prod-mac.sh — 生产 Mac 上构建 / 发布 topems-server 的固定姿势
#
# 为什么需要这个脚本（2026-11-26 两次踩坑）：
#   1) 非交互 ssh / launchd 的 PATH 不含 /opt/homebrew/bin，构建会报
#      "Could not find `protoc`"（etcd-client 的 build script 需要 protoc）。
#   2) ~/.cargo/config.toml 里 [profile.release] strip = true 会连带 strip 掉
#      proc-macro 的 dylib，产出无法加载的 rlib，报
#      "can't find crate for `zeroize_derive` / `serde_derive`"
#      （rustc 1.95 + macOS 26/27 已知问题，项目 Cargo.toml 已声明 release strip="none"，
#       但全局配置在某些路径下仍会生效，故用环境变量强制覆盖）。
#
# 用法：
#   ./scripts/deploy/build-prod-mac.sh build           只编译，不换二进制
#   ./scripts/deploy/build-prod-mac.sh deploy          编译 + 备份 + 换 bin + 重启 + 校验
#   ./scripts/deploy/build-prod-mac.sh rollback        用最近一次备份回滚并重启
#   ./scripts/deploy/build-prod-mac.sh verify          只做健康/登录校验
#
# 环境变量：
#   TOPEMS_BIN      二进制落点（默认 <repo>/bin/topems-server）
#   SERVER_PORT     探活端口（默认 8099）
#   HEALTH_PATH     健康检查路径（默认 /api/server/health）
#   LOGIN_PATH      登录路径（默认 /api/core/iam/auth/login）
#   PROBE_USER      登录探活用户名（默认 admin）
#   PROBE_PASSWORD  登录探活口令（不给则跳过登录校验）
#   LAUNCH_LABEL    launchd 标签（默认 com.topems.server）

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="${TOPEMS_BIN:-$ROOT/bin/topems-server}"
SERVER_PORT="${SERVER_PORT:-8099}"
HEALTH_PATH="${HEALTH_PATH:-/api/server/health}"
LOGIN_PATH="${LOGIN_PATH:-/api/core/iam/auth/login}"
PROBE_USER="${PROBE_USER:-admin}"
PROBE_PASSWORD="${PROBE_PASSWORD:-}"
LAUNCH_LABEL="${LAUNCH_LABEL:-com.topems.server}"

log() { printf '[build-prod] %s\n' "$*"; }
die() { printf '❌ [build-prod] %s\n' "$*" >&2; exit 1; }

# 构建环境：把 brew 与 cargo 目录补进 PATH（非交互 ssh 下两者都可能缺）
prepare_env() {
  local extra="/opt/homebrew/bin:/usr/local/bin:${HOME}/.cargo/bin"
  PATH="${extra}:${PATH}"; export PATH
  if command -v protoc >/dev/null 2>&1; then
    PROTOC="$(command -v protoc)"; export PROTOC
  else
    log "警告：未找到 protoc，若构建含 etcd-client 会失败（brew install protobuf）"
  fi
  # 强制关闭 release strip：避免 proc-macro dylib 被 strip 后无法加载
  CARGO_PROFILE_RELEASE_STRIP=none; export CARGO_PROFILE_RELEASE_STRIP
  CARGO_INCREMENTAL=0; export CARGO_INCREMENTAL
}

check_tools() {
  command -v cargo >/dev/null 2>&1 || die "未找到 cargo"
  command -v curl >/dev/null 2>&1 || die "未找到 curl"
}

# 已知失败签名：proc-macro dylib 损坏（rustc + macOS 26/27 + strip）
#   "can't find crate for `xxx_derive`"、"mis-aligned LINKEDIT string pool"
# 处理：把报错的 derive crate 清掉重编，再重试一次（大 workspace 并行编 proc-macro 时偶发）。
PROC_MACRO_BAD_SIG='can.t find crate for|mis-aligned LINKEDIT'

do_build() {
  check_tools
  # 与 build-release.sh 共用 $ROOT/target（CARGO_TARGET_DIR_SHARED），必须共用同一把串行锁，
  # 否则两条链路同时 cargo build --release 会争用同一份 release 产物。
  LOCK="$ROOT/target/.release.lock.d"
  mkdir -p "$ROOT/target"
  if ! mkdir "$LOCK" 2>/dev/null; then
    lock_age=$(( $(date +%s) - $(stat -f %m "$LOCK" 2>/dev/null || echo 0) ))
    if [ "${lock_age}" -gt 10800 ]; then
      log "回收陈旧锁（${lock_age}s）"
      rmdir "$LOCK" 2>/dev/null || true
      mkdir "$LOCK" 2>/dev/null || die "无法获取 release 锁 ${LOCK}"
    else
      die "另一构建正持有 release 锁 ${LOCK}（已 ${lock_age}s），稍后重试"
    fi
  fi
  trap 'rmdir "$LOCK" 2>/dev/null || true' EXIT
  prepare_env
  local log_file="$ROOT/target/topems-release-build.log"
  mkdir -p "$(dirname "$log_file")"
  log "构建 topems-server（release，strip 已强制 none）"
  log "protoc=${PROTOC:-未设置} cargo=$(command -v cargo)"
  log "构建日志：$log_file"

  if ! ( cd "$ROOT" && cargo build --release -p topems-server 2>&1 | tee "$log_file" ); then
    if grep -qE "$PROC_MACRO_BAD_SIG" "$log_file"; then
      local bad
      bad="$(grep -oE "can.?t find crate for \`[a-z0-9_]+\`" "$log_file" | grep -oE "\`[a-z0-9_]+\`" | tr -d '`' | sort -u)"
      [ -n "$bad" ] || bad="zeroize_derive"
      log "命中 proc-macro dylib 损坏签名，清理并重试：${bad//$'\n'/ }"
      local pkg
      for pkg in $bad; do
        ( cd "$ROOT" && cargo clean --release -p "$pkg" >/dev/null 2>&1 || true )
      done
      ( cd "$ROOT" && cargo clean --release -p topems-server >/dev/null 2>&1 || true )
      ( cd "$ROOT" && cargo build --release -p topems-server 2>&1 | tee -a "$log_file" ) || die "重试仍失败，见 $log_file"
    else
      die "构建失败，见 $log_file"
    fi
  fi

  [ -x "$ROOT/target/release/topems-server" ] || die "构建产物不存在"
  log "构建完成：$(stat -f '%z bytes' "$ROOT/target/release/topems-server")"
}

do_verify() {
  local health login
  health="$(curl -s -o /dev/null -m 8 -w '%{http_code}' "http://127.0.0.1:${SERVER_PORT}${HEALTH_PATH}" || true)"
  log "health ${HEALTH_PATH} → ${health}"
  [ "$health" = "200" ] || die "健康检查失败（HTTP ${health}）"
  if [ -n "$PROBE_PASSWORD" ]; then
    login="$(curl -s -o /dev/null -m 10 -w '%{http_code}' -X POST \
      "http://127.0.0.1:${SERVER_PORT}${LOGIN_PATH}" \
      -H 'Content-Type: application/json' \
      -d "{\"username\":\"${PROBE_USER}\",\"password\":\"${PROBE_PASSWORD}\"}" || true)"
    log "login ${PROBE_USER} → ${login}"
    [ "$login" = "200" ] || die "登录校验失败（HTTP ${login}）"
  else
    log "未提供 PROBE_PASSWORD，跳过登录校验"
  fi
}

do_restart() {
  local uid
  uid="$(id -u)"
  log "重启 launchd：${LAUNCH_LABEL}"
  launchctl kickstart -k "gui/${uid}/${LAUNCH_LABEL}" || die "launchctl kickstart 失败"
  for _ in $(seq 1 30); do
    if curl -s -o /dev/null -m 3 "http://127.0.0.1:${SERVER_PORT}${HEALTH_PATH}"; then
      return 0
    fi
    sleep 1
  done
  die "重启后 30s 内端口未就绪"
}

# 发布前拦一道：磁盘上存在「账本里没有」的迁移，说明这批代码引用的表/列还没建。
# 2026-12-02 实测：新二进制带了 scm 六个看板，prod 账本停在 ...065，六个迁移 066-071
# 未应用，发布后 10 个端点报 relation/column does not exist 全 500 —— deploy 只换
# 二进制、不跑迁移，这个耦合只能在这里显式拦。确需「代码先行」时用
# ALLOW_PENDING_MIGRATIONS=1 显式跳过（会打印警告，责任在发布人）。
do_check_pending_migrations() {
  [ "${ALLOW_PENDING_MIGRATIONS:-}" = "1" ] && { log "警告：已设置 ALLOW_PENDING_MIGRATIONS=1，跳过迁移落差检查"; return 0; }
  local db="${DEPLOY_DB:-topems_prod}" max disk_pending
  max="$(PGHOST="${PGHOST:-/tmp}" PGUSER="${PGUSER:-$(id -un)}" psql -d "$db" -Atc \
          "select coalesce(max(version),0) from public._sqlx_migrations where success" 2>/dev/null || true)"
  [ -z "$max" ] && { log "警告：读不到 ${db} 的迁移账本，跳过落差检查"; return 0; }
  disk_pending="$(ls "$ROOT/database/migrations/"*.sql 2>/dev/null \
    | sed -E 's#.*/([0-9]{14})_.*#\1#' | awk -v m="$max" '$1+0 > m+0' | sort | head -20)"
  if [ -n "$disk_pending" ]; then
    log "拒绝发布：${db} 账本 max=${max}，磁盘上还有未应用的迁移："
    printf '  %s\n' $disk_pending
    die "请先执行：PGHOST=/tmp PGUSER=$(id -un) bash scripts/migration/apply-forward.sh --db $db --prod --anchor $max --only $(echo $disk_pending | tr ' ' ',')"
  fi
  log "迁移账本一致：max=${max}，无未应用迁移"
}

do_deploy_legacy() {
  do_build
  do_check_pending_migrations
  [ -f "$BIN" ] || die "现有二进制不存在：${BIN}（首次部署请手动放置）"
  local stamp bak
  stamp="$(date +%Y%m%d-%H%M)"
  bak="${BIN}.bak-${stamp}"
  cp -p "$BIN" "$bak"
  log "已备份旧二进制：${bak}"
  install -m 755 "$ROOT/target/release/topems-server" "$BIN"
  log "已替换二进制：$(stat -f '%z bytes' "$BIN")"
  # 用子 shell 包住：do_restart / do_verify 内部用 die（= exit）报错，直接调用
  # 会让整个脚本退出，`||` 分支永远走不到 —— 2026-12-02 实测：新二进制启动
  # panic（路由冲突），30s 端口未就绪，脚本直接 die，既没回滚也没有后续提示，
  # 服务就这么停在半死状态。子 shell 把 exit 变成可捕获的返回码，回滚才生效。
  if ! ( do_restart && do_verify ); then
    log "发布后校验失败，自动回滚"
    cp -p "$bak" "$BIN"
    do_restart || log "回滚后重启仍失败，需人工介入"
    die "发布失败，已回滚到 ${bak}"
  fi
  # 收尾：把新对象的库权限补给应用角色（迁移由超管执行，新表属主不是 topems_owner）
  local grant="$ROOT/scripts/migration/grant-app-role.sh"
  if [ -f "$grant" ]; then
    log "补齐应用角色权限"
    bash "$grant" 2>&1 | tail -3 | sed 's/^/[build-prod]   /' || log "权限补齐跳过（不影响发布）"
  fi

  # 收尾：清理 Redis Streams 里的历史僵尸消费者（旧二进制带 UUID 命名留下的）。
  # 每轮发布都清一次，代价可忽略（全量扫一遍 ~1s），失败不影响发布结果。
  local prune="$ROOT/scripts/dev/prune-stale-redis-consumers.sh"
  if [ -x "$prune" ] || [ -f "$prune" ]; then
    log "清理 Redis 僵尸消费者"
    bash "$prune" --yes 2>&1 | tail -3 | sed 's/^/[build-prod]   /' || log "消费者清理跳过（不影响发布）"
  fi
  # 发布账本：记录"哪一份二进制真的在跑"（与 install-release.sh 同一账本）
  /usr/bin/python3 - "$ROOT/ops/release-ledger.jsonl" "$BIN" "$(cd "$ROOT" && git rev-parse --short HEAD 2>/dev/null || echo UNKNOWN)" "${BIN}.${stamp}.nopkg" <<'PY' || log "账本写入跳过"
import hashlib, json, sys, datetime, os
path, binp, commit, pkg = sys.argv[1:5]
h = hashlib.sha256(open(binp, "rb").read()).hexdigest()
os.makedirs(os.path.dirname(path), exist_ok=True)
rec = {"installed_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
       "bin_sha256": h, "size": os.path.getsize(binp), "commit": commit,
       "pkg": None, "via": "build-prod-mac.sh"}
open(path, "a", encoding="utf-8").write(json.dumps(rec, ensure_ascii=False) + "\n")
PY
  log "发布完成"
}

# 清理构建缓存（服务跑的是 bin/，清 target 不影响在线进程）
#
#   clean            清 dev 缓存（target/debug + target/tmp）； release 缓存保留，下次增量构建仍快
#   clean --release  连 release 缓存一起清（彻底回收磁盘，代价是下次构建从头编译 ~15min）
#   clean --backups N 只保留最近 N 个 bin 备份（默认保留 3 个，N=0 表示全清）
do_clean() {
  local also_release=0 keep_backups=3 mode=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --release) also_release=1; shift ;;
      --backups) mode="backups"; keep_backups="${2:-3}"; shift 2 ;;
      *) die "clean 未知参数：$1" ;;
    esac
  done

  local target="$ROOT/target" before after
  before="$(df -k "$ROOT" | awk 'NR==2 {print $4}')"

  if [ "$mode" = "backups" ]; then
    local dir list count i=0
    dir="${BIN%/*}"
    list="$(find "$dir" -maxdepth 1 -name "$(basename "$BIN").bak-*" -type f -print0 2>/dev/null \
      | xargs -0 stat -f '%m %N' 2>/dev/null | sort -rn | cut -d' ' -f2-)"
    count="$(printf '%s\n' "$list" | grep -c . || true)"
    for f in $list; do
      i=$((i+1))
      if [ "$i" -gt "$keep_backups" ]; then
        rm -f "$f"; log "删除旧备份：$f"
      fi
    done
    log "备份共 ${count} 个，保留最近 ${keep_backups} 个"
    return 0
  fi

  if [ -d "$target/debug" ]; then
    log "清理 $target/debug"
    rm -rf "$target/debug"
  fi
  [ -d "$target/tmp" ] && { log "清理 $target/tmp"; rm -rf "$target/tmp"; }

  if [ "$also_release" -eq 1 ] && [ -d "$target/release" ]; then
    log "清理 $target/release（下次构建将从头编译）"
    rm -rf "$target/release"
  fi

  after="$(df -k "$ROOT" | awk 'NR==2 {print $4}')"
  log "可用空间：$((before/1024)) MB → $((after/1024)) MB（释放 $(((after-before)/1024)) MB）"
  if [ "$also_release" -eq 0 ] && [ -d "$target/release" ]; then
    log "release 缓存已保留（彻底回收请用 clean --release）"
  fi
  log "在线服务未受影响（运行的是 ${BIN}）"
}

do_rollback_legacy() {
  local latest
  latest="$(find "${BIN%/*}" -maxdepth 1 -name "$(basename "$BIN").bak-*" -type f -print0 2>/dev/null \
    | xargs -0 stat -f '%m %N' 2>/dev/null | sort -rn | head -1 | cut -d' ' -f2- || true)"
  [ -n "$latest" ] || die "没有可用备份"
  install -m 755 "$latest" "$BIN"
  log "已回滚到：${latest}"
  do_restart
  do_verify
}

do_deploy() {
  cat >&2 <<'MSG'
[拒绝] deploy 已停用（2026-12-04）。发布走正式链路：
  cd /Users/xingzhai/topems
  ./scripts/release/build-release.sh
  ./scripts/release/install-release.sh releases/topems-server-<sha>-<ts>.tar.gz
原因：本命令拿当前工作区（可能是任意特性分支）编到 topems/target/release 并直接换 bin，
不校验 commit、不写 RELEASES.md，还与 build-release.sh 的构建树混用同一 target。
2026-11-30~12-04 因此产生 77 次无追溯 bak，含 12-04 02:34 那版 UNKNOWN。
MSG
  exit 3
}

do_rollback() {
  cat >&2 <<'MSG'
[拒绝] rollback 已停用（2026-12-04）。正式回滚：
  cd /Users/xingzhai/topems
  cp bin/topems-server.prev bin/topems-server
  launchctl kickstart -k gui/$(id -u)/com.topems.server
MSG
  exit 3
}

case "${1:-}" in
  build) do_build ;;
  deploy) do_deploy ;;
  rollback) do_rollback ;;
  verify) do_verify ;;
  clean) do_clean "${@:2}" ;;
  *) die "用法: $0 {build|deploy|rollback|verify|clean [--release] [--backups N]}" ;;
esac
