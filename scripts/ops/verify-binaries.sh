#!/usr/bin/env bash
# 校验「正在跑的服务二进制」是否来自当前分支，而不是其它 checkout / 旧提交。
#
# 背景：2026-11-30 出现过运行栈混入 main 分支构建产物——网关 /api/search 搜不到供应商，
# 但服务直连正常、日志无报错。原因是 target/release/topems-server 里根本没有本分支的
# 供应商检索分支（strings 里查不到 supplier-management）。只比 mtime 会被「从别处拷来的
# 新文件」骗过，必须查符号。
#
# 用法：
#   bash scripts/ops/verify-binaries.sh            # 校验默认清单（以正在运行的进程为准）
#   bash scripts/ops/verify-binaries.sh --verbose  # 额外打印二进制路径与 mtime
#   bash scripts/ops/verify-binaries.sh --static   # 不看进程，只看 target/release 下的文件（启动前门禁用）
#
# 退出码：0 全部通过；1 有服务缺标记（二进制来自其它代码树或提交过旧）。

set -u

# 「源码比二进制新」是否真有内容改动。
# `git checkout` 会把工作区所有文件 mtime 刷成当下，刚切完分支就满屏「改动未生效」；
# 只有该文件相对 HEAD 存在未提交改动，才算真的没编进去。
source_really_changed() {
  local f="$1"
  if git -C "$ROOT" rev-parse --git-dir >/dev/null 2>&1; then
    git -C "$ROOT" diff --quiet HEAD -- "$f" 2>/dev/null && return 1
    return 0
  fi
  return 0
}

# 在「比二进制新」的源文件里挑出第一个真有改动的（跳过 checkout 造成的 mtime 抖动）
newer_changed_src() {
  local f
  while IFS= read -r f; do
    [[ -z "$f" ]] && continue
    source_really_changed "$f" && { printf '%s' "$f"; return 0; }
  done < <(find "$srcdir" -name '*.rs' -newer "$bin" 2>/dev/null)
  return 1
}


ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT" || exit 1

VERBOSE=0
STATIC=0
ONLY=()
for a in "$@"; do
  case "$a" in
    --verbose) VERBOSE=1 ;;
    --static)  STATIC=1 ;;
    *) ONLY+=("$a") ;;
  esac
done

_in_only() {  # 无位置参数 = 校验全部
  (( ${#ONLY[@]} == 0 )) && return 0
  local s
  for s in "${ONLY[@]}"; do [[ "$s" == "$1" ]] && return 0; done
  return 1
}

# svc|port|marker|源目录
SPECS=(
  "server|8099|supplier-management|svc/server"
  "search|8082|supplier-management|svc/search"
  "master-data|8090|internal/searchable-snapshot|svc/master-data"
  "erp|8010|searchable-snapshot|svc/erp"
)

FAIL=0

port_pid() {
  lsof -nP -iTCP:"$1" -sTCP:LISTEN -t 2>/dev/null | head -1
}

bin_of_pid() {
  ps -o command= -p "$1" 2>/dev/null | awk '{print $1}'
}

has_marker() {
  strings -a "$1" 2>/dev/null | grep -qF "$2"
}

for spec in "${SPECS[@]}"; do
  IFS='|' read -r svc port marker srcdir <<<"$spec"
  _in_only "$svc" || continue
  if (( STATIC )); then
    # 静态模式：直接看本仓 target/release 下的产物，不依赖进程是否在跑
    bin="$ROOT/target/release/topems-$svc"
    if [[ ! -f "$bin" ]]; then
      echo "SKIP  $svc: 尚未构建（$bin 不存在）"
      continue
    fi
    if ! has_marker "$bin" "$marker"; then
      # 标记是「分支独有字面量」：若源码里已经没有它（被重构/迁走），标记判据失效，
      # 不能拿它永远卡住启动——退化为「产物必须在本仓构建」+「源码未比产物新」。
      if grep -rqF "$marker" "$srcdir" --include='*.rs' 2>/dev/null; then
        echo "FAIL  $svc 缺标记「${marker}」→ $bin 不是从本分支构建的（换源码树或旧提交），需重建后再启动"
        (( VERBOSE )) && echo "      bin=$bin ($(date -r "$bin" '+%m-%d %H:%M:%S'))"
        FAIL=$((FAIL + 1))
        continue
      fi
      echo "INFO  $svc 源码已无标记「${marker}」（该判据失效），改按「本仓构建 + 未落后于源码」校验"
    fi
    # 路径串只作参考：release 构建会重映射路径，缺它不构成失败（曾误判 3 个正常产物）
    if (( VERBOSE )) && ! has_marker "$bin" "$ROOT"; then
      echo "      note: 产物内未找到本仓路径串（release 路径重映射，仅参考）"
    fi
    newest="$(newer_changed_src || true)"
    if [[ -n "$newest" ]]; then
      echo "FAIL  $svc 源码更新于二进制之后（${newest#"$srcdir"/}），改动未编译"
      FAIL=$((FAIL + 1))
      continue
    fi
    (( VERBOSE )) && [[ -n "$(find "$srcdir" -name '*.rs' -newer "$bin" 2>/dev/null | head -1)" ]] \
      && echo "      note: 有源文件 mtime 更新但内容与 HEAD 一致（checkout 所致，不算改动未编译）"
    echo "PASS  $svc 含标记「${marker}」且源码未更新"
    (( VERBOSE )) && echo "      bin=$bin ($(date -r "$bin" '+%m-%d %H:%M:%S'))"
    continue
  fi

  pid="$(port_pid "$port")"
  if [[ -z "$pid" ]]; then
    echo "FAIL  $svc:$port 未监听（服务没起来）"
    FAIL=$((FAIL + 1))
    continue
  fi
  bin="$(bin_of_pid "$pid")"
  if [[ -z "$bin" || ! -f "$bin" ]]; then
    echo "FAIL  $svc:$port 无法定位二进制（pid=${pid}）"
    FAIL=$((FAIL + 1))
    continue
  fi

  # 进程启动时间 vs 产物 mtime：二进制在进程启动后被重新链接时，进程跑的是旧 inode，
  # 只看文件内容会把「文件是新的、跑的是旧的」判成 PASS（2026-12-02 实测踩到）。
  started="$(ps -o lstart= -p "$pid" 2>/dev/null | sed 's/ *$//')"
  start_epoch="$(date -j -f '%a %b %e %T %Y' "$started" +%s 2>/dev/null || echo 0)"
  bin_epoch="$(stat -f '%m' "$bin" 2>/dev/null || echo 0)"
  if [[ "$start_epoch" != "0" && "$bin_epoch" -gt "$start_epoch" ]]; then
    echo "FAIL  $svc:$port 进程跑的是旧产物（二进制 $(date -r "$bin" '+%m-%d %H:%M:%S') 晚于进程启动 ${started}），需 restart"
    (( VERBOSE )) && echo "      bin=$bin"
    FAIL=$((FAIL + 1))
    continue
  fi

  if has_marker "$bin" "$marker"; then
    line="PASS  $svc:$port 含标记「${marker}」"
    # 源比二进制新 → 跑的不是当前工作区代码（不判失败，只提示）
    newest="$(newer_changed_src || true)"
    [[ -n "$newest" ]] && line+="  · WARN 源码更新于二进制之后（${newest#"$srcdir"/}），改动未生效"
    echo "$line"
    if (( VERBOSE )); then
      echo "      bin=$bin ($(date -r "$bin" '+%m-%d %H:%M:%S'))"
    fi
  else
    echo "FAIL  $svc:$port 缺标记「${marker}」→ 该二进制不是从本分支构建的（换源码树或旧提交），需重建后 restart"
    (( VERBOSE )) && echo "      bin=$bin ($(date -r "$bin" '+%m-%d %H:%M:%S'))"
    FAIL=$((FAIL + 1))
  fi
done

echo
if (( FAIL == 0 )); then
  echo "BINARIES OK（校验范围内服务均为本分支构建）"
  exit 0
fi
echo "BINARIES FAILED（${FAIL} 项）"
exit 1
