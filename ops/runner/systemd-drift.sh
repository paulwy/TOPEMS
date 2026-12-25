#!/usr/bin/env bash
# systemd-drift.sh —— 8 台宿主 systemd unit / drop-in 与仓库基线的只读漂移比对
#
# 定位：**只读**。只比对、只打印，绝不 install / daemon-reload / restart / enable。
# 基线：systemd-manifest.tsv（随仓库 ops/runner/ 分发）
#       每行 path<TAB>hosts<TAB>sha256<TAB>source；path 相对 /etc/systemd/system，
#       hosts 为 all 或逗号分隔宿主名。
#
# 用法：
#   systemd-drift.sh                          # 全 8 台
#   systemd-drift.sh --host WS03 --host WS07  # 只看指定台
#   systemd-drift.sh --manifest ./systemd-manifest.tsv
#   systemd-drift.sh --brief                  # 只列有问题的台
#
# 退出码：0 全一致；1 存在 DRIFT / MISSING / EXTRA；2 基线缺失或全部主机不可达

set -uo pipefail

SSH_PW_FILE=/etc/topems/ssh-pw
SSH_KEY=/home/tykj/.ssh/id_ws_pool
SSH_TIMEOUT=40
MANIFEST=""
BRIEF=0
ONLY=()

HOSTS=(
  "WS04|local|Ubuntu|-"
  "WS01|pspw|Ubuntu|admin@192.168.100.101"
  "WS03|ps|Ubuntu-26.04|admin@192.168.100.103"
  "WS06|pspw|Ubuntu|admin@192.168.100.110"
  "WS07|ps|Ubuntu-26.04|admin@192.168.100.107"
  "WS08|pspw|Ubuntu|admin@192.168.100.108"
  "WS09|pspw|Ubuntu|admin@192.168.100.105"
  "WS10|wsl|Ubuntu|admin@192.168.100.106"
)

while [ $# -gt 0 ]; do
  case "$1" in
    --host) ONLY+=("$2"); shift 2 ;;
    --manifest) MANIFEST="$2"; shift 2 ;;
    --brief) BRIEF=1; shift ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$MANIFEST" ]; then
  for c in /etc/topems/systemd-manifest.tsv "$(cd "$(dirname "$0")" && pwd)/systemd-manifest.tsv" ./systemd-manifest.tsv; do
    [ -f "$c" ] && { MANIFEST="$c"; break; }
  done
fi
if [ -z "$MANIFEST" ] || [ ! -f "$MANIFEST" ]; then
  echo "ERR 找不到 systemd-manifest.tsv（用 --manifest 指定，或从 ops/runner/ 取）" >&2
  exit 2
fi

declare -A EXP_SHA=() EXP_SRC=() KNOWN=()
while IFS=$'\t' read -r path hosts sha src; do
  case "$path" in ''|\#*) continue ;; esac
  KNOWN["$path"]=1
  if [ "$hosts" = "all" ]; then hs="WS01 WS03 WS04 WS06 WS07 WS08 WS09 WS10"; else hs="${hosts//,/ }"; fi
  for h in $hs; do EXP_SHA["$h:$path"]="$sha"; EXP_SRC["$h:$path"]="${src:-}"; done
done < "$MANIFEST"

SSH_PW=""
if [ -r "$SSH_PW_FILE" ]; then
  SSH_PW=$(tr -d '\r\n' < "$SSH_PW_FILE"); SSH_PW="${SSH_PW#*:}"
fi

run_host() {
  local kind="$1" tgt="$2" distro="$3" inner
  case "$kind" in
    local) timeout "$SSH_TIMEOUT" bash -s ;;
    pspw)
      inner="\"C:\\Program Files\\WSL\\wsl.exe\" -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) sshpass -p "$SSH_PW" ssh -o StrictHostKeyChecking=no \
        -o PreferredAuthentications=password -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null ;;
    ps)
      inner="wsl.exe -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) ssh -i "$SSH_KEY" -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null ;;
    wsl)
      inner="\"C:\\Program Files\\WSL\\wsl.exe\" -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) ssh -i "$SSH_KEY" -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null ;;
    *) return 9 ;;
  esac
}

T_DRIFT=0; T_MISS=0; T_EXTRA=0; T_OK=0
BAD_HOSTS=0; UNREACH=()

for entry in "${HOSTS[@]}"; do
  IFS='|' read -r h kind distro tgt <<< "$entry"
  if [ ${#ONLY[@]} -gt 0 ]; then
    hit=0; for o in "${ONLY[@]}"; do [ "$o" = "$h" ] && hit=1; done
    [ "$hit" -eq 1 ] || continue
  fi
  paths=()
  for k in "${!EXP_SHA[@]}"; do [ "${k%%:*}" = "$h" ] && paths+=("${k#*:}"); done
  if [ ${#paths[@]} -eq 0 ]; then continue; fi

  rscript=$(
    echo 'cd /etc/systemd/system || { echo ERR-CDDIR; exit 3; }'
    echo "for p in ${paths[*]}; do"
    echo '  if [ -f "$p" ]; then printf "F\t%s\t%s\n" "$p" "$(sha256sum "$p" | cut -d" " -f1)"; else printf "M\t%s\t-\n" "$p"; fi'
    echo 'done'
    echo 'ls -1 *.timer 2>/dev/null | while IFS= read -r t; do printf "T\t%s\n" "$t"; done'
  )
  out=$(printf '%s\n' "$rscript" | run_host "$kind" "$tgt" "$distro"); rc=$?
  if [ "$rc" -ne 0 ] || [ -z "$out" ]; then UNREACH+=("$h"); continue; fi

  ok=0; d=(); m=(); e=()
  while IFS=$'\t' read -r tag p s; do
    case "$tag" in
      F)
        want="${EXP_SHA["$h:$p"]:-}"
        [ -z "$want" ] && continue
        if [ "$s" = "$want" ]; then ok=$((ok+1))
        else d+=("$p  host=${s:0:12} want=${want:0:12} src=${EXP_SRC["$h:$p"]}"); fi ;;
      M) m+=("$p") ;;
      T) [ -z "$p" ] && continue; [ -n "${KNOWN["$p"]:-}" ] || e+=("$p") ;;
    esac
  done <<< "$out"

  T_OK=$((T_OK+ok)); T_DRIFT=$((T_DRIFT+${#d[@]})); T_MISS=$((T_MISS+${#m[@]})); T_EXTRA=$((T_EXTRA+${#e[@]}))
  nb=$(( ${#d[@]} + ${#m[@]} + ${#e[@]} ))
  [ "$nb" -gt 0 ] && BAD_HOSTS=$((BAD_HOSTS+1))

  if [ "$BRIEF" -eq 1 ] && [ "$nb" -eq 0 ]; then continue; fi
  printf '== %-4s == ok=%d drift=%d missing=%d extra=%d\n' "$h" "$ok" "${#d[@]}" "${#m[@]}" "${#e[@]}"
  for x in "${d[@]}"; do echo "   DRIFT   $x"; done
  for x in "${m[@]}"; do echo "   MISSING $x"; done
  for x in "${e[@]}"; do echo "   EXTRA   $x  （/etc/systemd/system 下有、基线里没有的 timer）"; done
done

echo "---"
printf 'summary: ok=%d drift=%d missing=%d extra=%d | bad_hosts=%d unreach=%d\n' \
  "$T_OK" "$T_DRIFT" "$T_MISS" "$T_EXTRA" "$BAD_HOSTS" "${#UNREACH[@]}"
[ ${#UNREACH[@]} -gt 0 ] && echo "unreach: ${UNREACH[*]}"

if [ ${#UNREACH[@]} -gt 0 ] && [ "$BAD_HOSTS" -eq 0 ] && [ "$T_OK" -eq 0 ]; then exit 2; fi
[ $((T_DRIFT + T_MISS + T_EXTRA)) -gt 0 ] && exit 1
exit 0
