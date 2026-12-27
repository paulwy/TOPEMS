#!/bin/bash
# systemctl-audit-install.sh —— 安装/自愈 /usr/bin/systemctl 审计包装层（幂等）。
# 用法：systemctl-audit-install.sh [源文件，默认 /usr/local/bin/systemctl-audit.sh]
#
# 两种情况：
#   a) 当前 /usr/bin/systemctl 是壳（含 marker）→ 只换壳版本，真身不动；
#   b) 当前是真身（apt 升级覆盖过）→ 把「这一个新真身」搬成 /usr/bin/systemctl.real，
#      旧 .real 先备份成 .bak-<时间戳>，再装壳。
#      （2026-12-27 修：早先只在 .real 不存在时才搬，apt 升级后 .real 已存在 →
#        新真身会被壳直接覆盖，版本回退且 .real 变陈旧。）
set -eu
SRC="${1:-/usr/local/bin/systemctl-audit.sh}"
TGT=/usr/bin/systemctl
REAL=/usr/bin/systemctl.real

[ -f "$SRC" ] || { echo "缺源文件 $SRC" >&2; exit 1; }

is_wrapper=0
grep -qa 'systemctl 审计' "$TGT" 2>/dev/null && is_wrapper=1

if [ "$is_wrapper" = "0" ]; then
  if [ -e "$REAL" ]; then
    bk="$REAL.bak-$(date +%Y%m%d%H%M%S)"
    cp -a "$REAL" "$bk" && echo "旧真身已备份到 $bk" >&2
  fi
  cp -a "$TGT" "$REAL" && echo "新真身已搬到 $REAL" >&2
fi

# 真身必须存在且不是壳，否则装完就是递归调用
[ -x "$REAL" ] || { echo "缺真身 $REAL，拒绝安装" >&2; exit 1; }
grep -qa 'systemctl 审计' "$REAL" 2>/dev/null && { echo "$REAL 也是壳，拒绝安装" >&2; exit 1; }

install -m 0755 -o root -g root "$SRC" "$TGT.new"
mv -f "$TGT.new" "$TGT"
echo "installed wrapper sha=$(sha256sum "$TGT" | cut -c1-12) real=$REAL size=$(stat -c %s "$REAL")"
