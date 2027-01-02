#!/usr/bin/env bash
# TOPEMS 自建 runner 的健康兜底：把「inactive」的单元重新拉起，其他一概不碰。
#
# 触发场景（踩过）：ws10-04 会自行退出（listener 以 0 退出 → 单元 stop），
#   队列里该 lane 的 job 一直 pending，直到有人手工 restart。
#
# 2026-12-14 修掉的真缺陷：旧版本把单元名硬编码成 `for i in 1..8`，
#   而 ws10 已经扩到 12 条 lane（ws10-09..12）。多出来的 4 条死了没人救，
#   日志上表现为「某条 lane 长时间不出队」而不是报错。硬编码任何数字都会再犯，
#   所以这里按 `systemctl list-units` 的单元名枚举，单元增删不用改脚本。
#
# 设计取舍：
#   1) 只对 `is-active` 为假的单元动手。运行中的单元一律不 restart —— 一次
#      `systemctl restart` 会 SIGTERM 掉正在跑的作业，GitHub 侧记成 cancelled
#      （见 docs/ci/runner-hardening.md §七、§九）。
#   2) 一轮最多救 MAX_PER_RUN 条，避免整机同时重启把在跑的 job 全打断；
#      剩下的下一轮（timer 每 5 分钟）继续。
#   3) flock 串行，timer 与手工触发撞车时直接退出。
#   4) 日志留在 /var/log/runner-health.log，超过 2000 行只留尾部 500 行。
#   5) 幽灵单元（unit 文件已删、LoadState=not-found）直接跳过（2026-12-24 加）：
#      WS10 残留 4 条旧零填充命名（`topems-ws10-010/011/012/014`），`is-active` 恒假、
#      `restart` 恒失败。MAX_PER_RUN=1 时它们会吃掉本轮唯一名额，日志只剩
#      `restart FAILED`，真正掉线的 lane 永远轮不到。
#   6) 顺带做**宿主基线体检**（2026-12-24 加）：每轮以 runner 用户身份跑一次
#      `host-baseline.sh --check`，把缺口写进日志。基线漂移（node 版本掉了、
#      git 传输参数被别的脚本覆盖）过去只能等 job 判红才发现：实测 WS06/WS07/
#      WS08/WS09 的 `http.version` 早就没了，而没人知道。
#      体检只写日志、不动手；修不修由人按日志决定。
#
#   8) 顺带清理 **target 缓存**（2026-12-26 加）：~/target-cache 下超过 TTL 或超总量上限的
#      缓存目录按最久未用淘汰；2 小时内有写入的一律跳过，不碰在编任务。
#
#   7) 顺带处置 **Conflict 死循环**（2026-12-25 加，并入原 runner-guard.sh 的独有能力）：
#      同一 runner 名在 GitHub 侧仍挂着旧连接时，新进程会反复 `Runner connect error: Error: Conflict`，
#      单纯 restart 会立刻再冲突。必须 stop 一段时间让对端连接释放再 start。
#      原 runner-guard.sh 在 8 台里只有 WS09/WS10 装了且是 disabled，等于这条自愈根本没生效；
#      并进本脚本后由 8 台统一的 runner-health 承担，不再单独维护一条 timer。
#
#   9) 顺带核对 **SSH 授权基线**（2026-12-29 加）：只在 WS04 跑，每小时最多一次，
#      用 ssh-key-baseline.sh --brief 比八台 administrators_authorized_keys 与仓库清单。
#      只写 WARN 日志。为什么不能每台自检：授权文件 ACL 只给 SYSTEM/Administrators，
#      本机 WSL 读不到（drift 报 UNREAD），控制机走 ssh 拿的是管理员令牌才读得到。
#   10) 顺带核对 **清单与 main 一致**（2026-12-29 加，保险）：只在 WS04 跑，每小时最多一次，
#      比 /etc/topems/systemd-manifest.tsv 与仓库 main 的字节 sha；不一致只记 WARN，不改写、不回填。
#      要防的是：宿主实测值被回填进清单后，systemd-drift 变成自己跟自己比、恒绿且毫无异常日志。
#      2026-12-30 加去重：同一个 sha 对只记一次 WARN、追平补 RECOVERED，并每天补一条 SUMMARY（见下方清单块注释 5、6）。
#
# 安装：/usr/local/bin/runner-health.sh + runner-health.{service,timer}（每 5 分钟）。
#
# 用法：
#   runner-health.sh            # 正常兜底
#   runner-health.sh --dry-run  # 只打印会救哪些单元
#   RUNNER_UNIT_PREFIX=actions.runner.paulwy-TOPEMS. runner-health.sh
#   RUNNER_BASELINE_SH=/path/to/host-baseline.sh RUNNER_BASELINE_USER=tykj runner-health.sh
set -u

# 变更类动词的调用口径（2026-12-31）：本服务的 User 由 drop-in 决定，可能以 root 也可能以
# tykj 跑。root 直调；非 root 走 `sudo -n` —— tykj 的 sudo 白名单里已有 /usr/bin/systemctl
# 与 /usr/local/bin/runner-safe-restart.sh，这样「自愈能力」不会因为降权而悄悄失效
# （静默失效比报错更糟：日志上仍是「全健康」）。
as_root() { if [ "$(id -u)" -eq 0 ]; then "$@"; else sudo -n "$@"; fi; }

PREFIX="${RUNNER_UNIT_PREFIX:-actions.runner.paulwy-TOPEMS.}"
LOG="${RUNNER_HEALTH_LOG:-/var/log/runner-health.log}"
LOCK="${RUNNER_HEALTH_LOCK:-/run/runner-health.lock}"
MAX_PER_RUN="${RUNNER_HEALTH_MAX_PER_RUN:-1}"
CONFLICT_WINDOW="${RUNNER_CONFLICT_WINDOW:-600}"   # 只在启动后 10 分钟内判 Conflict
CONFLICT_SINCE="${RUNNER_CONFLICT_SINCE:-3 min ago}"
CONFLICT_MIN="${RUNNER_CONFLICT_MIN:-2}"           # 3 分钟内冲突次数阈值
CONFLICT_HOLD="${RUNNER_CONFLICT_HOLD:-150}"       # stop 后等待秒数，等对端连接释放
MAX_HEAL_PER_RUN="${RUNNER_CONFLICT_MAX_PER_RUN:-1}"
# conflict-hold 标记目录（2026-12-27 加）：自愈 stop 期间在这里留标记，告诉其它「补起」脚本
# 这段时间别把该 lane 拉起来。起因：docker-health.timer 每 2 分钟把 enabled+inactive 的 lane
# 全部 start，而 conflict_heal 要 stop HOLD 秒等 GitHub 侧旧 session 过期 —— 实测 10:53:52
# 被本脚本 stop、10:54:35 就被 docker-health 拉回，空窗从未成立，冲突自愈等于空转。
HOLD_DIR="${RUNNER_CONFLICT_HOLD_DIR:-/run/topems/conflict-hold}"
DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1

log() { echo "$(date -Is) $*" >> "$LOG" 2>/dev/null || echo "$(date -Is) $*"; }

# 枚举：单元名以 PREFIX 开头、类型为 service 的已加载单元。
# 用 list-units 而不是 list-unit-files：只看实际加载的，避免读到没 enabled 的残留文件。
units() {
  systemctl list-units --type=service --all --no-legend --plain --no-pager \
    | awk '{print $1}' | grep -F "$PREFIX" || true
}

# Conflict 死循环处置：stop → 等 HOLD 秒（让 GitHub 侧旧连接超时释放）→ start。
# 只对 active 且「刚启动」的单元动手；stop 不会误伤在跑作业——真冲突时该单元接不到活。
conflict_heal() {
  local svc="$1" start_ts age n
  start_ts=$(date -d "$(systemctl show -p ActiveEnterTimestamp --value "$svc" 2>/dev/null)" +%s 2>/dev/null || echo 0)
  [ "${start_ts:-0}" -gt 0 ] || return 0
  age=$(( $(date +%s) - start_ts ))
  [ "$age" -le "$CONFLICT_WINDOW" ] || return 0
  n=$(journalctl -u "$svc" --since "$CONFLICT_SINCE" --no-pager 2>/dev/null \
      | grep -c "Runner connect error: Error: Conflict" || true)
  [ "${n:-0}" -ge "$CONFLICT_MIN" ] || return 0
  if [ "$healed" -ge "$MAX_HEAL_PER_RUN" ]; then
    log "defer conflict-heal $svc (已达本轮上限 $MAX_HEAL_PER_RUN)"
    return 0
  fi
  if [ "$DRY_RUN" = "1" ]; then
    echo "would conflict-heal $svc conflicts=$n age=${age}s"
  else
    log "conflict-heal $svc conflicts=$n age=${age}s (stop→${CONFLICT_HOLD}s→start)"
    # 先打标记再 stop，docker-health 见到标记就跳过该 lane，HOLD 的空窗才守得住。
    # 标记在本轮 start 后删除；若本脚本被中途杀掉，由 docker-health 按 900s 兜底清理。
    mkdir -p "$HOLD_DIR" 2>/dev/null && : > "$HOLD_DIR/$svc" 2>/dev/null
    as_root systemctl stop "$svc" 2>/dev/null
    sleep "$CONFLICT_HOLD"
    as_root systemctl start "$svc" 2>/dev/null
    rm -f "$HOLD_DIR/$svc" 2>/dev/null
  fi
  healed=$((healed + 1))
}

exec 9>"$LOCK" 2>/dev/null || true
flock -n 9 || exit 0

fixed=0
seen=0
ghosts=0
healed=0
DISABLED=""
for svc in $(units); do
  [ -n "$svc" ] || continue
  # 幽灵单元：unit 文件已删、但 systemd 里还留着 not-found 的加载项（改名/缩容的残留）。
  # WS10 实测有 4 条（`topems-ws10-010/011/012/014`，旧零填充命名），它们的 `is-active`
  # 恒为假、`restart` 恒失败；MAX_PER_RUN=1 时第一条幽灵就把本轮唯一的救援名额吃掉，
  # 日志每 5 分钟只留一行 `restart FAILED`，真正的掉线 lane 一次也救不到。
  if [ "$(systemctl show -p LoadState --value "$svc" 2>/dev/null)" != "loaded" ]; then
    ghosts=$((ghosts + 1))
    continue
  fi
  seen=$((seen + 1))
  # 手工 disable 的 lane 既不会自愈、也不该被静默略过（WS04 曾有人在 11:37 stop+disable
  # 一条 lane、11:52 再 enable+start，自动化全程无感）。这里只收集，循环后按集合变化记一行。
  if ! systemctl is-enabled --quiet "$svc" 2>/dev/null; then
    DISABLED="$DISABLED $svc"
  fi
  if systemctl is-active --quiet "$svc"; then
    conflict_heal "$svc"
    continue
  fi
  if [ "$fixed" -ge "$MAX_PER_RUN" ]; then
    log "defer $svc (已达本轮上限 $MAX_PER_RUN)"
    continue
  fi
  # 2026-12-27 修：这条自愈原先被自己的闸门拦住了。systemctl 已换成「取证 + 闸门」壳，
  # 对 actions.runner.* 的 restart 要求 RUNNER_RESTART_OK=1，这里没带 → 被拒（exit 4），
  # 日志只留下 "restart FAILED"，而实际是闸门在拦，容易误判成 systemd 故障。
  # 这条路径动的是「已 inactive」的单元：里面没有 job，且每轮最多 1 个（MAX_PER_RUN），
  # 属计划内单点自愈，故显式放行；闸门侧仍会照常记一行审计。
  if [ "$DRY_RUN" = "1" ]; then
    echo "would restart $svc"
  else
    if [ "$(id -u)" -eq 0 ]; then
      RUNNER_RESTART_OK=1 systemctl restart "$svc" 2>/dev/null && log "restarted $svc" || log "restart FAILED $svc"
    else
      # 非 root：只能走闸门认可的唯一入口（它自己带 RUNNER_RESTART_OK，并先查有没有在跑 job）
      sudo -n /usr/local/bin/runner-safe-restart.sh "$svc" 2>/dev/null && log "restarted $svc (safe-restart)" || log "restart FAILED $svc"
    fi
  fi
  fixed=$((fixed + 1))
done

# 一条单元都没看到 = 前缀配错或 systemd 没起来，比「全健康」更值得记一笔
[ "$seen" -eq 0 ] && log "WARN 未匹配到任何单元（prefix=$PREFIX）"
[ "$ghosts" -gt 0 ] && log "skip $ghosts 个幽灵单元（LoadState!=loaded，单元文件已删）"

# 被 disable 的 runner 单元：只在集合变化时记一行，避免每 5 分钟刷屏。
DISABLED_NORM=$(printf '%s\n' $DISABLED | sed '/^$/d' | sort | tr '\n' ' ')
STATE="${RUNNER_DISABLED_STATE:-/run/topems/disabled-units.state}"
if [ -n "${DISABLED_NORM// /}" ]; then
  if [ "$(cat "$STATE" 2>/dev/null)" != "$DISABLED_NORM" ]; then
    log "WARN runner 单元处于 disabled（不会自愈；要恢复：systemctl enable --now <unit>）:$DISABLED_NORM"
    mkdir -p "${STATE%/*}" 2>/dev/null && printf '%s' "$DISABLED_NORM" > "$STATE" 2>/dev/null
  fi
else
  if [ -s "$STATE" ]; then
    log "runner 单元已全部 enabled（此前 disabled:$(cat "$STATE" 2>/dev/null)）"
    rm -f "$STATE" 2>/dev/null
  fi
fi

# timer 停滞诊断（2026-12-25 加，2026-12-27 改判据）：
#   2026-12-25 的版本是「SubState=elapsed 就 restart timer」，依据是 WS08 docker-health
#   停在 elapsed 9.5 小时且单调时钟连续。但这个判据本身站不住：elapsed 恰恰是只有
#   OnBoot/OnUnitActive/OnUnitInactive 这类单调规则、且尚未到下次触发时 timer 的正常
#   SubState（OnCalendar 型才是 waiting）。按 SubState 判断会把正常 timer 当成卡死。
#
#   2026-12-27 实测代价：WS04 topems-log-archive.timer 被每轮 restart，而
#   OnUnitInactiveSec 以「unit 上次变 inactive 的时刻」为锚，restart 后锚点缺失
#   → NextElapse=infinity，越修越死：归档从 03:31 到 07:04 零轮次（3.5 小时）。
#   restart 一条 timer 并不能凭空造出锚点，真正的修法是让该 timer 改用日历触发（#2290）。
#
#   新判据：只看 NextElapse —— 单调与 realtime 两条都为空/0/infinity 才算「没有下次」，
#   命中只记 WARN、不动手，与本脚本「基线只记录不修」的口径一致。
#
#   2026-12-27 二次修正：光看 NextElapse 还会误报一类——对偶 service 正在执行时，
#   systemd 把 NextElapseUSecRealtime 清空、单调那条对纯日历 timer 恒为 infinity，
#   于是每一轮执行期间都「看起来没有下次」。实测 10:22:15 那次 WARN 就是这么来的
#   （topems-log-archive.service 当时 activating，10:20:15 触发、还在扫 backlog）。
#   故先看对偶 service 状态：active/activating/reloading 说明是「正在跑」，跳过。
TIMER_NONEXT=""
TIMER_SCANNED=0
# 动态发现：/etc/systemd/system 下全部单调触发型 timer（OnBoot/OnStartup/OnActive/
#   OnUnitActive/OnUnitInactive）。不写死名单——实测各台集合差异极大
#   （WS04 有 14 个、WS10 只有 7 个），名单法必然漏。系统自带 timer 在 /usr/lib，不在此列。
#   排除模板 unit（含 @）与 runner-health 自身（自指无解）。
for f in /etc/systemd/system/*.timer; do
  [ -e "$f" ] || continue
  t=$(basename "$f" .timer)
  case "$t" in
    *@*) continue ;;
    runner-health) continue ;;
  esac
  grep -qE '^[[:space:]]*On(BootSys|Boot|Startup|Active|UnitActive|UnitInactive)Sec[[:space:]]*=' "$f" 2>/dev/null || continue
  systemctl cat "$t.timer" >/dev/null 2>&1 || continue
  # 对偶 service 正在执行 → 本轮没有「下次」是正常的，不是卡死。
  case "$(systemctl is-active "$t.service" 2>/dev/null)" in
    active|activating|reloading) continue ;;
  esac
  TIMER_SCANNED=$((TIMER_SCANNED + 1))
  nm=$(systemctl show "$t.timer" -p NextElapseUSecMonotonic --value 2>/dev/null)
  nr=$(systemctl show "$t.timer" -p NextElapseUSecRealtime --value 2>/dev/null)
  case "$nm" in ""|0|infinity) ;; *) continue ;; esac
  case "$nr" in ""|0|infinity) ;; *) continue ;; esac
  TIMER_NONEXT="$TIMER_NONEXT $t"
done
if [ -n "$TIMER_NONEXT" ]; then
  log "WARN timer 没有下次触发（仅记录，未处置）:$TIMER_NONEXT"
elif [ "$DRY_RUN" = "1" ]; then
  echo "timer 全部有下次触发（已扫 $TIMER_SCANNED 个）"
fi

# 客户端锚点体检：WSL 客户端会话（keepalive 计划任务拉起的 `tail -f /dev/null`）在发行版内可见。
#   2026-12-28 新增（ws07 收尾时实测出来的口径）：任务 XML 的 Repetition 只有 Interval、没有 Duration，
#   锚点被杀后并不保证按分钟重挂（实测 5 分钟未重建，兜底是下一次 boot/logon）。防关机主责是宿主
#   `vmIdleTimeout=-1`，锚点只作 lane 起停加速器，所以这里只记录「当前有没有锚点」，不补、不重启。
#   按 argv 整串精确比对，避免 pgrep -f / ps|grep 把自身命令行也数进去（WS04 实测会多数 1 条）。
#   2026-12-28 追加：n>1 也记 WARN（「多余锚点」）。起因是 ws03 的 `TOPEMS-WSL-KeepAlive-Watchdog`
#   停用后不再自动剪枝，多余的第二个锚点（人手工 ssh 直连、或旧的跨机保活）只能靠这行日志发现。
# 2026-12-29 改：n>1 时把每个锚点的 pid/uid/ppid/存活时长/argv 一并写进日志。
#   起因：WS04 连续两轮报 "anchor 多余 n=2"，日志里只有个数，得手工再跑一遍遍历才知道多出来的是
#   谁。实查= `sleep 999999`（root、ppid=1、来自 WS04 独有的 /etc/systemd/system/wsl-keepalive.service）
#   与 `tail -f /dev/null`（tykj、任务侧锚点）并存 —— 即「两套保活机制叠在一起」，不是外来会话。
#   判据改了，日志就该自带定位信息；否则每次都得多跑一次人工排查。
ANCHOR_N=0
ANCHOR_DETAIL=""
for _cm in /proc/[0-9]*/cmdline; do
  [ -r "$_cm" ] || continue
  _a=$(tr '\0' '|' < "$_cm" 2>/dev/null) || continue
  case "$_a" in
    "tail|-f|/dev/null|"|"sleep|999999|"|"sleep|infinity|")
      ANCHOR_N=$((ANCHOR_N + 1))
      _pid=$(basename "$(dirname "$_cm")")
      _pp=$(ps -o ppid= -p "$_pid" 2>/dev/null | tr -d ' ')
      ANCHOR_DETAIL="$ANCHOR_DETAIL pid=$_pid uid=$(stat -c %u "/proc/$_pid" 2>/dev/null || echo '?') ppid=${_pp:-?} etime=$(ps -o etime= -p "$_pid" 2>/dev/null | tr -d ' ' || echo '?') argv=[${_a//|/ }];"
      ;;
  esac
done
if [ "$ANCHOR_N" -eq 0 ]; then
  log "WARN anchor 0 个（发行版内无客户端会话；只记录不补锚，防关机归 vmIdleTimeout=-1）"
elif [ "$ANCHOR_N" -gt 1 ]; then
  log "WARN anchor 多余 n=$ANCHOR_N（>1 通常是两套保活机制叠加或外来会话；只记录不剪枝）：$ANCHOR_DETAIL"
else
  log "anchor OK n=$ANCHOR_N"
fi

# 宿主基线体检：只记录、不修。
# 必须以 runner 用户（tykj）身份跑 —— git 的四条键写在 /home/tykj/.gitconfig 里，
# 用 root 跑会读 /root/.gitconfig，八条全报「未设置」，看起来像整片漂移。
BASELINE="${RUNNER_BASELINE_SH:-/usr/local/bin/host-baseline.sh}"
BASELINE_USER="${RUNNER_BASELINE_USER:-tykj}"
if [ -x "$BASELINE" ]; then
  if [ "$(id -un 2>/dev/null)" = "$BASELINE_USER" ]; then
    # 本进程已经是该用户：runuser/su 都需要 root，直接用，别把身份切换失败记成「基线未达标」
    bout="$("$BASELINE" --check 2>&1)"; brc=$?
  elif command -v runuser >/dev/null 2>&1; then
    bout="$(runuser -u "$BASELINE_USER" -- "$BASELINE" --check 2>&1)"; brc=$?
  else
    bout="$(su - "$BASELINE_USER" -c "$BASELINE --check" 2>&1)"; brc=$?
  fi
  if [ "$brc" -eq 0 ]; then
    log "baseline OK"
  else
    gaps_oneline="$(printf '%s\n' "$bout" | grep -F '✗' | sed 's/^[[:space:]]*✗[[:space:]]*//' | tr '\n' ';' | sed 's/;$//')"
    log "WARN baseline 未达标（rc=${brc}）：${gaps_oneline:-（无输出）}"
  fi
else
  log "WARN 基线体检跳过：$BASELINE 不存在（宿主还没铺 host-baseline.sh）"
fi

# systemd 漂移自检（2026-12-26 加）：只读比对本机 unit / drop-in 与仓库基线 manifest。
# 为什么挂这里而不是独立 timer：
#   1) 本机 51 个文件的 sha256 用一次批量调用约 5ms，相对本脚本 ~900ms 的基线开销可忽略；
#      独立 timer 违反「涉及 runner 的定时任务只留一条」的口径。
#   2) 每台自检自己，不依赖 WS04 在线、不需要 ssh、不需要 ssh-pw，检测延迟仍是 5 分钟。
# 结果同时写 /var/lib/topems/systemd-drift.state（kv 一行），供巡检集中汇总。
# 只读：不 install、不 daemon-reload、不 restart、不 enable。
DRIFT_SH="${RUNNER_DRIFT_SH:-/usr/local/bin/systemd-drift.sh}"
DRIFT_STATE="${RUNNER_DRIFT_STATE:-/var/lib/topems/systemd-drift.state}"
if [ -x "$DRIFT_SH" ]; then
  # 以 root 采（as_root）：清单里有 /etc/sudoers.d/tykj-runner 属 root 0600，非 root 读不到会记
  # UNREAD/missing=1，每 5 分钟刷一条假 WARN。drift 只读，root 跑与改身份前完全同语义。
  dout="$(as_root "$DRIFT_SH" --local --quiet 2>&1)"; drc=$?
  if [ "$drc" -eq 0 ]; then
    if [ "$DRY_RUN" = "1" ]; then
      echo "systemd-drift OK: $(cat "$DRIFT_STATE" 2>/dev/null || echo '(无状态文件)')"
    fi
  elif [ "$drc" -eq 2 ]; then
    log "WARN systemd-drift 无法执行（rc=2）：$(printf '%s' "$dout" | head -1)"
  else
    while IFS= read -r dl; do
      if [ -n "$dl" ]; then log "WARN systemd-drift $dl"; fi
    done <<< "$dout"
  fi
else
  log "WARN systemd-drift 跳过：$DRIFT_SH 不存在"
fi

# SSH 授权基线（2026-12-29 加）：八台 administrators_authorized_keys 是否仍是基线里那几条。
# 为什么只在本机（WS04）跑：授权文件在 Windows 侧、ACL 只给 SYSTEM/Administrators，
#   每台自检读不到自己的文件（drift 对本机 /mnt/c 只能报 UNREAD）；从 WS04 走 ssh
#   进去的是管理员令牌，读得到。所以这条是「控制机侧」检查，只在一台跑。
# 频率：每小时一次（8 台 × 1 次 ssh，5 分钟一轮太重），stamp 文件限流。
# 只读：只取指纹比对，绝不写授权文件；失败只记 WARN，不动手。
AK_SH="${RUNNER_AK_SH:-/usr/local/bin/ssh-key-baseline.sh}"
AK_USER="${RUNNER_AK_USER:-tykj}"
AK_STAMP="${RUNNER_AK_STAMP:-/var/lib/topems/ssh-key-baseline.stamp}"
AK_EVERY="${RUNNER_AK_EVERY:-3600}"
if [ -x "$AK_SH" ] && [ "$(hostname -s 2>/dev/null || hostname)" = "WS04" ]; then
  ak_age=99999999
  if [ -f "$AK_STAMP" ]; then
    ak_age=$(( $(date +%s) - $(stat -c %Y "$AK_STAMP" 2>/dev/null || echo 0) ))
  fi
  if [ "$ak_age" -ge "$AK_EVERY" ]; then
    if [ "$(id -un 2>/dev/null)" = "$AK_USER" ]; then
      aout="$("$AK_SH" --brief 2>&1)"; akrc=$?
    elif command -v runuser >/dev/null 2>&1; then
      aout="$(runuser -u "$AK_USER" -- "$AK_SH" --brief 2>&1)"; akrc=$?
    else
      aout="$(su - "$AK_USER" -c "$AK_SH --brief" 2>&1)"; akrc=$?
    fi
    if [ "$akrc" -eq 0 ]; then
      log "ak-baseline OK"
    else
      log "WARN ak-baseline rc=${akrc}：$(printf '%s' "$aout" | grep -v '^---' | tr '\n' ';' | cut -c1-400)"
    fi
    date +%s > "$AK_STAMP" 2>/dev/null || true
  fi
fi

# 清单与本机一致性（2026-12-29 加，保险）：/etc/topems/systemd-manifest.tsv 是否与仓库 main 逐字节一致。
# 为什么要它：drift 的期望 sha 全部取自本机清单。若有人把宿主实测 sha 回填进清单、或手改清单，
#   drift 就变成「自己跟自己比」而恒绿 —— 治理面被蒙住眼睛，且日志上看不出任何异常。
# 口径：
#   1) 只在本机（WS04）跑，每小时最多一次（gh api 一次），stamp 限流；
#   2) 只读、只记日志：绝不改写清单，绝不回填；
#   3) 本机清单 mtime 未超过 MAN_GRACE（默认 1800s）时不一致记 manifest-main PENDING 不判错 ——
#      合并到部署之间存在正常窗口，这段不该刷告警；
#   4) 超窗口仍不一致记 WARN manifest-main DIVERGE；取不到 main 记 WARN manifest-main FETCH-FAIL，下一轮再试。
#   5) 2026-12-30 加「同状态去重 + 每日汇总」：同一个 local|main sha 对只在**首次**记 WARN，
#      后续轮次降级成 INFO manifest-main DIVERGE-STILL（仍是可 grep 的一行，但不再算告警），
#      追平的那一轮补一条 manifest-main RECOVERED（带持续秒数）。起因：保险块上线 12 小时里
#      24 轮出 7 条 WARN DIVERGE，逐点取证发现全部落在同一段「main 先走、本机 7 小时没跟」的空窗，
#      是同一件事的 7 次复述，把告警占比拉到 29%。判定本身不放宽（GRACE 仍 1800s）：
#      要去掉的是重复，不是把「部署滞后一整天」合法化。
#   6) 另外每天第一轮补一条 SUMMARY manifest-main <上一天>：一致 / PENDING / 不一致各几轮、
#      不一致累计秒数与最长一次 —— 常态一致的日子不必逐行翻日志。
MAN_SH="${RUNNER_MAN_SH:-/etc/topems/systemd-manifest.tsv}"
MAN_USER="${RUNNER_MAN_USER:-tykj}"
MAN_STAMP="${RUNNER_MAN_STAMP:-/var/lib/topems/manifest-main.stamp}"
MAN_STATE="${RUNNER_MAN_STATE:-/var/lib/topems/manifest-main.state}"
MAN_DAYF="${RUNNER_MAN_DAYFILE:-/var/lib/topems/manifest-main.day}"
MAN_EVERY="${RUNNER_MAN_EVERY:-3600}"
MAN_GRACE="${RUNNER_MAN_GRACE:-1800}"

# 极简键值持久化（无依赖、不引 jq）：一行 key=value，改写走临时文件 + mv，避免留下半截文件。
kv_get() { [ -f "$1" ] || return 0; grep -m1 "^$2=" "$1" 2>/dev/null | cut -d= -f2-; }
kv_set() {
  local f="$1" k="$2" v="$3" tmp="$1.tmp.$$"
  { [ -f "$f" ] && grep -v "^$k=" "$f" 2>/dev/null; printf '%s=%s\n' "$k" "$v"; } > "$tmp" 2>/dev/null \
    || { rm -f "$tmp" 2>/dev/null; return 0; }
  mv -f "$tmp" "$f" 2>/dev/null || rm -f "$tmp" 2>/dev/null
}
kv_inc() { local n; n=$(kv_get "$1" "$2"); n=${n:-0}; kv_set "$1" "$2" "$((n + ${3:-1}))"; }

if [ -f "$MAN_SH" ] && [ "$(hostname -s 2>/dev/null || hostname)" = "WS04" ]; then
  man_now=$(date +%s)
  man_age=99999999
  if [ -f "$MAN_STAMP" ]; then
    man_age=$(( man_now - $(stat -c %Y "$MAN_STAMP" 2>/dev/null || echo 0) ))
  fi
  if [ "$man_age" -ge "$MAN_EVERY" ]; then
    # 每日汇总：跨天时先把上一天的计数落成一条 SUMMARY，再清零重计。
    man_today=$(date +%F)
    man_day=$(kv_get "$MAN_DAYF" day)
    if [ -n "$man_day" ] && [ "$man_day" != "$man_today" ]; then
      d_ok=$(kv_get "$MAN_DAYF" ok); d_pend=$(kv_get "$MAN_DAYF" pend); d_div=$(kv_get "$MAN_DAYF" div)
      d_sec=$(kv_get "$MAN_DAYF" divsec); d_max=$(kv_get "$MAN_DAYF" divmax); d_ff=$(kv_get "$MAN_DAYF" ff)
      log "SUMMARY manifest-main ${man_day}：一致 ${d_ok:-0} 轮 / PENDING ${d_pend:-0} 轮 / 不一致 ${d_div:-0} 轮（累计 ${d_sec:-0}s，最长 ${d_max:-0}s）/ FETCH-FAIL ${d_ff:-0} 轮"
      : > "$MAN_DAYF" 2>/dev/null || true
    fi
    kv_set "$MAN_DAYF" day "$man_today"
    man_local="$(sha256sum "$MAN_SH" 2>/dev/null | cut -d' ' -f1)"
    man_snip="set -o pipefail; export PATH=/usr/local/bin:/usr/bin:/bin; timeout 25 gh api --hostname github.com 'repos/paulwy/TOPEMS/contents/ops/runner/systemd-manifest.tsv?ref=main' --jq .content | base64 -d | sha256sum | cut -d' ' -f1"
    if [ "$(id -un 2>/dev/null)" = "$MAN_USER" ]; then
      # 本进程已经是该用户：runuser/su 都要 root，非 root 调用会静默失败 → 记成 FETCH-FAIL
      man_main="$(env HOME="/home/$MAN_USER" bash -c "$man_snip" 2>/dev/null)"; manrc=$?
    elif command -v runuser >/dev/null 2>&1; then
      man_main="$(runuser -u "$MAN_USER" -- env HOME="/home/$MAN_USER" bash -c "$man_snip" 2>/dev/null)"; manrc=$?
    else
      man_main="$(su - "$MAN_USER" -c "$man_snip" 2>/dev/null)"; manrc=$?
    fi
    man_mtime_age=$(( man_now - $(stat -c %Y "$MAN_SH" 2>/dev/null || echo 0) ))
    man_key=$(kv_get "$MAN_STATE" key)
    man_since=$(kv_get "$MAN_STATE" since)
    man_roundgap=$(( man_now - $(stat -c %Y "$MAN_STAMP" 2>/dev/null || echo "$man_now") ))
    [ "${man_roundgap:-0}" -ge 0 ] || man_roundgap=0
    if [ "$manrc" -ne 0 ] || [ -z "$man_main" ]; then
      log "WARN manifest-main FETCH-FAIL（取不到 main，跳过本轮）"
      kv_inc "$MAN_DAYF" ff
    elif [ "$man_local" = "$man_main" ]; then
      if [ -n "$man_key" ]; then
        man_dur=$(( man_since > 0 ? man_now - man_since : 0 ))
        log "manifest-main RECOVERED（不一致持续 ${man_dur}s 后追平，local=main=${man_local:0:12}）"
        : > "$MAN_STATE" 2>/dev/null || true
      fi
      log "manifest-main OK"
      kv_inc "$MAN_DAYF" ok
    elif [ "$man_mtime_age" -lt "$MAN_GRACE" ]; then
      log "manifest-main PENDING（本机清单 ${man_mtime_age}s 前刚更新，等部署窗口）"
      kv_inc "$MAN_DAYF" pend
    else
      man_pair="${man_local:0:12}|${man_main:0:12}"
      if [ -n "$man_key" ] && [ "$man_key" != "$man_pair" ]; then
        # 形态变了（换了 sha 对）：旧段结束、新段重新按首次告警，避免把新问题藏在旧状态里。
        man_old=$(( man_since > 0 ? man_now - man_since : 0 ))
        log "INFO manifest-main DIVERGE-CHANGED（上一段 local|main=${man_key} 持续 ${man_old}s 后形态改变，按新状态重新告警）"
        man_since=""
      fi
      if [ -n "$man_since" ]; then
        man_dur=$(( man_now - man_since ))
        log "INFO manifest-main DIVERGE-STILL（已持续 ${man_dur}s，local=${man_local:0:12} main=${man_main:0:12}；WARN 只在首次，追平后补 RECOVERED）"
      else
        man_since="$man_now"
        log "WARN manifest-main DIVERGE（local=${man_local:0:12} main=${man_main:0:12}，本机清单 ${man_mtime_age}s 未更新；同状态后续轮次降级 INFO）"
      fi
      kv_set "$MAN_STATE" key "$man_pair"
      kv_set "$MAN_STATE" since "$man_since"
      kv_inc "$MAN_DAYF" div
      kv_inc "$MAN_DAYF" divsec "$man_roundgap"
      man_max=$(kv_get "$MAN_DAYF" divmax); man_max=${man_max:-0}
      man_per=$(( man_now - man_since ))
      [ "$man_per" -le "$man_max" ] || kv_set "$MAN_DAYF" divmax "$man_per"
    fi
    date +%s > "$MAN_STAMP" 2>/dev/null || true
  fi
fi


# systemctl 审计壳自愈（2026-12-27 加）：/usr/bin/systemctl 是「取证 + 闸门」壳，真身在 .real。
# 一次 apt upgrade systemd 会把壳换回真身：闸门与取证同时静默消失，而其它检查照旧全绿。
# manifest 已纳管该路径，所以 systemd-drift 会报红 —— 但 drift 只检测、不自愈，这里补上自愈。
# 边界：
#   1) 期望 sha 取自 manifest（不硬编码），manifest 里没有这条就什么都不做；
#   2) 只在「壳源码 + 幂等安装脚本」都在时动手，缺任何一个只记 WARN（不猜、不装半套）；
#   3) 安装脚本自己保证：真身先备份、真身缺失或本身是壳就拒绝，不会把 systemctl 弄成递归。
AUDIT_TGT="${RUNNER_AUDIT_TARGET:-/usr/bin/systemctl}"
AUDIT_SRC="${RUNNER_AUDIT_SRC:-/usr/local/bin/systemctl-audit.sh}"
AUDIT_INSTALL="${RUNNER_AUDIT_INSTALL:-/usr/local/bin/systemctl-audit-install.sh}"
AUDIT_MANIFEST="${RUNNER_MANIFEST:-/etc/topems/systemd-manifest.tsv}"
audit_expect=$(awk -F'\t' -v p="$AUDIT_TGT" '$1==p {print $3; exit}' "$AUDIT_MANIFEST" 2>/dev/null)
audit_now=$(sha256sum "$AUDIT_TGT" 2>/dev/null | cut -d' ' -f1)
if [ -n "$audit_expect" ] && [ "$audit_now" != "$audit_expect" ]; then
  if [ -x "$AUDIT_INSTALL" ] && [ -f "$AUDIT_SRC" ]; then
    if [ "$DRY_RUN" = "1" ]; then
      echo "would reinstall systemctl audit wrapper (now=${audit_now:0:12} expect=${audit_expect:0:12})"
    else
      log "WARN systemctl 审计壳与清单不符（now=${audit_now:0:12} expect=${audit_expect:0:12}），用安装脚本恢复"
      aout=$("$AUDIT_INSTALL" "$AUDIT_SRC" 2>&1); arc=$?
      audit_new=$(sha256sum "$AUDIT_TGT" 2>/dev/null | cut -d' ' -f1)
      if [ "$arc" -eq 0 ] && [ "$audit_new" = "$audit_expect" ]; then
        log "systemctl 审计壳已恢复（now=${audit_new:0:12}）"
      else
        log "WARN systemctl 审计壳恢复失败（安装脚本 rc=$arc，now=${audit_new:0:12}）：$(printf '%s' "$aout" | tail -1)"
      fi
    fi
  else
    log "WARN systemctl 审计壳与清单不符（now=${audit_now:0:12} expect=${audit_expect:0:12}），缺安装脚本或壳源码，未处置"
  fi
fi

# target 缓存清理（2026-12-26 加）：openapi-spec-gate 把真实 target 挪到了
#   ~/target-cache/<cache-key>-<runner>（workspace 内只留符号链接），单 runner 实测 9744MB
#   （1953 deps + 1.59GB openapi-gen，debuginfo=1）。14 台 lane-2 全暖约 133GB。
# 为什么挂这里而不是独立 timer：贯彻「涉及 runner 的定时任务只留一条」，复用 5 分钟节拍。
# 安全边界（三条，缺一不可）：
#   1) 只碰 $CACHE_ROOT 下的直接子目录，不递归到别处、不碰 workspace；
#   2) 目录内 2 小时内有任何写入 → 视为正在构建，整轮跳过（正在跑的 job 会持续写文件，
#      mtime 一定新鲜；反过来 stale 才删，不会撞上在编任务）；
#   3) 先按 TTL（默认 7 天）删陈旧，再按总量上限（默认 60G）从最久未用的开始淘汰。
# 只写日志，动作前后各一条记录，便于回溯。
CACHE_ROOT="${RUNNER_TARGET_CACHE_ROOT:-/home/tykj/target-cache}"
CACHE_TTL_DAYS="${RUNNER_TARGET_CACHE_TTL_DAYS:-7}"
CACHE_MAX_GB="${RUNNER_TARGET_CACHE_MAX_GB:-60}"
CACHE_BUSY_WINDOW="${RUNNER_TARGET_CACHE_BUSY_MIN:-120}"   # 分钟内有写入即认为在跑
if [ -d "$CACHE_ROOT" ]; then
  now=$(date +%s)
  cutoff=$((now - CACHE_TTL_DAYS * 86400))
  pruned_n=0
  pruned_mb=0
  dry_hits=0
  for d in "$CACHE_ROOT"/*/; do
    [ -d "$d" ] || continue
    name=$(basename "$d")
    # 2) 有新鲜写入 → 在跑，整轮跳过这一条
    if [ -n "$(find "$d" -newermt "-${CACHE_BUSY_WINDOW} minutes" -print -quit 2>/dev/null)" ]; then
      [ "$DRY_RUN" = "1" ] && echo "skip target-cache $name（${CACHE_BUSY_WINDOW} 分钟内有写入，可能在跑）"
      continue
    fi
    mtime=$(stat -c %Y "$d" 2>/dev/null || echo "$now")
    if [ "$mtime" -lt "$cutoff" ]; then
      mb=$(du -sm "$d" 2>/dev/null | cut -f1); mb=${mb:-0}
      age_d=$(( (now - mtime) / 86400 ))
      if [ "$DRY_RUN" = "1" ]; then
        echo "would prune target-cache $name stale=${age_d}d size=${mb}MB"
        dry_hits=$((dry_hits + 1))
      else
        rm -rf "$d" && log "pruned target-cache $name stale=${age_d}d size=${mb}MB"
        pruned_n=$((pruned_n + 1)); pruned_mb=$((pruned_mb + mb))
      fi
    fi
  done
  # 3) 总量超上限：按 mtime 升序（最久未用先删），跳过新鲜目录
  total_mb=$(du -sm "$CACHE_ROOT" 2>/dev/null | cut -f1); total_mb=${total_mb:-0}
  limit_mb=$((CACHE_MAX_GB * 1024))
  if [ "$total_mb" -gt "$limit_mb" ]; then
    log "WARN target-cache 总量 ${total_mb}MB 超上限 ${limit_mb}MB，开始按最久未用淘汰"
    while read -r _ d; do
      [ -d "$d" ] || continue
      total_mb=$(du -sm "$CACHE_ROOT" 2>/dev/null | cut -f1); total_mb=${total_mb:-0}
      [ "$total_mb" -gt "$limit_mb" ] || break
      [ -n "$(find "$d" -newermt "-${CACHE_BUSY_WINDOW} minutes" -print -quit 2>/dev/null)" ] && continue
      mb=$(du -sm "$d" 2>/dev/null | cut -f1); mb=${mb:-0}
      if [ "$DRY_RUN" = "1" ]; then
        echo "would evict target-cache $(basename "$d") size=${mb}MB (over cap)"
        dry_hits=$((dry_hits + 1))
      else
        rm -rf "$d" && log "evicted target-cache $(basename "$d") size=${mb}MB (over cap ${CACHE_MAX_GB}G)"
        pruned_n=$((pruned_n + 1)); pruned_mb=$((pruned_mb + mb))
      fi
    done < <(for d in "$CACHE_ROOT"/*/; do [ -d "$d" ] && printf '%s %s\n' "$(stat -c %Y "$d" 2>/dev/null || date +%s)" "$d"; done | sort -n)
  fi
  if [ "$pruned_n" -gt 0 ]; then
    log "target-cache 本轮清理 ${pruned_n} 项，回收 ${pruned_mb}MB，当前 $(du -sm "$CACHE_ROOT" 2>/dev/null | cut -f1)MB"
  elif [ "$DRY_RUN" = "1" ] && [ "$dry_hits" -eq 0 ]; then
    echo "target-cache 无需清理（当前 $(du -sm "$CACHE_ROOT" 2>/dev/null | cut -f1)MB / TTL ${CACHE_TTL_DAYS}d / 上限 ${CACHE_MAX_GB}G）"
  fi
fi

# 9) 顺带体检 sccache 共享 server 的 jobserver 令牌池（2026-12-27 加）
#    背景：sccache 0.21 的 server 会继承「先起它的那条 lane」的 cargo jobserver 令牌池，
#    整机编译并发于是被钉成那条 lane 的 -jN。实测 ws10（20 核 / 14 lane）被钉成 2，
#    24 个客户端在 recvfrom 上排队、CPU 只有 11~27%，单个 Build 步骤卡到 118 分钟；
#    同一批作业换台无此问题的机器 40 分钟就完了。
#    口径：只写日志告警、不动手。restart sccache server 会打断在编编译（客户端会
#    `failed to execute compile`），属于人的决定；壳已经改成不带令牌池后，
#    新起的 server 都是干净的，这里只是把「存量脏 server」暴露出来。
if [ "${RUNNER_HEALTH_SCCACHE_PROBE:-1}" = "1" ]; then
  # 谁是 server：以「谁占着 4226」为准，不看命令行。
  # 2026-12-27 评审纠错：上一版写 pgrep -f '^/usr/local/bin/sccache\.real$'，锚定整串只命中
  # 「裸二进制」这一种形态；客户端自举出来的 server 命令行常带 `--start-server <port>`，
  # 也不排除被 sccache 改写进程标题。锚定写法会让整段体检空跑、日志里永远没有 WARN ——
  # 宣称的保护层实际不生效，比不写更糟。
  port="${SCCACHE_SERVER_PORT:-4226}"
  srv=$(ss -ltnpH "sport = :$port" 2>/dev/null | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2)
  # 兜底：没装 iproute2、或 ss 看不到对端 pid（跨 uid 且非 root）时按命令行找，
  # 两种形态都收：裸路径、`--start-server [port]`。客户端那批带 rustc 参数的不会被匹配。
  [ -n "$srv" ] || srv=$(pgrep -f 'sccache\.real( --start-server)?( [0-9]+)?$' 2>/dev/null | head -1)
  if [ -n "$srv" ] && [ -r "/proc/$srv/environ" ]; then
    jp=$(tr '\0' '\n' < "/proc/$srv/environ" 2>/dev/null | grep -E '^(MAKEFLAGS|MFLAGS|CARGO_MAKEFLAGS)=' | head -3 | tr '\n' ' ')
    if [ -n "$jp" ]; then
      log "WARN sccache server pid=$srv uid=$(stat -c %u "/proc/$srv" 2>/dev/null || echo ?) 继承了 cargo jobserver 令牌池 [$jp]，全局编译并发被钉死；"
      log "WARN   处置：低峰期手工 pkill -9 该 server 后以 env -u MAKEFLAGS -u MFLAGS -u CARGO_MAKEFLAGS sccache.real --start-server 重启"
    fi
  elif [ -n "$srv" ]; then
    # 读不到 environ（跨 uid 且非 root）时不能静默跳过：判不了就报出来。
    log "WARN sccache server pid=$srv uid=$(stat -c %u "/proc/$srv" 2>/dev/null || echo ?) /proc/$srv/environ 不可读，无法判定是否带 jobserver 令牌池"
  fi
fi

# 10) 温度采样新鲜度（2026-12-28 加）：只记 WARN、不动手。
#   背景：八台的 CPU/GPU 温度由两条机制采，产物是同一个文件
#   C:\ProgramData\topems\hwmon.json（WSL 侧 /mnt/c/ProgramData/topems/hwmon.json）。
#   六台是 topems-hwmon.timer 每 60s 跑 hwmon-sample.sh；WS01/WS04 因 WSL interop
#   的 Windows 令牌不是全权，改由 Windows SYSTEM 计划任务跑 hwmon-sample.ps1。
#   两条机制共同的失效形态是「静默断采」：文件还在、内容不再更新，而此前巡检
#   （drift / baseline / sccache / timer）都不看它，实测停更无人知晓。
#   判据只看 json 自身 mtime 与传感器条数，不区分哪条机制，八台口径一致。
HWMON_JSON="${RUNNER_HWMON_JSON:-/mnt/c/ProgramData/topems/hwmon.json}"
HWMON_MAX_AGE="${RUNNER_HWMON_MAX_AGE:-900}"   # 秒；采样周期 60s，900s = 连续漏 15 轮
if [ -f "$HWMON_JSON" ]; then
  hm_mtime=$(stat -c %Y "$HWMON_JSON" 2>/dev/null || echo 0)
  hm_age=$(( $(date +%s) - hm_mtime ))
  hm_n=$(grep -o '"hw"' "$HWMON_JSON" 2>/dev/null | wc -l)
  if [ "$hm_age" -gt "$HWMON_MAX_AGE" ]; then
    log "WARN hwmon 采样停更：$HWMON_JSON 已 ${hm_age}s 未更新（阈值 ${HWMON_MAX_AGE}s，机上 ${hm_n} 个传感器）"
  elif [ "$DRY_RUN" = "1" ]; then
    echo "hwmon OK age=${hm_age}s sensors=${hm_n}"
  fi
else
  log "WARN hwmon 采样缺失：$HWMON_JSON 不存在"
fi

# 11) 宿主停机 / WSL 重载窗口痕迹（2026-12-29 加）
#    背景：WS03 在 2026-12-29 09:52:58 发生**整机重启**（Windows System 日志 Event 1074
#    wininit.exe 代表 WS03\admin 发起、原因码 0x800000ff；随后 SCM 7034 OpenSSH 意外停止、
#    Kernel-Power 109 关机原因 Kernel API、VmSwitch NIC 全删重建），打断了 09:52:59 起的
#    Migration 作业。当时所有巡检口径（drift / baseline / sccache / timer / hwmon）都是绿的——
#    因为它们都在重启之后重新采样，天然看不到"中间断过一段"。
#    缺口就是：没有任何一条口径记录"本机从什么时候开始活着"。
#    判据三条，全部只读、全部在 WSL 侧可判、不依赖 interop（WS01/WS04 的 interop 令牌不是全权）：
#      a) WSL 实例启动时刻与开机时长：不足 BOOT_WARN_MIN 分钟就记一行提示（不是异常本身，
#         而是"这台刚重启过，若同时间段有作业失败按重启取证"）。
#      b) 停机窗口：hwmon.json（每 60s 采样、八台都在写）的 mtime 早于 WSL 启动时刻超过
#         HOST_DOWN_GAP 秒 → 说明中间整段采样器不在线，即存在停机/断电窗口，记 WARN 并给出空窗秒数。
#      c) WSL 重载：wsl-idle-reload.ps1 的 'WINDOW:' 行（格式 `[YYYY-MM-DD HH:MM:SS] WINDOW: ...`）
#         在最近 WINDOW_SCAN_H 小时内出现过 → 发生过 stop units + wsl --terminate，
#         每次都会终止在跑作业，记 WARN 含次数与最后一条原文。
#    去重：a/b 按本次 WSL 启动时刻做标记（/tmp/runner-health-boot-<epoch>），一次启动只报一次，
#    否则每 5 分钟刷屏；c 每轮按窗口统计，够大就报。
BOOT_WARN_MIN="${RUNNER_BOOT_WARN_MIN:-120}"
HOST_DOWN_GAP="${RUNNER_HOST_DOWN_GAP:-600}"
WINDOW_LOG="${RUNNER_WINDOW_RELOAD_LOG:-/mnt/c/ProgramData/topems/log/wsl-window-reload.log}"
WINDOW_SCAN_H="${RUNNER_WINDOW_SCAN_HOURS:-6}"
boot_s=$(date -d "$(uptime -s 2>/dev/null)" +%s 2>/dev/null || echo 0)
if [ "${boot_s:-0}" -gt 0 ]; then
  up_min=$(( ( $(date +%s) - boot_s ) / 60 ))
  bm="/tmp/runner-health-boot-${boot_s}"
  if [ "$up_min" -lt "$BOOT_WARN_MIN" ] && [ ! -f "$bm" ]; then
    : > "$bm" 2>/dev/null || true
    log "INFO 本机 WSL 实例启动于 $(uptime -s)，已运行 ${up_min} 分钟（<${BOOT_WARN_MIN}）；若同时间段有作业中断，按宿主重启取证：Windows Event 1074/1076/6008、Kernel-Power 109"
  fi
  if [ -f "$HWMON_JSON" ] && [ ! -f "$bm.gap" ]; then
    hm_m=$(stat -c %Y "$HWMON_JSON" 2>/dev/null || echo 0)
    if [ "${hm_m:-0}" -gt 0 ] && [ "$hm_m" -lt "$boot_s" ]; then
      gap=$(( boot_s - hm_m ))
      if [ "$gap" -gt "$HOST_DOWN_GAP" ]; then
        : > "$bm.gap" 2>/dev/null || true
        log "WARN 宿主停机窗口：hwmon 采样在 $(date -Is -d "@$hm_m") 之后中断，直到本机启动 $(date -Is -d "@$boot_s")，空窗 ${gap}s（阈值 ${HOST_DOWN_GAP}s）"
      fi
    fi
  fi
fi
if [ -f "$WINDOW_LOG" ]; then
  wsince=$(date -d "-${WINDOW_SCAN_H} hours" '+%Y-%m-%d %H' 2>/dev/null || echo "")
  if [ -n "$wsince" ]; then
    # 计数与「最后一条」都按同一时间窗取，避免把窗口外的旧行当证据报出去
    wagg=$(awk -v since="$wsince" 'substr($0,1,1)=="[" { ts=substr($0,2,13); if (/WINDOW:/ && ts>=since) { n++; l=$0 } } END { print n+0 "\t" l }' "$WINDOW_LOG" 2>/dev/null || printf '0\t')
    wn=${wagg%%	*}; wlast=${wagg#*	}
    if [ "${wn:-0}" -gt 0 ]; then
      log "WARN 近 ${WINDOW_SCAN_H}h 内 wsl-idle-reload 执行过 ${wn} 次 WSL 重载（每次终止在跑作业），最后一条：${wlast:-?}"
    fi
  fi
fi

# 12) 禁 root 保活锚点（2026-12-29 加）
#    背景：在 ssh 会话里跑 `wsl.exe … tail -f /dev/null` 这类 root 锚点，会让该 distro 永远
#    "有客户端"，从而整个防关机 / 窗口重载链路失效；外来会话还能反复拉起重复锚点（WS04 踩过）。
#    判据：扫 uid=0 的 `tail -f /dev/null` / `sleep infinity`（含带路径写法）。
#    口径：只报不动手 —— 清理要定位来源会话与命令，盲目 kill 可能断掉别人的作业。
#    去重：pid 集合与上一轮一致就不重复记，集合变化（新起/清零）各记一行。
ANCHOR_STATE="${RUNNER_ANCHOR_STATE:-/tmp/runner-health-anchors.txt}"
anchors=$(pgrep -u 0 -f '(^|/)(tail -f /dev/null|sleep infinity|sleep [0-9]{6,})' 2>/dev/null | sort -n | tr '\n' ' ' || true)
anchors=$(echo ${anchors:-} | sed 's/ *$//')
prev=$(cat "$ANCHOR_STATE" 2>/dev/null || echo "")
if [ -z "$anchors" ]; then
  [ -n "$prev" ] && log "root 保活锚点已清零（上一轮 pid: $prev）"
else
  if [ "$anchors" != "$prev" ]; then
    for ap in $anchors; do
      app=$(ps -o ppid= -p "$ap" 2>/dev/null | tr -d ' ')
      acmd=$(tr '\0' ' ' < "/proc/$ap/cmdline" 2>/dev/null || echo '?')
      acmd=${acmd% }
      apar=$(tr '\0' ' ' < "/proc/${app:-0}/cmdline" 2>/dev/null || echo '?')
      apar=${apar% }
      log "WARN root 保活锚点 pid=$ap ppid=${app:-?} 存活 $(ps -o etime= -p "$ap" 2>/dev/null | tr -d ' ' || echo '?') cmd=[$acmd] parent=[$apar]"
    done
    log "WARN root 锚点合计 $(echo $anchors | wc -w) 个：会让 WSL 永远有客户端、防关机/重载链路失效，需定位来源会话后清理"
  fi
fi
printf '%s' "$anchors" > "$ANCHOR_STATE" 2>/dev/null || true

# 13) 角色属性期望值比对（2027-01-02 加）
#    背景：宿主上的角色属性是**派生状态** —— 每个 job 起手都会 ALTER ROLE，落后 base 的作业
#    会把旧口径写回来。实测 S2 落地后 WS04/WS01/WS07/WS08 的 topems_test 又回到 SUPERUSER，
#    而日志上没有任何红。做进体检，至少让「被写回去」有据可查。
#    口径：只读比对、只写日志，不 ALTER 任何角色 —— 改角色会打断在跑作业（连接建立中/新连接），
#    必须由人挑窗口处理。
#    去重：与上一轮完全一致就静默；状态变化（含从不符合回到符合）各记一行。
#    期望值来源：#2744 v8 + #2772（topems_test 摘 CREATEROLE）、#2746（topems_gate 走本机超管）。
ROLE_ATTR_STATE="${RUNNER_ROLE_ATTR_STATE:-/var/lib/topems/role-attr.state}"
ROLE_SQL="SELECT rolname||' '||rolsuper::int||rolcreatedb::int||rolcreaterole::int||rolbypassrls::int||rolcanlogin::int FROM pg_roles WHERE rolname IN ('topems_test','topems_db_test','topems_gate','topems_test_runner') ORDER BY rolname"
role_rows=""
if command -v psql >/dev/null 2>&1; then
  role_rows="$(PGPASSWORD=postgres psql -h localhost -U postgres -d postgres -Atc "$ROLE_SQL" 2>/dev/null)"
  if [ -z "$role_rows" ] && [ "$(id -u)" -eq 0 ]; then
    role_rows="$(runuser -u postgres -- psql -d postgres -Atc "$ROLE_SQL" 2>/dev/null)"
  fi
fi
if [ -z "$role_rows" ]; then
  log "WARN 角色属性比对跳过：取不到本机 postgres（psql 缺失 / 口令与入口不符）"
else
  declare -A ROLE_EXPECT=([topems_test]=01011 [topems_db_test]=01101 [topems_gate]=00001)
  role_bad=""
  while IFS=' ' read -r rn rv; do
    [ -n "$rn" ] || continue
    if [ "$rn" = "topems_test_runner" ]; then
      # 该角色无任何消费者（仓库/宿主 0 引用），处置形态待定；这里只在它仍是超管时报一次
      case "$rv" in
        0*) : ;;
        *) role_bad="${role_bad}${rn}=${rv}(期望 0****，仍 SUPERUSER、无消费者，待处置);" ;;
      esac
      continue
    fi
    exp="${ROLE_EXPECT[$rn]:-}"
    [ -n "$exp" ] || continue     # 该台本就没有这个角色（如 WS10 无 topems_test）不算漂移
    [ "$rv" = "$exp" ] || role_bad="${role_bad}${rn}=${rv}(期望 ${exp});"
  done <<< "$role_rows"
  role_now="$(printf '%s\n' "$role_rows" | tr '\n' ' ')"
  role_prev="$(cat "$ROLE_ATTR_STATE" 2>/dev/null || echo)"
  if [ -n "$role_bad" ]; then
    if [ "${role_now}|${role_bad}" != "$role_prev" ]; then
      log "WARN 角色属性与期望不符：${role_bad}（派生状态：落后 base 的作业会写回来；只报不动手）"
    fi
  elif [ -n "$role_prev" ] && [ "${role_now}|" != "$role_prev" ]; then
    log "角色属性已回到期望值（上一轮曾不符）：${role_now}"
  fi
  printf '%s' "${role_now}|${role_bad}" > "$ROLE_ATTR_STATE" 2>/dev/null || true
fi

if [ -f "$LOG" ]; then
  n=$(wc -l < "$LOG" 2>/dev/null || echo 0)
  # 原位重写：非 root 时 /var/log 里建不了 .tmp（目录不归自己），原来那版会静默不截断
  if [ "$n" -gt 2000 ]; then _keep="$(tail -500 "$LOG" 2>/dev/null)" && printf '%s\n' "$_keep" > "$LOG" 2>/dev/null; fi
fi