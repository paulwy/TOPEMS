#!/usr/bin/env bash
# ssh-key-baseline.sh —— 八台宿主 administrators_authorized_keys 与仓库基线的只读比对
#
# 定位：**只读**。只取指纹、只打印，绝不写授权文件、不重启 sshd。
# 基线：admin-authorized-keys.tsv（随仓库 ops/ssh/ 分发，五列：
#       指纹<TAB>注释<TAB>允许来源 from=<TAB>期望持有该钥匙的主机（all 或 WS01,WS03…）<TAB>持钥方）
#       按台拆分后每台各有一把专用钥匙，hosts 列把它们钉在各自宿主上：某台出现别人的专用钥匙 = EXTRA。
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
# 退出码：0 全一致；1 存在漂移/缺失/多余；2 基线缺失或主机不可达
#
# CA 面（2026-12-29 加）：`/etc/topems/ca-trust.tsv` 登记「哪台信任 TOPEMS SSH CA」，
#       三列：主机 <TAB> ca_topems.pub 的 SHA256 指纹 <TAB> 说明。该文件不存在则整段跳过（ca=off）。
#       每台经受管探针 `C:\ProgramData\topems\bin\ssh-ca-probe.ps1` 取四项判据：
#         TrustedUserCAKeys 是否存在、指向哪个文件、行号是否在第一个 Match 块之前、ca_topems.pub 指纹。
#       基线登记台缺指令 = CA-MISSING；指纹/路径/位置不符 = CA-DRIFT；未登记台却有通道 = CA-EXTRA。
#
# 依赖：ssh（id_ws_pool 钥匙）、sshpass（口令类宿主的 /etc/topems/ssh-pw）、ssh-keygen
# 备注：授权文件在 Windows 侧（SYSTEM/Administrators ACL），WSL 内不可读，
#       故采集统一走 `ssh <host> powershell -Command Get-Content`。

set -uo pipefail

SSH_PW_FILE=/etc/topems/ssh-pw
SSH_KEY=/home/tykj/.ssh/id_ws_pool
SSH_TIMEOUT=40
AK='C:\ProgramData\ssh\administrators_authorized_keys'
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

usage() { sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'; }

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

# CA 面基线（2026-12-29 加）：登记哪台信任 TOPEMS SSH CA 短期证书。
# 不在基线上的台必须既没有 TrustedUserCAKeys 指令、也没有 ca_topems.pub —— 出现即视为灰度越界。
# 探针是受管载荷 C:\ProgramData\topems\bin\ssh-ca-probe.ps1（纯 ASCII，只读）。
CA_BASELINE=""
for c in /etc/topems/ca-trust.tsv "$(cd "$(dirname "$0")" && pwd)/../ssh/ca-trust.tsv" ./ca-trust.tsv; do
  [ -f "$c" ] && { CA_BASELINE="$c"; break; }
done
CA_ON=0
declare -A CA_EXP=()
if [ -n "$CA_BASELINE" ]; then
  CA_ON=1
  while IFS=$'\t' read -r ch cfp cnote; do
    case "$ch" in ''|\#*) continue ;; esac
    : "$cnote"   # 说明列仅供人读
    CA_EXP["${ch^^}"]="$cfp"
  done < "$CA_BASELINE"
  [ ${#CA_EXP[@]} -eq 0 ] && CA_ON=0
fi
CA_PROBE='C:\ProgramData\topems\bin\ssh-ca-probe.ps1'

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

collect() {   # $1=kind  $2=target  $3=host
  local kind="$1" tgt="$2" host="$3" cmd key
  key=$(key_for_host "${host,,}")
  cmd="powershell -NoProfile -NonInteractive -Command \"Get-Content '$AK'\""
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

# CA 面采集：调受管探针取一行 `CA|DIR=|PATH=|LN=|MN=|PUB=|FP=|SHA=`
collect_ca() {   # $1=kind  $2=target  $3=host
  local kind="$1" tgt="$2" host="$3" key cmd
  key=$(key_for_host "${host,,}")
  cmd="powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File '$CA_PROBE'"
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

# CA 面判定：$1=host  $2=探针原始输出（可为空）  $3=探针退出码
# 输出两行：状态（ok/missing/drift/extra/unread/off）与明细（无问题则空）
judge_ca() {
  local h="$1" out="$2" rc="$3" exp dir=0 cpath='-' ln=0 mn=0 pub0=0 fp='-' p base
  exp="${CA_EXP["${h^^}"]:-}"
  if [ "$CA_ON" -eq 0 ]; then echo "off"; return; fi
  if [ "$rc" -ne 0 ] || [ -z "$out" ]; then
    echo "unread"; echo "探针取不到（$CA_PROBE 未部署或 ssh 失败）"; return
  fi
  out="$(printf '%s' "$out" | tr -d '\r' | grep '^CA|' | head -1)"
  if [ -z "$out" ]; then echo "unread"; echo "探针输出无 CA 行"; return; fi
  local -a parts=()
  IFS='|' read -ra parts <<< "$out"
  for p in "${parts[@]}"; do
    case "$p" in
      DIR=*)  dir="${p#DIR=}" ;;
      PATH=*) cpath="${p#PATH=}" ;;
      LN=*)   ln="${p#LN=}" ;;
      MN=*)   mn="${p#MN=}" ;;
      PUB=*)  pub0="${p#PUB=}" ;;
      FP=*)   fp="${p#FP=}" ;;
    esac
  done
  if [ -n "$exp" ]; then
    if [ "$dir" -eq 0 ]; then
      echo "missing"; echo "基线登记该台信任 CA，但 sshd_config 无 TrustedUserCAKeys"
    elif [ "$fp" != "$exp" ]; then
      echo "drift"; echo "CA 指纹不符：host=$fp want=$exp"
    else
      base="${cpath##*\\}"; base="${base##*/}"
      if [ "$base" != "ca_topems.pub" ]; then
        echo "drift"; echo "TrustedUserCAKeys 指向 $cpath（期望 ca_topems.pub）"
      elif [ "$mn" -gt 0 ] && [ "$ln" -gt "$mn" ]; then
        echo "drift"; echo "TrustedUserCAKeys 在第 ${ln} 行、Match 块起于第 ${mn} 行 —— 落在 Match 内会被静默忽略"
      else
        echo "ok"
      fi
    fi
  else
    if [ "$dir" -ne 0 ] || [ "$pub0" -ne 0 ]; then
      echo "extra"; echo "未登记该台却启用 CA（dir=${dir} pub=${pub0}）—— 灰度越界"
    else
      echo "off"
    fi
  fi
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

  nb=$(( ${#D[@]} + ${#M[@]} + ${#E[@]} + UR ))
  T_OK=$((T_OK+ok)); T_DRIFT=$((T_DRIFT+${#D[@]})); T_MISS=$((T_MISS+${#M[@]}))
  T_EXTRA=$((T_EXTRA+${#E[@]})); T_UNREAD=$((T_UNREAD+UR))

  # CA 面（仅在 ca-trust.tsv 存在时启用）
  CA_ST="off"; C=(); ca_add=0
  if [ "$CA_ON" -eq 1 ]; then
    caout=$(collect_ca "$kind" "$tgt" "$h"); carc=$?
    { read -r CA_ST; read -r ca_note; } <<< "$(judge_ca "$h" "$caout" "$carc")"
    [ -n "${ca_note:-}" ] && C+=("$ca_note")
    case "$CA_ST" in
      ok) T_CA_OK=$((T_CA_OK+1)) ;;
      off) : ;;
      *) T_CA_BAD=$((T_CA_BAD+1)); ca_add=1 ;;
    esac
    nb=$((nb+ca_add))
  fi

  [ "$nb" -gt 0 ] && BAD=$((BAD+1))
  [ "$BRIEF" -eq 1 ] && [ "$nb" -eq 0 ] && continue

  printf '== %-4s == ok=%d drift=%d missing=%d extra=%d unread=%d ca=%s\n' \
    "$h" "$ok" "${#D[@]}" "${#M[@]}" "${#E[@]}" "$UR" "$CA_ST"
  for x in "${D[@]:-}"; do [ -n "$x" ] && echo "   DRIFT   $x"; done
  for x in "${M[@]:-}"; do [ -n "$x" ] && echo "   MISSING $x"; done
  for x in "${E[@]:-}"; do [ -n "$x" ] && echo "   EXTRA   $x"; done
  [ "$UR" -gt 0 ] && echo "   UNREAD  $UR 条取不到指纹（ACL/权限/powershell 输出被截断？）"
  for x in "${C[@]:-}"; do [ -n "$x" ] && echo "   CA-${CA_ST^^}  $x"; done
done

if [ "$BRIEF" -eq 0 ]; then
  echo "---"
  printf 'summary: ok=%d drift=%d missing=%d extra=%d unread=%d | bad_hosts=%d unreach=%d\n' \
    "$T_OK" "$T_DRIFT" "$T_MISS" "$T_EXTRA" "$T_UNREAD" "$BAD" "${#UNREACH[@]}"
  [ "$CA_ON" -eq 1 ] && printf 'ca-summary: ok=%d bad=%d (基线 %s，未登记的台必须无 CA 通道)\n' \
    "$T_CA_OK" "$T_CA_BAD" "${CA_BASELINE##*/}"
  [ ${#UNREACH[@]} -gt 0 ] && echo "unreach: ${UNREACH[*]}"
fi

if [ ${#UNREACH[@]} -gt 0 ] && [ "$BAD" -eq 0 ] && [ "$T_OK" -eq 0 ]; then exit 2; fi
[ $((T_DRIFT + T_MISS + T_EXTRA + T_UNREAD + T_CA_BAD)) -gt 0 ] && exit 1
exit 0
