#!/usr/bin/env bash
# 自建 runner 宿主的**最小基线**：node 版本 + git 传输参数 + protoc。
#
# 为什么需要（2026-12-14 实测，一天里踩了两台）：
#   - WS03 的 node 是 v22.11.0，`@rolldown/binding-*` 的 engines 是 `^20.19.0 || >=22.12.0`，
#     pnpm 按 engines **静默跳过**这些 optionalDependencies → 前端 job 30 秒判红在
#     `Cannot find native binding`，看上去像测试失败。
#   - WS07 上**根本没装 node**（`node: command not found`），落到它上面的 node 类 job 直接死。
#   - 两台都出现过 `RPC failed; curl 92/56 … HTTP/2 stream … CANCEL`、`early EOF`
#     的 clone 失败，是 HTTP/2 在弱链路上的老问题，`http.version=HTTP/1.1` + 大 postBuffer 可解。
#   - WS07 上还缺 C 编译器：Rust job 编译第一个 build script 就 `error: linker \`cc\` not found`，
#     Rust Lint / Gate L / Rust Smoke 全跟着红，看上去像代码编不过。
#
# 2026-12-24 口径调整（`http.lowSpeedLimit` / `http.lowSpeedTime`）：
#   原基线写 0 / 999999（永不因低速中断），实测 8 台宿主实际一致的是 100 / 120，
#   且这组值更符合现状——弱链路卡死时「低于 100B/s 持续 2 分钟就失败重试」比无限等待
#   可操作性更好，最后由 job 超时兜底。综上：**以宿主现状为准**，脚本改口径，
#   不再反向要求改 8 台宿主。改回 0 / 999999 需要 ADR，不能只改这一行。
#
# 用法（在 runner 宿主的 WSL/终端里跑，root 或 sudo 免密）：
#   ops/runner/host-baseline.sh --check     # 只读体检，有缺口退 1
#   ops/runner/host-baseline.sh --apply     # 补齐（可重复执行）
#
# 可用环境变量覆盖：TOPEMS_NODE_VERSION（默认 22.23.5，对齐 ci.yml 的 NODE_VERSION）、
#                   TOPEMS_NODE_MIRROR（默认 https://registry.npmmirror.com/-/binary/node）
#
# 退出码：0 达标 / 1 有缺口（--check）或安装失败 / 2 用法错误。
set -uo pipefail

NODE_VERSION="${TOPEMS_NODE_VERSION:-22.23.5}"
NODE_MIN="${TOPEMS_NODE_MIN:-22.12.0}"
NODE_MIRROR="${TOPEMS_NODE_MIRROR:-https://registry.npmmirror.com/-/binary/node}"
MODE=""
NODE_DIR="/usr/local/lib/nodejs/node-v${NODE_VERSION}-linux-x64"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check) MODE="check" ;;
    --apply) MODE="apply" ;;
    -h | --help)
      sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "未知参数：$1" >&2
      exit 2
      ;;
  esac
  shift
done
[[ -n "$MODE" ]] || { echo "用法：$0 --check|--apply" >&2; exit 2; }

if [[ "$(id -u)" -eq 0 ]]; then SUDO=""; else SUDO="sudo -n"; fi
gaps=0
note() { echo "  ✗ $*"; gaps=$((gaps + 1)); }
ok() { echo "  ✓ $*"; }

# 语义化版本比较：ver_ge a b  → a >= b
ver_ge() {
  local a="$1" b="$2" i
  local -a pa pb
  IFS=. read -r -a pa <<<"$a"
  IFS=. read -r -a pb <<<"$b"
  for i in 0 1 2; do
    local x="${pa[$i]:-0}" y="${pb[$i]:-0}"
    ((10#$x > 10#$y)) && return 0
    ((10#$x < 10#$y)) && return 1
  done
  return 0
}

echo "== node"
have_node=""
if command -v node >/dev/null 2>&1; then
  have_node="$(node -v | sed 's/^v//')"
  if ver_ge "$have_node" "$NODE_MIN"; then
    ok "node v${have_node}（>= ${NODE_MIN}）"
  else
    note "node v${have_node} 低于 ${NODE_MIN}：pnpm 会按 engines 跳过 @rolldown/binding-*，前端 job 会死在 Cannot find native binding"
  fi
else
  note "没有 node：落到这台宿主的 node 类 job 直接 command not found"
fi

echo "== git 传输参数（HTTP/2 弱链路上 clone 会 RPC failed / early EOF）"
# `-C /` 是必需的：在 Windows 挂载的工作树里（.git 文件里存的是 `E:/…` 这类 Windows 路径）
# `git config --global` 会先做仓库发现、报 `fatal: not a git repository` 并 rc=128，
# 于是四条全被读成「未设置」——一次假红，且 --apply 会因 set -e 中途退出。
for key in http.version:HTTP/1.1 http.postBuffer:524288000 http.lowSpeedLimit:100 http.lowSpeedTime:120; do
  k="${key%%:*}"
  want="${key#*:}"
  got="$(git -C / config --global --get "$k" 2>/dev/null || true)"
  if [[ "$got" == "$want" ]]; then ok "$k=$got"; else note "$k=${got:-未设置}（应为 $want）"; fi
done

echo "== 编译工具链（Rust job 要 cc 链 build script / 二进制）"
if command -v cc >/dev/null 2>&1 || command -v gcc >/dev/null 2>&1; then
  ok "cc $(command -v cc 2>/dev/null || command -v gcc)"
else
  note "没有 cc/gcc：Rust job 会死在 error: linker \`cc\` not found（看上去像编译失败，其实是宿主缺工具）"
fi
if command -v ld >/dev/null 2>&1; then ok "ld 在"; else note "没有 ld（binutils 缺失）"; fi
if command -v pkg-config >/dev/null 2>&1; then ok "pkg-config 在"; else echo "  · pkg-config 未安装（非硬缺口）：sudo apt-get install -y pkg-config"; fi

echo "== protoc（.github/actions/setup-rust 允许缺席，但缺了会走降级分支）"
if command -v protoc >/dev/null 2>&1; then
  ok "protoc $(protoc --version 2>/dev/null | awk '{print $2}')"
else
  echo "  · 未安装（非硬缺口）：sudo apt-get install -y protobuf-compiler"
fi

# 防回归（2026-12-31 定）：--check 段**不得出现 $SUDO / sudo / install / apt-get** 等写操作。
#   理由：runner-health 以 tykj 身份每 5 分钟跑一次 `--check`，而 tykj 的 root 面是命令白名单
#   （/etc/sudoers.d/tykj-runner）。只读体检一旦掺进 sudo -n，就会依赖白名单条目，白名单一收窄
#   就把「读数失败」记成「基线未达标」——假红，且看上去像宿主坏了。写操作只允许在下面的 --apply 段。
#   判据：`sed -n '/^if \[\[ "\$MODE" == "check" \]\]/,/^fi/p'` 这一段里 grep 不到 SUDO/sudo。
if [[ "$MODE" == "check" ]]; then
  if [[ "$gaps" -gt 0 ]]; then
    echo "✗ 基线缺口 ${gaps} 处（补法：$0 --apply）" >&2
    exit 1
  fi
  echo "✓ 宿主基线达标"
  exit 0
fi

# ---------------------------------------------------------------- --apply
set -e
if [[ -z "$have_node" ]] || ! ver_ge "${have_node:-0.0.0}" "$NODE_MIN" || [[ "$have_node" != "$NODE_VERSION" ]]; then
  echo "== 安装 node v${NODE_VERSION}"
  tgz="/tmp/node-v${NODE_VERSION}-linux-x64.tar.xz"
  curl -fL --connect-timeout 10 --max-time 600 -o "$tgz" "${NODE_MIRROR}/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-x64.tar.xz"
  rm -rf /tmp/node-baseline-x && mkdir -p /tmp/node-baseline-x
  tar -xJf "$tgz" -C /tmp/node-baseline-x
  "$SUDO" mkdir -p /usr/local/lib/nodejs
  "$SUDO" rm -rf "$NODE_DIR"
  "$SUDO" mv "/tmp/node-baseline-x/node-v${NODE_VERSION}-linux-x64" /usr/local/lib/nodejs/
  if [[ -e /usr/local/bin/node && ! -e /usr/local/bin/node.bak-old ]]; then
    "$SUDO" cp -a /usr/local/bin/node /usr/local/bin/node.bak-old
  fi
  for b in node npm npx corepack; do
    [[ -e "$NODE_DIR/bin/$b" ]] && "$SUDO" ln -sfn "$NODE_DIR/bin/$b" "/usr/local/bin/$b"
  done
  hash -r
  echo "  → $(node -v)"
fi

if ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1; then
  echo "== 安装编译工具链（build-essential + pkg-config）"
  "$SUDO" env DEBIAN_FRONTEND=noninteractive apt-get install -y -q build-essential pkg-config
  hash -r
fi

echo "== 写 git 配置"
# 同 --check：必须 `-C /`，否则在工作树/损坏仓库里会 rc=128 + set -e 直接中断
git -C / config --global http.version HTTP/1.1
git -C / config --global http.postBuffer 524288000
git -C / config --global http.lowSpeedLimit 100
git -C / config --global http.lowSpeedTime 120
git -C / config --global --get http.version

echo "✓ 已补齐；再跑一次 --check 复核"