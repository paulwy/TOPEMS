#!/bin/bash
# TOPEMS lane reconcile v7（webhook 走 env 文件；v6：汇聚名单/私钥/文案）
#   主控：WS04 WSL（无 STANDBY，立即补建）
#   冷备：WS09（STANDBY=1，同一缺口持续 15 分钟才动手；缺 gh/密钥时只告警）
#   v4：区分「目录缺」与「注册被 GitHub 侧回收」，后者原地重注册
#   v6：① 汇聚名单补上 ws01（此前 8 台里唯独它不被收集）；② 去掉 sshpass+明文密码，
#       一律走池私钥（ws06/ws08 用 key 早就能连）；③ 看门狗日志 0 字节时提示改成"无告警"，
#       不再误报"不可达"；④ 同机 scp 也改 key。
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
NAMES=$(gh api "repos/$REPO/actions/runners?per_page=100" --jq '.runners[].name' 2>/dev/null) || { say "gh api 失败，本轮跳过"; exit 1; }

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
