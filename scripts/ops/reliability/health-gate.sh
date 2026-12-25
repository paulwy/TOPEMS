#!/bin/bash
# =====================================================================
# health-gate.sh — 生产机统一健康门禁（每 30 分钟由 launchd 调起）
# =====================================================================
# 检查：服务健康 / launchd 三件套 / 本地 dump / 双仓备份 / 磁盘 / 增量缓存 /
#      发布一致性 / 脚本变量展开隐患 / GitHub 凭证健康 / air 远端只读探测
# 产出：ops/state.json、ops/logs/health-YYYYMMDD.log
# 告警：FAIL 桌面+飞书（若配）；WARN 桌面轻提示
# 退出：0=通过（含 WARN），1=有 FAIL
#
# 2026-12-04 重建：12-02 18:48 一次 git 回滚把 12-01 的加固（增量缓存检测、
# 磁盘 25% 提前预警、air 仓检查）全部抹掉，导致 TC 断挂 + air 仓被删后
# 连续 3 天无人发现。本版把上述检查恢复，并新增发布一致性与脚本自检。
# =====================================================================
set -uo pipefail
BASE="/Users/xingzhai/TOPEMS"
OPS="$BASE/ops"
# TC(192.168.110.200) 与 QNAP(192.168.110.41) 同处的物理局域网；可用环境变量覆盖。
# 同网段 = 同一物理场地，二者互为“本地第二副本”，不构成异地/离线副本。
# 注意（回应 hbtykj 建议 7）：该 CIDR 是人工声明的场地拓扑常量，脚本并未实时校验
# TC/QNAP 真的在同一二层网段（未从 mount/smbutil/ARP 推导）。若网络拓扑调整，必须
# 同步更新此处或用 BACKUP_SITE_CIDR 覆盖；在未核实前，“同场地”结论仅基于人工声明。
SITE_CIDR="${BACKUP_SITE_CIDR:-192.168.110.0/24}"
mkdir -p "$OPS/logs"
LOG="$OPS/logs/health-$(date +%Y%m%d).log"
STAMP="$(date '+%F %T')"
FAILS=""
WARNS=""
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"

ok()   { echo "[OK]   $*" | tee -a "$LOG" >/dev/null; }
bad()  { echo "[FAIL] $*" | tee -a "$LOG" >/dev/null; FAILS="${FAILS}- $*
"; }
warn() { echo "[WARN] $*" | tee -a "$LOG" >/dev/null; WARNS="${WARNS}- $*
"; }

echo "===== ${STAMP} health-gate =====" >> "$LOG"

# 1) 服务健康
H=$(curl -fsS --max-time 5 http://127.0.0.1:8099/api/server/health 2>/dev/null)
if [ -n "$H" ] && echo "$H" | grep -q '"status":"ok"'; then
  if echo "$H" | grep -q '"degraded_count":0'; then ok "server health ok, degraded 0"
  else bad "server health ok 但有降级模块：$(echo "$H" | grep -o '"degraded_modules":\[[^]]*\]')"; fi
else
  bad "server health 不可达（127.0.0.1:8099）"
fi

# 2) launchd 三件套
for svc in com.topems.server com.topems.nginx com.topems.cloudflared; do
  PID=$(launchctl list 2>/dev/null | awk -v s="$svc" '$3==s {print $1}')
  case "$PID" in
    ''|'-') bad "${svc} 未运行（pid=${PID}）" ;;
    *)      ok "${svc} 运行中 pid=${PID}" ;;
  esac
done

# 3) 本地最新 dump ≤ 26h
NEWEST=$(find "$BASE/backups" -maxdepth 1 -name 'topems_prod-*.dump' -mmin -1560 2>/dev/null | head -1)
if [ -n "$NEWEST" ]; then ok "本地 dump 新鲜：$(basename "$NEWEST")"
else bad "本地 26h 内无 topems_prod dump"; fi

# 4) 双仓可用性与快照时效
snap_age() { # $1=repo → 秒；失败返回空
  # `--latest 1` 是按 (host, paths) 分组各取最新，备份路径集变化后会返回多组，
  # 因此这里取所有返回快照中 time 最大者，而不是 d[0]（否则会读到旧路径组的快照，误报 >26h）。
  # 时区：restic 的 time 是 RFC3339 UTC（...Z，带纳秒）。`date -j -f` 按本地时区解析，
  # 直接算会让 age 偏大 8 小时（快照 6h 一轮时不误报，但备份失败累计到 18h 就会被算成
  # 26h+ 报红）。这里先剥掉小数与尾随 Z，再用 TZ=UTC 解析，保证与 restic 同一时间基准。
  RESTIC_REPOSITORY="$1" RESTIC_PASSWORD_FILE="$BASE/.secrets/restic-pass" \
    restic snapshots --latest 1 --json 2>/dev/null \
    | python3 -c 'import sys,json;d=json.load(sys.stdin);print(max((s["time"] for s in d), default=""))' 2>/dev/null \
    | { read -r t; [ -n "$t" ] || exit 1
        t2=$(printf '%s' "$t" | sed -E 's/\.[0-9]+//; s/Z$//')
        E=$(TZ=UTC date -j -f '%Y-%m-%dT%H:%M:%S' "$t2" +%s 2>/dev/null) || exit 1
        echo $(( $(date +%s) - E )); }
}

TCROOT=$(cat "/Users/xingzhai/TOPEMS/ops/tc-mount.root" 2>/dev/null || echo /Volumes)
TCREPO="$TCROOT/TC/backup-topems/restic"
AIRREPO="sftp:air:/Users/air/TOPEMS-BACKUP/restic"

if [ -f "$BASE/.secrets/restic-pass" ]; then
  TCAGE=""; AIRAGE=""
  if mount | grep -q " on $TCROOT/TC "; then
    ok "主仓 TC 挂载在线"
    TCAGE=$(snap_age "$TCREPO")
    if [ -z "${TCAGE}" ]; then bad "主仓 TC 仓无快照或不可读"
    elif [ "${TCAGE}" -lt 93600 ]; then ok "主仓快照 $((TCAGE/3600))h 前"
    else bad "主仓快照 $((TCAGE/3600))h 前（>26h）"; fi
  else
    TCS=$(awk '{print $NF}' "$OPS/tc-mount.state" 2>/dev/null)
    warn "主仓 TC 未挂载（tc-mount.state=${TCS:-unknown}）"
  fi

  # 异地状态（回应 hbtykj 建议 6）：落 state.json 供巡检/看板消费，而不只在日志 WARN。
  # unknown=未能判定；local-only=TC/QNAP 同场地双副本、无异地；air=air 异地仓新鲜；
  # none=有本地副本但当前无可用异地（或全部不可用）。
  OFFSITE_STATE="unknown"
  # 上一轮异地状态：用于“仅在状态变化时告警”，避免同场地长期不变导致 warn_count
  # 常年 ≥1、看板黄灯疲劳（回应 hbtykj 二轮建议 6）。
  OFFSITE_PREV_FILE="$OPS/offsite-state.prev"
  PREV_OFFSITE=""
  [ -f "$OFFSITE_PREV_FILE" ] && PREV_OFFSITE=$(cat "$OFFSITE_PREV_FILE" 2>/dev/null || true)

  # QNAP 局域网 NAS（优先第二仓）：挂载由 qnap-mount.sh 自愈维护
  QNAPAGE=""
  QMP=$(cat "$OPS/qnap-mount.root" 2>/dev/null || true)
  if [ -n "$QMP" ] && [ -d "$QMP" ] \
     && perl -e 'alarm 6; exec @ARGV' /bin/ls -1 "$QMP" >/dev/null 2>&1; then
    QNAPREPO="$QMP/TOPEMS-BACKUP/restic"
    if [ -d "$QNAPREPO" ]; then
      QNAPAGE=$(snap_age "$QNAPREPO")
      if [ -z "${QNAPAGE}" ]; then warn "第二仓 QNAP 无快照或不可读"
      elif [ "${QNAPAGE}" -lt 93600 ]; then ok "第二仓 QNAP 快照 $((QNAPAGE/3600))h 前"
      else warn "第二仓 QNAP 快照 $((QNAPAGE/3600))h 前（>26h）"; fi
    else
      warn "QNAP 已挂载但未初始化备份仓（${QNAPREPO}）"
    fi
  else
    warn "QNAP 未挂载（qnap-mount.state=$(awk '{print $NF}' "$OPS/qnap-mount.state" 2>/dev/null)）"
  fi

  # air 异地仓（可选兜底）：仅当 QNAP 不新鲜/不可用时才检查，避免 QNAP 正常时被 air 离线打扰
  QNAP_HEALTHY=0
  if [ -n "${QNAPAGE}" ] && [ "${QNAPAGE}" -lt 93600 ]; then QNAP_HEALTHY=1; fi
  if [ "$QNAP_HEALTHY" -ne 1 ]; then
    if ssh -o BatchMode=yes -o ConnectTimeout=5 air true >/dev/null 2>&1; then
      if ! ssh -o BatchMode=yes -o ConnectTimeout=5 air 'test -f /Users/air/TOPEMS-BACKUP/restic/config' >/dev/null 2>&1; then
        warn "air 备份仓已移除（2026-12-15 腾空间）；QNAP 异常时无异地兜底"
      else
        ssh -o BatchMode=yes air 'test -f /Users/air/.topems-secrets/restic-pass' >/dev/null 2>&1 \
          || warn "air 上无 restic 密码副本（本地盘损毁时第二仓无法恢复）"
        AIRAGE=$(snap_age "$AIRREPO")
        if [ -z "${AIRAGE}" ]; then bad "第二仓 air 无快照或不可读"
        elif [ "${AIRAGE}" -lt 93600 ]; then ok "第二仓 air 快照 $((AIRAGE/3600))h 前"; OFFSITE_STATE="air"
        else warn "第二仓 air 快照 $((AIRAGE/3600))h 前（>26h）"; fi
        AIRFREE=$(ssh -o BatchMode=yes air "df -g / | awk 'NR==2 {print \$4}'" 2>/dev/null)
        if [ -n "${AIRFREE:-}" ] && [ "${AIRFREE}" -lt 30 ]; then
          warn "air 可用仅 ${AIRFREE}G（<30G，prune 可能失败）"
        fi
      fi
    else
      warn "air 不可达（QNAP 未就绪时第二仓无异地副本）"
    fi
  fi

  # 所有已配置仓（TC/QNAP/air）必须至少一仓在 26h 内，否则视为备份全灭。
  # 注意：air 异地仓已于 2026-12-15 删除，当前实际只有 TC/QNAP 两个同场地副本。
  if [ -z "${TCAGE}" ] && [ -z "${QNAPAGE}" ] && [ -z "${AIRAGE}" ]; then
    bad "TC/QNAP/air 均无 26h 内快照（备份全灭）"
    OFFSITE_STATE="none"
  fi

  # 异地语义（回应 hbtykj 阻断）：TC 与 QNAP 同在 SITE_CIDR、同一物理场地，
  # 即使两仓都新鲜也只是“本地双副本”，并非异地；air 异地仓已删、云/离线异地
  # 尚未建立。常态由 state.json 的 offsite 字段承载；WARN 只在异地状态“进入”
  # 非健康态（或首次观测）时发一次，避免每 30 分钟重复、warn_count 常年≥1。
  if [ -n "${TCAGE}" ] && [ -n "${QNAPAGE}" ] && [ "${OFFSITE_STATE}" != "air" ]; then
    OFFSITE_STATE="local-only"
  elif [ "${OFFSITE_STATE}" = "unknown" ] && { [ -n "${TCAGE}" ] || [ -n "${QNAPAGE}" ]; }; then
    # 仅有一个本地仓、且 air 未提供可用异地
    OFFSITE_STATE="none"
  fi
  if [ "${OFFSITE_STATE}" != "${PREV_OFFSITE:-}" ]; then
    case "$OFFSITE_STATE" in
      local-only)
        warn "TC 与 QNAP 同处 ${SITE_CIDR} 同一物理场地，仅为本地双副本、非异地；air 异地仓已删，云/离线异地未建立（场地级全损仍无异地恢复点）"
        ;;
      none)
        warn "当前无可用异地副本（offsite=none）：仅本地副本，场地级全损无异地恢复点"
        ;;
      air)
        ok "异地副本恢复可用（air 新鲜）"
        ;;
    esac
    printf '%s\n' "$OFFSITE_STATE" > "$OFFSITE_PREV_FILE" 2>/dev/null || true
  fi
else
  bad "缺少 restic 密码文件 .secrets/restic-pass"
fi

# 4b) 备份任务自身状态
if [ -f "$OPS/backup-state.json" ]; then
  BST=$(python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));print(d.get("status",""),d.get("message",""))' "$OPS/backup-state.json" 2>/dev/null)
  case "$BST" in
    ok*)       ok "备份任务：${BST}" ;;
    degraded*) warn "备份降级：${BST#degraded }" ;;
    failed*)   bad "备份任务失败：${BST#failed }" ;;
    *)         warn "备份状态未知：${BST}" ;;
  esac
fi

# 5) 磁盘余量：可用 <20G FAIL，<30G 提前 WARN（与 disk-guard 同口径）
AVAIL=$(df -k /System/Volumes/Data | awk 'NR==2 {print $4}')
AVAIL_GB=$(( AVAIL / 1048576 ))
if [ "$AVAIL_GB" -lt 20 ]; then bad "磁盘可用仅 ${AVAIL_GB}G（阈值 20G，与 disk-guard 一致）"
elif [ "$AVAIL_GB" -lt 30 ]; then warn "磁盘可用 ${AVAIL_GB}G（<30G 提前预警）"
else ok "磁盘可用 ${AVAIL_GB}G"; fi

# 6) 增量缓存复燃检测（本机已 incremental=false）
INC="$BASE/target/debug/incremental"
INC_FAIL_MB="${INC_FAIL_MB:-5120}"
if [ -d "$INC" ]; then
  INCN=$(find "$INC" -type f 2>/dev/null | wc -l | tr -d ' ')
  if [ "$INCN" -eq 0 ]; then ok "增量缓存 0 文件（已关闭）"
  else
    INCM=$(du -sm "$INC" 2>/dev/null | cut -f1); INCM=${INCM:-0}
    if [ "${INCM}" -ge "$INC_FAIL_MB" ]; then
      bad "增量缓存复燃：${INCN} 文件 / ${INCM}M（检查 ~/.cargo/config.toml）"
    else
      warn "增量缓存有 ${INCN} 文件 / ${INCM}M"
    fi
  fi
else
  ok "无增量缓存目录"
fi

# 7) 发布一致性：在跑的 bin 必须能在发布账本里找到
LEDGER="$OPS/release-ledger.jsonl"
if [ -f "$BASE/bin/topems-server" ]; then
  CURSHA=$(shasum -a 256 "$BASE/bin/topems-server" | awk '{print $1}')
  if [ -f "$LEDGER" ]; then
    LAST=$(tail -1 "$LEDGER" | python3 -c 'import json,sys;d=json.loads(sys.stdin.readline());print(d.get("bin_sha256",""))' 2>/dev/null)
    if [ "$CURSHA" = "$LAST" ]; then ok "bin 与发布账本一致（${CURSHA:0:12}）"
    else warn "bin 指纹未在账本中（${CURSHA:0:12} ≠ 最后记录 ${LAST:0:12}），疑似未留痕替换"; fi
  else
    warn "无发布账本（ops/release-ledger.jsonl）"
  fi
fi

# 8) 前端发布来源：dist/current 必须是 publish-web.sh 发的（有 VERSION + 发布日志）
#    2026-12-11 两次手工 ln -sfn 切 current，既无 VERSION 也无日志，线上跑哪份代码查无凭据。
#    不合规时先自愈：rollback-web.sh 切回上一份验真通过的脚本发布版本；
#    TOPEMS_WEB_AUTO_HEAL=0 关闭自愈（只告警不切换）。
VERIFY_WEB="$BASE/scripts/release/verify-web-release.sh"
ROLLBACK_WEB="$BASE/scripts/release/rollback-web.sh"
if [ -x "$VERIFY_WEB" ]; then
  if WEBOUT="$(bash "$VERIFY_WEB" 2>&1)"; then
    ok "前端发布来源合规（${WEBOUT#OK }）"
  else
    BADWEB="${WEBOUT#FAIL: }"
    if [ "${TOPEMS_WEB_AUTO_HEAL:-1}" != "0" ] && [ -x "$ROLLBACK_WEB" ]; then
      if ROUT="$(bash "$ROLLBACK_WEB" --quiet 2>&1)"; then
        ok "前端 current 不合规，已自愈回滚：${ROUT#OK }"
      else
        bad "前端 current 不合规，自愈失败：${BADWEB}；${ROUT#FAIL: }"
      fi
    else
      bad "前端 current 不是脚本发布：$BADWEB"
    fi
  fi
else
  warn "缺 scripts/release/verify-web-release.sh，跳过前端发布来源校验"
fi

# 9) 脚本变量展开隐患：$VAR 紧跟非 ASCII（中文括号）会被 bash 吞进变量名，
#    set -u 下报 unbound variable，且只出现在报错分支——真故障时脚本自己先崩
HITS=$(python3 - "$BASE/scripts" <<'PY'
import re,sys,glob,os
root=sys.argv[1]
pat=re.compile(r'\$[A-Za-z_][A-Za-z0-9_]*[^\x00-\x7f]')
n=0
for f in glob.glob(os.path.join(root,"**","*.sh"),recursive=True):
    for l in open(f,encoding="utf-8",errors="replace"):
        if pat.search(l): n+=1; break
print(n)
PY
)
if [ "${HITS:-0}" -gt 0 ]; then warn "${HITS} 个脚本存在 \$VAR+中文 展开隐患"; else ok "脚本变量展开自检通过"; fi

# 10) GitHub 凭证健康（A5）：active 账号可登录、token 能调通 api、scope 齐备。
#     失效/401/账号串号 → FAIL；scope 缺 repo/workflow → WARN。只核对本机 active 账号，
#     不用其它账号绕过；topmap163 处于 inactive 是已知口径，不参与判定。
if command -v gh >/dev/null 2>&1; then
  GH_REPORT="$(gh auth status --json hosts 2>/dev/null | python3 -c '
import sys,json
try:
  d=json.load(sys.stdin)
except Exception:
  print("PARSE_FAIL"); sys.exit(0)
hosts=d.get("hosts",{}).get("github.com",[])
act=[h for h in hosts if h.get("active")]
if not act: print("NO_ACTIVE"); sys.exit(0)
h=act[0]
if h.get("state")!="success": print("BAD_STATE:"+str(h.get("state"))); sys.exit(0)
scopes=(h.get("scopes") or "")
missing=[s for s in ("repo","workflow") if s not in scopes]
tag="missing="+"|".join(missing) if missing else "scope-ok"
print("OK:"+h.get("login","?")+":"+tag)
' 2>/dev/null)"
  GH_KIND="${GH_REPORT%%:*}"
  case "$GH_KIND" in
    OK)
      GH_LOGIN="$(printf '%s' "$GH_REPORT" | cut -d: -f2)"
      GH_SCOPE_TAG="$(printf '%s' "$GH_REPORT" | cut -d: -f3-)"
      if GH_API_LOGIN="$(gh api user --jq .login 2>/dev/null)"; then
        if [ "$GH_API_LOGIN" != "$GH_LOGIN" ]; then
          bad "gh active=${GH_LOGIN} 与 api 返回 ${GH_API_LOGIN} 串号，PR 自动化将卡点"
        elif [ "$GH_SCOPE_TAG" = "scope-ok" ]; then
          ok "gh 凭证有效（active=${GH_LOGIN}，scope repo+workflow）"
        else
          warn "gh active=${GH_LOGIN} 可登录但 ${GH_SCOPE_TAG}（PR 评审/CI 文件改动可能 403）"
        fi
      else
        bad "gh active=${GH_LOGIN} token 调不通 api（401/网络），PR 自动化将卡点"
      fi
      ;;
    NO_ACTIVE) bad "gh 无 active 账号（两账号均未激活），PR 自动化将卡点" ;;
    BAD_STATE) bad "gh 凭证失效（${GH_REPORT#BAD_STATE:}），PR 自动化将卡点" ;;
    *) warn "gh 凭证状态解析失败（${GH_REPORT:-空}），按待人工核对处理" ;;
  esac
else
  warn "未找到 gh CLI（PR 自动化/评审将无法运行）"
fi

# 11) air 远端只读探测（不写 air、不代录凭证）：连通性 + 磁盘水位 + gh 凭证。
#     air 为开发/出包机（非生产混部），异常一律 WARN，不抬成 FAIL 阻断 mini 门禁；
#     gh 凭证失效记卡点，由 air 侧重登 topmap163，mini 不代录 token。
if ssh -o BatchMode=yes -o ConnectTimeout=6 air true >/dev/null 2>&1; then
  AIR2_FREE=$(ssh -o BatchMode=yes -o ConnectTimeout=6 air "df -g / | awk 'NR==2 {print \$4}'" 2>/dev/null)
  if [ -n "${AIR2_FREE:-}" ]; then
    if [ "$AIR2_FREE" -lt 10 ]; then warn "air 磁盘可用仅 ${AIR2_FREE}G（<10G，偏紧）"
    elif [ "$AIR2_FREE" -lt 30 ]; then warn "air 磁盘可用 ${AIR2_FREE}G（<30G）"
    else ok "air 磁盘可用 ${AIR2_FREE}G"; fi
  else
    warn "air 磁盘水位读取失败"
  fi
  if AIR2_LOGIN=$(ssh -o BatchMode=yes -o ConnectTimeout=6 air "export PATH=/opt/homebrew/bin:\$PATH; gh api user --jq .login" 2>/dev/null) && [ -n "$AIR2_LOGIN" ]; then
    ok "air gh 凭证有效（${AIR2_LOGIN}）"
  else warn "air gh 凭证失效/401（topmap163 待 air 侧重登，mini 不代录）"; fi
else
  warn "air 不可达（远端磁盘/凭证探测跳过）"
fi

# 状态落盘
/usr/bin/python3 - "$STAMP" "$FAILS" "$WARNS" "$OPS/state.json" "${OFFSITE_STATE:-unknown}" <<'PY'
import json, sys
ts, fails, warns, out, offsite = sys.argv[1:6]
f = [l[2:] for l in fails.splitlines() if l.startswith('- ')]
w = [l[2:] for l in warns.splitlines() if l.startswith('- ')]
json.dump({"ts": ts, "fail_count": len(f), "warn_count": len(w),
           "offsite": offsite,
           "fails": f, "warns": w}, open(out, "w"), ensure_ascii=False, indent=1)
PY

# 告警
if [ -n "$FAILS" ]; then
  osascript -e "display notification \"$(echo "$FAILS" | head -1 | sed 's/^- //' | cut -c1-80)\" with title \"TOPEMS 健康门禁 FAIL\"" >/dev/null 2>&1 || true
  if [ -f "$BASE/.secrets/ops-alert.env" ]; then
    # shellcheck disable=SC1090
    . "$BASE/.secrets/ops-alert.env"
    if [ -n "${FEISHU_WEBHOOK:-}" ]; then
      TEXT="【TOPEMS 生产告警】${STAMP}\n${FAILS}"
      curl -fsS --max-time 8 -H 'Content-Type: application/json' \
        -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"$TEXT\"}}" "$FEISHU_WEBHOOK" >/dev/null 2>&1 \
        && echo "[ALERT] 已推送飞书" >> "$LOG" || echo "[ALERT] 飞书推送失败" >> "$LOG"
    fi
  fi
elif [ -n "$WARNS" ]; then
  osascript -e "display notification \"$(echo "$WARNS" | head -1 | sed 's/^- //' | cut -c1-80)\" with title \"TOPEMS 健康门禁 预警\"" >/dev/null 2>&1 || true
fi

find "$OPS/logs" -name 'health-*.log' -mtime +30 -delete 2>/dev/null

if [ -n "$FAILS" ]; then echo "FAIL:$FAILS"; exit 1; fi
if [ -n "$WARNS" ]; then echo "WARN（不阻断）：$WARNS"; exit 0; fi
echo "PASS"; exit 0
