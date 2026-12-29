#!/usr/bin/env bash
# 目的：把「以 root 身份编译」这条入口关掉。
#
# 现状（2026-12-29 实测 ws04/ws10）：/usr/local/bin/cargo、rustc 是
# /home/tykj/.cargo/bin/* 的符号链接。root 一执行就命中 tykj 的工具链，产物按 root
# 属主落盘：target/**/*.d、*.rmeta、*.rcgu.o。同一 lane 里 tykj 的 job 读回就是
#   could not parse/generate dep info ... Permission denied (os error 13)
# 2026-12-29 实证：Gate L / Rust Lint / W6-C 的三门禁红全是这一句，与 PR 代码无关
# （本机 `cargo check -p topems-finance --all-targets` 通过）。
#
# sccache 那一层已经在 sccache-guard.sh 里封过（root 不许起 server，且 chown 脚本会
# 清 root server）；本脚本补的是「root 直接跑 cargo / rustc / rustdoc」这条剩下的口子。
#
# 口径与 sccache-guard.sh 完全一致：
#   · wrapper 只拦 uid=0，tykj 原样 exec 真二进制，行为不变；
#   · 原子落盘（同目录 tmp + rename），可被 timer 反复执行，不会撞 Text file busy；
#   · 判据（MARK）进「已归位」检查，缺判据的旧壳会被重写，换机/重装不会静默丢防护。
#
# 用法：
#   ./root-toolchain-guard.sh --check      # 只读，报告哪些入口还没封
#   ./root-toolchain-guard.sh --apply      # 封口（需 root；非 root 时用 sudo -n）
#   ./root-toolchain-guard.sh --selftest   # 不碰系统路径，验证 wrapper 行为
set -euo pipefail

RU=tykj
BIN_DIR=/usr/local/bin
REAL_DIR=/home/tykj/.cargo/bin
TOOLS="${TOOLS:-cargo rustc rustdoc}"
MARK='拒绝以 root 运行'
QUIET=0

log() { [ "$QUIET" = 1 ] || echo "$*"; }

mk_wrapper() { # $1=wrapper 路径  $2=真实二进制
  local tool tmp
  tool=$(basename "$1")
  tmp="$1.tmp.$$"
  {
    echo '#!/usr/bin/env bash'
    echo "# topems-root-toolchain-guard: root 不许编译。"
    echo "# root 跑编译会把 *.d/*.rmeta/*.rcgu.o 写成 root 属主，同 lane 的 tykj job 读回"
    echo "# 直接 Permission denied (os error 13)（2026-12-29 Gate L / W6-C 三门禁假红实测）。"
    echo "if [ \"\${TOPEMS_GUARD_SIMULATE_ROOT:-0}\" = \"1\" ] || [ \"\$(id -u)\" = \"0\" ]; then"
    echo "  echo \"$tool: ${MARK}（root 会把编译产物写成 root 属主，毒化 lane 的 target-cache）；请以 ${RU} 身份调用\" >&2"
    echo '  exit 1'
    echo 'fi'
    echo "exec $2 \"\$@\""
  } > "$tmp" || return 1
  chmod 755 "$tmp" || { rm -f "$tmp"; return 1; }
  mv -f "$tmp" "$1"
}

is_wrapped() { # $1=wrapper 路径
  [ -f "$1" ] || return 1
  [ -L "$1" ] && return 1
  grep -q "$MARK" "$1" 2>/dev/null || return 1
  return 0
}

real_of() { # $1=入口路径；输出真实二进制路径（不存在则空）
  if [ -L "$1" ]; then readlink "$1"; return 0; fi
  if [ -f "$1.real" ]; then echo "$1.real"; return 0; fi
  echo ""
}

apply_one() { # $1=tool
  local p="$BIN_DIR/$1" real
  [ -e "$p" ] || { log "  $1: 不存在，跳过"; return 0; }
  if is_wrapped "$p"; then log "  $1: 已封"; return 0; fi
  real=$(real_of "$p")
  if [ -z "$real" ]; then
    # 普通二进制：先改名再封，避免 wrapper exec 到自己
    mv -f "$p" "$p.real" || return 1
    real="$p.real"
  fi
  [ -x "$real" ] || { log "  $1: 真实二进制不可执行（$real），跳过"; return 1; }
  mk_wrapper "$p" "$real" || { log "  $1: 写入失败"; return 1; }
  log "  $1: 已封 -> $real"
}

selftest() {
  # 注意：本脚本在宿主上是以 root 跑的（timer），所以「正常路径」必须借 tykj 身份验，
  # 否则 root 一调 wrapper 就被自己的判据挡住，selftest 自己先失败。
  set +e
  local d ok=0 fail=0 out rc as_root=0 as_user=1
  [ "$(id -u)" = 0 ] && as_root=1
  d=$(mktemp -d); chmod 755 "$d"
  printf '#!/usr/bin/env bash\necho "REAL:$*"\n' > "$d/demo.real"; chmod 755 "$d/demo.real"
  mk_wrapper "$d/demo" "$d/demo.real"

  if [ "$as_root" = 1 ] && id tykj >/dev/null 2>&1; then
    out=$(su - tykj -c "$d/demo --version" 2>&1); rc=$?
    if [ "$rc" = 0 ] && [ "$out" = "REAL:--version" ]; then ok=$((ok+1)); else fail=$((fail+1)); echo "FAIL tykj 正常调用被拦：rc=$rc out=$out"; fi
  else
    out=$(TOPEMS_GUARD_SIMULATE_ROOT=0 "$d/demo" --version 2>&1); rc=$?
    if [ "$rc" = 0 ] && [ "$out" = "REAL:--version" ]; then ok=$((ok+1)); else fail=$((fail+1)); echo "FAIL 正常调用被拦：rc=$rc out=$out"; fi
  fi

  if [ "$as_root" = 1 ]; then
    out=$("$d/demo" --version 2>&1); rc=$?          # 真 root，判据必须命中
  else
    out=$(TOPEMS_GUARD_SIMULATE_ROOT=1 "$d/demo" --version 2>&1); rc=$?
  fi
  if [ "$rc" = 1 ] && printf '%s' "$out" | grep -q "$MARK"; then ok=$((ok+1)); else fail=$((fail+1)); echo "FAIL root 未被拦：rc=$rc out=$out"; fi

  if is_wrapped "$d/demo"; then ok=$((ok+1)); else fail=$((fail+1)); echo "FAIL is_wrapped 判据没命中"; fi
  printf 'plain\n' > "$d/plain"; chmod 755 "$d/plain"
  if is_wrapped "$d/plain"; then fail=$((fail+1)); echo "FAIL 非 wrapper 被判成已封"; else ok=$((ok+1)); fi

  ln -s "$d/demo.real" "$d/link"
  if [ "$(real_of "$d/link")" = "$d/demo.real" ]; then ok=$((ok+1)); else fail=$((fail+1)); echo "FAIL 符号链接解析错"; fi

  rm -rf "$d"
  echo "selftest: $ok PASS / $fail FAIL"
  [ "$fail" = 0 ]
}

MODE="${1:---check}"
case "$MODE" in
  --selftest) selftest; exit $? ;;
  --check|--apply) ;;
  *) echo "用法：$0 [--check|--apply|--selftest]" >&2; exit 2 ;;
esac
[ "${2:-}" = "--quiet" ] && QUIET=1

# 只对 runner 宿主（WSL/Linux）有意义；在 macOS 上跑 --check 直接跳过，
# 免得本地 `--check` 恒 exit 1 被当成门禁噪声。
if [ "$MODE" != "--selftest" ] && [ "$(uname -s)" != "Linux" ]; then
  echo "root-toolchain-guard: 非 Linux/WSL 宿主（$(uname -s)），跳过"; exit 0
fi

if [ "$(id -u)" != 0 ] && [ "$MODE" = "--apply" ]; then
  exec sudo -n "$0" --apply ${QUIET:+--quiet}
fi

missing=0
for t in $TOOLS; do
  if [ "$MODE" = "--apply" ]; then
    apply_one "$t" || missing=$((missing+1))
  else
    p="$BIN_DIR/$t"
    [ -e "$p" ] || continue
    is_wrapped "$p" || { echo "  $t: 未封（$(real_of "$p")）"; missing=$((missing+1)); }
  fi
done

if [ "$MODE" = "--check" ]; then
  if [ "$missing" = 0 ]; then echo "root-toolchain-guard: 全部入口已封（$TOOLS）"; exit 0; fi
  echo "root-toolchain-guard: $missing 个入口未封"; exit 1
fi
log "root-toolchain-guard: apply 完成，失败 $missing 个"
[ "$missing" = 0 ]
