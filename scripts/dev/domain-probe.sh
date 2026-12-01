#!/usr/bin/env bash
# ==============================================================================
# 业务域运行态探活门禁（GET 全路径 5xx 扫描）
# 用途：对 svc/<crate>/src 抽取 utoipa path → BFF 实跑 GET → 报告 5xx/超时
#       （挂载后 500 = 缺表/缺列/运行态缺陷，与 contract-gate 静态挂载互补）
# 用法：
#   bash scripts/dev/domain-probe.sh                 # 全量 27 域（含已核销 master-data/analytics/ai 等）
#   bash scripts/dev/domain-probe.sh --domain erp    # 指定域
#   bash scripts/dev/domain-probe.sh --skip-verified # 跳过已核销域（旧口径：22 域）
#   bash scripts/dev/domain-probe.sh --base http://localhost:8098 --token /tmp/smoke_token.txt
# 退出码：0=无 5xx；1=存在 5xx 或超时
# ==============================================================================
set -uo pipefail

BASE="${BASE:-http://localhost:8098}"
TOKEN_FILE="${TOKEN_FILE:-/tmp/smoke_token.txt}"
DOMAIN=""
# 默认全量口径（含已核销域 master-data/analytics/ai/plugin-registry/unified-core/server）
SKIP=""
CURL_TIMEOUT="${CURL_TIMEOUT:-12}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --domain) DOMAIN="$2"; shift 2 ;;
    --base) BASE="$2"; shift 2 ;;
    --token) TOKEN_FILE="$2"; shift 2 ;;
    --timeout) CURL_TIMEOUT="$2"; shift 2 ;;
    --include-verified) SKIP="" ;;
    --skip-verified) SKIP="master-data analytics ai plugin-registry unified-core server" ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

# BFF 存活探测：在线则严格 5xx 检查；离线（日常 push 无 BFF）输出 SKIP_WARN 不阻断
BFF_OK="$(curl -s -m 5 -o /dev/null -w '%{http_code}' "$BASE/health" 2>/dev/null || echo 000)"
if [[ "$BFF_OK" != "200" ]]; then
  echo "DOMAIN_PROBE_SKIP_WARN（BFF $BASE 不可达，探活跳过——部署/开发机启动后手动 bash scripts/dev/domain-probe.sh 复核）"
  exit 0
fi

# token 检查置于 BFF 探测之后：离线场景不要求 token（SKIP_WARN 不阻断），在线才必须登录 token
TOKEN="$(head -1 "$TOKEN_FILE" 2>/dev/null || true)"
if [[ -z "$TOKEN" ]]; then echo "ERR: BFF 在线但无 token（$TOKEN_FILE 空）——请先登录获取 token 写入后重试" >&2; exit 2; fi

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
FAIL=0

run_probe() {
  python3 - "$REPO" "$BASE" "$TOKEN" "$CURL_TIMEOUT" "$1" <<'PYEOF'
import re, pathlib, sys, urllib.request, urllib.error, json
repo, base, token, timeout, domain = sys.argv[1], sys.argv[2], sys.argv[3], float(sys.argv[4]), sys.argv[5]
def concrete(p):
    """把 utoipa 路径模板里的 `{param}` 换成合法占位值再发请求。

    早先直接发 `{id}` 字面量：服务端 Uuid 解析失败 → 500「获取xx失败」，
    被计成运行态缺陷。15 条 EHS/analytics 的「5xx」全是这么来的，
    而换成合法 uuid 后同一路由稳定返回 404（记录不存在）——路由本身是好的。
    占位统一用全零 uuid：后端 id 一律 Uuid，解析得过；记录不存在给 404，
    属正常分支。若换占位后仍 500，那才是真的运行态缺陷。
    """
    return re.sub(r'\{[^}]+\}', '00000000-0000-0000-0000-000000000000', p)
def probe(p, method='GET'):
    req = urllib.request.Request(base + concrete(p), headers={'Authorization': 'Bearer ' + token}, method=method)
    # 瞬时抖动消噪：重试 1 次再判定（全量扫描时长内偶发超时不误拦）
    # 盲区补强：HTTP 200 但 body code>=500（业务级错误被包装，如 ehs 缺表时
    # CoreResponse::error(500) 外层 HTTP 200）同样计 5xx——读 body 解析 JSON code
    #
    # 关键：重试后必须把「最后一次观察到的状态」返回出去。早先这里是
    # `if e.code >= 500: continue`，两次都 5xx 就落进末尾的 'ERR'——所有
    # 500/501/502/503 全被抹成同一个 'ERR'，明细里看不出是哪个码，
    # 有意的 501「暂无数据源」和真正的 500 缺陷也无法区分。改为记录 last。
    last = 'ERR'
    for _ in range(2):
        try:
            r = urllib.request.urlopen(req, timeout=timeout)
            if r.status >= 500:
                last = r.status
                continue
            try:
                body = r.read(512).decode('utf-8', 'ignore')
                parsed = json.loads(body)
                code = parsed.get('code')
                if isinstance(code, int) and code >= 500:
                    msg = str(parsed.get('message') or '')
                    if unconfigured_msg(msg):
                        return f'{code}+unconfigured'
                    return f'{r.status}+body{code}'
            except Exception:
                pass
            return r.status
        except urllib.error.HTTPError as e:
            if e.code >= 500:
                # 读 body 判断是否「依赖未配置」——这类 503 是环境缺配置而非代码缺陷，
                # 必须与真 5xx 分开：混在一起会让门禁长期红，从而被整体忽略。
                try:
                    msg = e.read(512).decode('utf-8', 'ignore')
                except Exception:
                    msg = ''
                if unconfigured_msg(msg):
                    return f'{e.code}+unconfigured'
                last = e.code
                continue
            return e.code
        except Exception:
            last = 'ERR'
            continue
    return last
def unconfigured_msg(msg):
    """依赖未配置的特征：明确要求设置某个环境变量 / API Key 的提示。"""
    m = msg.lower()
    return ('未配置' in msg) or ('not configured' in m) or ('未设置' in msg and 'key' in m)
def not_impl(c):
    """501 = 刻意的「暂无真实数据源」语义，不是缺陷；但必须可见、必须登记。"""
    s = str(c)
    return s == '501' or s.startswith('501+') or 'body501' in s
def not_configured(c):
    """503/500 + 「依赖未配置」= 环境缺配置，不是代码缺陷；同样必须可见。"""
    return str(c).endswith('+unconfigured')
def is_bad(c):
    if c == 'ERR':
        return True
    if not isinstance(c, int):
        return True          # 形如 '500+body500' 的包装错误
    return c >= 500 and c != 501
skip = {'master-data','analytics','ai','plugin-registry','unified-core','server'}
d = pathlib.Path(repo) / 'svc' / domain
ps = set()
for f in d.rglob('*.rs'):
    try: s = f.read_text()
    except Exception: continue
    for m in re.findall(r'path\s*=\s*"(/[^"]+)"', s):
        ps.add(m if m.startswith('/api') else '/api' + m)
bad = []
warn = []
ni = []
nc = []
for p in sorted(ps):
    c = probe(p)
    if not_impl(c):
        ni.append((p, str(c)))
    elif not_configured(c):
        nc.append((p, str(c)))
    elif is_bad(c):
        bad.append((p, str(c)))
    if not is_bad(c) and not not_impl(c) and not not_configured(c) and isinstance(c, int) and 200 <= c < 300:
        # 写探针：空 body POST，5xx/body500 计 FAIL（服务端错误）；
        # 2xx 意外可写记 WARN 不拦（提示人工关注，避免误伤宽容 handler）
        w = probe(p, 'POST')
        if not_impl(w):
            ni.append((p, 'POST ' + str(w)))
        elif not_configured(w):
            nc.append((p, 'POST ' + str(w)))
        elif is_bad(w):
            bad.append((p, 'POST ' + str(w)))
        elif isinstance(w, int) and 200 <= w < 300:
            warn.append((p, str(w)))
for p, c in bad:
    print(f"  {c} {p}")
for p, c in ni:
    print(f"  NOT_IMPL {c} {p}")
for p, c in nc:
    print(f"  NOT_CONFIGURED {c} {p}")
for p, c in warn:
    print(f"  WARN POST {c} {p}（空 body 可写，需人工确认）")
print(f"[{domain}] total={len(ps)} 5xx={len(bad)} not_impl={len(ni)} not_configured={len(nc)} write_warn={len(warn)}")
PYEOF
}

targets=()
if [[ -n "$DOMAIN" ]]; then
  targets+=("$DOMAIN")
else
  for d in "$REPO"/svc/*/; do
    name="$(basename "$d")"
    skip_hit=0
    for s in $SKIP; do [[ "$name" == "$s" ]] && skip_hit=1; done
    [[ "$skip_hit" == "1" ]] && continue
    targets+=("$name")
  done
fi

for d in "${targets[@]}"; do
  out="$(run_probe "$d")"
  # 明细行分四类：`<code> <path>`（5xx/超时，置 FAIL）、`NOT_IMPL`（501 刻意未实现）、
  # `NOT_CONFIGURED`（依赖未配置的环境降级）、`WARN POST`（意外可写）。后三类恒打印但不置 FAIL。
  # 注意：超时/异常的 code 不是数字而是错误文本，早先按 `^  [0-9]` 过滤会把它们
  # 同时漏出「计数」和「打印」两处 —— 表现为只报 5xx=24 却一条路径都不给，
  # 无法定位。这里改为按「非 WARN / 非 NOT_IMPL / 非 NOT_CONFIGURED 的缩进行」判定。
  n_warn="$(echo "$out" | grep -c '^  WARN' || true)"
  n_ni="$(echo "$out" | grep -c '^  NOT_IMPL' || true)"
  n_nc="$(echo "$out" | grep -c '^  NOT_CONFIGURED' || true)"
  n_all="$(echo "$out" | grep -c '^  ' || true)"
  n=$(( ${n_all:-0} - ${n_warn:-0} - ${n_ni:-0} - ${n_nc:-0} ))
  if [[ "${n:-0}" -gt 0 ]]; then
    echo "$out" | grep '^  ' | grep -v '^  WARN' | grep -v '^  NOT_IMPL' | grep -v '^  NOT_CONFIGURED' || true   # 5xx/超时明细（失败必显，便于定位修复）
    FAIL=1
  fi
  echo "$out" | grep '^  NOT_IMPL' || true        # 501 刻意未实现：可见但不置 FAIL
  echo "$out" | grep '^  NOT_CONFIGURED' || true  # 依赖未配置：可见但不置 FAIL
  echo "$out" | grep '^  WARN' || true            # 意外可写提示（不 FAIL）
  echo "$out" | grep -v '^  ' || true
done

# [P2] usage 采集写探针（系统完善批次）：POST collect → success 校验（数据基建闭环）
# /api/internal/* 由共享密钥 X-Internal-Token 认证（INTERNAL_API_TOKEN），用户 access
# token 无效。未提供密钥时跳过并说明——否则这条写探针在任何没配密钥的机器上恒红，
# 变成"永远失败的噪声"，把真正的 5xx 淹掉。
if [[ -n "${INTERNAL_API_TOKEN:-}" ]]; then
  COLLECT_OUT="$(curl -s -m 20 -X POST "$BASE/api/core/internal/usage/collect" \
    -H "Authorization: Bearer $TOKEN" -H "X-Internal-Token: $INTERNAL_API_TOKEN" 2>/dev/null)"
  if echo "$COLLECT_OUT" | grep -q '"success":true'; then
    echo "USAGE_COLLECT_OK（写探针：core_tenant_usage 采集成功）"
  else
    echo "USAGE_COLLECT_FAIL（写探针：采集失败 ${COLLECT_OUT:0:80}）"
    FAIL=1
  fi
else
  echo "USAGE_COLLECT_SKIP（未提供 INTERNAL_API_TOKEN，内部采集写探针跳过；导出该变量后自动启用）"
fi

# [P4] hidden-500 probe (system hardening): GET body-code check - HTTP 200 wrapping body code=500 must FAIL
for HB in "api/wms/batches" "api/qms/quality-costs" "api/ticket/tickets" "api/srm/suppliers" "api/mes/teams" "api/crm/customers" "api/ehs/hazards"; do
  HBODY="$(curl -s -m 8 "$BASE/$HB" -H "Authorization: Bearer $TOKEN" 2>/dev/null)"
  HBCODE="$(printf '%s' "$HBODY" | python3 -c 'import sys,json
try:
  d=json.load(sys.stdin); print(d.get("code") if d.get("code") is not None else (0 if d.get("success") is True else -1))
except Exception: print(-2)' 2>/dev/null)"
  if [[ "$HBCODE" == "200" || "$HBCODE" == "0" || "$HBCODE" == "400" || "$HBCODE" == "404" ]]; then
    echo "BODY_OK $HB (no hidden 500)"
  else
    echo "BODY_FAIL $HB -> body_code=$HBCODE (hidden 500)"; FAIL=1
  fi
done

# [P3] write-path probe (system hardening): POST spot check - 422/400/404/409 = OK (validation/route), 5xx = FAIL
for WR in "api/crm/tags" "api/gis/devices"; do
  WC="$(curl -s -m 8 -o /dev/null -w '%{http_code}' -X POST "$BASE/$WR" -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' -d '{}' 2>/dev/null)"
  case "$WC" in
    422|400|404|409) echo "WRITE_OK $WR -> $WC (validation/route, no 5xx)" ;;
    200) echo "WRITE_OK $WR -> 200 (empty body accepted)" ;;
    *) echo "WRITE_FAIL $WR -> $WC (write-path 5xx)"; FAIL=1 ;;
  esac
done

if [[ "$FAIL" -eq 0 ]]; then echo "DOMAIN_PROBE_OK（全部域 0 个 5xx）"; else echo "DOMAIN_PROBE_FAIL（存在 5xx，见上）"; fi
exit $FAIL
