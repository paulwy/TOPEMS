#!/usr/bin/env bash
# ssh-key-baseline.sh —— 八台宿主 administrators_authorized_keys 与仓库基线的只读比对
#
# 定位：**只读**。只取指纹、只打印，绝不写授权文件、不重启 sshd。
# 基线：admin-authorized-keys.tsv（随仓库 ops/ssh/ 分发，五列：
#       指纹<TAB>注释<TAB>允许来源 from=<TAB>期望持有该钥匙的主机（all 或 WS01,WS03…）<TAB>持钥方）
#       按台拆分后每台各有一把专用钥匙，hosts 列把它们钉在各自宿主上：某台出现别人的专用钥匙 = EXTRA。
# CA 面：第二段比对 sshd_config 的 TrustedUserCAKeys 与 C:\ProgramData\ssh\ca_topems.pub。
#       只允许 CA_ON_HOSTS 里的台（默认全八台）持有该指令；名单外的台出现即判 CA_EXTRA（边界扩散）。
#       期望台三条硬判据：① 指令行号在首个 Match 行之前（落在 Match 内被 sshd 静默忽略、sshd -T 仍 rc=0）；
#       ② 路径就是 ca_topems.pub；③ 公钥**指纹**与 CA_FP 一致（用指纹不用文件 sha：仓库为 LF、宿主为 CRLF，
#       同一把钥两处字节不同，拿文件 sha 比对会恒红）。
#       用 TOPEMS_CA_HOSTS="WS03" 覆盖期望集；TOPEMS_CA_PUB 覆盖期望路径；TOPEMS_CA_FP 覆盖期望指纹。
# ACL 面：第三段只读比对 administrators_authorized_keys 与 ca_topems.pub 的 DACL，取 SDDL 不取 ACL 文本
#       （避开 Get-Acl 的本地化差异）。判据：① DACL 受保护（无继承）；② 无 Deny 或仅继承 ACE；
#       ③ SYSTEM(SY) 与 Administrators(BA) 各一条 FullControl；④ 其他主体不得带写权限。
#       AK 与 ca_topems.pub 均按 CA_ON_HOSTS 判 ACL（名单外的台，其 pub 存在性由 CA 面判 CA_EXTRA）。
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
# CA 结果：CA_MISSING（该台期望信任却没有指令）/ CA_DRIFT（路径、位置、指纹不符或有重复）
#           / CA_EXTRA（不该信任的台出现了指令，或只留了 pub 文件）/ CA_PUB_MISSING（指了路径但文件不在）
#           / CA_PUB_UNREAD（pub 在但指纹算不出来）
# ACL 结果：ACL_DRIFT（未受保护、有 Deny/继承 ACE，或非特权主体带写权限）/ ACL_WEAK（SY 或 BA 不是 FullControl）
#           / ACL_ABSENT（该有的文件不在）/ ACL_UNREAD（SDDL 取不到）
# 退出码：0 全一致；1 存在漂移/缺失/多余；2 基线缺失或主机不可达
#
# 依赖：ssh（id_ws_pool 钥匙）、sshpass 与 /etc/topems/ssh-pw（仅作授权面损坏时的取证回落）、ssh-keygen
# 备注：授权文件在 Windows 侧（SYSTEM/Administrators ACL），WSL 内不可读，
#       故采集统一走 `ssh <host> powershell -Command Get-Content`。

set -uo pipefail

SSH_PW_FILE=/etc/topems/ssh-pw
SSH_KEY=/home/tykj/.ssh/id_ws_pool
SSH_TIMEOUT=40
AK='C:\ProgramData\ssh\administrators_authorized_keys'
CA_CFG='C:\ProgramData\ssh\sshd_config'
CA_PUB="${TOPEMS_CA_PUB:-C:\\ProgramData\\ssh\\ca_topems.pub}"
CA_ON_HOSTS="${TOPEMS_CA_HOSTS:-WS01,WS03,WS04,WS06,WS07,WS08,WS09,WS10}"
# 期望的 CA 公钥指纹（ssh-keygen -lf 的 SHA256:… 形式）。换 CA 时必须同步改这里，否则判 CA_DRIFT。
CA_FP="${TOPEMS_CA_FP:-SHA256:YIv5z4fR+RWeCldNik6c2fwijbvnMDMGWn8pHLNdKGo}"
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

usage() { sed -n '2,39p' "$0" | sed 's/^# \{0,1\}//'; }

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

# 该台是否被期望信任 CA（灰度边界；2026-12-29 扩铺后默认八台全列）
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
      # 2026-12-29：这四台（WS01/06/08/09）的授权面早已含 ws-pool，先走钥匙；
      # 钥匙失败（典型：administrators_authorized_keys 被改坏、这条被删）才回落到口令，
      # 保住「授权面坏掉时仍能取证」的能力，同时把日常口令认证降到 0。
      timeout $((SSH_TIMEOUT+20)) ssh -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$cmd" 2>/dev/null && return 0
      [ -z "$SSH_PW" ] && return 8
      timeout $((SSH_TIMEOUT+20)) sshpass -p "$SSH_PW" ssh -o StrictHostKeyChecking=no \
        -o PreferredAuthentications=password -o ConnectTimeout=15 "$tgt" "$cmd" 2>/dev/null ;;
    *) return 9 ;;
  esac
}

collect() {   # $1=kind  $2=target  $3=host
  run_remote "$1" "$2" "powershell -NoProfile -NonInteractive -Command \"Get-Content '$AK'\"" "$3"
}

# CA 面采集：现场拼一行判据摘要 "CA|DIR=<指令条数>|PATH=<指向>|LN=<指令行号>|MN=<首个 Match 行号>|PUB=<pub 是否存在>|FP=<指纹>"
#   指纹在 WSL 侧用公钥 base64 现算（ssh-keygen -lf），避开 Windows/Linux 换行差异。
#   远端只跑一段只读 powershell：取 sshd_config 全文、pub 的 sha256、pub 的 base64。
collect_ca() {   # $1=kind  $2=target  $3=host  -> 摘要行
  local kind="$1" tgt="$2" h="$3" cmd raw cfg b64 fp pub0=0 n=0 ln=0 mn=0 cpath='-' tl
  cmd="powershell -NoProfile -NonInteractive -Command \"Get-Content '$CA_CFG'; '~~~CA~~~'; if (Test-Path '$CA_PUB') { (Get-FileHash -Algorithm SHA256 '$CA_PUB').Hash }; '~~~FP~~~'; if (Test-Path '$CA_PUB') { [Convert]::ToBase64String([IO.File]::ReadAllBytes('$CA_PUB')) }\""
  raw=$(run_remote "$kind" "$tgt" "$cmd" "$h") || { printf 'CA|ERR|rc=%s\n' "$?"; return 1; }
  [ -z "$raw" ] && { printf 'CA|ERR|empty\n'; return 1; }
  raw=$(printf '%s\n' "$raw" | tr -d '\r')
  cfg=$(printf '%s\n' "$raw" | sed -n '1,/^~~~CA~~~$/p' | sed '$d')
  b64=$(printf '%s\n' "$raw" | sed -n '/^~~~FP~~~$/,$p' | sed '1d' | tr -d ' \t\n')
  [ -n "$b64" ] && pub0=1
  fp=$(pub_fp_from_b64 "$b64")
  tl=$(printf '%s\n' "$cfg" | grep -inE '^[[:space:]]*TrustedUserCAKeys[[:space:]]+' | head -1)
  n=$(printf '%s\n' "$cfg" | grep -icE '^[[:space:]]*TrustedUserCAKeys[[:space:]]+'); n=${n:-0}
  if [ -n "$tl" ]; then
    ln="${tl%%:*}"
    cpath=$(printf '%s' "${tl#*:}" | sed 's/^[[:space:]]*//' | awk '{print $2}')
    [ -n "$cpath" ] || cpath='-'
  fi
  mn=$(printf '%s\n' "$cfg" | grep -inE '^[[:space:]]*Match[[:space:]]' | head -1 | cut -d: -f1); mn=${mn:-0}
  printf 'CA|DIR=%s|PATH=%s|LN=%s|MN=%s|PUB=%s|FP=%s\n' "$n" "$cpath" "$ln" "$mn" "$pub0" "${fp:--}"
}

# 公钥 base64 -> SHA256 指纹（空输入或算不出时输出空）
pub_fp_from_b64() {   # $1=base64
  local b64="$1" t fp
  [ -n "$b64" ] || { printf ''; return; }
  t=$(mktemp) || { printf ''; return; }
  if printf '%s' "$b64" | base64 -d > "$t" 2>/dev/null; then
    fp=$(ssh-keygen -lf "$t" 2>/dev/null | awk '{print $2}')
  fi
  rm -f "$t"
  printf '%s' "${fp:-}"
}

# ACL 面采集：一行摘要 "ACL|AK|<SDDL|ABSENT>" 与 "ACL|CA|<SDDL|ABSENT>"
#   取 SDDL 而不是 Get-Acl 文本：SDDL 里主体是 SY/BA/AU 这类固定别名、权限是 FA/0x… 掩码，
#   不受系统语言与权限名本地化影响；且 SDDL 的 "D:PAI" 直接给出「DACL 是否受保护」。
collect_acl() {   # $1=kind  $2=target  $3=host
  local kind="$1" tgt="$2" h="$3" cmd
  cmd="powershell -NoProfile -NonInteractive -Command \"if (Test-Path '$AK') { 'ACL|AK|' + (Get-Acl '$AK').Sddl } else { 'ACL|AK|ABSENT' }; if (Test-Path '$CA_PUB') { 'ACL|CA|' + (Get-Acl '$CA_PUB').Sddl } else { 'ACL|CA|ABSENT' }\""
  run_remote "$kind" "$tgt" "$cmd" "$h"
}

# SDDL 权限串是否含写类权限。0=含写 1=不含写；不认识的符号按含写处理（fail closed）。
acl_has_write() {   # $1=SDDL 权限串
  local r="$1"
  case "$r" in
    0x*|0X*) [ $(( r & 0x500D0156 )) -ne 0 ] && return 0 || return 1 ;;
  esac
  case "$r" in
    FR|FX|GR|GX|FRFX|FRGX) return 1 ;;
    *) return 0 ;;
  esac
}

# SDDL -> "<state>\t<消息>"。纯函数：不取远端、不改宿主，便于单测。
#   $1=host  $2=AK|CA  $3=SDDL 或 ABSENT
#   state: ok / absent / weak / drift / unread
judge_acl() {
  local h="$1" tag="$2" sddl="$3" want=1 st=ok msg='' dacl flags rest ace typ facl rights sid
  local have_sy=0 have_ba=0 pathl
  local -a aces=()
  if [ "$tag" = "CA" ]; then
    pathl="$CA_PUB"; ca_expects "$h" || want=0
  else
    pathl="$AK"
  fi
  if [ "$want" -eq 0 ]; then printf 'ok\t\n'; return; fi
  if [ "$sddl" = "ABSENT" ]; then printf 'absent\tACL_ABSENT  %s 不存在\n' "$pathl"; return; fi
  if [ -z "$sddl" ] || [ "${sddl#*D:}" = "$sddl" ]; then
    printf 'unread\tACL_UNREAD  %s 的 SDDL 取不到\n' "$pathl"; return
  fi
  dacl="${sddl#*D:}"
  flags="${dacl%%(*}"
  case "$flags" in
    *P*) ;;
    *) printf 'drift\tACL_DRIFT  %s 的 DACL 未受保护（存在继承）\n' "$pathl"; return ;;
  esac
  while IFS= read -r ace; do aces+=("$ace"); done < <(printf '%s' "$dacl" | grep -oE '\([^)]*\)')
  if [ ${#aces[@]} -eq 0 ]; then
    printf 'weak\tACL_WEAK  %s 的 DACL 为空，sshd 读不到\n' "$pathl"; return
  fi
  for ace in "${aces[@]}"; do
    rest="${ace#(}"; rest="${rest%)}"
    typ="${rest%%;*}"; rest="${rest#*;}"
    facl="${rest%%;*}"; rest="${rest#*;}"
    rights="${rest%%;*}"
    sid="${rest##*;}"
    case "$facl" in
      *ID*|*IO*) st=drift; msg="ACL_DRIFT  $pathl 存在继承/仅继承 ACE：$ace"; break ;;
    esac
    case "$typ" in
      A|OA) ;;
      *) st=drift; msg="ACL_DRIFT  $pathl 存在非 Allow ACE：$ace"; break ;;
    esac
    case "$sid" in
      SY|BA)
        if [ "$rights" = "FA" ] || [ "$rights" = "0x1f01ff" ]; then
          [ "$sid" = "SY" ] && have_sy=1
          [ "$sid" = "BA" ] && have_ba=1
        else
          st=weak; msg="ACL_WEAK  $pathl 的 ${sid} 权限不是 FullControl：$ace"; break
        fi ;;
      *)
        if acl_has_write "$rights"; then
          st=drift; msg="ACL_DRIFT  $pathl 给非特权主体 ${sid} 带写权限：$ace"; break
        fi ;;
    esac
  done
  if [ "$st" = "ok" ] && { [ "$have_sy" -eq 0 ] || [ "$have_ba" -eq 0 ]; }; then
    st=weak
    if [ "$have_sy" -eq 0 ]; then msg="ACL_WEAK  $pathl 缺 SYSTEM(SY) 的 FullControl"
    else msg="ACL_WEAK  $pathl 缺 Administrators(BA) 的 FullControl"; fi
  fi
  printf '%s\t%s\n' "$st" "$msg"
}

# 判据摘要 -> "<state>\t<消息>"。纯函数：不取远端、不改宿主，便于单测。
#   state: on / off / missing / drift / extra / unread
judge_ca() {   # $1=host  $2=摘要行
  local h="$1" line="$2" want=0 dir=0 cpath='-' ln=0 mn=0 pub0=0 fp='-' p base msg='' st
  local -a parts=()
  ca_expects "$h" && want=1
  IFS='|' read -ra parts <<< "$line"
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
  case "$dir"  in ''|*[!0-9]*) dir=-1 ;; esac
  case "$ln"   in ''|*[!0-9]*) ln=0  ;; esac
  case "$mn"   in ''|*[!0-9]*) mn=0  ;; esac
  case "$pub0" in ''|*[!0-9]*) pub0=0 ;; esac
  if [ "$want" -eq 1 ]; then
    if [ "$dir" -lt 0 ]; then st=unread; msg="CA_UNREAD  sshd_config 取不到或解析失败"; 
    elif [ "$dir" -eq 0 ]; then st=missing; msg="CA_MISSING  期望信任 ${CA_PUB}，sshd_config 里没有 TrustedUserCAKeys"
    elif [ "$dir" -gt 1 ]; then st=drift; msg="CA_DRIFT    TrustedUserCAKeys 出现 ${dir} 次（应 1 次）"
    else
      base="${cpath##*\\}"; base="${base##*/}"
      if [ "${cpath,,}" != "$(printf '%s' "$CA_PUB" | tr 'A-Z' 'a-z')" ] || [ "$base" != "ca_topems.pub" ]; then
        st=drift; msg="CA_DRIFT    路径=${cpath} want=${CA_PUB}"
      elif [ "$mn" -gt 0 ] && [ "$ln" -gt "$mn" ]; then
        st=drift; msg="CA_DRIFT    TrustedUserCAKeys 在第 ${ln} 行、首个 Match 起于第 ${mn} 行 —— 落在 Match 内会被静默忽略"
      elif [ "$pub0" -eq 0 ]; then st=drift; msg="CA_PUB_MISSING  ${CA_PUB} 不存在"
      elif [ -z "$fp" ] || [ "$fp" = "-" ]; then st=drift; msg="CA_PUB_UNREAD  ${CA_PUB} 指纹算不出来"
      elif [ "$fp" != "$CA_FP" ]; then st=drift; msg="CA_DRIFT    CA 指纹不符：host=${fp} want=${CA_FP}"
      else st=on
      fi
    fi
  else
    if [ "$dir" -gt 0 ]; then
      st=extra; msg="CA_EXTRA    该台不在灰度名单（${CA_ON_HOSTS}），却配了 TrustedUserCAKeys：${cpath}"
    elif [ "$pub0" -ne 0 ]; then
      st=extra; msg="CA_EXTRA    该台不在灰度名单（${CA_ON_HOSTS}），却留着 ${CA_PUB}"
    else st=off
    fi
  fi
  printf '%s\t%s\n' "$st" "$msg"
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
T_ACL_OK=0; T_ACL_BAD=0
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

  # --- CA 面（采集 -> 纯函数判定）---
  CA=(); ca_state="off"; ca_fp=""
  crawl=$(collect_ca "$kind" "$tgt" "$h")
  case "$crawl" in
    CA\|ERR*) ca_state="unread"; CA+=("CA_UNREAD  sshd_config 取不到（${crawl##*|}）") ;;
    *)
      ca_fp=$(printf '%s' "$crawl" | sed -n 's/.*|FP=\(.*\)$/\1/p')
      jout=$(judge_ca "$h" "$crawl")
      ca_state="${jout%%$'\t'*}"
      jmsg="${jout#*$'\t'}"
      [ -n "$jmsg" ] && CA+=("$jmsg")
      ;;
  esac

  # --- ACL 面（采集 -> 纯函数判定）---
  ACL=(); acl_state="ok"
  aclraw=$(collect_acl "$kind" "$tgt" "$h")
  if [ -z "$aclraw" ]; then
    acl_state="unread"; ACL+=("ACL_UNREAD  SDDL 取不到（管理员通道失败或 powershell 无输出）")
  else
    while IFS= read -r aline; do
      aline=$(printf '%s' "$aline" | tr -d '\r')
      case "$aline" in
        'ACL|AK|'*) aout=$(judge_acl "$h" AK "${aline#ACL|AK|}") ;;
        'ACL|CA|'*) aout=$(judge_acl "$h" CA "${aline#ACL|CA|}") ;;
        *) continue ;;
      esac
      a_st="${aout%%$'\t'*}"; a_msg="${aout#*$'\t'}"
      [ -n "$a_msg" ] && ACL+=("$a_msg")
      [ "$a_st" = "unread" ] && acl_state="unread"
    done <<< "$aclraw"
    [ ${#ACL[@]} -gt 0 ] && [ "$acl_state" = "ok" ] && acl_state="bad"
  fi

  nb=$(( ${#D[@]} + ${#M[@]} + ${#E[@]} + UR + ${#CA[@]} + ${#ACL[@]} ))
  T_OK=$((T_OK+ok)); T_DRIFT=$((T_DRIFT+${#D[@]})); T_MISS=$((T_MISS+${#M[@]}))
  T_EXTRA=$((T_EXTRA+${#E[@]})); T_UNREAD=$((T_UNREAD+UR))
  [ ${#CA[@]} -eq 0 ] && T_CA_OK=$((T_CA_OK+1)) || T_CA_BAD=$((T_CA_BAD+${#CA[@]}))
  [ ${#ACL[@]} -eq 0 ] && T_ACL_OK=$((T_ACL_OK+1)) || T_ACL_BAD=$((T_ACL_BAD+${#ACL[@]}))
  [ "$nb" -gt 0 ] && BAD=$((BAD+1))
  [ "$BRIEF" -eq 1 ] && [ "$nb" -eq 0 ] && continue

  caf=${ca_fp#SHA256:}; caf=${caf:0:12}
  printf '== %-4s == ok=%d drift=%d missing=%d extra=%d unread=%d ca=%s%s acl=%s\n' \
    "$h" "$ok" "${#D[@]}" "${#M[@]}" "${#E[@]}" "$UR" "$ca_state" "${caf:+ fp=${caf}}" "$acl_state"
  for x in "${D[@]:-}"; do [ -n "$x" ] && echo "   DRIFT   $x"; done
  for x in "${M[@]:-}"; do [ -n "$x" ] && echo "   MISSING $x"; done
  for x in "${E[@]:-}"; do [ -n "$x" ] && echo "   EXTRA   $x"; done
  for x in "${CA[@]:-}"; do [ -n "$x" ] && echo "   $x"; done
  for x in "${ACL[@]:-}"; do [ -n "$x" ] && echo "   $x"; done
  [ "$UR" -gt 0 ] && echo "   UNREAD  $UR 条取不到指纹（ACL/权限/powershell 输出被截断？）"
done

if [ "$BRIEF" -eq 0 ]; then
  echo "---"
  printf 'summary: ok=%d drift=%d missing=%d extra=%d unread=%d | ca_ok=%d ca_bad=%d | acl_ok=%d acl_bad=%d | bad_hosts=%d unreach=%d\n' \
    "$T_OK" "$T_DRIFT" "$T_MISS" "$T_EXTRA" "$T_UNREAD" "$T_CA_OK" "$T_CA_BAD" "$T_ACL_OK" "$T_ACL_BAD" "$BAD" "${#UNREACH[@]}"
  [ ${#UNREACH[@]} -gt 0 ] && echo "unreach: ${UNREACH[*]}"
fi

if [ ${#UNREACH[@]} -gt 0 ] && [ "$BAD" -eq 0 ] && [ "$T_OK" -eq 0 ]; then exit 2; fi
[ $((T_DRIFT + T_MISS + T_EXTRA + T_UNREAD + T_CA_BAD + T_ACL_BAD)) -gt 0 ] && exit 1
exit 0
