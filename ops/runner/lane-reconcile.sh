#!/bin/bash
# TOPEMS lane reconcile v8（v7：webhook 走 env 文件；v6：汇聚名单/私钥/文案）
#   主控：WS04 WSL（无 STANDBY，立即补建）
#   冷备：WS09（STANDBY=1，同一缺口持续 15 分钟才动手；缺 gh/密钥时只告警）
#   v4：区分「目录缺」与「注册被 GitHub 侧回收」，后者原地重注册
#   v6：① 汇聚名单补上 ws01（此前 8 台里唯独它不被收集）；② 去掉 sshpass+明文密码，
#       一律走池私钥（ws06/ws08 用 key 早就能连）；③ 看门狗日志 0 字节时提示改成"无告警"，
#       不再误报"不可达"；④ 同机 scp 也改 key。
#   v8：补「GitHub 侧 offline 但本机 listener 存活且无 Worker」的僵尸会话自愈（检测在控制面、
#       动作在宿主，见 2b 段注释）；宿主侧不落地任何凭据。
#   v5：告警落地到 GitHub Issue（ci-alert 标签），并把各机看门狗日志里的 ALERT 汇聚过来
#       理由：飞书 webhook 一直空着，告警只落日志等于没人看。控制面本来就有 gh + PAT，
#       issue 自带通知、时间线、可审计，且不需要往 7 台机器扩散凭据。
#   v7（2027-01-02）：远端脚本里的 systemctl 一律写绝对路径 /usr/bin/systemctl。sudoers 白名单
#       （ops/runner/sudoers-tykj-runner）按**路径字符串**匹配，而 sudo 走 secure_path；裸写
#       「systemctl」能否通过取决于执行时 PATH 里第一个命中是不是 /usr/bin/systemctl ——
#       宿主的 /usr/bin/systemctl 本身已是审计壳，将来若有人再放一个同名壳到 /usr/local/bin，
#       裸写就会掉进「需要密码」分支，被 `2>/dev/null` 吞成静默失效。口径见 ops/runner/README.md。
set -uo pipefail
REPO=paulwy/TOPEMS
STANDBY=${STANDBY:-0}
LOG=/home/tykj/.local/state/topems-lane-reconcile.log
CONF=/home/tykj/.config/topems-lane-reconcile.conf
STATE=/home/tykj/.local/state/topems-lane-deficit.tsv
CURSOR=/home/tykj/.local/state/alert-cursor.tsv
THROTTLE=/home/tykj/.local/state/issue-throttle.tsv
REGISTRY=/home/tykj/.local/state/alert-issues.tsv
# shellcheck source=/dev/null  # 配置文件路径运行时决定（宿主各机不同），壳层无法静态跟随
[ -r "$CONF" ] && . "$CONF"
ENVF=${TOPEMS_WEBHOOK_ENV:-/home/tykj/.config/topems-webhook.env}
# webhook：conf 优先（$CONF 已在上面 source），conf 没给才回落到 env 文件。
# env 文件存在但缺 TOPEMS_WEBHOOK= 键（改键名 / 空值 / 半截文件）时，不得把 conf 里的值冲空。
WEBHOOK=${WEBHOOK:-}
if [ -z "$WEBHOOK" ] && [ -r "$ENVF" ]; then
  _webhook_env=$(grep -m1 '^TOPEMS_WEBHOOK=' "$ENVF" 2>/dev/null | cut -d= -f2-)
  [ -n "$_webhook_env" ] && WEBHOOK=$_webhook_env
fi
mkdir -p "$(dirname "$LOG")"; touch "$LOG" "$CURSOR" "$THROTTLE" "$REGISTRY"
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }

# 告警 → GitHub Issue
#   去重靠本地登记表 REGISTRY（key → issue 号），不靠 issue 搜索：GitHub 搜索有秒级索引延迟，
#   首轮实测同一事故会在 4 秒内开出两张单（#1940/#1941）。
#   已开着的单，1 小时最多追加一条评论，避免 5 分钟一轮刷屏。
gh_issue(){
  local key="$1" msg="$2" num last now url state
  local title="[CI-ALERT] $key"
  num=$(awk -F'\t' -v k="$key" '$1==k{print $2}' "$REGISTRY" 2>/dev/null | tail -1)
  if [ -n "$num" ]; then
    state=$(gh issue view "$num" --repo "$REPO" --json state --jq .state 2>/dev/null)
    [ "$state" != "OPEN" ] && num=""
  fi
  now=$(date +%s)
  if [ -z "$num" ]; then
    if url=$(gh issue create --repo "$REPO" --label ci-alert --title "$title" --body "$msg" 2>/dev/null) && [ -n "$url" ]; then
      num=${url##*/}
      awk -F'\t' -v k="$key" '$1!=k' "$REGISTRY" > "$REGISTRY.tmp" 2>/dev/null || :
      printf '%s\t%s\n' "$key" "$num" >> "$REGISTRY.tmp"; mv "$REGISTRY.tmp" "$REGISTRY"
      say "ISSUE 新建 #$num $title"
    else
      say "ISSUE 新建失败：$title"
    fi
    return
  fi
  last=$(awk -F'\t' -v k="$key" '$1==k{print $2}' "$THROTTLE" 2>/dev/null)
  if [ -z "$last" ] || [ $((now - last)) -ge 3600 ]; then
    if gh issue comment "$num" --repo "$REPO" --body "$msg" >/dev/null 2>&1; then
      say "ISSUE 追加 #$num（$key）"
      printf '%s\t%s\n' "$key" "$now" >> "$THROTTLE"
      awk -F'\t' '!seen[$1]++' "$THROTTLE" > "$THROTTLE.tmp" && mv "$THROTTLE.tmp" "$THROTTLE"
    else
      say "ISSUE 追加失败 #$num"
    fi
  else
    say "ISSUE 节流 $key（#${num} 1h 内已追加）"
  fi
}

alert(){
  say "ALERT $*"
  gh_issue "$(printf '%s' "$*" | cut -c1-60)" "**$(date '+%F %T')** ｜ lane-reconcile@$(hostname)

$*"
  if [ -n "$WEBHOOK" ]; then
    curl -s -m 8 -H 'Content-Type: application/json' \
      -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][lane-reconcile] $*\"}}" \
      "$WEBHOOK" >/dev/null 2>&1 || say "webhook 发送失败"
  fi
}

# 汇聚各机看门狗日志里新出现的 ALERT / 重启失败行（WARN 的 >90min 不进 issue，避免刷屏）
collect_host_alerts(){
  local H raw lines ts key
  for H in ws04 ws01 ws03 ws06 ws07 ws08 ws09 ws10; do
    if [ "$H" = "ws04" ]; then
      raw=$(sudo -n tail -n 200 /var/log/topems-runner-watchdog.log 2>/dev/null)
    else
      raw=$(ssh $SSHO admin@$H "bash -lc 'tail -n 200 /var/log/topems-runner-watchdog.log'" 2>/dev/null)
    fi
    [ -z "$raw" ] && { say "collect $H: 无告警行（日志为空或不可达）"; continue; }
    ts=$(awk -F'\t' -v h="$H" '$1==h{print $2}' "$CURSOR" 2>/dev/null)
    lines=$(printf '%s\n' "$raw" | tr -d '\r' | grep -E ' ALERT |重启后仍非 active' \
            | awk -v cur="${ts:-1970-01-01 00:00:00}" '{
                t=$1" "$2
                if (t > cur) print
              }')
    [ -z "$lines" ] && continue
    while IFS= read -r line; do
      [ -z "$line" ] && continue
      # 事故键：优先取日志里的单元/lane 名，同一单元的多条告警归到同一张单
      key=$(printf '%s' "$line" | grep -oE 'topems-[a-z0-9]+-[0-9]+|runner-[0-9]+|actions-runner-[0-9]+' | head -1)
      [ -z "$key" ] && key=$(printf '%s' "$line" | sed -E 's/^[0-9-]+ [0-9:]+ \[[A-Z0-9]+\] //' | cut -c1-40)
      key="$H $key"
      gh_issue "$key" "来源：\`$H\` 看门狗日志 \`/var/log/topems-runner-watchdog.log\`

\`\`\`
$line
\`\`\`"
    done <<< "$lines"
    lastts=$(printf '%s\n' "$raw" | tr -d '\r' | grep -E ' ALERT |重启后仍非 active' | tail -1 | awk '{print $1" "$2}')
    if [ -n "$lastts" ]; then
      grep -v "^$H	" "$CURSOR" > "$CURSOR.tmp" 2>/dev/null || :
      printf '%s\t%s\n' "$H" "$lastts" >> "$CURSOR.tmp"
      mv "$CURSOR.tmp" "$CURSOR"
    fi
  done
}

exec 9>/tmp/topems-lane-reconcile.lock; flock -n 9 || exit 0

TARGETS="ws10:14 ws09:6 ws03:8 ws07:4"
WATCH="ws04:9 ws06:2 ws08:2 ws01:1"
KEY=/home/tykj/.ssh/id_ws_pool
SSHO="-i $KEY -o IdentitiesOnly=yes -o PubkeyAuthentication=yes -o PreferredAuthentications=publickey -o StrictHostKeyChecking=no -o ConnectTimeout=10 -o LogLevel=ERROR"

command -v gh >/dev/null 2>&1 || { say "$(hostname) 无 gh，仅监控模式，跳过（缺口请人工或主控处理）"; exit 0; }
# 一次取 name/status/busy/id：name 维持原「按注册名计数」口径，status 供 2b) 僵尸判据用
RTAB=$(gh api "repos/$REPO/actions/runners?per_page=100" --jq '.runners[] | [.name, .status, (.busy|tostring), (.id|tostring)] | @tsv' 2>/dev/null) || { say "gh api 失败，本轮跳过"; exit 1; }
NAMES=$(printf '%s\n' "$RTAB" | cut -f1)

gh label create ci-alert --repo "$REPO" --color B60205 --description "自建 runner 池告警（lane-reconcile 自动开单）" >/dev/null 2>&1 || true
collect_host_alerts

need=0; for t in $WATCH; do need=$((need + ${t##*:})); done; for t in $TARGETS; do need=$((need + ${t##*:})); done
online=$(printf '%s\n' "$NAMES" | grep -c '^topems-' || true)
say "run online=$online need=$need standby=$STANDBY"
[ "$online" -lt "$need" ] && alert "池子在线 $online < 目标 $need"

for t in $WATCH; do
  H=${t%%:*}; N=${t##*:}
  cur=$(printf '%s\n' "$NAMES" | grep -c "^topems-$H-" || true)
  [ "$cur" -lt "$N" ] && say "WARN $H 在线注册 $cur < 目标 $N（目录布局不同，补建需人工）"
done

labels_for(){
  case $1 in
    ws10) echo 'self-hosted,Linux,X64,topems-ci,lane-1,lane-2,tail,heavy,io' ;;
    ws09) echo 'self-hosted,Linux,X64,topems-ci,lane-1,lane-2,heavy,io' ;;
    *)    echo 'self-hosted,Linux,X64,topems-ci,lane-1,lane-2,io' ;;
  esac
}

# 原地重注册：目录在、但 GitHub 侧已无该名字（长时间离线被服务端自动删除注册）
rereg_in_place(){
  local H=$1 i=$2 TOK=$3
  local LBL; LBL=$(labels_for "$H")
  local pad; pad=$(printf '%02d' "$i")
  cat > "/tmp/lane_fix_${H}_$i.sh" <<EOS
set -u
i=$i; tok='$TOK'; lbl='$LBL'; H='$H'
d=/opt/gh/runner-\$i
u=actions.runner.paulwy-TOPEMS.topems-\$H-\$(printf %02d \$i).service
nm=topems-\$H-\$(printf %02d \$i)
cd "\$d" || { echo "DIR_MISSING"; exit 1; }
sudo -n /usr/bin/systemctl stop "\$u" 2>/dev/null
sudo -n ./svc.sh uninstall >/dev/null 2>&1
sudo -u tykj -H ./config.sh remove --token "\$tok" >/dev/null 2>&1
rm -f .runner .credentials .credentials_rsaparams
out=\$(sudo -u tykj -H ./config.sh --unattended --url 'https://github.com/paulwy/TOPEMS' --token "\$tok" --name "\$nm" --labels "\$lbl" --work "_work-\$i" --replace 2>&1 | grep -aE 'Runner successfully added|Error|Failed|Cannot' | tail -2)
echo "CONFIG=\$(printf '%s' "\$out" | tr '\n' ' ')"
sudo -n ./svc.sh install tykj >/dev/null 2>&1
sudo -n /usr/bin/systemctl enable "\$u" >/dev/null 2>&1
sudo -n /usr/bin/systemctl start "\$u" 2>/dev/null; sleep 5
echo "UNIT=\$(systemctl is-active \$u)"
EOS
  local out
  out=$(ssh $SSHO admin@$H "bash -s" < "/tmp/lane_fix_${H}_$i.sh" 2>&1 | tr -d '\r' | grep -av 'post-quantum\|store now\|openssh')
  say "$H: 原地重注册 runner-$i → topems-$H-$pad :: $(printf '%s' "$out" | tr '\n' ' ')"
  if printf '%s' "$out" | grep -q 'UNIT=active'; then
    say "$H: topems-$H-$pad 已恢复 active"
  else
    alert "$H: topems-$H-$pad 原地重注册失败（$(printf '%s' "$out" | tr '\n' ' ' | cut -c1-120)）"
  fi
}

# 2b) GitHub 侧 offline + 本机 listener 存活 + 无 Worker → 僵尸会话，受控重启该单元
#     2027-01-02 WS03 topems-ws03-07 实测形态：listener 进程活着、累计 CPU 极小、
#     _diag 里无 error，GitHub 侧却判 offline 数小时。宿主两套自愈都覆盖不到它：
#       · runner-lane-guard.sh 只看 enabled/active（active 就跳过）；
#       · topems-runner-watchdog.sh 只看「active 但无 listener 进程」。
#     判据必须取 GitHub 侧状态，而 7 台宿主既无 gh 也无 /etc/topems/gh-token
#     （2027-01-02 实测 WS03：无 gh、无 token，只有 curl/jq），令牌只在控制面 ⇒
#     检测放控制面、动作放宿主：ssh 走 admin@<ip> → wsl.exe -d <distro> -u root，
#     不向宿主扩散凭据，也不新增 unit（沿用 WS04 5 分钟一轮的 reconciliation 窗口）。
#     防误杀（对齐 docs/ci/runner-policy.md「status=offline 与可派发性脱钩」）：
#       · 连续 offline ≥ OFFLINE_MIN（默认 600s），中间隔 OFFLINE_RESAMPLE_SEC 二次采样，
#         过滤重启窗口/心跳抖动的瞬态；
#       · 动作前由宿主自证 active + 本 lane listener≥1 + 该单元 cgroup 内 Worker=0 +
#         单元运行时长 ≥ ZOMBIE_MIN_UPTIME（默认 300s，避开「start→stop→start」重启回环：
#         回环单元的 uptime 只有十几秒，重启只会让回环更快）；
#       · 单 lane 在 ZOMBIE_WINDOW（默认 2h）内最多重启 ZOMBIE_MAX_RESTART（默认 3）次，
#         超出只告警不再动手，避免把「真的连不上」放大成刷屏重启。
ZOMBIE_STATE=/home/tykj/.local/state/topems-zombie.tsv
HOSTIP=${TOPEMS_HOST_IP:-/etc/topems/host-ip.tsv}
OFFLINE_MIN=${OFFLINE_MIN:-600}
OFFLINE_RESAMPLE_SEC=${OFFLINE_RESAMPLE_SEC:-20}
OFFLINE_VERIFY_SEC=${OFFLINE_VERIFY_SEC:-25}
ZOMBIE_MIN_UPTIME=${ZOMBIE_MIN_UPTIME:-300}
ZOMBIE_MAX_RESTART=${ZOMBIE_MAX_RESTART:-3}
ZOMBIE_WINDOW=${ZOMBIE_WINDOW:-7200}
ZOMBIE_ALERT_GAP=${ZOMBIE_ALERT_GAP:-3600}

# host-ip.tsv 是「人在哪、怎么连」的单一事实源（host → ip/disto），不要在这里硬编码 IP
host_of(){
  awk -F'\t' -v h="$1" '!/^#/ && tolower($1)==h {print $2"\t"$3; exit}' "$HOSTIP" 2>/dev/null
}
zombie_state_line(){
  awk -F'\t' -v n="$1" '$1==n{print $2"\t"$3"\t"$4"\t"$5; exit}' "$ZOMBIE_STATE" 2>/dev/null
}

zombie_heal(){
  local now cands still newstate name id hk idx ip distro sl first rest lastr lasta age out ver map
  mkdir -p /home/tykj/.local/state
  now=$(date +%s)
  cands=$(printf '%s\n' "$RTAB" | awk -F'\t' '$2!="online" && $1 ~ /^topems-ws[0-9][0-9]-[0-9][0-9]$/ {print $1"\t"$2"\t"$4}')
  if [ -z "$cands" ]; then
    say "zombie: GitHub 侧无 offline lane，跳过"
    return 0
  fi
  say "zombie: GitHub 判 offline $(printf '%s\n' "$cands" | wc -l) 条，${OFFLINE_RESAMPLE_SEC}s 后二次采样"
  sleep "$OFFLINE_RESAMPLE_SEC"
  still=""
  while IFS=$'\t' read -r name _ id; do
    [ -z "${name:-}" ] && continue
    ver=$(gh api "repos/$REPO/actions/runners/$id" --jq '.status' 2>/dev/null || true)
    if [ "${ver:-}" = "online" ]; then
      say "zombie: $name 二次采样已 online（瞬态，不动）"
      continue
    fi
    still="${still}${name}"$'\t'"${ver:-unknown}"$'\t'"$id"$'\n'
  done <<< "$cands"
  if [ -z "$still" ]; then
    say "zombie: 二次采样后无持续 offline"
    return 0
  fi

  newstate=""
  while IFS=$'\t' read -r name _ id; do
    [ -z "${name:-}" ] && continue
    hk=${name#topems-}; hk=${hk%%-*}
    idx=${name##*-}
    idx=$((10#$idx))
    sl=$(zombie_state_line "$name")
    first=$(printf '%s' "$sl" | cut -f1)
    rest=$(printf '%s' "$sl" | cut -f2)
    lastr=$(printf '%s' "$sl" | cut -f3)
    lasta=$(printf '%s' "$sl" | cut -f4)
    first=${first:-$now}; rest=${rest:-0}; lastr=${lastr:-0}; lasta=${lasta:-0}
    age=$((now - first))

    if [ "$age" -lt "$OFFLINE_MIN" ]; then
      say "zombie: $name offline 持续 ${age}s（<${OFFLINE_MIN}s 门槛），本轮不动"
    elif [ "$STANDBY" = "1" ] && [ "$age" -lt 900 ]; then
      say "zombie: $name 冷备未到 900s 接管门槛，本轮不动"
    elif [ "$rest" -ge "$ZOMBIE_MAX_RESTART" ] && [ $((now - lastr)) -lt "$ZOMBIE_WINDOW" ]; then
      if [ $((now - lasta)) -ge "$ZOMBIE_ALERT_GAP" ]; then
        alert "$name 持续 offline ${age}s，${ZOMBIE_WINDOW}s 内已重启 ${rest} 次仍未恢复，停止自动重启，需人工"
        lasta=$now
      fi
    else
      map=$(host_of "$hk")
      ip=$(printf '%s' "$map" | cut -f1)
      distro=$(printf '%s' "$map" | cut -f2)
      if [ -z "$ip" ]; then
        say "zombie: $name 的宿主 $hk 不在 $HOSTIP，跳过"
      else
        distro=${distro:-Ubuntu}
        cat > "/tmp/zombie_${name}.sh" <<EOS
set -u
u=actions.runner.paulwy-TOPEMS.$name.service
d=/opt/gh/runner-$idx
st=\$(systemctl is-active "\$u" 2>/dev/null || true)
l=\$(pgrep -fc "\$d/bin/Runner.Listener run" 2>/dev/null || true)
cg=\$(systemctl show -p ControlGroup --value "\$u" 2>/dev/null)
w=0
if [ -n "\$cg" ]; then
  for p in \$(cat "/sys/fs/cgroup\$cg/cgroup.procs" 2>/dev/null); do
    tr '\\0' ' ' < "/proc/\$p/cmdline" 2>/dev/null | grep -q 'Runner\\.Worker' && w=\$((w+1))
  done
fi
ts=\$(systemctl show -p ActiveEnterTimestamp --value "\$u" 2>/dev/null)
up=0
if [ -n "\$ts" ]; then
  s0=\$(date -d "\$ts" +%s 2>/dev/null || echo 0)
  [ "\$s0" -gt 0 ] && up=\$(( \$(date +%s) - s0 ))
fi
echo "PRE active=\${st:-?} listener=\${l:-0} workers=\$w uptime=\${up}s unit=\$u"
if [ "\${st:-}" != "active" ] || [ "\${l:-0}" -eq 0 ] || [ "\$w" -ne 0 ] || [ "\$up" -lt $ZOMBIE_MIN_UPTIME ]; then
  echo "SKIP 宿主侧未自证通过（需 active + listener≥1 + Worker=0 + uptime≥$ZOMBIE_MIN_UPTIME s）"
  exit 0
fi
RUNNER_RESTART_OK=1 systemctl restart "\$u" 2>/dev/null
sleep 6
echo "AFTER active=\$(systemctl is-active "\$u" 2>/dev/null || true) listener=\$(pgrep -fc "\$d/bin/Runner.Listener run" 2>/dev/null || true)"
EOS
        out=$(ssh $SSHO "admin@$ip" "wsl.exe -d $distro -u root -- bash -s" < "/tmp/zombie_${name}.sh" 2>&1 | tr -d '\r' | grep -av 'post-quantum\|store now\|openssh')
        say "zombie: $name（$hk/$ip）→ $(printf '%s' "$out" | tr '\n' ' ')"
        if printf '%s' "$out" | grep -q '^AFTER'; then
          rest=$((rest+1)); lastr=$now
          sleep "$OFFLINE_VERIFY_SEC"
          ver=$(gh api "repos/$REPO/actions/runners/$id" --jq '.status' 2>/dev/null || true)
          if [ "${ver:-}" = "online" ]; then
            say "zombie: $name 重启后 GitHub 侧已 online，恢复"
            first=0
          else
            alert "$name 重启后 GitHub 侧仍为 ${ver:-未知}（offline 已 ${age}s），需人工"
            lasta=$now
          fi
        elif printf '%s' "$out" | grep -q '^SKIP'; then
          if [ $((now - lasta)) -ge "$ZOMBIE_ALERT_GAP" ]; then
            alert "$name GitHub 侧 offline ${age}s，但宿主侧未自证通过（$(printf '%s' "$out" | tr '\n' ' ' | cut -c1-140)），本轮不动手"
            lasta=$now
          fi
        else
          alert "$name 宿主 $hk($ip) 不可达或动作失败：$(printf '%s' "$out" | tr '\n' ' ' | cut -c1-140)"
          lasta=$now
        fi
      fi
    fi

    if [ "$first" -gt 0 ]; then
      newstate="${newstate}${name}"$'\t'"${first}"$'\t'"${rest}"$'\t'"${lastr}"$'\t'"${lasta}"$'\n'
    fi
  done <<< "$still"
  printf '%s' "$newstate" > "$ZOMBIE_STATE"
  return 0
}

# 2b) 僵尸会话自愈（GitHub 侧 offline 判据）
zombie_heal

now=$(date +%s); : > "${STATE}.new"
for t in $TARGETS; do
  H=${t%%:*}; N=${t##*:}
  cur=$(printf '%s\n' "$NAMES" | grep -c "^topems-$H-" || true)
  if [ "$cur" -ge "$N" ]; then continue; fi
  first=$(awk -F'\t' -v h="$H" '$1==h{print $2; exit}' "$STATE" 2>/dev/null)
  [ -z "$first" ] && first=$now
  printf '%s\t%s\n' "$H" "$first" >> "${STATE}.new"
  age=$((now - first))
  say "$H: 在线注册 $cur < 目标 $N（缺口已持续 ${age}s）"

  if [ "$STANDBY" = "1" ] && [ "$age" -lt 900 ]; then
    say "$H: 冷备未到 900s 接管门槛，本轮不动"
    continue
  fi
  if ssh $SSHO admin@$H "test -f /opt/gh/.lane-freeze" 2>/dev/null; then
    say "$H: 存在 /opt/gh/.lane-freeze（人工冻结），本轮不补建"
    continue
  fi
  idx=$(ssh $SSHO admin@$H "for i in \$(seq 1 $N); do [ -d /opt/gh/runner-\$i ] || { echo \$i; break; }; done" 2>/dev/null | tr -d '\r')
  if [ -z "$idx" ]; then
    for i in $(seq 1 "$N"); do
      pad=$(printf '%02d' "$i")
      if ! printf '%s\n' "$NAMES" | grep -qx "topems-$H-$pad"; then
        TOK=$(gh api -X POST "repos/$REPO/actions/runners/registration-token" --jq .token 2>/dev/null) || { say "$H: token 获取失败"; continue; }
        rereg_in_place "$H" "$i" "$TOK"
      fi
    done
    continue
  fi
  nn=$(printf '%02d' "$idx")
  TOK=$(gh api -X POST "repos/$REPO/actions/runners/registration-token" --jq .token 2>/dev/null) || { say "$H: token 获取失败"; continue; }
  LBL=$(labels_for "$H")
  cat > /tmp/lane_add_$H.sh <<EOS
set -u
d=/opt/gh/runner-$idx
u=actions.runner.paulwy-TOPEMS.topems-$H-$nn.service
if [ ! -d "\$d" ]; then
  sudo rsync -a --exclude '_work*' --exclude '.runner*' --exclude '.credentials*' --exclude '.service' --exclude '.path' --exclude '.env' --exclude '_diag' /opt/gh/runner-1/ "\$d"/ && sudo chown -R tykj:tykj "\$d" || { echo "TPL_FAIL"; exit 1; }
fi
cd "\$d" || exit 1
ts=\$(date +%s)
for f in .runner .runner_migrated .credentials .credentials_rsaparams .service .env .path; do [ -e "\$f" ] && mv -f "\$f" "\$f.old.\$ts"; done
sudo -u tykj -H ./config.sh --unattended --url 'https://github.com/paulwy/TOPEMS' --token '$TOK' --name 'topems-$H-$nn' --labels '$LBL' --work "_work-$idx" --replace 2>&1 | grep -aE 'Runner successfully added|Error|Failed|Cannot' | tail -1
sudo ./svc.sh install tykj >/dev/null 2>&1
sudo /usr/bin/systemctl enable "\$u" >/dev/null 2>&1
sudo /usr/bin/systemctl start "\$u"; sleep 4
echo "UNIT=\$(systemctl is-active \$u)"
EOS
  timeout 90 scp $KEY -o StrictHostKeyChecking=no -o ConnectTimeout=10 /tmp/lane_add_$H.sh admin@$H:C:/Temp/ >/dev/null 2>&1
  out=$(ssh $SSHO admin@$H "bash -s" < /tmp/lane_add_$H.sh 2>&1 | tr -d '\r' | grep -av 'post-quantum\|store now\|openssh')
  say "$H: 补 runner-$idx → topems-$H-$nn :: $(printf '%s' "$out" | tr '\n' ' ')"
done
mv -f "${STATE}.new" "$STATE" 2>/dev/null || true
exit 0
