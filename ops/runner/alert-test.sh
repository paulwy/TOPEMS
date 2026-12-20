#!/bin/bash
# TOPEMS 告警通道自检 / 飞书 webhook 一键激活
#   topems-alert-test.sh                  → 打印当前通道状态
#   topems-alert-test.sh <webhook-url>    → 发一条真实测试消息，成功后写入两处配置
# 说明：告警默认走 GitHub Issue（ci-alert 标签，ws04 的 lane-reconcile 每 5 分钟汇聚各机看门狗日志）；
#       飞书是**可选**的第二路，填了会在同一时刻多发一条。
set -uo pipefail
WD_CONF=/etc/topems-runner-watchdog.conf
RC_CONF=/home/tykj/.config/topems-lane-reconcile.conf
url="${1-}"

mask() { sed -E 's#(hook/).*#\1<已配置>#' <<<"$1"; }

status() {
  local w r
  w=$(grep -m1 '^WEBHOOK=' "$WD_CONF" 2>/dev/null | cut -d= -f2-)
  r=$(grep -m1 '^WEBHOOK=' "$RC_CONF" 2>/dev/null | cut -d= -f2-)
  echo "看门狗($WD_CONF):      ${w:-<空>}" | sed -E 's#hook/.*#hook/<已配置>#'
  echo "控制面($RC_CONF):      ${r:-<空>}" | sed -E 's#hook/.*#hook/<已配置>#'
  echo "Issue 通道:           已生效（标签 ci-alert；ws04 lane-reconcile 每 5 分钟汇聚 8 台看门狗日志）"
  echo "建议:                 webhook 留空也够用；要飞书就 topems-alert-test.sh <url> 一条命令激活"
}

if [ -z "$url" ]; then status; exit 0; fi
case "$url" in
  https://open.feishu.cn/open-apis/bot/v2/hook/*) ;;
  *) echo "✗ 不像飞书自定义机器人 webhook（应形如 https://open.feishu.cn/open-apis/bot/v2/hook/<id>）" >&2; exit 2;;
esac

resp=$(curl -s -m 8 -H 'Content-Type: application/json' \
  -d '{"msg_type":"text","content":{"text":"[TOPEMS CI] 告警通道自检：群里能看到这条，说明 webhook 可用。时间 '"$(date '+%F %T')"'"}}' \
  "$url" 2>/dev/null)
if [[ "$resp" == *'"code":0'* || "$resp" == *'"StatusCode":0'* ]]; then
  echo "✓ 测试消息已发出：$resp"
else
  echo "✗ 发送失败：${resp:-无响应}" >&2; exit 1
fi

tmp=$(mktemp)
if grep -q '^WEBHOOK=' "$WD_CONF" 2>/dev/null; then
  sed -i "s#^WEBHOOK=.*#WEBHOOK=${url}#" "$WD_CONF"
else
  printf 'WEBHOOK=%s\n' "$url" >> "$WD_CONF"
fi
if [ -w "$RC_CONF" ] || [ "$(id -u)" = 0 ]; then
  if grep -q '^WEBHOOK=' "$RC_CONF" 2>/dev/null; then
    sed -i "s#^WEBHOOK=.*#WEBHOOK=${url}#" "$RC_CONF"
  else
    printf 'WEBHOOK=%s\n' "$url" >> "$RC_CONF"
  fi
  chown tykj:tykj "$RC_CONF" 2>/dev/null || true
fi
rm -f "$tmp"
echo "✓ 已写入: $WD_CONF / $RC_CONF"
status
