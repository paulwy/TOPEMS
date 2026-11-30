#!/usr/bin/env bash
# 校验「正在跑的服务二进制」是否来自当前分支，而不是其它 checkout / 旧提交。
#
# 背景：2026-11-30 出现过运行栈混入 main 分支构建产物——网关 /api/search 搜不到供应商，
# 但服务直连正常、日志无报错。原因是 target/release/topems-server 里根本没有本分支的
# 供应商检索分支（strings 里查不到 supplier-management）。只比 mtime 会被「从别处拷来的
# 新文件」骗过，必须查符号。
#
# 用法：
#   bash scripts/ops/verify-binaries.sh            # 校验默认清单
#   bash scripts/ops/verify-binaries.sh --verbose  # 额外打印二进制路径与 mtime
#
# 退出码：0 全部通过；1 有服务缺标记（二进制来自其它代码树或提交过旧）。

set -u

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

VERBOSE=0
[[ "${1:-}" == "--verbose" ]] && VERBOSE=1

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
  pid="$(port_pid "$port")"
  if [[ -z "$pid" ]]; then
    echo "FAIL  $svc:$port 未监听（服务没起来）"
    FAIL=$((FAIL + 1))
    continue
  fi
  bin="$(bin_of_pid "$pid")"
  if [[ -z "$bin" || ! -f "$bin" ]]; then
    echo "FAIL  $svc:$port 无法定位二进制（pid=$pid）"
    FAIL=$((FAIL + 1))
    continue
  fi

  if has_marker "$bin" "$marker"; then
    line="PASS  $svc:$port 含标记「${marker}」"
    # 源比二进制新 → 跑的不是当前工作区代码（不判失败，只提示）
    newest="$(find "$srcdir" -name '*.rs' -newer "$bin" 2>/dev/null | head -1)"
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
  echo "BINARIES OK（4 个关键服务均为本分支构建）"
  exit 0
fi
echo "BINARIES FAILED（${FAIL} 项）"
exit 1
