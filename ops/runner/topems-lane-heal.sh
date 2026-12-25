#!/bin/bash
# 注册级自愈：GitHub 侧缺失的 lane 自动重建注册（hold 名单内的不处理）
# 设计原则：只补「缺失」，不碰正在跑的 lane；重注册前确认无 Runner.Worker
exec 9>/var/lock/topems-lane-heal.lock; flock -n 9 || exit 0
LOG=/var/log/topems-lane-heal.log
INV=/etc/topems/lane-inventory.tsv
HOLD=/etc/topems/lane-hold
export HOME=/home/tykj
# 口令从受控文件读取（root:root 600），不再硬编码
SSH_PW=$(sudo -n cat /etc/topems/ssh-pw 2>/dev/null)
[ -z "$SSH_PW" ] && SSH_PW="${TOPEMS_SSH_PW:-}"
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }
[ -r "$INV" ] || exit 0
LIST=$(sudo -n -u tykj -H gh api "repos/paulwy/TOPEMS/actions/runners?per_page=100" --jq '.runners[].name' 2>/dev/null)
if [ -z "$LIST" ]; then say "WARN GitHub 列表获取失败，跳过"; exit 0; fi
TOK=""
for h in ws01 ws03 ws06 ws08 ws09 ws10; do :; done
ssh_of(){ case $1 in
  ws10) echo "sudo -n -u tykj -H ssh -i /root/.ssh/id_ed25519_topems -o BatchMode=yes -o StrictHostKeyChecking=no -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.106";;
  ws03|ws07) echo "sudo -n -u tykj -H ssh -o BatchMode=yes -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.$([ "$1" = ws03 ] && echo 103 || echo 107)";;
  ws01) echo "sshpass -p $SSH_PW sudo -n -u tykj -H ssh -o StrictHostKeyChecking=no -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.101";;
  ws06) echo "sshpass -p $SSH_PW sudo -n -u tykj -H ssh -o StrictHostKeyChecking=no -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.110";;
  ws08) echo "sshpass -p $SSH_PW sudo -n -u tykj -H ssh -o StrictHostKeyChecking=no -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.108";;
  ws09) echo "sshpass -p $SSH_PW sudo -n -u tykj -H ssh -o StrictHostKeyChecking=no -o PreferredAuthentications=password -o PubkeyAuthentication=no -o ConnectTimeout=12 -o LogLevel=ERROR admin@192.168.100.105";;
esac; }
distro_of(){ case $1 in ws03|ws07) echo Ubuntu-26.04;; *) echo Ubuntu;; esac; }
healed=0
while IFS=$'\t' read -r name host idx labels dir; do
  [ -z "$name" ] && continue
  grep -qx "$name" <<< "$LIST" && continue
  grep -qx "$name" "$HOLD" 2>/dev/null && { say "HOLD $name 跳过（有意下线）"; continue; }
  [ -n "$TOK" ] || TOK=$(sudo -n -u tykj -H bash -c 'cd /home/tykj && gh api -X POST repos/paulwy/TOPEMS/actions/runners/registration-token --jq .token' 2>/dev/null)
  [ -z "$TOK" ] && { say "WARN token 获取失败，中止本轮"; break; }
  d=$(distro_of "$host"); ss=$(ssh_of "$host")
  out=$(cat <<RE | timeout 180 $ss "wsl.exe -d $d -u root -- bash -s" 2>&1 | tr -d '\0\r'
cd "$dir" 2>/dev/null || { echo MISSING_DIR; exit 0; }
pgrep -fc "$dir/bin/Runner.Worker" >/dev/null 2>&1 && { echo BUSY; exit 0; }
TS=\$(date +%H%M%S)
for f in .runner .runner_migrated .credentials .credentials_rsaparams .service .env .path; do [ -e "\$f" ] && mv -f "\$f" "\$f.old.\$TS"; done
sudo -n -u tykj -H ./config.sh --unattended --url https://github.com/paulwy/TOPEMS --token $TOK --name $name --labels "$labels" --work "_work-$idx" --replace 2>&1 | grep -aE 'Runner successfully|Error|Failed|Cannot' | tail -1
sudo -n ./svc.sh install tykj >/dev/null 2>&1
systemctl enable --now actions.runner.paulwy-TOPEMS.$name.service >/dev/null 2>&1
sleep 4; systemctl is-active actions.runner.paulwy-TOPEMS.$name.service
RE
)
  say "HEAL $name ($host) -> $(echo "$out" | tr '\n' ' ' | cut -c1-160)"
  healed=$((healed+1))
done < "$INV"
[ "$healed" -gt 0 ] && say "本轮重建 $healed 个 lane"
[ -x /usr/local/sbin/topems-label-reconcile.sh ] && /usr/local/sbin/topems-label-reconcile.sh
if [ -f "$LOG" ]; then c=$(wc -l < "$LOG"); [ "$c" -gt 2000 ] && { tail -600 "$LOG" > "$LOG.tmp"; mv "$LOG.tmp" "$LOG"; }; fi
exit 0
