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
#   upload --name <pkg.tar.gz> [--sha256 h] [--size N] 从 stdin 接收包到 releases/
#     --size N  客户端声明的字节数（可选，用于落盘前预检）；服务端另有流式硬上限，
#               即使客户端不声明也不会写超。容量策略见 REMOTE_RELEASE_MAX_BYTES /
#               REMOTE_RELEASE_RESERVE_BYTES（默认单包 2GiB、卷上保留 1GiB）。
#               未声明 --size（或声明 0）时，流式上限取 min(单包上限, 可用-保留)，
#               避免卷上只剩“保留+少量空间”时把预留余量吃穿。
#     并发上传由独立的 releases/.upload.lock 串行化（复用 release-lock.sh 的陈旧回收），
#               使“余量检查→落盘”相对其它上传原子；上传不占用 install 的全局发布锁。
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

# 上传容量策略（可用环境变量覆盖）。releases/ 与生产库 dump/日志同卷，
# 必须限制单包大小并保留余量，防止坏包把数据卷写满（hbtykj 评审阻断）。
MAX_BYTES="${REMOTE_RELEASE_MAX_BYTES:-$((2*1024*1024*1024))}"
RESERVE_BYTES="${REMOTE_RELEASE_RESERVE_BYTES:-$((1*1024*1024*1024))}"

# 上传串行锁（独立于 install 的 ~/.topems-release.lock，避免长上传阻塞安装）。
UPLOAD_LOCK_DIR="$RELEASES/.upload.lock"
# 慢链路/大包可能超过 release-lock 默认 60min TTL；上传锁放宽到 180min，避免
# “进程仍存活但超过 TTL”被误判陈旧而抢走正在进行的上传（可用环境变量覆盖）。
UPLOAD_LOCK_TTL_MIN="${TOPEMS_UPLOAD_LOCK_TTL_MIN:-180}"

mkdir -p "$(dirname "$LOG")" "$RELEASES"

# sha256：macOS 用 shasum，Linux 通常是 sha256sum；输出统一为 <hash>  <file>。
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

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
NAME=""; SHA=""; SIZE=""; DRY=0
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
    --size)
      [ "$i" -lt "$(( ${#REST[@]} - 1 ))" ] || die "--size 缺少值"
      SIZE="${REST[$((i+1))]}"
      i=$((i+2)) ;;
    --size=*)
      SIZE="${a#*=}"; i=$((i+1)) ;;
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
    # 生产进程自报的构建号（2026-12-19 新增）：账本里的 commit 是「air 认为它打了什么」，
    # 这一行才是「进程实际在跑什么」。老二进制没有 build 字段时显示 <absent>，
    # 与「装着装着被覆盖」区分开：absent 说明版本太老，不该和「报了别的提交」混为一谈。
    echo "runtime_build: $(curl -sk --max-time 5 https://localhost/api/info 2>/dev/null \
      | /usr/bin/python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    print("<unreachable>")
    raise SystemExit(0)
b = d.get("build") or {}
sha = b.get("sha") or ""
if not sha:
    print("<absent>")
else:
    print("%s ref=%s built_at=%s dirty=%s" % (
        sha[:9], b.get("ref") or "-", b.get("built_at") or "-", 1 if b.get("dirty") else 0))
' 2>/dev/null || echo '<error>')"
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
    [[ "$MAX_BYTES" =~ ^[0-9]+$ && "$RESERVE_BYTES" =~ ^[0-9]+$ ]] \
      || die "容量配置非法：MAX_BYTES=$MAX_BYTES RESERVE_BYTES=${RESERVE_BYTES}（须为非负整数）"

    # 串行化并发上传：把“余量检查→落盘”相对其它 upload 原子化，避免两个 2GiB
    # 流各自通过预检后合计写穿数据卷。锁复用 release-lock.sh（含陈旧回收），
    # 独立目录不与 install 的全局发布锁互斥。
    if ! TOPEMS_RELEASE_LOCK_DIR="$UPLOAD_LOCK_DIR" \
        TOPEMS_LOCK_TTL_MIN="$UPLOAD_LOCK_TTL_MIN" \
        bash "$LOCK" acquire "upload $NAME" --pid "$$" >/dev/null; then
      die "另一个上传正在进行（upload 锁忙），请稍后重试: $NAME"
    fi
    tmp=""
    cleanup_upload() {
      [ -n "$tmp" ] && rm -f "$tmp"
      TOPEMS_RELEASE_LOCK_DIR="$UPLOAD_LOCK_DIR" \
        bash "$LOCK" release --pid "$$" >/dev/null 2>&1 || true
    }
    trap cleanup_upload EXIT

    # 磁盘余量预检：releases/ 与生产库 dump/日志同卷，余量不足直接拒绝。
    # df 报错时其 stderr 已丢弃，这里必须先校验是纯数字，避免杂讯进入算术比较。
    # pipefail 下 df 失败会让整条管道非零，必须用 || 兜底成空串，否则 set -e 会在
    # 下面的数值守卫之前静默退出（无审计、无友好话术）。
    AVAIL_BYTES=$(df -Pk "$RELEASES" 2>/dev/null | awk 'NR==2{print $4*1024}') || AVAIL_BYTES=""
    if [[ ! "$AVAIL_BYTES" =~ ^[0-9]+$ ]]; then
      die "无法读取 releases 所在卷剩余空间（df 失败，avail='${AVAIL_BYTES}'），拒绝上传: $NAME"
    fi
    USABLE_BYTES=$(( AVAIL_BYTES - RESERVE_BYTES ))
    if [ "$USABLE_BYTES" -le 0 ]; then
      die "磁盘可用 ${AVAIL_BYTES}B 扣除保留 ${RESERVE_BYTES}B 后为 0，拒绝上传: $NAME"
    fi

    # --size 归一化：显式 0 视为“未声明”。空包由落盘后的 GOT=0 检查拒绝，
    # 避免 stat 双回退失败（客户端传 0）或显式 --size 0 把流式上限压成 0B、
    # 导致任何包都被误判为“超过上限 0B”。
    if [ -n "$SIZE" ]; then
      [[ "$SIZE" =~ ^[0-9]+$ ]] || die "--size 必须是非负整数（字节）"
      if [ "$SIZE" -eq 0 ]; then
        SIZE=""
      else
        [ "$SIZE" -le "$MAX_BYTES" ] || die "包大小 ${SIZE}B 超过单包上限 ${MAX_BYTES}B"
        [ "$SIZE" -le "$USABLE_BYTES" ] \
          || die "磁盘空间不足：声明 ${SIZE}B，可用 ${AVAIL_BYTES}B，需保留 ${RESERVE_BYTES}B"
      fi
    fi

    # 流式硬上限：声明了 --size 用声明值（已过预检）；未声明时取
    # min(单包上限, 可用-保留)，使卷上只剩“保留+少量空间”时也不会把预留吃穿。
    if [ -n "$SIZE" ]; then
      EFFECTIVE_MAX="$SIZE"
    elif [ "$USABLE_BYTES" -lt "$MAX_BYTES" ]; then
      EFFECTIVE_MAX="$USABLE_BYTES"
    else
      EFFECTIVE_MAX="$MAX_BYTES"
    fi

    dest="$RELEASES/$NAME"
    tmp="$RELEASES/.upload-$$.$(date +%s).tmp"
    # stdin 落盘（二进制安全）。最多写 EFFECTIVE_MAX+1 字节，超出即丢弃并拒绝，
    # 不依赖客户端是否诚实声明 --size。磁盘满等写失败不能靠 set -e 静默退出：
    # 显式记一条审计行（来源 IP/包名/声明大小/上限），再走 die。
    CAP=$(( EFFECTIVE_MAX + 1 ))
    if ! head -c "$CAP" > "$tmp"; then
      rm -f "$tmp"; tmp=""
      die "落盘失败（可能磁盘已满或连接中断）name=$NAME size_decl=${SIZE:-auto} cap=$CAP avail=$AVAIL_BYTES"
    fi
    # 先 GNU（stat -c %s）后 BSD（stat -f %z）：GNU 的 -f 会把文件系统信息打到
    # stdout 且退出非零，若放前面会污染命令替换，使 GOT 非数字、每个上传都被误拒。
    GOT=$(stat -c %s "$tmp" 2>/dev/null || stat -f %z "$tmp" 2>/dev/null || true)
    if [[ ! "$GOT" =~ ^[0-9]+$ ]]; then
      rm -f "$tmp"; tmp=""
      die "无法读取已写入字节数（stat 失败），已丢弃: $NAME"
    fi
    if [ "$GOT" -gt "$EFFECTIVE_MAX" ]; then
      rm -f "$tmp"; tmp=""
      die "上传超过大小上限 ${EFFECTIVE_MAX}B（已接收 ${GOT}B），已丢弃: $NAME"
    fi
    [ "$GOT" -gt 0 ] || { rm -f "$tmp"; tmp=""; die "上传内容为空: $NAME"; }
    if [ -n "$SHA" ]; then
      actual="$(sha256_of "$tmp")"
      if [ "$actual" != "$SHA" ]; then
        rm -f "$tmp"; tmp=""
        die "sha256 不匹配：期望 $SHA 实际 $actual: $NAME"
      fi
    fi
    mv -f "$tmp" "$dest"
    tmp=""
    # 同步写入 .sha256（若客户端未提供则按实际计算），供 install-release 校验。
    # 锁持有到侧车写完；侧车写失败（如磁盘满）时回滚删除已落盘的包，避免留下
    # “有包无 sha”的残包继续占空间。EXIT trap 负责释放锁。
    if [ -n "$SHA" ]; then
      if ! printf '%s  %s\n' "$SHA" "$NAME" > "$dest.sha256"; then
        rm -f "$dest" "$dest.sha256"
        die "写入 .sha256 失败（可能磁盘已满），已回滚删除包: $NAME"
      fi
    else
      if ! sha256_of "$dest" | awk -v n="$NAME" '{print $1"  "n}' > "$dest.sha256"; then
        rm -f "$dest" "$dest.sha256"
        die "计算/写入 .sha256 失败，已回滚删除包: $NAME"
      fi
    fi
    # 清理 SIGKILL/断电残留的过期临时文件（>1h），避免占用卷空间或被误读。
    find "$RELEASES" -maxdepth 1 -name '.upload-*.tmp' -mmin +60 -delete 2>/dev/null || true
    echo "uploaded: $dest ($(du -h "$dest" | cut -f1))"
    log 0 "upload $NAME bytes=$GOT sha=${SHA:-auto}"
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
