# shellcheck shell=bash
# =============================================
# crate 目录 → Cargo 包名（单一来源：各 crate 的 Cargo.toml `[package] name`）
# =============================================
# 为什么需要：`svc/unified-core` 的目录名是 `unified-core`，包名却是
# `topems-unified-core`。脚本里按目录名拼 `cargo clippy -p unified-core` 会报
# 「package ID specification `unified-core` did not match any packages」——
# 2026-12-12 的 preflight 就是踩在这个坑上（#1553 修逗号时整条 preflight 红）。
#
# 规则：任何按目录定位包的脚本都必须走这里，不要手写映射表，也不要假设
# 目录名 == 包名。包名的权威来源只有 Cargo.toml；本函数不从目录名推导。
#
# 用法：
#   source scripts/lib/crate-pkg.sh
#   pkg="$(crate_pkg_name svc/unified-core)" || pkg=unified-core   # 取不到就回退
#   pkg="$(crate_pkg_name unified-core)"                          # 纯目录名，按 svc/crates/apps 依次探测
#
# 返回：成功打印包名并 rc=0；找不到 Cargo.toml 或无 `[package] name` 时 rc=1。

crate_pkg_name() {
  local dir="${1:-}" root="${2:-}" toml="" cand pkg=""

  [ -n "$dir" ] || return 1

  if [ -z "$root" ]; then
    root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)" || return 1
  fi

  case "$dir" in
    */Cargo.toml) toml="$dir" ;;
    svc/* | lib/* | tools/*) toml="$root/$dir/Cargo.toml" ;;
    *)
      # 不含 / 的裸目录名：先看它自己是不是 crate（如 lib），再到 svc/lib/tools 下探测
      case "$dir" in
        */*) ;;
        *) [ -f "$root/$dir/Cargo.toml" ] && toml="$root/$dir/Cargo.toml" ;;
      esac
      # 纯目录名：svc 是主战场，lib/tools 兜底（同名前缀下 svc 优先）
      for cand in svc lib tools; do
        if [ -f "$root/$cand/$dir/Cargo.toml" ]; then
          toml="$root/$cand/$dir/Cargo.toml"
          break
        fi
      done
      ;;
  esac

  [ -n "$toml" ] && [ -f "$toml" ] || return 1

  # 只认 [package] 段内的 name；[lib]/[[bin]]/profile 段的 name 一律不取
  pkg="$(
    awk '
      /^\[/ { in_pkg = ($0 ~ /^\[package\]/); next }
      in_pkg && /^name[[:space:]]*=/ {
        sub(/^name[[:space:]]*=[[:space:]]*"/, "");
        sub(/".*$/, "");
        print;
        exit
      }
    ' "$toml"
  )"

  [ -n "$pkg" ] || return 1
  printf '%s\n' "$pkg"
}

# 返回 crate 目录对应的 Cargo.toml 路径（标准输出）；找不到 rc=1。
crate_manifest_path() {
  local dir="${1:-}" root="${2:-}" toml=""

  [ -n "$dir" ] || return 1
  if [ -z "$root" ]; then
    root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)" || return 1
  fi

  case "$dir" in
    */Cargo.toml) toml="$dir" ;;
    svc/* | lib/* | tools/* | apps/server/*) toml="$root/$dir/Cargo.toml" ;;
    *) return 1 ;;
  esac

  [ -f "$toml" ] || return 1
  printf '%s\n' "$toml"
}

# 该 crate 是否是独立 workspace（Cargo.toml 自带 `[workspace]` 段）。
# 独立 manifest 不在主仓 members 里，不能用主仓 `cargo clippy -p <pkg>`（会报
# 「did not match any packages」），须 `--manifest-path` 单独跑。现状仅 tools/route-graph
# （2026-12-19 preflight clippy 对它报未匹配包）。
crate_is_standalone_ws() {
  local toml
  toml="$(crate_manifest_path "$1" "${2:-}")" || return 1
  grep -qE '^\[workspace\]' "$toml"
}
