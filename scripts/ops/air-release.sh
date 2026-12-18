#!/bin/bash
# =====================================================================
# air-release.sh — air 侧发布客户端（上传 + 触发 xingzhai 受限安装）
# =====================================================================
# 对应 xingzhai 端 scripts/ops/remote-release.sh（forced-command 通道）。
# 前置：air ~/.ssh/config 已有 Host xingzhai-deploy（专用部署密钥）。
#
# 用法：
#   air-release.sh <pkg.tar.gz>                 # 上传并安装（安装会重启生产）
#   air-release.sh <pkg.tar.gz> --upload-only   # 只上传，不安装
#   air-release.sh <pkg.tar.gz> --dry-run        # 只打印计划，不连机
#   air-release.sh --status                     # 查看 xingzhai 当前版本/锁/web
#
# 包要求：文件名 topems-server-<sha>-<时间>.tar.gz，同目录有 .sha256
# （没有则按实际计算并在上传时校验）。构建/打包按
# docs/deploy/release-role-split-2026-12-08.md §5 在 air 侧完成。
# =====================================================================
set -euo pipefail

# sha256：macOS 用 shasum，Linux 通常是 sha256sum。
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

HOST="${XINGZHAI_DEPLOY_HOST:-xingzhai-deploy}"
DRY=0
UPLOAD_ONLY=0
PKG=""

usage() {
  sed -n '2,20p' "$0"
  exit "${1:-0}"
}

while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY=1; shift ;;
    --upload-only) UPLOAD_ONLY=1; shift ;;
    --status)
      exec ssh -o BatchMode=yes "$HOST" status
      ;;
    -h|--help) usage 0 ;;
    --*) echo "未知参数: $1" >&2; usage 2 ;;
    *)
      if [ -z "$PKG" ]; then PKG="$1"; else echo "多余参数: $1" >&2; usage 2; fi
      shift ;;
  esac
done

[ -n "$PKG" ] || { echo "缺少包路径"; usage 2; }
[ -f "$PKG" ] || { echo "包不存在: ${PKG}"; exit 2; }

NAME="$(basename "$PKG")"
if [[ ! "$NAME" =~ ^topems-server-[A-Za-z0-9._-]+\.tar\.gz$ ]]; then
  echo "非法包名（应为 topems-server-<sha>-<时间>.tar.gz）: ${NAME}" >&2
  exit 2
fi

SHA_FILE="${PKG}.sha256"
if [ -f "$SHA_FILE" ]; then
  SHA="$(awk '{print $1}' "$SHA_FILE")"
else
  SHA="$(sha256_of "$PKG")"
  echo "提示：未找到 ${NAME}.sha256，已按实际计算 ${SHA}"
fi
[[ "$SHA" =~ ^[0-9a-f]{64}$ ]] || { echo "sha256 非法: ${SHA}"; exit 2; }

if [ "$DRY" -eq 1 ]; then
  echo "[dry-run] host=${HOST}"
  echo "[dry-run] 上传 ${PKG} (${SHA}) -> xingzhai:~/TOPEMS/releases/${NAME}"
  if [ "$UPLOAD_ONLY" -eq 0 ]; then
    echo "[dry-run] 然后执行 install --pkg ${NAME}（重启生产并探针/回滚）"
  fi
  exit 0
fi

# 取不到大小（stat 双回退都失败，如未知平台/路径异常）时不要传 --size 0：
# 服务端会把显式 0 当成“上限 0B”而拒绝一切上传。改为省略 --size，由服务端
# 按 min(单包上限, 可用-保留) 流式兜底；空包仍会被服务端 GOT=0 检查拒绝。
PKG_SIZE=""
if command -v stat >/dev/null 2>&1; then
  # 先 GNU（-c %s）后 BSD（-f %z）：GNU 的 -f 会把文件系统信息打到 stdout 且退出
  # 非零，若放前面会污染变量，使大小退化为 unknown、--size 预检失效。
  PKG_SIZE=$(stat -c %s "$PKG" 2>/dev/null || stat -f %z "$PKG" 2>/dev/null || true)
fi
[[ "$PKG_SIZE" =~ ^[0-9]+$ ]] || PKG_SIZE=""

UPLOAD_ARGS=(upload --name "$NAME" --sha256 "$SHA")
if [ -n "$PKG_SIZE" ]; then
  UPLOAD_ARGS+=(--size "$PKG_SIZE")
fi
echo "==> 上传 ${NAME} (${PKG_SIZE:-unknown}B) 到 ${HOST}"
# 注意：服务端在落盘前预检失败（超限/空间不足/sha 不符）会提前关闭 stdin，
# 此时本地 cat 常先收到 SIGPIPE、整条管道以非零（常见 ssh 255 / cat 141）退出，
# 操作者看到的可能是 ssh 报错而非服务端的“超过上限”文案。服务端 stderr 会经 ssh
# 透传，先往上翻日志；--size 预检能让绝大多数拒绝发生在传字节之前。
# 本脚本 set -o pipefail，管道非零会如实中止，不要为了“退出码好看”改成吞掉 cat 状态。
if ! cat "$PKG" | ssh -o BatchMode=yes "$HOST" "${UPLOAD_ARGS[@]}"; then
  echo "上传失败：可能是服务端拒绝（超限/空间不足/sha 不符）、网络中断或 ssh 异常；" >&2
  echo "服务端拒绝明细见 xingzhai 的 logs/remote-release.log（ssh stderr 通常已在上方透传）。" >&2
  exit 1
fi

if [ "$UPLOAD_ONLY" -eq 1 ]; then
  echo "上传完成（--upload-only，未安装）"
  exit 0
fi

echo "==> 触发 xingzhai 安装 ${NAME}"
ssh -o BatchMode=yes "$HOST" install --pkg "$NAME"
