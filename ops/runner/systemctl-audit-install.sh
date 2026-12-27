#!/bin/bash
# systemctl-audit-install.sh —— 安装/自愈 /usr/bin/systemctl 审计包装层（幂等）。
# 用法：systemctl-audit-install.sh [源文件，默认 /usr/local/bin/systemctl-audit.sh]
# 两种情况都覆盖：
#   a) 当前 /usr/bin/systemctl 是壳（我们装的）→ 直接换成新版本；
#   b) 当前是 systemd 真身（apt 升级覆盖过）→ 先把它搬成 /usr/bin/systemctl.real，再装壳。
set -eu
SRC="${1:-/usr/local/bin/systemctl-audit.sh}"
TGT=/usr/bin/systemctl
REAL=/usr/bin/systemctl.real

[ -f "$SRC" ] || { echo "缺源文件 $SRC" >&2; exit 1; }

is_wrapper=0
grep -qa 'systemctl 审计' "$TGT" 2>/dev/null && is_wrapper=1

if [ "$is_wrapper" = "0" ]; then
  if [ ! -x "$REAL" ]; then
    echo "把真身 $TGT 搬到 $REAL" >&2
    cp -a "$TGT" "$REAL"
  fi
fi

# 真身必须存在且不是壳，否则装完就是递归调用
[ -x "$REAL" ] || { echo "缺真身 $REAL，拒绝安装" >&2; exit 1; }
grep -qa 'systemctl 审计' "$REAL" 2>/dev/null && { echo "$REAL 也是壳，拒绝安装" >&2; exit 1; }

install -m 0755 -o root -g root "$SRC" "$TGT.new"
mv -f "$TGT.new" "$TGT"
echo "installed wrapper sha=$(sha256sum "$TGT" | cut -c1-12) real=$REAL size=$(stat -c %s "$REAL")"
