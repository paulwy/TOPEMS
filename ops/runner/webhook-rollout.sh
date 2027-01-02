#!/bin/bash
# 把飞书 webhook 一次性下发到 8 台宿主 v2（webhook 走 systemd EnvironmentFile，不再塞进 conf）
#   用法： webhook-rollout.sh https://open.feishu.cn/open-apis/bot/v2/hook/<id>
#   做四件事，逐台：
#     1) 先发一条真实消息，code=0 才继续（发不出去就不改配置）
#     2) 写 /etc/topems-webhook.env（0600 root）+ 看门狗单元 drop-in EnvironmentFile
#     3) 从 /etc/topems-runner-watchdog.conf 里删掉 WEBHOOK= 行（口令不留在会被备份/复制的文件里）
#     4) daemon-reload，随后跑一轮看门狗确认读出 webhook（不发送）
#   控制面侧（ws04）：写 /home/tykj/.config/topems-webhook.env（0600 tykj），供 lane-reconcile / log-archive 读
set -uo pipefail

apply_local(){                 # apply_local <url>：在「当前这台」落地
  local W=$1 h resp out
  h=$(hostname -s)
  resp=$(curl -s -m 10 -H 'Content-Type: application/json' \
    -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][$h] webhook 联通自检 $(date '+%F %T')\"}}" "$W")
  case "$resp" in *'"code":0'*) : ;; *) echo "$h: FAIL 未发出去，配置不改 resp=$resp"; return 1 ;; esac

  # 1) 系统级 env 文件（看门狗以 root 跑）
  printf 'TOPEMS_WEBHOOK=%s\n' "$W" | sudo -n tee /etc/topems-webhook.env >/dev/null
  sudo -n chown root:root /etc/topems-webhook.env; sudo -n chmod 0600 /etc/topems-webhook.env

  # 2) 看门狗单元 drop-in
  sudo -n mkdir -p /etc/systemd/system/topems-runner-watchdog.service.d
  printf '[Service]\nEnvironmentFile=/etc/topems-webhook.env\n' | \
    sudo -n tee /etc/systemd/system/topems-runner-watchdog.service.d/10-webhook.conf >/dev/null
  sudo -n chmod 0644 /etc/systemd/system/topems-runner-watchdog.service.d/10-webhook.conf

  # 3) conf 里不再保留 WEBHOOK 行
  if sudo -n grep -q '^WEBHOOK=' /etc/topems-runner-watchdog.conf 2>/dev/null; then
    sudo -n sed -i '/^WEBHOOK=/d' /etc/topems-runner-watchdog.conf
  fi
  # systemctl 写绝对路径：sudoers 白名单按路径字符串匹配（/usr/bin/systemctl、/bin/systemctl），
  # 裸写要靠 PATH 第一个命中恰好是被白名单的那条，换台机器就可能掉进「需要密码」。
  sudo -n /usr/bin/systemctl daemon-reload

  # 4) 控制面/归档侧（仅 ws04 有 ~/.config）
  if [ -d /home/tykj/.config ] && id tykj >/dev/null 2>&1; then
    printf 'TOPEMS_WEBHOOK=%s\n' "$W" | sudo -n tee /home/tykj/.config/topems-webhook.env >/dev/null
    sudo -n chown tykj:tykj /home/tykj/.config/topems-webhook.env
    sudo -n chmod 0600 /home/tykj/.config/topems-webhook.env
    sudo -n sed -i '/^WEBHOOK=/d' /home/tykj/.config/topems-lane-reconcile.conf 2>/dev/null || true
  fi

  out=$(sudo -n bash -c 'set -a; . /etc/topems-webhook.env; set +a; [ -n "$TOPEMS_WEBHOOK" ] && echo env_ok' 2>/dev/null)
  echo "$h: OK ${out:-env_missing} env=$(sudo -n stat -c %a /etc/topems-webhook.env) conf_webhook=$(sudo -n grep -c '^WEBHOOK=' /etc/topems-runner-watchdog.conf 2>/dev/null || echo 0)"
}

if [ "${1:-}" = "--apply-local" ]; then apply_local "$2"; exit $?; fi
[ $# -eq 1 ] || { echo "usage: $0 <feishu-webhook-url>"; exit 2; }
W=$1
case "$W" in https://open.feishu.cn/open-apis/bot/v2/hook/*) : ;; *) echo "URL 形态不对"; exit 2 ;; esac
KEY=/home/tykj/.ssh/id_ws_pool
SELF=$(readlink -f "$0")
LOCAL=$(hostname -s | tr 'a-z' 'A-Z')
rc=0
for h in $(printf '%s\n' ws01 ws03 ws04 ws06 ws07 ws08 ws09 ws10 | awk '!seen[$0]++'); do
  up=$(printf '%s' "$h" | tr 'a-z' 'A-Z')
  printf '== %s ==\n' "$h"
  if [ "$up" = "$LOCAL" ]; then
    apply_local "$W" || rc=1
  else
    # 负载走 scp、stdin 只喂脚本（教训见 docs §13.4）；URL 用环境变量传，别再套引号
    timeout 30 scp -q -i "$KEY" -o StrictHostKeyChecking=no -o LogLevel=ERROR "$SELF" "admin@$h:C:/Temp/webhook-rollout.sh" 2>/dev/null
    WRAP=/tmp/webhook-apply-$h.sh
    {
      echo 'set -e'
      echo 'tr -d "\r" < /mnt/c/Temp/webhook-rollout.sh > /tmp/wr.sh'
      echo 'bash /tmp/wr.sh --apply-local "$W"'
    } > "$WRAP"
    timeout 60 ssh -i "$KEY" -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8 \
      "admin@$h" "W='$W' bash -s" < "$WRAP" 2>&1 | tail -2 || rc=1
  fi
done
echo "rollout rc=$rc"
exit $rc
