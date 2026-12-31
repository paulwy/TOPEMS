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

# 宿主自己的缓存目录口径写在 /etc/topems/sccache-guard.env（systemd 用 EnvironmentFile 读）。
# 这里再读一次，是为了让「人手工 bash sccache-guard.sh」与 timer 跑出口径一致——
# 2026-12-24 ws04 实测：手工跑不带 env 时 CACHE_DIR 落回 /opt/gh/sccache，
# 于是把钉在 ~/.cache/sccache 的 wrapper 全部翻成 /opt，下一分钟 timer 又翻回来，来回抖。
if [ -z "${SCCACHE_GUARD_DIR:-}" ] && [ -r /etc/topems/sccache-guard.env ]; then
  # shellcheck disable=SC1091
  . /etc/topems/sccache-guard.env
fi

CACHE_DIR="${SCCACHE_GUARD_DIR:-/opt/gh/sccache}"
# 2026-12-28 owner 拍板「只升不降」：默认上限 50G -> 80G，任何一台都不许因此变小；
# 单机可在 /etc/topems/sccache-guard.env 覆盖，但降值要 owner 单独拍板。
# 上限是口径：改它必须同 PR 回填 systemd-manifest.tsv 的期望 sha，否则 timer 会
# 每分钟把 8 台的壳重写一遍、drift 全红（12-27 清单纪律）。
CACHE_SIZE="${SCCACHE_GUARD_SIZE:-80G}"
# server 错误日志（2026-01-01 新增）。起因：WS09 的 server 约每 19 分钟换一任
# （03:11:27→03:30:42），但该宿主既没有 SCCACHE_ERROR_LOG、/var/log/sccache* 也停在旧日期，
# journal 里只有 guard 每分钟的 Starting/Finished —— 退出原因至今取不到（已排除 OOM 与
# runner 重启）。没有这份日志，「为什么要接管」和「server 会不会一直换任」都只能靠猜。
ERR_LOG_DIR="${SCCACHE_GUARD_LOG_DIR:-/var/log/sccache}"
ERR_LOG="$ERR_LOG_DIR/server.log"

mkdir -p "$CACHE_DIR"

mk_wrapper() { # $1=wrapper 路径  $2=真实二进制路径
  # 必须原子落盘：timer 每分钟跑一次，而 cargo 随时可能 exec 这个路径。
  # 直接 `> "$1"` 会在文件被截断/重写的瞬间让并发 exec 拿到
  #   could not execute process `sccache ...` (never executed): Text file busy (os error 26)
  # 2026-12-24 ws07 实测：Rust Tests 的 `Build tests with nextest` 就是被这一下打成
  # 硬失败的（不是超时）。写同目录临时文件 + rename 是原子替换，exec 要么看到旧 inode
  # 要么看到新 inode，不存在半写窗口。
  local tmp="$1.tmp.$$"
  printf '%s\n' \
    '#!/usr/bin/env bash' \
    '# root 不许起 server：一台宿主只有一个 server（127.0.0.1:4226），谁先起谁当服务端。' \
    '# root 起的 server 会以 root 派生 rustc，把 target/debug/deps 的 *.d/*.rlib 写成' \
    '# root:root 640，随后同一 lane 的 tykj job 读回就是 Permission denied (os error 13)。' \
    '# 2026-12-28 实测：ws01-02 的 Gate L 在 Run cargo check 上 2 秒即 exit 101。' \
    'if [ "$(id -u)" = "0" ]; then' \
    '  echo "sccache: 拒绝以 root 运行（root server 会把编译产物写成 root，毒化 lane 产物属主）；请以 tykj 身份调用" >&2' \
    '  exit 1' \
    'fi' \
    "export SCCACHE_DIR=$CACHE_DIR" \
    "export SCCACHE_CACHE_SIZE=$CACHE_SIZE" \
    '# 2026-12-29 加：server 默认 SCCACHE_IDLE_TIMEOUT=600s，空闲 10 分钟就自己退出。' \
    '# 退出若落在 job 的非编译阶段，同一 job 下一次编译会拿到「server looks like it' \
    '# shut down unexpectedly」并退化为本地编译（12-28 全池冷编的残留形态）。' \
    '# 0 = 永不因空闲退出；停 server 仍然只由人来做（与 --stop-server 口径一致）。' \
    'export SCCACHE_IDLE_TIMEOUT=0' \
    '# 2026-01-01 加：把 server 的错误日志钉到宿主机可读位置（不是 job 的 _diag）。' \
    '# 没有它就只能看到「server looks like it shut down unexpectedly」，看不到为什么；' \
    '# 2026-12-31 WS09 的换任原因（约每 19 分钟一次）就是这样丢掉的。只钉路径、不动' \
    '# SCCACHE_LOG 级别，避免给每个编译的 stderr 加噪。' \
    "export SCCACHE_ERROR_LOG=$ERR_LOG" \
    '# 2026-01-01 加（接管竞态的配套开关）：server 可能被 guard 收回 —— 非本单元持有的 server' \
    '# 会被 TERM 掉，由宿主级单元重新拉起。此时正在编译的客户端会拿到「连接被对端关闭」，' \
    '# 默认行为是整条编译硬失败（cargo 报错 → job 红）。打开这个开关后，客户端遇到 server' \
    '# IO 错误退化为本地编译（只是这一轮不命中缓存），把「换任」从「打挂 job」降级成「变慢」。' \
    'export SCCACHE_IGNORE_SERVER_IO_ERROR=1' \
    '# 共用 server 不允许被单个 job 停掉（会连带打断同宿主其它 lane 的在编任务）' \
    'for a in "$@"; do [ "$a" = "--stop-server" ] && exit 0; done' \
    '# topems-no-jobserver' \
    '# sccache 0.21 会把 cargo 的 jobserver 令牌池收进共享 server：哪个 lane 先起 server，' \
    '# 整机编译并发就被钉成那份 -jN，server 侧串行化而 CPU 大量空闲。' \
    '# 2026-12-27 实测：ws10 20 核 / 14 条 lane 被钉成 2，24 个 sccache 客户端全在 recvfrom' \
    '# 阻塞、CPU 11~27%、单步 Build 卡到 118 分钟。清掉这三个变量后客户端不再向 server' \
    '# 传递令牌池，server 端并发只受 CPU 与 SCCACHE 自身队列约束。' \
    '# 注意：cargo 自己的并行度（CARGO_BUILD_JOBS / 命令行 -j）不受影响，因为 cargo' \
    '# 不依赖 sccache 的令牌，它自己就是调度者。' \
    'unset MAKEFLAGS MFLAGS CARGO_MAKEFLAGS' \
    "exec $2 \"\$@\"" > "$tmp" || return 1
  chmod +x "$tmp" || { rm -f "$tmp"; return 1; }
  mv -f "$tmp" "$1"
}

# 已归位判据：目录钉对了（SCCACHE_DIR=$CACHE_DIR）、--stop-server 被过滤、**上限也对**
# （SCCACHE_CACHE_SIZE=$CACHE_SIZE）。三件都满足才不重写——重写本身有代价（见 mk_wrapper
# 的原子写注释）。
# 2026-12-25 教训：判据原先只看目录 + --stop-server。宿主上已有 50G/20G 上限的 wrapper
# 于是被判「已归位」，改 /etc/topems/sccache-guard.env 的 SIZE 之后 `--check` 仍报
# 0 未归位、目录上限却纹丝不动（WS07/WS09/WS10 全部停在 51G、WS01 39.6G 之上），
# 只能靠手工删 wrapper 才能生效。上限和目录一样是口径，必须一起断言。
is_wrapped() { # $1=wrapper 路径
  [ -f "$1" ] || return 1
  grep -q "SCCACHE_DIR=$CACHE_DIR" "$1" 2>/dev/null || return 1
  grep -q "SCCACHE_CACHE_SIZE=$CACHE_SIZE" "$1" 2>/dev/null || return 1
  grep -q -- "--stop-server" "$1" 2>/dev/null || return 1
  # 2026-12-27 加：不带 jobserver 的壳才允许判「已归位」。缺这一条的话存量的旧壳
  # 永远满足前三条，timer 每分钟跑一遍也不会把令牌池问题修掉（判据不升级等于没改）。
  grep -q 'topems-no-jobserver' "$1" 2>/dev/null || return 1
  # 2026-12-28 加：root 拒绝判据也进已归位口径。缺这一条的话，靠人手插过判据的壳会被
  # 判成「已归位」而永不重写，换机/重装后这层防护就静默丢失（判据不升级等于没改，同
  # 2026-12-27 jobserver 那次）。
  grep -q '拒绝以 root 运行' "$1" 2>/dev/null || return 1
  # 2026-12-29 加：空闲不退出也进「已归位」口径。缺这条的话存量壳永远满足前几条，
  # timer 每分钟跑也不会把 idle 退出修掉（判据不升级等于没改，同 12-27/12-28 两次）。
  grep -q 'SCCACHE_IDLE_TIMEOUT=0' "$1" 2>/dev/null || return 1
  # 2026-01-01 加：server 错误日志路径也进判据。同样道理 —— 不加这条，8 台的存量壳
  # 永远满足前几条，timer 每分钟跑也不会把错误日志钉上，「server 为什么换任」继续无证可取。
  grep -q 'SCCACHE_ERROR_LOG=' "$1" 2>/dev/null || return 1
  # 2026-01-01 加（同批接管竞态）：server IO 错误降级开关也进判据。不加这条的话，8 台存量
  # 壳满足上面全部条件，timer 永远不会重写它们，接管时在飞编译照样硬失败（判据不升级等于
  # 没改，与 12-27 / 12-28 / 12-29 / 本次 ERROR_LOG 五次同一教训）。
  grep -q 'SCCACHE_IGNORE_SERVER_IO_ERROR=1' "$1" 2>/dev/null || return 1
  return 0
}

# 0) 存活检查：server 不在就拉起来（2026-12-28 实测 WS03/WS09/WS10 三台 server 已死，
#    job 日志里只有 `sccache: warning: The server looks like it shut down unexpectedly,
#    compiling locally instead`，全池随机退化成冷编译，并且中途崩溃会留下 0 字节 .o，
#    rustc 报 `failed to build archive ...: memory map must have a non-zero length`
#    （ws03-07 的 OpenAPI Gate 就是这样红的）。停共用 server 只能由人来做，但「没人起」
#    必须由这里兜住：每秒一次的 timer 已经是天然的重启探针，不需要额外 unit。
# 监听者识别（2026-01-01 新增）：4226 上只有一个监听者，光判「端口在听」不够，
# 必须读 /proc/<pid>/cgroup 才知道它归谁。
sccache_listener_pid() { ss -ltnp 2>/dev/null | grep -F ':4226' | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2; }
sccache_listener_cg()  { sed 's#^0::##' "/proc/$1/cgroup" 2>/dev/null | head -1; }

ensure_errlog_dir() {   # server 以 tykj 跑，日志目录必须 tykj 可写
  [ -d "$ERR_LOG_DIR" ] || mkdir -p "$ERR_LOG_DIR" 2>/dev/null
  [ -d "$ERR_LOG_DIR" ] || return 0
  if [ "$(stat -c '%U' "$ERR_LOG_DIR" 2>/dev/null)" != "$RUNNER_USER" ]; then
    chown "$RUNNER_USER:" "$ERR_LOG_DIR" 2>/dev/null
  fi
  return 0
}

ensure_server() {
  # 只允许 root 侧的 timer 做拉起：server 必须属于 tykj（wrapper 也拦了 root，见上）
  [ "$(id -u)" = "0" ] || return 0
  RUNNER_USER="${SCCACHE_GUARD_USER:-tykj}"
  id "$RUNNER_USER" >/dev/null 2>&1 || return 0
  ensure_errlog_dir

  # 归属断言（2026-01-01 新增，本函数此前只判「4226 有没有人听」）
  # ─────────────────────────────────────────────────────────────
  # 一台宿主只有一个 server，它代执行全机所有 lane 的编译 —— 所以它落在谁的 cgroup 里，
  # 这些算力就记在谁的 CPUQuota 里。原先端口在听就 return 0，于是任何一条 lane 的 job
  # 抢先自举出来的 server 都会让 guard 永久不再接管。2026-12-31 WS09 实测：server 落在
  # topems-ws09-04.service，该 lane 常驻撞满 400%（throttled_usec 累计 889s）、其余五条
  # 恒 0.00 核、25 个 sccache 客户端全阻塞在 tcp_recvmsg —— 现场看起来就是「worker 挂起、
  # 不消耗算力」。同一份脚本在 WS04 上一直是正确拓扑（开机时 guard 先起），server 已连续
  # 由 sccache-guard.service 持有 38 小时，说明「本单元持有」这条路是通的。
  _lp=$(sccache_listener_pid)
  if [ -n "$_lp" ]; then
    _lcg=$(sccache_listener_cg "$_lp")
    if [ -z "$_lcg" ]; then
      # 读不到归属就别动手：盲杀一个来源不明的 server 比寄生更危险
      logger -t sccache-guard "4226 有监听（pid ${_lp}）但读不到 /proc/${_lp}/cgroup，跳过接管"
      return 0
    fi
    case "$_lcg" in
      */sccache-guard.service*) return 0 ;;   # 已由本单元持有：正常，不碰
    esac
    # 非本单元持有 → 接管。限频 2 分钟一次：杀完端口一空，紧接着的 job 仍可能先抢到
    # （客户端连不上会自己 fork 一个 server），如果不限频就变成每分钟一次「杀-抢-杀」，
    # 每次换任都会清零缓存统计、打断在编编译，比寄生更糟。
    _stamp=/run/sccache-guard.takeover
    _now=$(date +%s)
    _last=$(cat "$_stamp" 2>/dev/null || echo 0)
    if [ $(( _now - ${_last:-0} )) -lt 120 ]; then
      logger -t sccache-guard "server 仍由 ${_lcg:-未知cgroup} 持有（pid ${_lp}），2 分钟内已接管过一次，本轮跳过"
      return 0
    fi
    _nr=$(pgrep -xc rustc 2>/dev/null); _nr=${_nr:-0}
    kill -TERM "$_lp" 2>/dev/null
    _i=0
    while [ "$_i" -lt 50 ]; do
      [ -z "$(sccache_listener_pid)" ] && break
      sleep 0.1; _i=$((_i + 1))
    done
    _lp2=$(sccache_listener_pid)
    if [ -n "$_lp2" ]; then
      kill -9 "$_lp2" 2>/dev/null
      sleep 0.5
    fi
    date +%s > "$_stamp" 2>/dev/null
    logger -t sccache-guard "接管 sccache server：原归属 ${_lcg:-未知cgroup}（pid ${_lp}），当时在跑 rustc ${_nr} 个；改由 sccache-guard.service 持有（在飞编译退化为本地编译，正确性不受影响）"
    # 端口已释放，落到下面按既有路径拉起
  fi

  # 拉起（2026-01-01 竞态修复）：杀完之后端口是空的，但**客户端会自己抢**——检测到连接被
  # 对端关闭就会 fork 一个 server 去绑 4226。原先这里只 start-server 一次，实测 WS09 在
  # 05:18:25 与 05:23:51 两次接管全部吃到 `sccache: error: Address in use (os error 98)`，
  # 抢到的是一个 lane（先 ws09-05、后 ws09-01），于是下一轮再杀 —— 变成每 2 分钟一次
  # 「杀-抢-杀」，每次换任都清零缓存统计、退一批在飞编译，比寄生更糟。改为短间隔重试：
  # 抢不到就再来，20 次 × 0.5s 覆盖客户端那几次抢绑，通常 1~3 次内落到本单元。
  _try=0; _np=""
  while : ; do
    runuser -u "$RUNNER_USER" -- env SCCACHE_DIR="$CACHE_DIR" SCCACHE_CACHE_SIZE="$CACHE_SIZE" SCCACHE_IDLE_TIMEOUT=0 SCCACHE_ERROR_LOG="$ERR_LOG" /usr/local/bin/sccache --start-server >/dev/null 2>&1
    sleep 0.5
    _np=$(sccache_listener_pid)
    [ -n "$_np" ] && break
    _try=$((_try + 1))
    [ "$_try" -ge 20 ] && break
  done
  if [ -n "${_np:-}" ]; then
    _ncg=$(sccache_listener_cg "$_np")
    case "$_ncg" in
      */sccache-guard.service*)
        logger -t sccache-guard "server 已由本单元拉起 pid=${_np} cgroup=${_ncg} dir=${CACHE_DIR}（第 $((_try + 1)) 次尝试）"
        ;;
      *)
        logger -t sccache-guard "拉起后端口仍被 ${_ncg:-未知cgroup} 持有（pid ${_np}，第 $((_try + 1)) 次尝试），下一轮再接管；在飞编译已由 SCCACHE_IGNORE_SERVER_IO_ERROR 降级为本地编译"
        ;;
    esac
  else
    logger -t sccache-guard "start-server 连试 $((_try + 1)) 次仍未在 127.0.0.1:4226 建立监听（${RUNNER_USER} / dir=${CACHE_DIR}），该宿主 Rust 作业将退化为本地编译"
  fi
}
ensure_server

# 1) 系统 PATH 里的入口
# 2026-12-24 教训：这一段原先无条件 mk_wrapper，等于每分钟重写一次
# /usr/local/bin/sccache，把「wrapper 本身」变成宿主机上最脆的一环。
if [ -f /usr/local/bin/sccache.real ] && ! is_wrapped /usr/local/bin/sccache; then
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
  if is_wrapped "$bin"; then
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
