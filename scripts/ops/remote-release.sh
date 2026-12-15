#!/bin/bash
# =====================================================================
# remote-release.sh — air → xingzhai 受限发布通道（forced-command）
# =====================================================================
# 设计：
#   - 仅由 ~/.ssh/authorized_keys 中带 command= 限制的专用部署密钥调用；
#     客户端原始命令放在 SSH_ORIGINAL_COMMAND，本脚本只接受白名单子命令，
#     不使用 eval，任何额外参数/未知命令一律拒绝。
#   - 上传走 stdin 管道（不开放 scp/sftp），落盘到 releases/ 并做 sha256 校验；
#   - 安装复用唯一入口 scripts/release/install-release.sh（自带发布锁、
#     sha256、探针、失败自动回滚、RELEASES/ledger 记录），本脚本不重复加锁。
#
# 支持的命令（SSH_ORIGINAL_COMMAND 或本地参数）：
#   ping                                   连通性/身份自检
#   status                                 只读：当前二进制/账本/锁/web 指针
#   upload --name <pkg.tar.gz> [--sha256 h] 从 stdin 接收包到 releases/
#   install --pkg <pkg.tar.gz> [--dry-run]  安装 releases/ 下已上传的包
#
# 日志：logs/remote-release.log（时间/来源 IP/命令/结果）。
# 退出码：0 成功；2 参数/校验错误；3 锁或安装失败（透传 install-release）。
# =====================================================================
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RELEASES="$REPO/releases"
LOG="$REPO/logs/remote-release.log"
BIN_SHA="$REPO/bin/topems-server.sha256"
LEDGER="$REPO/ops/release-ledger.jsonl"
LOCK="$REPO/scripts/release/release-lock.sh"
INSTALL="$REPO/scripts/release/install-release.sh"

mkdir -p "$(dirname "$LOG")" "$RELEASES"

RAW_CMD="${SSH_ORIGINAL_COMMAND:-$*}"

log() {
  local rc="$1"; shift
  {
    printf '%s rc=%s src=%s cmd=' "$(date '+%F %T')" "$rc" \
      "${SSH_CLIENT:-local}"
    printf '%s' "$*"
    printf '\n'
  } >> "$LOG" 2>/dev/null || true
}

die() {
  echo "ERROR: $*" >&2
  log 2 "rejected: ${RAW_CMD} :: $*"
  exit 2
}

# 仅允许标准发布包文件名：topems-server-<sha/时间等>.tar.gz
valid_name() {
  [[ "$1" =~ ^topems-server-[A-Za-z0-9._-]+\.tar\.gz$ ]]
}
valid_sha() {
  [[ "$1" =~ ^[0-9a-f]{64}$ ]]
}

# 取命令数组：forced-command 时解析 SSH_ORIGINAL_COMMAND；本地调用用 "$@"
if [ "${#@}" -gt 0 ]; then
  ARGV=("$@")
elif [ -n "${SSH_ORIGINAL_COMMAND:-}" ]; then
  # shellcheck disable=SC2206 # 白名单分词，且后续逐 token 校验，不做 eval
  ARGV=($SSH_ORIGINAL_COMMAND)
else
  die "空命令（forced-command 拒绝交互式 shell）"
fi

[ "${#ARGV[@]}" -ge 1 ] || die "缺少子命令"
SUB="${ARGV[0]}"
REST=("${ARGV[@]:1}")

# 解析 --name/--pkg/--sha256/--dry-run，拒绝未知 flag 与多余位置参数
NAME=""; SHA=""; DRY=0
i=0
while [ "$i" -lt "${#REST[@]}" ]; do
  a="${REST[$i]}"
  case "$a" in
    --name|--pkg)
      [ "$i" -lt "$(( ${#REST[@]} - 1 ))" ] || die "$a 缺少值"
      NAME="${REST[$((i+1))]}"
      i=$((i+2)) ;;
    --name=*|--pkg=*)
      NAME="${a#*=}"; i=$((i+1)) ;;
    --sha256)
      [ "$i" -lt "$(( ${#REST[@]} - 1 ))" ] || die "--sha256 缺少值"
      SHA="${REST[$((i+1))]}"
      i=$((i+2)) ;;
    --sha256=*)
      SHA="${a#*=}"; i=$((i+1)) ;;
    --dry-run) DRY=1; i=$((i+1)) ;;
    *) die "未知参数: $a" ;;
  esac
done

case "$SUB" in
  ping)
    echo "pong host=$(hostname -s) repo=$REPO time=$(date '+%F %T')"
    log 0 "ping"
    exit 0
    ;;

  status)
    echo "== remote-release status =="
    echo "host=$(hostname -s) time=$(date '+%F %T')"
    if [ -f "$BIN_SHA" ]; then
      echo "bin_sha256: $(awk '{print $1}' "$BIN_SHA")"
    else
      echo "bin_sha256: <missing>"
    fi
    if [ -f "$LEDGER" ]; then
      echo "last_ledger: $(tail -1 "$LEDGER" 2>/dev/null || true)"
    fi
    if [ -x "$LOCK" ]; then
      bash "$LOCK" status 2>&1 | sed 's/^/lock: /' || true
    fi
    echo "web_current: $(readlink "$REPO/dist/current" 2>/dev/null || echo '<none>')"
    log 0 "status"
    exit 0
    ;;

  upload)
    [ -n "$NAME" ] || die "upload 需要 --name"
    valid_name "$NAME" || die "非法包名: $NAME"
    if [ -n "$SHA" ]; then valid_sha "$SHA" || die "sha256 必须是 64 位十六进制"; fi
    dest="$RELEASES/$NAME"
    tmp="$RELEASES/.upload-$$.$(date +%s).tmp"
    trap 'rm -f "$tmp"' EXIT
    # stdin 落盘（二进制安全）
    cat > "$tmp"
    [ -s "$tmp" ] || die "上传内容为空"
    if [ -n "$SHA" ]; then
      actual="$(shasum -a 256 "$tmp" | awk '{print $1}')"
      if [ "$actual" != "$SHA" ]; then
        rm -f "$tmp"
        die "sha256 不匹配：期望 $SHA 实际 $actual"
      fi
    fi
    mv -f "$tmp" "$dest"
    trap - EXIT
    # 同步写入 .sha256（若客户端未提供则按实际计算），供 install-release 校验
    if [ -n "$SHA" ]; then
      printf '%s  %s\n' "$SHA" "$NAME" > "$dest.sha256"
    else
      shasum -a 256 "$dest" | awk -v n="$NAME" '{print $1"  "n}' > "$dest.sha256"
    fi
    echo "uploaded: $dest ($(du -h "$dest" | cut -f1))"
    log 0 "upload $NAME sha=${SHA:-auto}"
    exit 0
    ;;

  install)
    [ -n "$NAME" ] || die "install 需要 --pkg"
    valid_name "$NAME" || die "非法包名: $NAME"
    pkg="$RELEASES/$NAME"
    [ -f "$pkg" ] || die "包不存在: ${pkg}（请先 upload）"
    [ -f "$pkg.sha256" ] || die "缺少 $pkg.sha256，拒绝安装"
    if [ "$DRY" -eq 1 ]; then
      echo "[dry-run] 将执行: bash $INSTALL $pkg"
      echo "[dry-run] sha256: $(awk '{print $1}' "$pkg.sha256")"
      log 0 "install --dry-run $NAME"
      exit 0
    fi
    [ -x "$INSTALL" ] || die "安装脚本不可执行: $INSTALL"
    log 0 "install start $NAME"
    set +e
    bash "$INSTALL" "$pkg"
    rc=$?
    set -e
    if [ "$rc" -eq 0 ]; then
      log 0 "install ok $NAME"
    else
      log "$rc" "install FAILED $NAME"
    fi
    exit "$rc"
    ;;

  *)
    die "未知子命令: ${SUB}（允许 ping/status/upload/install）"
    ;;
esac
