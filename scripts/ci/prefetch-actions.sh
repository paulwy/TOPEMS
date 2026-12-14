#!/usr/bin/env bash
# 预热 self-hosted runner 的 GitHub Actions 缓存
#
# 背景：局域网 runner 的出口偶尔拉不动 codeload.github.com，runner 每次下载 action
# 都会 100s 超时 ×3 再失败，job 直接卡在 "Set up job"。本脚本用 ghfast.top 镜像
# 预先把 action 包铺进 runner 的 _actions 目录，之后 job 命中本地缓存、不再联网。
#
# 正常网络下不需要跑；只在外网抖动、或新机器首次接入时用一次。
#
# 用法（在 runner 那台机器的 WSL 里，用 runner 所属用户执行，不要 sudo）：
#   bash scripts/ci/prefetch-actions.sh                       # 自动探测 _work/_actions
#   ACT_DIR=/home/tykj/_work-2/_actions bash scripts/ci/prefetch-actions.sh
#
# 可重复执行：已缓存的 action 会跳过。

set -uo pipefail

MIRROR="${MIRROR:-https://ghfast.top/https://github.com}"
API="${API:-https://api.github.com}"

# 未显式指定时，从 runner 目录里找第一个 _work*/_actions
if [ -z "${ACT_DIR:-}" ]; then
  ACT_DIR="$(ls -d "$HOME"/_work*/_actions 2>/dev/null | head -1 || true)"
fi
if [ -z "${ACT_DIR:-}" ]; then
  echo "找不到 _actions 目录。请显式传入：ACT_DIR=/path/to/_work/_actions $0" >&2
  exit 2
fi

mkdir -p "$ACT_DIR"
ok=0; skip=0; fail=0

prefetch() {
  repo="$1"; ref="$2"
  sha=$(curl -fsSL --retry 3 --max-time 30 "$API/repos/$repo/commits/$ref" 2>/dev/null \
        | python3 -c 'import sys,json;print(json.load(sys.stdin)["sha"])' 2>/dev/null)
  if [ -z "${sha:-}" ]; then
    echo "FAIL  resolve     $repo@$ref"; fail=$((fail+1)); return
  fi

  target="$ACT_DIR/$repo/$ref"
  if ls "$target"/action.y*ml >/dev/null 2>&1; then
    echo "skip  $repo@$ref (已缓存)"; skip=$((skip+1))
  else
    mkdir -p "$target"
    if curl -fsSL --retry 3 --max-time 300 "$MIRROR/$repo/archive/$sha.tar.gz" \
         | tar -xz -C "$target" --strip-components=1 && ls "$target"/action.y*ml >/dev/null 2>&1; then
      echo "ok    $repo@$ref"; ok=$((ok+1))
    else
      echo "FAIL  download    $repo@$ref"; fail=$((fail+1)); rmdir "$target" 2>/dev/null; return
    fi
  fi

  # runner 缓存可能按 ref 命名，也可能按解析后的 commit SHA 命名，两种都铺上
  ln -sfn "$ref" "$ACT_DIR/$repo/$sha" 2>/dev/null
}

echo "缓存目录：$ACT_DIR"
echo

# GitHub 官方
prefetch actions/checkout              v4
prefetch actions/checkout              v5
prefetch actions/cache                 v5
prefetch actions/setup-node            v4
prefetch actions/setup-node            v5
prefetch actions/setup-python          v5
prefetch actions/upload-artifact       v5
prefetch actions/download-artifact     v5
prefetch actions/github-script         v7
prefetch actions/configure-pages       v5
prefetch actions/deploy-pages          v4
prefetch actions/upload-pages-artifact v3

# 本项目依赖的第三方
prefetch dtolnay/rust-toolchain            master
prefetch mozilla-actions/sccache-action    v0.0.9
prefetch Swatinem/rust-cache               v2
prefetch dorny/paths-filter                v4
prefetch pnpm/action-setup                 v4
prefetch taiki-e/install-action            v2
prefetch gitleaks/gitleaks-action          v2
prefetch aquasecurity/trivy-action         master
prefetch anchore/sbom-action               v0
prefetch github/codeql-action              v3

# 容器 / K8s
prefetch docker/setup-buildx-action        v3
prefetch docker/login-action               v3
prefetch docker/metadata-action            v5
prefetch docker/build-push-action          v6
prefetch azure/setup-kubectl               v4

echo
echo "完成：成功 $ok / 已存在 $skip / 失败 $fail"
echo "已缓存清单："
ls -1 "$ACT_DIR"/*/*/action.y*ml 2>/dev/null | sed "s|$ACT_DIR/||; s|/action\.y.*||" | sort -u

if [ "$fail" -gt 0 ]; then
  echo
  echo "有失败项，重跑一次即可（镜像偶发超时）。"
  exit 1
fi