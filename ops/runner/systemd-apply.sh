#!/usr/bin/env bash
# systemd-apply.sh — 按 /etc/topems/systemd-manifest.tsv 把仓库 ops/runner 下的
# unit / drop-in 安装到 /etc/systemd/system（唯一事实源 = manifest + 仓库文件）。
#
# 默认 dry-run，只报告不落盘；--apply 才写，写完只做一次 daemon-reload。
# 不做 enable / disable / start / restart / stop：新配置对"下一次启动"生效，
# 在跑 job 不受影响。
#
# path 以 / 开头时视为绝对路径（脚本类，如 /usr/local/bin/xxx.sh），否则相对 /etc/systemd/system。
# path 以 /mnt/c/ 开头 → Windows 侧计划任务载荷（drvfs）：只落字节，属主/ACL 交 Windows，
# 且不参与 daemon-reload；hosts 列按实际部署集合分组，同一路径不同内容可多行。
#
# 第 5 列 mode（2026-12-31 加，可选）：4 位八进制期望权限。给定时一律按它落盘（优先于
#   扩展名推定——扩展名推定会把无扩展名的 /etc/sudoers.d/tykj-runner 写成 0755，sudo 不接受）；
#   空或 "-" 时回落到老规则（*.service|*.timer|*.conf → 0644，其余 0755）。4 列老清单行为不变。
#
# 用法：
#   systemd-apply.sh --src <含 ops/runner 的目录>            # 体检（默认）
#   systemd-apply.sh --src <dir> --apply                     # 落盘
#   systemd-apply.sh --src <dir> --brief                     # 只打摘要
# 退出码：0 全部一致（或 --apply 成功）  1 存在差异/源不匹配  2 用法或环境错误
set -uo pipefail

MANIFEST="${TOPEMS_MANIFEST:-/etc/topems/systemd-manifest.tsv}"
SYSD="${TOPEMS_SYSD:-/etc/systemd/system}"
BACKUP_ROOT="${TOPEMS_BACKUP_DIR:-/var/backups/topems-systemd}"
SRC=""
APPLY=0
BRIEF=0
MY_HOST="${TOPEMS_HOST:-$(hostname)}"
TS="$(date +%Y%m%d-%H%M%S)"

die() { echo "ERR $*" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --src) SRC="${2:-}"; shift 2;;
    --src=*) SRC="${1#*=}"; shift;;
    --apply) APPLY=1; shift;;
    --brief) BRIEF=1; shift;;
    --host) MY_HOST="${2:-}"; shift 2;;
    --manifest) MANIFEST="${2:-}"; shift 2;;
    -h|--help) sed -n '2,18p' "$0"; exit 0;;
    *) die "未知参数 $1";;
  esac
done

[ -r "$MANIFEST" ] || die "manifest 不可读：$MANIFEST"
[ -n "$SRC" ] || die "缺少 --src（仓库 ops/runner 所在目录，如 --src /tmp/topems-src）"
[ -d "$SRC/ops/runner" ] || die "$SRC/ops/runner 不存在，--src 要指到仓库根"

BAK=""
if [ "$APPLY" -eq 1 ]; then
  BAK="$BACKUP_ROOT/$TS"
  mkdir -p "$BAK" || die "无法创建备份目录 $BAK"
fi

ok=0; drift=0; miss=0; badsrc=0; wrote=0; wrote_win=0

while IFS=$'\t' read -r path hosts want src mode; do
  case "$path" in ''|\#*) continue;; esac
  [ "$path" = "path" ] && continue
  [ -n "${src:-}" ] || continue
  if [ "$hosts" != "all" ]; then
    case ",$hosts," in *",$MY_HOST,"*) ;; *) continue;; esac
  fi

  sfile="$SRC/$src"
  if [ ! -f "$sfile" ]; then
    printf 'NO-SRC  %-46s %s\n' "$path" "$src"
    badsrc=$((badsrc+1)); continue
  fi
  got="$(sha256sum "$sfile" | cut -c1-64)"
  if [ "$got" != "$want" ]; then
    printf 'SRC-BAD %-46s want=%s got=%s\n' "$path" "${want:0:12}" "${got:0:12}"
    badsrc=$((badsrc+1)); continue
  fi

  case "$path" in
    /*) tfile="$path" ;;
    *)  tfile="$SYSD/$path" ;;
  esac
  if [ ! -e "$tfile" ]; then
    state=MISSING; miss=$((miss+1))
  else
    cur="$(sha256sum "$tfile" | cut -c1-64)"
    if [ "$cur" = "$want" ]; then
      # 内容对了还要看权限：清单声明了 mode 且实测不符 → 仍算待修（MODE），否则会「内容对、权限错」静默放过
      wm="${mode:--}"
      case "$wm" in
        ''|-) state=OK; ok=$((ok+1)) ;;
        *)
          cm="$(stat -c %a "$tfile" 2>/dev/null || echo -)"
          a_m="${cm#0}"; b_m="${wm#0}"     # stat 给 644、清单写 0644，去前导 0 再比
          if [ "$a_m" = "-" ] || [ "$a_m" = "$b_m" ]; then state=OK; ok=$((ok+1))
          else state=MODE; drift=$((drift+1)); fi ;;
      esac
    else state=DRIFT; drift=$((drift+1)); fi
  fi
  [ "$BRIEF" -eq 1 ] && [ "$state" = "OK" ] && continue
  [ "$state" = "OK" ] || printf '%-7s %s\n' "$state" "$path"

  if [ "$state" != "OK" ] && [ "$APPLY" -eq 1 ]; then
    if [ -e "$tfile" ]; then
      mkdir -p "$BAK/$(dirname "$path")"
      cp -a "$tfile" "$BAK/$path"
    fi
    case "${mode:--}" in
      ''|-)
        case "$tfile" in
          *.service|*.timer|*.conf) _m=0644 ;;
          *) _m=0755 ;;
        esac ;;
      *)
        # 清单显式声明：优先于扩展名推定（无扩展名的 sudoers 就是靠这条拿到 0440）
        _m="$mode" ;;
    esac
    case "$tfile" in
      /home/tykj/*) _o=tykj; _g=tykj ;;
      *)            _o=root; _g=root ;;
    esac
    case "$tfile" in
      /mnt/c/*)
        # Windows 载荷：cp 只写字节（drvfs 上 chmod/chown 无效），ACL 由 Windows 侧管
        if cp -f "$sfile" "$tfile"; then wrote_win=$((wrote_win+1)); else echo "WRITE-FAIL $tfile" >&2; badsrc=$((badsrc+1)); fi ;;
      *)
        if install -D -m "$_m" -o "$_o" -g "$_g" "$sfile" "$tfile"; then
          wrote=$((wrote+1)); changed+=("$path")
        else
          echo "WRITE-FAIL $tfile" >&2; badsrc=$((badsrc+1))
        fi ;;
    esac
  fi
done < "$MANIFEST"

if [ "$wrote" -gt 0 ] || [ "${wrote_win:-0}" -gt 0 ]; then
  [ "$wrote" -gt 0 ] && systemctl daemon-reload && echo "已写入 $wrote 个 systemd 文件（unit/drop-in 落 $SYSD，脚本落各自绝对路径），daemon-reload 完成（未 enable/restart，新配置对下次启动生效）"
  [ "${wrote_win:-0}" -gt 0 ] && echo "已写入 $wrote_win 个 Windows 载荷（/mnt/c 只落字节，属主/ACL 由 Windows 侧管理，无需 daemon-reload）"
  echo "备份：$BAK"
else
  echo "合计 ok=$ok drift=$drift missing=$miss src_bad=$badsrc｜$([ "$APPLY" -eq 1 ] && echo "已 apply，无需写入" || echo "dry-run，未改动任何文件")"
fi

# apply 模式下 drift/miss 已就地写入解决，只剩源不匹配或无源才算失败
if [ "$APPLY" -eq 1 ]; then
  [ "$badsrc" -gt 0 ] && exit 1
  exit 0
fi
[ $((drift + miss + badsrc)) -gt 0 ] && exit 1
exit 0
