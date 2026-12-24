#!/usr/bin/env bash
# 宿主侧 sccache 归一（自托管 runner）。
#
# 为什么需要：sccache 在一台宿主机上只有一个 server，固定监听 127.0.0.1:4226。
# 如果 SCCACHE_DIR 指到 job 的 checkout 目录（曾经就是 ${{ github.workspace }}/.sccache），
# 下一个 job 的 checkout 一清理，server 的缓存目录就消失了，之后所有编译都报
#   sccache: error: failed to execute compile
# 表现为「同一台机器上 Rust 作业随机 1 分钟级失败」，换台机器就绿。
#
# 第二个坑：server 是共用的，任何一个 job 结束时的 `sccache --stop-server`
# 都会把**同宿主其它 lane 正在编译**的任务一起打断，日志表现为某条 lane 卡住几分钟后
# `sccache: error: failed to execute compile`。所以 wrapper 直接把 --stop-server 吞掉——
# 停共用 server 只能由人来做。
#
# 这个脚本把宿主机上所有 sccache 入口（/usr/local/bin 与各 lane 的 _tool 副本）
# 统一包一层：钉 SCCACHE_DIR，并过滤 --stop-server。由 systemd timer
# sccache-guard.timer 每分钟跑一次，新自举出来的 lane 也会被纠正。
set -u

CACHE_DIR="${SCCACHE_GUARD_DIR:-/opt/gh/sccache}"
CACHE_SIZE="${SCCACHE_GUARD_SIZE:-50G}"

mkdir -p "$CACHE_DIR"

mk_wrapper() { # $1=wrapper 路径  $2=真实二进制路径
  printf '%s\n' \
    '#!/usr/bin/env bash' \
    "export SCCACHE_DIR=$CACHE_DIR" \
    "export SCCACHE_CACHE_SIZE=$CACHE_SIZE" \
    '# 共用 server 不允许被单个 job 停掉（会连带打断同宿主其它 lane 的在编任务）' \
    'for a in "$@"; do [ "$a" = "--stop-server" ] && exit 0; done' \
    "exec $2 \"\$@\"" > "$1"
  chmod +x "$1"
}

# 1) 系统 PATH 里的入口
if [ -f /usr/local/bin/sccache.real ]; then
  mk_wrapper /usr/local/bin/sccache /usr/local/bin/sccache.real
fi

# 2) 各 lane 的 _tool 副本（actions 按 lane 下载的 sccache）
# 三种布局都要扫：runner 装在 /opt/gh/runner-* 且 work 目录带序号（_work-1，WS07/09/10）、
# 装在 /opt/gh/runner-* 但 work 目录不带序号（_work，WS03）、以及 work 目录挂在
# /home/<user>/actions-runner-*/（WS04/WS06/WS08）。只按其中一种写 glob，另外两种的
# _tool 副本就会保持原始二进制（23242944B），job 从那里调 `sccache --stop-server`
# 就能真把同宿主共用 server 停掉，打挂其它 lane 正在跑的编译（2026-12-24 ws06 实测：
# 「Build tests with nextest」在 topems-server 之后静默 42 分钟，到 60 分钟 step 上限
# 被杀，残留 8 对 rustc+sccache 孤儿进程）。`_work*` 同时匹配 _work 与 _work-1。
for bin in /opt/gh/runner-*/_work*/_tool/sccache/*/x64/sccache \
           /home/*/actions-runner-*/_work*/_tool/sccache/*/x64/sccache; do
  [ -f "$bin" ] || continue
  d=$(dirname "$bin")
  # 只有「目录对 + 已经过滤 --stop-server」两件都满足才算已归位。早先宿主机上手写的
  # 旧 wrapper 只钉了 SCCACHE_DIR（WS04 的 _tool 副本就是 374B 那种，还带 20G 的
  # SCCACHE_CACHE_SIZE），只按目录串判断会把它们当成已完成，--stop-server 永远没人挡。
  if grep -q "SCCACHE_DIR=$CACHE_DIR" "$bin" 2>/dev/null && grep -q -- "--stop-server" "$bin" 2>/dev/null; then
    continue
  fi
  # 只在「当前是真正的二进制」时才把它改名成 sccache.real。如果它已经是个脚本
  # （旧 wrapper）而旁边又没有 sccache.real，直接 mv 会让新 wrapper 去 exec 旧
  # wrapper、旧 wrapper 又 exec 自己，变成自调用死循环。那种情况宁可跳过并在
  # timer 日志里留不下痕迹，也不制造无限递归。
  if [ ! -f "$d/sccache.real" ]; then
    if [ "$(head -c 2 "$bin" 2>/dev/null)" = "#!" ]; then
      continue
    fi
    mv "$bin" "$d/sccache.real" 2>/dev/null || continue
  fi
  [ -f "$d/sccache.real" ] || continue
  mk_wrapper "$bin" "$d/sccache.real"
done
