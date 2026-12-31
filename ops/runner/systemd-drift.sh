#!/usr/bin/env bash
# systemd-drift.sh —— 宿主 systemd unit / drop-in 与仓库基线的只读漂移比对
#
# 定位：**只读**。只比对、只打印，绝不 install / daemon-reload / restart / enable。
# 基线：systemd-manifest.tsv（随仓库 ops/runner/ 分发）
#       每行 path<TAB>hosts<TAB>sha256<TAB>source[<TAB>mode]；path 相对 /etc/systemd/system，
#       以 / 开头时视为绝对路径（用于 /usr/local/bin、/home/tykj 下的脚本）。
#       hosts 为 all 或逗号分隔宿主名。
#       第 5 列 mode（2026-12-31 加，可选）：4 位八进制期望权限（0440/0644/0755）；
#       空或 "-" 表示不校验（4 列老清单等价于全部 "-"，向后兼容）。只比对普通文件，
#       /mnt/c 下的 Windows 载荷一律 "-"（drvfs 上 mode 不可靠，实测 777/555 混杂）。
#
# 用法：
#   systemd-drift.sh --local                  # 只查本机（不联网、不 ssh，给 runner-health 用）
#   systemd-drift.sh                          # 8 台集中采（跑在 WS04）
#   systemd-drift.sh --host WS03 --host WS07  # 只看指定台
#   systemd-drift.sh --manifest ./x.tsv       # 指定基线
#   systemd-drift.sh --brief                  # 只列有问题的台
#   systemd-drift.sh --local --quiet          # 有异常才输出（定时任务用）
#   systemd-drift.sh --map ./host-ip.tsv       # 指定主机表（默认 /etc/topems → 脚本同目录 → ./）
#
# 主机表（2026-12-30 加）：host-ip.tsv（host / ip / distro / auth / channel），集中采时的
#   「哪台在哪、走哪条通道」只认它；找不到时退回脚本内置的老表（100 段）并在 summary 里标注。
#   这样「换网段」只改一份数据文件，不再像 130 迁移那次一样漏改漂移/分发各一处。
# 采集 tag：F 指纹 / M 缺文件 / U 存在但读不了（ACL/9p/权限）/ T timer 清单
#   2026-12-31：T 同时承载「已纳管 unit 的 drop-in 文件清单」，用于发现手加/漏管的 *.d/*.conf
#   F 行格式：F<TAB>path<TAB>sha256<TAB>mode（mode 取不到时为 "-"）
# U 计入 missing 计数（状态仍 ok 会掩盖权限故障，故一律按异常处理）
# 权限失配（mode）单独成行打印为 MODE，但**计入 drift 计数**，不新增第四类，
#   避免下游（runner-health / 巡检的 `drift=` 解析面）扩散。
#
# 状态文件：/var/lib/topems/systemd-drift.state（--local 时写，kv 一行，巡检可解析）
#   字段：ts / host / ok / drift / missing / extra / mode_drift / status
#   mode_drift 是 drift 的子集（drift 已含它），单独给出来只为了看「这批异常里有几条是权限」。
# 退出码：0 全一致；1 存在 DRIFT / MODE / MISSING / EXTRA；2 基线缺失或主机不可达
#
# 钥匙：默认共用 /home/tykj/.ssh/id_ws_pool（TOPEMS_SSH_KEY 可覆盖）。
#   按主机拆分钥匙的开关是 TOPEMS_SSH_KEY_DIR=<目录>：该目录下存在
#   id_ws_<host 小写>（如 id_ws_ws01）就按台用它，不存在则回退共用钥匙。
#   环境变量没设时读 /etc/topems/ssh-key-dir（首行非空即目录，# 开头忽略）；
#   两处都没有 = 8 台共用一把，与拆分前完全一致。
#   用 -i 指定钥匙时必须配 IdentitiesOnly=yes：否则 ssh-agent 里的旧钥匙会先被命中，
#   灰度看着「生效」但实际仍在用共用钥匙（2026-12-29 实测踩到）。
#   背景见 ops/ssh/README.md「按主机拆分钥匙」一节。

set -uo pipefail

SSH_PW_FILE=/etc/topems/ssh-pw
SSH_KEY="${TOPEMS_SSH_KEY:-/home/tykj/.ssh/id_ws_pool}"
KEY_DIRFILE=/etc/topems/ssh-key-dir
KEY_DIR="${TOPEMS_SSH_KEY_DIR:-}"
if [ -z "$KEY_DIR" ] && [ -r "$KEY_DIRFILE" ]; then
  KEY_DIR=$(sed -n 's/#.*//; s/[[:space:]]//g; /^$/d; p; q' "$KEY_DIRFILE" 2>/dev/null)
fi
SSH_TIMEOUT=40
STATE_FILE=/var/lib/topems/systemd-drift.state
SYSD=/etc/systemd/system
MANIFEST=""
BRIEF=0
QUIET=0
LOCAL=0
ONLY=()

# ---------------- 主机表（host-ip.tsv，2026-12-30 加） ----------------
# 取值顺序：--map > $TOPEMS_HOST_IP_MAP > /etc/topems/host-ip.tsv > 脚本同目录 host-ip.tsv > ./
#   找不到表时退回内置老表（2026-12-30 前的 100 段）并在 summary 标注「内置(legacy)」，
#   保证没装新表的宿主机行为与改前完全一致，不会因为缺一份数据文件就直接瘫。
MAP_FILE="${TOPEMS_HOST_IP_MAP:-}"
HOSTS=()
HOST_MAP_SRC=""

load_host_map() {
  local f="" h ip distro auth chan note tgt c
  if [ -n "$MAP_FILE" ]; then
    [ -f "$MAP_FILE" ] || { echo "ERR 主机表不存在：$MAP_FILE" >&2; exit 2; }
    f="$MAP_FILE"
  else
    for c in /etc/topems/host-ip.tsv "$(cd "$(dirname "$0")" && pwd)/host-ip.tsv" ./host-ip.tsv; do
      [ -f "$c" ] && { f="$c"; break; }
    done
  fi
  if [ -n "$f" ]; then
    while IFS=$'\t' read -r h ip distro auth chan note; do
      case "$h" in ''|\#*) continue ;; esac
      [ -n "${ip:-}" ] || continue
      if [ "$auth" = "local" ]; then tgt="-"; else tgt="admin@$ip"; fi
      HOSTS+=("$h|${chan:-pspw}|${distro:-Ubuntu}|$tgt")
      : "$note"   # note 列只给人看，读出来是为了和 host-ip.tsv 列序对齐（shellcheck SC2034）
    done < "$f"
    HOST_MAP_SRC="$f"
    return 0
  fi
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
  HOST_MAP_SRC="内置(legacy 100 段)"
}
load_host_map

usage() { sed -n '2,/^set -uo pipefail/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; }

while [ $# -gt 0 ]; do
  case "$1" in
    --local) LOCAL=1; shift ;;
    --host) ONLY+=("$2"); shift 2 ;;
    --manifest) MANIFEST="$2"; shift 2 ;;
    --map) MAP_FILE="$2"; load_host_map; shift 2 ;;
    --brief) BRIEF=1; shift ;;
    --quiet) QUIET=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$MANIFEST" ]; then
  for c in /etc/topems/systemd-manifest.tsv "$(cd "$(dirname "$0")" && pwd)/systemd-manifest.tsv" ./systemd-manifest.tsv; do
    [ -f "$c" ] && { MANIFEST="$c"; break; }
  done
fi
if [ -z "$MANIFEST" ] || [ ! -f "$MANIFEST" ]; then
  echo "ERR 找不到 systemd-manifest.tsv（--manifest 指定，或从 ops/runner/ 分发）" >&2
  exit 2
fi

declare -A EXP_SHA=() EXP_SRC=() EXP_MODE=() KNOWN=()
while IFS=$'\t' read -r path hosts sha src mode; do
  case "$path" in ''|\#*) continue ;; esac
  KNOWN["$path"]=1
  if [ "$hosts" = "all" ]; then hs="WS01 WS03 WS04 WS06 WS07 WS08 WS09 WS10"; else hs="${hosts//,/ }"; fi
  for h in $hs; do
    EXP_SHA["$h:$path"]="$sha"
    EXP_SRC["$h:$path"]="${src:-}"
    EXP_MODE["$h:$path"]="${mode:--}"     # 第 5 列缺失 = "-" = 不校验（4 列老清单）
  done
done < "$MANIFEST"

# 已纳管 unit 名集合（2026-12-31 加）：drop-in 的 EXTRA 只扫这些 unit 的 *.d/*.conf。
#   为什么不扫全量：lane 单元 actions.runner.*.service.d 下每台约 490 个文件，属 lane 供给面
#   （由 pool 脚本按 lane 生成），纳入全量扫描会让八台全员误报 EXTRA。只看基线里出现过的 unit，
#   正好覆盖「手工加了一个 drop-in 但没进清单」这一类漏洞，且不受 lane 数量变化影响。
U_UNITS=()
for k in "${!KNOWN[@]}"; do
  case "$k" in */*) continue ;; esac
  case "$k" in *.service|*.timer) U_UNITS+=("$k") ;; esac
done

MY_HOST="$(hostname -s 2>/dev/null || hostname)"
C_OK=0; C_D=(); C_M=(); C_U=(); C_E=(); C_P=()

# 权限字串归一：stat 给 "644"，清单写 "0644"，直接比字符串会全员误报（自测第一轮就踩到）。
# 规则：去掉前导 0；"-" / "?" / 空 视为「不判」。
norm_mode() {
  local v="${1:-}"
  case "$v" in ''|'-'|'?') printf '%s' '-'; return 0 ;; esac
  while [ "${v#0}" != "$v" ] && [ ${#v} -gt 1 ]; do v="${v#0}"; done
  printf '%s' "$v"
}

# 从 stdin 解析采集结果并比对（tag \t path \t sha \t mode）
# 权限只在 sha 一致时才判：内容都错了先报内容漂移，同一行不叠两条噪声。
compare_host() {
  local h="$1" tag p s m want wmode
  C_OK=0; C_D=(); C_M=(); C_U=(); C_E=(); C_P=()
  while IFS=$'\t' read -r tag p s m; do
    case "$tag" in
      F)
        want="${EXP_SHA["$h:$p"]:-}"
        [ -z "$want" ] && continue
        if [ "$s" = "$want" ]; then
          wmode="${EXP_MODE["$h:$p"]:--}"
          if [ "$(norm_mode "$wmode")" != "-" ] && [ "$(norm_mode "${m:--}")" != "$(norm_mode "$wmode")" ]; then
            C_P+=("$p  mode=${m:--} want=$wmode src=${EXP_SRC["$h:$p"]}")
          else
            C_OK=$((C_OK+1))
          fi
        else C_D+=("$p  host=${s:0:12} want=${want:0:12} src=${EXP_SRC["$h:$p"]}"); fi ;;
      M) C_M+=("$p") ;;
      U) C_U+=("$p") ;;
      T) [ -z "$p" ] && continue; [ -n "${KNOWN["$p"]:-}" ] || C_E+=("$p") ;;
    esac
  done
}

report_host() {   # $1=host
  local h="$1" nb nu
  nu=${#C_U[@]}
  nb=$(( ${#C_D[@]} + ${#C_P[@]} + ${#C_M[@]} + nu + ${#C_E[@]} ))
  if [ "$QUIET" -eq 1 ] && [ "$nb" -eq 0 ]; then return 0; fi
  if [ "$BRIEF" -eq 1 ] && [ "$nb" -eq 0 ]; then return 0; fi
  printf '== %-4s == ok=%d drift=%d missing=%d extra=%d\n' "$h" "$C_OK" "$(( ${#C_D[@]} + ${#C_P[@]} ))" "$(( ${#C_M[@]} + nu ))" "${#C_E[@]}"
  local x
  for x in "${C_D[@]:-}"; do [ -n "$x" ] && echo "   DRIFT   $x"; done
  for x in "${C_P[@]:-}"; do [ -n "$x" ] && echo "   MODE    $x  （权限与基线不符）"; done
  for x in "${C_M[@]:-}"; do [ -n "$x" ] && echo "   MISSING $x"; done
  for x in "${C_U[@]:-}"; do [ -n "$x" ] && echo "   UNREAD  $x  （文件在但取不到指纹：ACL/权限/9p？）"; done
  for x in "${C_E[@]:-}"; do [ -n "$x" ] && echo "   EXTRA   $x  （$SYSD 下有、基线里没有的 timer / 已纳管 unit 的 drop-in）"; done
  return 0
}

write_state() {   # $1=host  $2=ok  $3=drift(含 mode)  $4=miss  $5=extra  $6=mode
  [ "$LOCAL" -eq 1 ] || return 0
  local d; d="$(dirname "$STATE_FILE")"
  [ -d "$d" ] || mkdir -p "$d" 2>/dev/null || return 0
  local st=ok
  [ $(( $3 + $4 + $5 )) -gt 0 ] && st=bad
  printf 'ts=%s host=%s ok=%s drift=%s missing=%s extra=%s mode_drift=%s status=%s\n' \
    "$(date +%s)" "$1" "$2" "$3" "$4" "$5" "${6:-0}" "$st" > "$STATE_FILE" 2>/dev/null || true
}

# ---------------- 本机模式 ----------------
if [ "$LOCAL" -eq 1 ]; then
  paths=()
  for k in "${!EXP_SHA[@]}"; do [ "${k%%:*}" = "$MY_HOST" ] && paths+=("${k#*:}"); done
  if [ ${#paths[@]} -eq 0 ]; then
    echo "ERR 基线里没有 $MY_HOST 的条目（hostname 对不上？）" >&2
    exit 2
  fi
  loc_out=$(
    for p in "${paths[@]}"; do
      case "$p" in
        /*) a="$p" ;;
        *)  a="$SYSD/$p" ;;
      esac
      if [ ! -f "$a" ]; then
        # /mnt/* 上 stat 失败多半是 9p 客户端身份不够（目录都看不见），报 U 更诚实
        if [ "${a#/mnt/}" != "$a" ] && ! ls -1 "$(dirname "$a")" >/dev/null 2>&1; then printf 'U\t%s\t-\t-\n' "$p"; else printf 'M\t%s\t-\t-\n' "$p"; fi
        continue
      fi
      # 单项取指纹：文件存在但读不了（ACL / 9p / 权限）必须报 U，不能静默丢行
      s=$(sha256sum "$a" 2>/dev/null | cut -d' ' -f1)
      # 权限（2026-12-31 加）：stat 取不到（9p/ACL）时给 "-"，此时不判权限，只报内容
      m=$(stat -c %a "$a" 2>/dev/null || true)
      if [ -n "${s:-}" ]; then printf 'F\t%s\t%s\t%s\n' "$p" "$s" "${m:--}"; else printf 'U\t%s\t-\t-\n' "$p"; fi
    done
    ( cd "$SYSD" && ls -1 *.timer 2>/dev/null ) | grep -v '@' | sed 's/^/T\t/'
    # 已纳管 unit 的 drop-in：未进清单的一律算 EXTRA（2026-12-31 加）
    ( cd "$SYSD" && for u in "${U_UNITS[@]}"; do ls -1 "$u.d"/*.conf 2>/dev/null; done ) | sed 's/^/T\t/'
  )
  # 必须用 herestring 而不是管道：管道会让 compare_host 跑在子 shell，C_OK/C_D 赋值丢失
  compare_host "$MY_HOST" <<< "$loc_out"

  write_state "$MY_HOST" "$C_OK" "$(( ${#C_D[@]} + ${#C_P[@]} ))" "$(( ${#C_M[@]} + ${#C_U[@]} ))" "${#C_E[@]}" "${#C_P[@]}"
  report_host "$MY_HOST"
  # UNREAD 也是异常：文件在但取不到指纹同样要计入退出码，否则单台自检静默通过
  nb=$(( ${#C_D[@]} + ${#C_P[@]} + ${#C_M[@]} + ${#C_U[@]} + ${#C_E[@]} ))
  [ "$nb" -gt 0 ] && exit 1
  exit 0
fi

# ---------------- 集中模式（8 台） ----------------
SSH_PW=""
if [ -r "$SSH_PW_FILE" ]; then
  SSH_PW=$(tr -d '\r\n' < "$SSH_PW_FILE"); SSH_PW="${SSH_PW#*:}"
fi

# 按主机选钥匙：TOPEMS_SSH_KEY_DIR 下存在 id_ws_<host 小写> 就用它，
# 否则回退共用 id_ws_pool（不设这个变量时行为与拆分前完全一致）。
key_for_host() {
  local h k
  h=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
  if [ -n "$KEY_DIR" ]; then
    k="$KEY_DIR/id_ws_$h"
    [ -r "$k" ] && { printf '%s' "$k"; return 0; }
  fi
  printf '%s' "$SSH_KEY"
}

run_host() {
  local kind="$1" tgt="$2" distro="$3" host="$4" inner key
  key=$(key_for_host "$host")
  case "$kind" in
    local) timeout "$SSH_TIMEOUT" bash -s ;;
    pspw)
      # 2026-12-29：先走钥匙（这四台的授权面都含 ws-pool），钥匙不通才回落到口令；
      # 保留回落是为了「授权文件被改坏时漂移仍然测得出来」。
      inner="\"C:\\Program Files\\WSL\\wsl.exe\" -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) ssh -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null && return 0
      [ -z "$SSH_PW" ] && return 8
      timeout $((SSH_TIMEOUT+20)) sshpass -p "$SSH_PW" ssh -o StrictHostKeyChecking=no \
        -o PreferredAuthentications=password -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null ;;
    ps)
      inner="wsl.exe -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) ssh -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o BatchMode=yes -o ConnectTimeout=15 "$tgt" "$inner" 2>/dev/null ;;
    wsl)
      inner="\"C:\\Program Files\\WSL\\wsl.exe\" -d $distro -u root -- bash -s"
      timeout $((SSH_TIMEOUT+20)) ssh -i "$key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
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
  [ ${#paths[@]} -eq 0 ] && continue

  rscript=$(
    echo 'for p in '"${paths[*]}"'; do case "$p" in /*) a="$p" ;; *) a="'$SYSD'/$p" ;; esac; if [ ! -f "$a" ]; then if [ "${a#/mnt/}" != "$a" ] && ! ls -1 "$(dirname "$a")" >/dev/null 2>&1; then printf "U\t%s\t-\t-\n" "$p"; else printf "M\t%s\t-\t-\n" "$p"; fi; continue; fi; s=$(sha256sum "$a" 2>/dev/null | cut -d" " -f1); m=$(stat -c %a "$a" 2>/dev/null); if [ -n "$s" ]; then printf "F\t%s\t%s\t%s\n" "$p" "$s" "${m:--}"; else printf "U\t%s\t-\t-\n" "$p"; fi; done'
    echo 'cd '$SYSD' || { echo ERR-CDDIR; exit 3; }; ls -1 *.timer 2>/dev/null | grep -v "@" | sed "s/^/T\t/"; for u in '"${U_UNITS[*]}"'; do ls -1 "$u.d"/*.conf 2>/dev/null; done | sed "s/^/T\t/"'
  )
  out=$(printf '%s\n' "$rscript" | run_host "$kind" "$tgt" "$distro" "$h"); rc=$?
  if [ "$rc" -ne 0 ] || [ -z "$out" ]; then UNREACH+=("$h"); continue; fi

  compare_host "$h" <<< "$out"
  T_OK=$((T_OK+C_OK)); T_DRIFT=$((T_DRIFT+${#C_D[@]}+${#C_P[@]}))
  T_MISS=$((T_MISS+${#C_M[@]}+${#C_U[@]})); T_EXTRA=$((T_EXTRA+${#C_E[@]}))
  nb=$(( ${#C_D[@]} + ${#C_P[@]} + ${#C_M[@]} + ${#C_U[@]} + ${#C_E[@]} ))
  [ "$nb" -gt 0 ] && BAD_HOSTS=$((BAD_HOSTS+1))
  report_host "$h"
done

if [ "$QUIET" -eq 0 ]; then
  echo "---"
  printf 'host map=%s hosts=%d\n' "$HOST_MAP_SRC" "${#HOSTS[@]}"
  printf 'summary: ok=%d drift=%d missing=%d extra=%d | bad_hosts=%d unreach=%d\n' \
    "$T_OK" "$T_DRIFT" "$T_MISS" "$T_EXTRA" "$BAD_HOSTS" "${#UNREACH[@]}"
  [ ${#UNREACH[@]} -gt 0 ] && echo "unreach: ${UNREACH[*]}"
fi

if [ ${#UNREACH[@]} -gt 0 ] && [ "$BAD_HOSTS" -eq 0 ] && [ "$T_OK" -eq 0 ]; then exit 2; fi
[ $((T_DRIFT + T_MISS + T_EXTRA)) -gt 0 ] && exit 1
exit 0
