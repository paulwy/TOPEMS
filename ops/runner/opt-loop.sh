#!/usr/bin/env bash
# Topems runner 持续检测与自适应调参（systemd 常驻）
#
# 2026-12-18 重写：
#   1) 单元与工作目录自动发现（原来硬编码 lane 1..5 + topems-win-0N，WS04 上单元早改名
#      topems-ws04-0N，脚本里的「单作业超时重启」一直打在 Unit not found 上，等于死代码）；
#   2) STUCK 动作默认改为「只记录」，要真重启必须显式 STUCK_ACTION=restart，
#      且重启走 runner-safe-restart.sh（会先查有没有在跑的 job）。理由：长作业（db-tests
#      基线已 38 分钟、超时预算 75 分钟）被重启打断的代价远大于卡住的代价。
#   3) 自适应 cargo jobs 写到每个单元自己的 drop-in 目录。
W=/home/tykj/watch
LOG=$W/opt.log
STATE=$W/opt.state
PRUNE=$W/last-prune
SAFE_RESTART=/usr/local/bin/runner-safe-restart.sh
TAG=$(hostname | tr '[:upper:]' '[:lower:]')
UNIT_GLOB="actions.runner.paulwy-TOPEMS.topems-${TAG}-*.service"
STUCK_ACTION=${STUCK_ACTION:-log}      # log | restart
STUCK_MIN_NORMAL=${STUCK_MIN_NORMAL:-40}
STUCK_MIN_HEAVY=${STUCK_MIN_HEAVY:-150}
CORES=$(nproc)
HI=$(awk -v c="$CORES" 'BEGIN{printf "%d", c*1.15}')
LO=$(awk -v c="$CORES" 'BEGIN{printf "%d", c*0.45}')
HIGHS=0; LOCONT=0
mkdir -p "$W"
[ -f "$STATE" ] || echo 4 > "$STATE"
JOBS=$(cat "$STATE")

UNITS=(); WD=()
discover() {
  # 一次性问 systemd 要所有单元的 Id + WorkingDirectory：这台 WSL 上单次 systemctl show
  # 要 1~2 秒，逐个单元问会在 60 秒循环里吃掉十几秒
  UNITS=(); WD=()
  local u="" k v
  while IFS='=' read -r k v; do
    case "$k" in
      Id) u=$v;;
      WorkingDirectory)
        if [ -n "${u:-}" ] && [ -n "${v:-}" ]; then UNITS+=("$u"); WD+=("$v"); fi
        u="";;
    esac
  done < <(systemctl show "$UNIT_GLOB" -p Id -p WorkingDirectory 2>/dev/null)
}

lane_log() { ls -t "$1/_diag/Runner_"*.log 2>/dev/null | head -1; }

job_elapsed() {   # $1 = 工作目录；输出分钟数，无作业输出 0
  local log last ts
  log=$(lane_log "$1")
  [ -z "$log" ] && { echo 0; return; }
  last=$(grep -a -E "Listening for Jobs|Running job:" "$log" 2>/dev/null | tail -1)
  case "$last" in
    *"Running job:"*)
      ts=$(echo "$last" | grep -aoE "[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}Z" | head -1)
      if [ -n "$ts" ]; then echo $(( ( $(date -u +%s) - $(date -u -d "$ts" +%s) ) / 60 )); else echo 0; fi;;
    *) echo 0;;
  esac
}

lane_job() {      # $1 = 工作目录；当前作业名（40 字符内），无作业输出空
  local log last
  log=$(lane_log "$1")
  [ -z "$log" ] && { echo ""; return; }
  last=$(grep -a -E "Listening for Jobs|Running job:" "$log" 2>/dev/null | tail -1)
  case "$last" in
    *"Running job:"*) printf '%s' "$last" | sed 's/.*Running job: //' | cut -c1-40;;
    *) echo "";;
  esac
}

is_heavy() { case "$1" in *rust-test*|*Rust\ Test*|*coverage*|*Coverage*|*Docker*|*docker*|*e2e*|*E2E*|*Desktop*|*db-tests*|*DB*) return 0;; esac; return 1; }

set_jobs() {
  local v=$1 u d
  sed -i "s/^jobs = .*/jobs = $v/" /home/tykj/.cargo/config.toml 2>/dev/null
  for u in "${UNITS[@]}"; do
    d="/etc/systemd/system/${u}.d"
    mkdir -p "$d"
    printf '[Service]\nEnvironment=CARGO_BUILD_JOBS=%s\n' "$v" > "$d/20-cargo-jobs.conf"
  done
  systemctl daemon-reload
  echo "$v" > "$STATE"; echo "$(date '+%F %H:%M:%S') [调整] cargo jobs $JOBS -> $v（${#UNITS[@]} 个单元）" >> "$LOG"
  JOBS=$v
}

discover
echo "$(date '+%F %H:%M:%S') [启动] cores=$CORES hi=$HI lo=$LO jobs=$JOBS 单元=${#UNITS[@]} stuck_action=$STUCK_ACTION 版本=20261218-autodiscover" >> "$LOG"
i=0
while true; do
  i=$((i+1))
  [ $((i % 10)) -eq 1 ] && discover
  L1=$(cut -d' ' -f1 /proc/loadavg); L5=$(cut -d' ' -f2 /proc/loadavg)
  MEM=$(free -m | awk '/Mem:/{print $3}')
  if [ $((i % 5)) -eq 1 ]; then
    Q=$(sudo -u tykj timeout 20 gh api "repos/paulwy/TOPEMS/actions/runs?status=queued&per_page=1" --jq '.total_count' 2>/dev/null)
  fi
  [ -z "$Q" ] && Q="?"
  LINE="$(date '+%H:%M:%S') load=$L1/$L5 mem=${MEM}M jobs=$JOBS q=$Q"
  BUSY=0
  idx=0
  for wd in "${WD[@]}"; do
    line_el=$(job_elapsed "$wd")
    LINE="$LINE L$((idx+1))=${line_el}m"
    idx=$((idx+1))
  done
  echo "$LINE" >> "$LOG"

  idx=0
  for u in "${UNITS[@]}"; do
    wd=${WD[$idx]}; idx=$((idx+1))
    m=$(job_elapsed "$wd")
    [ "${m:-0}" -gt 0 ] && BUSY=$((BUSY+1))
    j=$(lane_job "$wd")
    TH=$STUCK_MIN_NORMAL; is_heavy "$j" && TH=$STUCK_MIN_HEAVY
    if [ "${m:-0}" -ge "$TH" ]; then
      if [ "$STUCK_ACTION" = "restart" ]; then
        echo "$(date '+%F %H:%M:%S') [STUCK] ${u##*.} \"${j:0:30}\" 单作业 ${m} 分钟 (阈值 ${TH})，重启" >> "$LOG"
        "$SAFE_RESTART" --force "$u" >> "$LOG" 2>&1
      else
        echo "$(date '+%F %H:%M:%S') [STUCK] ${u##*.} \"${j:0:30}\" 单作业 ${m} 分钟 (阈值 ${TH})，只记录不重启" >> "$LOG"
      fi
    fi
    # 卡在 Install sccache（从 github.com 下 release 包）超过 6 分钟
    if [ "${m:-0}" -ge 6 ]; then
      w=$(ls -t "$wd"/_diag/Worker_*.log 2>/dev/null | head -1)
      last=$(grep -a "Starting: " "$w" 2>/dev/null | tail -1)
      case "$last" in
        *"Install sccache"*)
          if [ "$STUCK_ACTION" = "restart" ]; then
            echo "$(date '+%F %H:%M:%S') [STUCK-INSTALL] ${u##*.} Install sccache 已 ${m} 分钟，重启" >> "$LOG"
            "$SAFE_RESTART" --force "$u" >> "$LOG" 2>&1
          else
            echo "$(date '+%F %H:%M:%S') [STUCK-INSTALL] ${u##*.} Install sccache 已 ${m} 分钟，只记录不重启" >> "$LOG"
          fi;;
      esac
    fi
  done

  # 每周一次：清理悬空卷与悬空镜像（只删未被引用的，对运行中作业无影响）
  now=$(date +%s); lastp=0
  [ -f "$PRUNE" ] && lastp=$(cat "$PRUNE" 2>/dev/null || echo 0)
  case "$lastp" in ''|*[!0-9]*) lastp=0;; esac
  if [ $((now - lastp)) -ge 604800 ]; then
    before=$(df -h / | awk 'NR==2{print $4}')
    vout=$(docker volume prune -f 2>/dev/null | tail -1)
    iout=$(docker image prune -f 2>/dev/null | tail -1)
    after=$(df -h / | awk 'NR==2{print $4}')
    echo "$now" > "$PRUNE"
    echo "$(date '+%F %H:%M:%S') [PRUNE] $vout; $iout; 可用 $before -> $after" >> "$LOG"
  fi

  if awk "BEGIN{exit !($L1 > $HI)}"; then HIGHS=$((HIGHS+1)); LOCONT=0; else HIGHS=0; fi
  if awk "BEGIN{exit !($L1 < $LO)}"; then LOCONT=$((LOCONT+1)); HIGHS=0; else LOCONT=0; fi

  if [ "$HIGHS" -ge 3 ] && [ "$JOBS" -gt 2 ]; then set_jobs $((JOBS-1)); HIGHS=0; fi
  if [ "$LOCONT" -ge 10 ] && [ "$JOBS" -lt 4 ] && [ "$Q" != "?" ]; then
    if [ "$Q" -ge 3 ]; then set_jobs $((JOBS+1)); LOCONT=0; fi
  fi

  if [ $((i % 60)) -eq 0 ]; then
    echo "$(date '+%F %H:%M:%S') [小时汇总] $LINE" >> $W/opt-hourly.log
    tail -n 2000 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
  fi
  sleep 60
done
