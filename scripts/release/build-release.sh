#!/bin/bash
# =====================================================================
# build-release.sh — xingzhai 侧出包（v2 发布流程，air 不再是构建者）
# =====================================================================
# 设计要点（对应 docs/deploy/release-role-split-2026-12-02.md 工作包 A）：
#   A1 绝对路径调用 rustup 的 cargo，断言 nightly 钉版（PATH 上 Homebrew 会抢）
#   A2 构建树 HEAD 必须等于待发布 sha，且工作树干净
#   A3 该 sha 必须在 origin/main 上
#   A4 与开发树共用 CARGO_TARGET_DIR，不新建第二份 target
#   A5 磁盘水位门禁（< 40G 拒绝）
#   A6 只保留最近 2 个包
#   A7 VERSION 写 toolchain / profile
# 用法：
#   ./build-release.sh                 # 构建当前 origin/main
#   ./build-release.sh <sha>           # 构建指定已推送 commit
#   ./build-release.sh --check [<sha>] # 只跑前置断言，不构建
# =====================================================================
set -euo pipefail
# 2026-12-08 角色降级：出包已迁至 air（见 docs/deploy/release-role-split-2026-12-08.md）。
# xingzhai 只保留「安装 + 开发」，不再承担出包。确需在本机构建时显式置
# TOPEMS_ALLOW_LOCAL_BUILD=1，并在安装前确认包 commit 在 origin/main 上。
if [ "${TOPEMS_ALLOW_LOCAL_BUILD:-0}" != "1" ]; then
  echo "ERROR: xingzhai 已降级为「只安装、不构建」。" >&2
  echo "       出包请在 air 侧构建后 scp 到 ~/topems/releases/ 再安装。" >&2
  echo "       确需本机构建：TOPEMS_ALLOW_LOCAL_BUILD=1 $0 <sha>" >&2
  exit 3
fi


DEV_REPO="/Users/xingzhai/topems"
WORKTREE="/Users/xingzhai/topems-build"
CARGO="/Users/xingzhai/.cargo/bin/cargo"
CARGO_TARGET_DIR_SHARED="$DEV_REPO/target"
OUT="$DEV_REPO/releases"
MIN_FREE_GB=40
JOBS=6
KEEP_PKGS=2

CHECK_ONLY=0
TARGET_SHA=""
for arg in "$@"; do
  case "$arg" in
    --check) CHECK_ONLY=1 ;;
    -*) echo "未知参数: $arg" >&2; exit 2 ;;
    *) TARGET_SHA="$arg" ;;
  esac
done

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 2; }

# ---------- A5 磁盘水位 ----------
free_gb=$(df -g "$DEV_REPO" | awk 'NR==2{print $4}')
log "[1/7] 磁盘水位: ${free_gb}G 可用（门限 ${MIN_FREE_GB}G）"
[ "$free_gb" -ge "$MIN_FREE_GB" ] || die "磁盘可用 ${free_gb}G < ${MIN_FREE_GB}G，拒绝构建"

# ---------- A1 工具链断言 ----------
[ -x "$CARGO" ] || die "找不到 rustup 的 cargo: $CARGO"
toolchain_line=$("$CARGO" --version)
case "$toolchain_line" in
  *nightly*) : ;;
  *) die "cargo 不是 nightly：${toolchain_line}（PATH 上的 Homebrew cargo 会抢，必须用 ${CARGO}）" ;;
esac
pin=$(grep -E '^channel' "$DEV_REPO/rust-toolchain.toml" 2>/dev/null | sed -E 's/.*"(.*)".*/\1/')
log "[2/7] 工具链: ${toolchain_line}（钉版: ${pin:-未声明}）"

# A0：用户级 ~/.cargo/config.toml 的 [profile.release] 优先级高于项目配置，
# 若其为 strip=true 会生成 -C strip=symbols，把 proc-macro 的 dylib 剥成非法 Mach-O，
# 构建必炸且报错是误导性的 E0463 can't find crate for *_derive（2026-12-02 实锤）。
ucfg="${CARGO_HOME:-$HOME/.cargo}/config.toml"
if [ -f "$ucfg" ]; then
  urelease=$(awk '
    /^\[/ { inrel = ($0 ~ /\[profile\.release\]/) ; next }
    inrel && $0 ~ /^[[:space:]]*strip[[:space:]]*=/ {
      sub(/[[:space:]]*#.*$/, ""); sub(/^[^=]*=[[:space:]]*/, ""); gsub(/"/, ""); print; exit
    }' "$ucfg")
  if [ -n "$urelease" ] && [ "$urelease" != "none" ]; then
    die "用户级 ${ucfg} 的 [profile.release] strip=${urelease} 会破坏 proc-macro dylib，请改为 \"none\"（优先级高于项目配置，改仓库无效）"
  fi
fi
rustc_line=$("$CARGO" --version >/dev/null 2>&1; "$CARGO" rustc --version 2>/dev/null || true)

# ---------- 解析目标 sha ----------
cd "$DEV_REPO"
git fetch origin --quiet
[ -n "$TARGET_SHA" ] || TARGET_SHA="$(git rev-parse origin/main)"
sha="$(git rev-parse --short "$TARGET_SHA")"
# ---------- A3 必须在 origin/main 上 ----------
git merge-base --is-ancestor "$TARGET_SHA" origin/main \
  || die "commit $sha 不在 origin/main 上，禁止出包（先推送）"
log "[3/7] 目标 commit: ${sha}（已在 origin/main）"

# ---------- A2 分离工作树 ----------
[ -L "$WORKTREE" ] && die "$WORKTREE 是符号链接，构建树必须是独立目录"
if [ -d "$WORKTREE/.git" ] || [ -f "$WORKTREE/.git" ]; then
  cd "$WORKTREE"
  git fetch origin --quiet
  git checkout -f --detach "$TARGET_SHA" >/dev/null 2>&1
  git clean -xffd -e target >/dev/null 2>&1 || true
else
  git -C "$DEV_REPO" worktree add --detach "$WORKTREE" "$TARGET_SHA" >/dev/null
  cd "$WORKTREE"
fi
head_sha="$(git rev-parse HEAD)"
[ "$head_sha" = "$(git rev-parse "$TARGET_SHA")" ] || die "构建树 HEAD 不匹配"
dirty="$(git status --porcelain | wc -l | tr -d ' ')"
[ "$dirty" = "0" ] || die "构建树有 $dirty 处未提交改动，拒绝出包"
log "[4/7] 构建树: $WORKTREE @ ${sha}，工作树干净"

if [ "$CHECK_ONLY" = "1" ]; then
  log "[--check] 前置断言全部通过，未构建"
  exit 0
fi

# ---------- swagger-ui 离线包 ----------
# shellcheck source=../lib/swagger-ui.sh
source "$WORKTREE/scripts/lib/swagger-ui.sh"
topems_ensure_swagger_ui_archive || die "swagger-ui 离线包缺失"

# ---------- A4 共用 target + 串行锁 ----------
mkdir -p "$OUT" "$CARGO_TARGET_DIR_SHARED"
LOCK="$CARGO_TARGET_DIR_SHARED/.release.lock.d"
if [ -d "$LOCK" ]; then
  # 陈旧锁（>3 小时）自动回收，避免中断后长期阻塞
  if [ -n "$(find "$LOCK" -maxdepth 0 -mmin +180 2>/dev/null)" ]; then
    rmdir "$LOCK" 2>/dev/null || true
    log "    回收陈旧锁: $LOCK"
  fi
fi
mkdir "$LOCK" 2>/dev/null || die "另一构建正持有 target 锁（${LOCK}），稍后重试"
trap 'rmdir "$LOCK" 2>/dev/null || true' EXIT
# 防混用：清理 topems-server 自身产物，避免其它工作区（如 build-prod-mac.sh build）
# 用同一 target 编出的旧 rlib/obj 被复用（2026-12-04 收敛决策）。依赖缓存不受影响。
"$CARGO" clean -p topems-server --release >/dev/null 2>&1 || true
log "     已清理 topems-server 旧产物（防异树混用）"

log "[5/7] 串行锁已获取（mkdir 锁，macOS 无 flock），开始构建（-j ${JOBS}，共用 target）"

export CARGO_TARGET_DIR="$CARGO_TARGET_DIR_SHARED"
export CARGO_TERM_COLOR=never
"$CARGO" build --release -p topems-server -j "$JOBS"

BIN="$CARGO_TARGET_DIR_SHARED/release/topems-server"
[ -x "$BIN" ] || die "构建产物缺失: $BIN"

# ---------- A7 打包 + VERSION ----------
ts=$(date +%Y%m%d-%H%M%S)
pkg="topems-server-${sha}-${ts}"
stage="$OUT/$pkg"
mkdir -p "$stage"
cp "$BIN" "$stage/topems-server"
# 只剥最终二进制（release profile 的 strip 会误伤 proc-macro dylib，故 profile 设为 none）
if command -v strip >/dev/null 2>&1; then
  strip -x "$stage/topems-server" && log "     已对最终二进制 strip -x"
fi
{
  echo "commit=$sha"
  echo "version=$sha"
  echo "arch=$(uname -m)"
  echo "built=$ts"
  echo "builder=$(hostname -s)"
  echo "toolchain=${toolchain_line} / ${rustc_line}"
  echo "profile=release opt-level=3 lto=thin codegen-units=16"
} > "$stage/VERSION"
echo "xingzhai 构建产物；按 docs/deploy/release-role-split-2026-12-02.md 安装。" > "$stage/README.txt"
tar czf "$OUT/$pkg.tar.gz" -C "$OUT" "$pkg"
shasum -a 256 "$OUT/$pkg.tar.gz" > "$OUT/$pkg.tar.gz.sha256"
rm -rf "$stage"
log "[6/7] 包: $OUT/$pkg.tar.gz"
cat "$OUT/$pkg.tar.gz.sha256"

# ---------- A6 只留最近 2 个 ----------
ls -t "$OUT"/topems-server-*.tar.gz 2>/dev/null | tail -n +$((KEEP_PKGS+1)) | while read -r old; do
  rm -f "$old" "$old.sha256"
  log "    清理旧包: $(basename "$old")"
done

log "[7/7] 完成。下一步: ./install-release.sh $OUT/$pkg.tar.gz"
