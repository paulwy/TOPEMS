#!/usr/bin/env bash
# ssh-key-baseline.sh —— 八台宿主 administrators_authorized_keys 与仓库基线的只读比对
#
# 定位：**只读**。只取指纹、只打印，绝不写授权文件、不重启 sshd。
# 基线：admin-authorized-keys.tsv（随仓库 ops/ssh/ 分发，五列：
#       指纹<TAB>注释<TAB>允许来源 from=<TAB>期望持有该钥匙的主机（all 或 WS01,WS03…）<TAB>持钥方）
#       按台拆分后每台各有一把专用钥匙，hosts 列把它们钉在各自宿主上：某台出现别人的专用钥匙 = EXTRA。
# CA 面：第二段比对 sshd_config 的 TrustedUserCAKeys 与 C:\ProgramData\ssh\ca_topems.pub。
#       灰度期只允许 CA_ON_HOSTS 里的台（默认 WS03）持有该指令；其余台出现即判 CA_EXTRA（边界扩散）。
#       用 TOPEMS_CA_HOSTS="WS03" 覆盖期望集；TOPEMS_CA_PUB 覆盖期望路径。
#
# 钥匙：默认共用 /home/tykj/.ssh/id_ws_pool；TOPEMS_SSH_KEY_DIR 或 /etc/topems/ssh-key-dir
#       指向的目录里存在 id_ws_<host 小写> 就按台用它（与 systemd-drift.sh 同一口径）。
#       `-i` 必须配 IdentitiesOnly=yes，否则 ssh-agent 里的旧钥匙会抢先命中、灰度假生效。
#
# 用法：
#   ssh-key-baseline.sh                     # 八台集中比对（跑在 WS04 WSL）
#   ssh-key-baseline.sh --host WS04         # 只看指定台，可重复
#   ssh-key-baseline.sh --brief             # 只列有问题的台
#   ssh-key-baseline.sh --baseline ./x.tsv  # 指定基线
#
# 采集 tag：K 指纹/来源/注释 / U 文件在但读不到 / M 文件缺失
# 比对结果：DRIFT（来源或注释与基线不符）/ MISSING（基线有、宿主没这条钥匙）
#           / EXTRA（宿主有、基线没登记）/ UNREAD（取不到，按异常计）
# CA 结果：CA_MISSING（该台期望信任却没有指令）/ CA_DRIFT（路径不符或重复）
#           / CA_EXTRA（不该信任的台出现了指令）/ CA_PUB_MISSING（指了路径但文件不在）
# 退出码：0 全一致；1 存在漂移/缺失/多余；2 基线缺失或主机不可达
#
# 依赖：ssh（id_ws_pool 钥匙）、sshpass（口令类宿主的 /etc/topems/ssh-pw）、ssh-keygen
# 备注：授权文件在 Windows 侧（SYSTEM/Administrators ACL），WSL 内不可读，
#       故采集统一走 `ssh <host> powershell -Command Get-Content`。

set -uo pipefail

SSH_PW_FILE=/etc/topems/ssh-pw
SSH_KEY=/home/tykj/.ssh/id_ws_pool
SSH_TIMEOUT=40
AK='C:\ProgramData\ssh\administrators_authorized_keys'
CA_CFG='C:\ProgramData\ssh\sshd_config'
CA_PUB="${TOPEMS_CA_PUB:-C:\\ProgramData\\ssh\\ca_topems.pub}"
CA_ON_HOSTS="${TOPEMS_CA_HOSTS:-WS03}"
BASELINE=""
BRIEF=0
ONLY=()

HOSTS=(
  "WS01|pw|admin@192.168.100.101"
  "WS03|key|admin@192.168.100.103"
  "WS04|key|admin@192.168.100.104"
  "WS06|pw|admin@192.168.100.110"
  "WS07|key|admin@192.168.100.107"
  "WS08|pw|admin@192.168.100.108"
  "WS09|pw|admin@192.168.100.105"
  "WS10|key|admin@192.168.100.106"
)

usage() { sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --host) ONLY+=("$2"); shift 2 ;;
    --baseline) BASELINE="$2"; shift 2 ;;
    --brief) BRIEF=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$BASELINE" ]; then
  for c in /etc/topems/admin-authorized-keys.tsv "$(cd "$(dirname "$0")" && pwd)/../ssh/admin-authorized-keys.tsv" ./admin-authorized-keys.tsv; do
    [ -f "$c" ] && { BASELINE="$c"; break; }
  done
fi
if [ -z "$BASELINE" ] || [ ! -f "$BASELINE" ]; then
  echo "ERR 找不到 admin-authorized-keys.tsv（用 --baseline 指定）" >&2
  exit 2
fi

declare -A EXP_FROM=() EXP_CM=() EXP_HOSTS=()
while IFS=$'\t' read -r fp cm fr hosts holder; do
  case "$fp" in ''|\#*) continue ;; esac
  : "$holder"   # 持钥方列仅供人读，比对不参与
  EXP_FROM["$fp"]="$fr"; EXP_CM["$fp"]="$cm"; EXP_HOSTS["$fp"]="${hosts:-all}"
done < "$BASELINE"
[ ${#EXP_FROM[@]} -eq 0 ] && { echo "ERR 基线为空" >&2; exit 2; }

# 某把钥匙是否被该台期望持有：hosts 列为 all 或逗号分隔主机名（大小写不敏感）
expects() {   # $1=fingerprint  $2=host
  local hs="${EXP_HOSTS[$1]:-all}" h
  [ "$hs" = "all" ] && return 0
  for h in ${hs//,/ }; do
    [ "${h^^}" = "${2^^}" ] && return 0
  done
  return 1
}

# 该台是否被期望信任 CA（灰度边界）
ca_expects() {   # $1=host
  local h
  for h in ${CA_ON_HOSTS//,/ }; do
    [ "${h^^}" = "${1^^}" ] && return 0
  done
  return 1
}

SSH_PW=""
if [ -r "$SSH_PW_FILE" ]; then
  SSH_PW=$(tr -d '\r\n' < "$SSH_PW_FILE"); SSH_PW="${SSH_PW#*:}"
fi

KEY_DIRFILE=/etc/topems/ssh-key-dir
KEY_DIR="${TOPEMS_SSH_KEY_DIR:-}"
if [ -z "$KEY_DIR" ] && [ -r "$KEY_DIRFILE" ]; then
  KEY_DIR=$(sed -n 's/#.*//; s/[[:space:]]//g; /^$/d; p; q' "$KEY_DIRFILE" 2>/dev/null)
fi
key_for_host() {   # $1=host（小写）
  local k="$KEY_DIR/id_ws_$1"
  if [ -n "$KEY_DIR" ] && [ -r "$k" ]; then printf '%s' "$k"; else printf '%s' "$SSH_KEY"; fi
}

run_remote() {   # $1=kind  $2=target  $3=command
  local kind="$1" tgt="$2" cmd="$3" key
  key=$(key_for_host "${4,,}")
  case "$kind" in
    key)
      timeout $((SSH_TIMEOUT+20)) ssh -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$cmd" 2>/dev/null ;;
    pw)
      [ -z "$SSH_PW" ] && return 8
      timeout $((SSH_TIMEOUT+20)) sshpass -p "$SSH_PW" ssh -o StrictHostKeyChecking=no \
        -o PreferredAuthentications=password -o ConnectTimeout=15 "$tgt" "$cmd" 2>/dev/null ;;
    *) return 9 ;;
  esac
}

collect() {   # $1=kind  $2=target  $3=host
  run_remote "$1" "$2" "powershell -NoProfile -NonInteractive -Command \"Get-Content '$AK'\"" "$3"
}

# CA 面采集：输出 "<sshd_config 全文>~~~CA~~~<ca_topems.pub sha256 或空>"
collect_ca() {   # $1=kind  $2=target  $3=host
  local cmd
  cmd="powershell -NoProfile -NonInteractive -Command \"Get-Content '$CA_CFG'; '~~~CA~~~'; if (Test-Path '$CA_PUB') { (Get-FileHash -Algorithm SHA256 '$CA_PUB').Hash }\""
  run_remote "$1" "$2" "$cmd" "$3"
}

# 从一行授权记录解析出指纹、来源、注释
parse_line() {   # $1=line -> "fingerprint<TAB>from<TAB>comment" 或 U
  local line="$1" opts="" from="" type="" blob="" comment="" ti=-1 i
  local -a p
  read -r -a p <<< "$line"
  [ ${#p[@]} -lt 2 ] && { echo U; return; }
  for i in 0 1 2; do
    [ $i -lt ${#p[@]} ] || break
    case "${p[$i]}" in ssh-*|ecdsa-*|sk-*) ti=$i; break ;; esac
  done
  [ $ti -lt 0 ] && { echo U; return; }
  [ $ti -gt 0 ] && opts="${p[0]}"
  type="${p[$ti]}"; blob="${p[$((ti+1))]:-}"
  [ $((ti+2)) -le $(( ${#p[@]}-1 )) ] && comment="${p[*]:$((ti+2))}"
  from=$(sed -n 's/.*from="\([^"]*\)".*/\1/p' <<< "$opts")
  local tmp fp
  tmp=$(mktemp)
  printf '%s %s\n' "$type" "$blob" > "$tmp"
  fp=$(ssh-keygen -lf "$tmp" 2>/dev/null | awk '{print $2}')
  rm -f "$tmp"
  [ -z "$fp" ] && { echo U; return; }
  printf '%s\t%s\t%s\n' "$fp" "${from:--}" "${comment:--}"
}

T_OK=0; T_DRIFT=0; T_MISS=0; T_EXTRA=0; T_UNREAD=0
T_CA_OK=0; T_CA_BAD=0
BAD=0; UNREACH=()

for entry in "${HOSTS[@]}"; do
  IFS='|' read -r h kind tgt <<< "$entry"
  if [ ${#ONLY[@]} -gt 0 ]; then
    hit=0; for o in "${ONLY[@]}"; do [ "$o" = "$h" ] && hit=1; done
    [ "$hit" -eq 1 ] || continue
  fi

  raw=$(collect "$kind" "$tgt" "$h"); rc=$?
  if [ "$rc" -ne 0 ] || [ -z "$raw" ]; then UNREACH+=("$h"); continue; fi

  seen=(); D=(); M=(); E=(); UR=0; ok=0
  while IFS= read -r line; do
    line="$(printf '%s' "$line" | tr -d '\r')"
    [ -z "${line//[[:space:]]/}" ] && continue
    case "$line" in \#*) continue ;; esac
    rec=$(parse_line "$line")
    if [ "$rec" = "U" ]; then UR=$((UR+1)); continue; fi
    IFS=$'\t' read -r fp from cm <<< "$rec"
    seen+=("$fp")
    if [ -z "${EXP_FROM["$fp"]+x}" ]; then
      E+=("$fp  from=${from} cm=${cm}")
      continue
    fi
    if ! expects "$fp" "$h"; then
      E+=("$fp  from=${from} cm=${cm}  （基线登记在 ${EXP_HOSTS["$fp"]}，不含 $h）")
      continue
    fi
    if [ "${EXP_FROM["$fp"]}" != "$from" ]; then
      D+=("$fp  from=${from} want=${EXP_FROM["$fp"]}")
    elif [ "${EXP_CM["$fp"]}" != "${cm// /_}" ] && [ "${EXP_CM["$fp"]}" != "$cm" ]; then
      D+=("$fp  comment=${cm} want=${EXP_CM["$fp"]}")
    else
      ok=$((ok+1))
    fi
  done <<< "$raw"

  for fp in "${!EXP_FROM[@]}"; do
    expects "$fp" "$h" || continue
    hit=0; for s in "${seen[@]:-}"; do [ "$s" = "$fp" ] && hit=1; done
    [ "$hit" -eq 1 ] || M+=("$fp  ${EXP_CM["$fp"]}")
  done

  # --- CA 面 ---
  CA=(); ca_state="off"; ca_hash=""
  craw=$(collect_ca "$kind" "$tgt" "$h"); crc=$?
  if [ "$crc" -ne 0 ] || [ -z "$craw" ]; then
    CA+=("CA_UNREAD  sshd_config 取不到（rc=${crc}）")
  else
    craw_c=$(printf '%s\n' "$craw" | tr -d '\r')
    cfg=$(printf '%s\n' "$craw_c" | sed -n '1,/^~~~CA~~~$/p' | sed '$d')
    ca_hash=$(printf '%s\n' "$craw_c" | sed -n '/^~~~CA~~~$/,$p' | sed '1d' | grep -Eo '[0-9A-Fa-f]{64}' | head -1)
    mapfile -t ca_lines < <(printf '%s\n' "$cfg" | tr -d '\r' | grep -iE '^[[:space:]]*TrustedUserCAKeys[[:space:]]+' | sed 's/^[[:space:]]*//')
    n=${#ca_lines[@]}
    if ca_expects "$h"; then
      ca_state="on"
      if [ "$n" -eq 0 ]; then
        CA+=("CA_MISSING  期望信任 ${CA_PUB}，sshd_config 里没有 TrustedUserCAKeys")
      elif [ "$n" -gt 1 ]; then
        CA+=("CA_DRIFT    TrustedUserCAKeys 出现 ${n} 次（应 1 次）")
      else
        val=$(printf '%s' "${ca_lines[0]}" | awk '{print $2}')
        if [ "${val,,}" != "$(printf '%s' "$CA_PUB" | tr 'A-Z' 'a-z')" ]; then
          CA+=("CA_DRIFT    路径=${val} want=${CA_PUB}")
        fi
      fi
      [ -n "$ca_hash" ] || CA+=("CA_PUB_MISSING  ${CA_PUB} 不存在或取不到 sha")
    else
      ca_state="off"
      if [ "$n" -gt 0 ]; then
        CA+=("CA_EXTRA    该台不在灰度名单（${CA_ON_HOSTS}），却配了 TrustedUserCAKeys：${ca_lines[0]}")
      fi
    fi
  fi

  nb=$(( ${#D[@]} + ${#M[@]} + ${#E[@]} + UR + ${#CA[@]} ))
  T_OK=$((T_OK+ok)); T_DRIFT=$((T_DRIFT+${#D[@]})); T_MISS=$((T_MISS+${#M[@]}))
  T_EXTRA=$((T_EXTRA+${#E[@]})); T_UNREAD=$((T_UNREAD+UR))
  [ ${#CA[@]} -eq 0 ] && T_CA_OK=$((T_CA_OK+1)) || T_CA_BAD=$((T_CA_BAD+${#CA[@]}))
  [ "$nb" -gt 0 ] && BAD=$((BAD+1))
  [ "$BRIEF" -eq 1 ] && [ "$nb" -eq 0 ] && continue

  printf '== %-4s == ok=%d drift=%d missing=%d extra=%d unread=%d ca=%s%s\n' \
    "$h" "$ok" "${#D[@]}" "${#M[@]}" "${#E[@]}" "$UR" "$ca_state" "${ca_hash:+ sha=${ca_hash:0:12}}"
  for x in "${D[@]:-}"; do [ -n "$x" ] && echo "   DRIFT   $x"; done
  for x in "${M[@]:-}"; do [ -n "$x" ] && echo "   MISSING $x"; done
  for x in "${E[@]:-}"; do [ -n "$x" ] && echo "   EXTRA   $x"; done
  for x in "${CA[@]:-}"; do [ -n "$x" ] && echo "   $x"; done
  [ "$UR" -gt 0 ] && echo "   UNREAD  $UR 条取不到指纹（ACL/权限/powershell 输出被截断？）"
done

if [ "$BRIEF" -eq 0 ]; then
  echo "---"
  printf 'summary: ok=%d drift=%d missing=%d extra=%d unread=%d | ca_ok=%d ca_bad=%d | bad_hosts=%d unreach=%d\n' \
    "$T_OK" "$T_DRIFT" "$T_MISS" "$T_EXTRA" "$T_UNREAD" "$T_CA_OK" "$T_CA_BAD" "$BAD" "${#UNREACH[@]}"
  [ ${#UNREACH[@]} -gt 0 ] && echo "unreach: ${UNREACH[*]}"
fi

if [ ${#UNREACH[@]} -gt 0 ] && [ "$BAD" -eq 0 ] && [ "$T_OK" -eq 0 ]; then exit 2; fi
[ $((T_DRIFT + T_MISS + T_EXTRA + T_UNREAD + T_CA_BAD)) -gt 0 ] && exit 1
exit 0
