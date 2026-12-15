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
  SHA="$(shasum -a 256 "$PKG" | awk '{print $1}')"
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

PKG_SIZE=$(stat -f %z "$PKG" 2>/dev/null || stat -c %s "$PKG" 2>/dev/null || echo 0)
echo "==> 上传 ${NAME} (${PKG_SIZE}B) 到 ${HOST}"
cat "$PKG" | ssh -o BatchMode=yes "$HOST" upload --name "$NAME" --sha256 "$SHA" --size "$PKG_SIZE"

if [ "$UPLOAD_ONLY" -eq 1 ]; then
  echo "上传完成（--upload-only，未安装）"
  exit 0
fi

echo "==> 触发 xingzhai 安装 ${NAME}"
ssh -o BatchMode=yes "$HOST" install --pkg "$NAME"
