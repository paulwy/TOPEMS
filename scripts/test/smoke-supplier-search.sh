#!/usr/bin/env bash
# 供应商检索链路冒烟（只读，不改数据）
#
# 校验四段：
#   1) 五个服务健康（iam 8000 / erp 8010 / search 8082 / master-data 8090 / 网关 8099）
#   2) GET /api/search?keyword=供应商 返回 200，且每条 description 都含「分类」「信用」
#   3) 投影行数：…0000 = 1（公共行）、…0001 = 287
#   4) 事件流：search-group 只有 1 个消费者、pending = 0、lag = 0
#
# 用法：
#   bash scripts/test/smoke-supplier-search.sh              # 自动登录取 token
#   EMS_TOKEN=xxx bash scripts/test/smoke-supplier-search.sh # 复用已有 token
#
# 退出码：0 全通过；1 有断言失败
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT" || exit 1

# .env 是未跟踪文件：在 worktree 里跑时 $ROOT 下没有，回落到主仓（git-common-dir 的上一级）
ENV_FILE="${ENV_FILE:-}"
if [[ -z "$ENV_FILE" ]]; then
  for c in "$ROOT/.env" "$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)/../.env"; do
    [[ -f "$c" ]] && { ENV_FILE="$c"; break; }
  done
fi
if [[ -z "$ENV_FILE" || ! -f "$ENV_FILE" ]]; then
  echo "  FAIL 找不到 .env（worktree 里跑请带 ENV_FILE=<主仓>/.env）"
  echo; echo "SMOKE FAILED (1 项)"; exit 1
fi

GW="${GW:-http://127.0.0.1:8099}"
SEARCH="${SEARCH:-http://127.0.0.1:8082}"
IAM="${IAM:-http://127.0.0.1:8000}"
TENANT="${TENANT:-00000000-0000-0000-0000-000000000001}"
FAIL=0

pass() { echo "  PASS  $*"; }
fail() { echo "  FAIL  $*"; FAIL=$((FAIL + 1)); }

echo "== 1. 服务健康"
for p in 8000 8010 8082 8090 8099; do
  code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 5 "http://127.0.0.1:${p}/health" || echo 000)"
  [[ "$code" == "200" ]] && pass "port ${p} = 200" || fail "port ${p} = ${code}"
done

echo "== 2. 取 token"
if [[ -z "${EMS_TOKEN:-}" ]]; then
  # 不再内置任何默认口令：本地调试用 EMS_PASS=xxx 传，CI 用 EMS_TOKEN 直接注入
  : "${EMS_PASS:?请通过 EMS_PASS 提供测试账号口令，或直接提供 EMS_TOKEN}"
  EMS_TOKEN="$(curl -s -X POST "${IAM}/api/core/iam/auth/login" \
    -H 'Content-Type: application/json' \
    -d '{"username":"'"${EMS_USER:-test_admin}"'","password":"'"${EMS_PASS}"'"}' \
    | python3 -c 'import json,sys;print(json.load(sys.stdin)["data"]["access_token"])' 2>/dev/null)"
fi
[[ -n "${EMS_TOKEN:-}" ]] && pass "token 获取成功" || { fail "token 获取失败"; echo; echo "SMOKE FAILED (${FAIL} 项)"; exit 1; }

echo "== 3. 检索结果内容"
BODY="$(curl -s --max-time 15 -H "Authorization: Bearer ${EMS_TOKEN}" -H "x-tenant-id: ${TENANT}" \
  "${GW}/api/search?keyword=%E4%BE%9B%E5%BA%94%E5%95%86&page_size=10")"
echo "$BODY" | python3 -c '
import json, sys
d = json.load(sys.stdin)
data = d.get("data") or {}
items = data.get("items") or []
total = data.get("total")
print("  INFO  HTTP ok, total=%s, 返回 %d 条" % (total, len(items)))
if not items:
    print("  FAIL  供应商检索 0 条（网关侧）")
    sys.exit(1)
bad = []
for i in items:
    if i.get("type_name") != "供应商":
        continue
    desc = i.get("description") or ""
    if "分类 " not in desc or "信用 " not in desc:
        bad.append(i)
if bad:
    print("  FAIL  %d 条供应商描述缺「分类」或「信用」：%s" % (len(bad), bad[0].get("title")))
    sys.exit(1)
first = items[0]
print("  PASS  %d 条均含「分类」「信用」（示例：%s | %s）"
      % (len(items), first.get("title"), (first.get("description") or "")[:60]))
' || {
  FAIL=$((FAIL + 1))
  # 分层定位：网关为 0 时直接问 search 服务，区分「检索服务坏」与「网关转发/装配坏」
  DIR="$(curl -s --max-time 15 -H "Authorization: Bearer ${EMS_TOKEN}" -H "x-tenant-id: ${TENANT}" \
    "${SEARCH}/api/search?keyword=%E4%BE%9B%E5%BA%94%E5%95%86&limit=10" \
    | python3 -c 'import json,sys;d=json.load(sys.stdin).get("data") or {};print(len(d.get("items") or []))' 2>/dev/null || echo 0)"
  if [[ "${DIR:-0}" -gt 0 ]]; then
    echo "  DIAG  服务直连 ${SEARCH} 返回 ${DIR} 条 → 检索服务正常，问题在网关侧装配/转发（查 svc/server/src/modules/search_real_module.rs）"
  else
    echo "  DIAG  服务直连也返回 0 条 → 投影/查询侧问题（查投影表与事件流）"
  fi
}

echo "== 4. 投影行数"
PW="$(grep -E '^MIGRATE_URL' "$ENV_FILE" | sed -E 's#.*topems_owner:([^@]*)@.*#\1#')"
proj() {
  # 以 rls_system 旁路读计数：topems_owner 受 FORCE RLS 约束，不设 GUC 会少算行数
  PGCONNECT_TIMEOUT=8 PGPASSWORD="$PW" psql -w -h 127.0.0.1 -U topems_owner -d topems -tAc "SET app.rls_system='on'; $1" 2>/tmp/smoke_psql_err.$$ \
    | grep -v '^SET$' | tr -d ' '
}
n0000="$(proj "SELECT count(*) FROM public.search_entity_projections WHERE entity_type='supplier' AND tenant_id='00000000-0000-0000-0000-000000000000';")"
n0001="$(proj "SELECT count(*) FROM public.search_entity_projections WHERE entity_type='supplier' AND tenant_id='00000000-0000-0000-0000-000000000001';")"
[[ "$n0000" == "1" ]] && pass "公共行（…0000）供应商投影 = 1" || fail "公共行供应商投影 = ${n0000:-<空>}（期望 1）"
# 期望值取自在册数（不写死，避免新增供应商后误报）
n_active="$(proj "SELECT count(*) FROM master_data.mdm_suppliers WHERE tenant_id='00000000-0000-0000-0000-000000000001' AND deleted_at IS NULL;")"
if [[ -z "$n_active" ]]; then
  fail "在册供应商数查询失败"
  [[ -s /tmp/smoke_psql_err.$$ ]] && sed 's/^/        psql: /' /tmp/smoke_psql_err.$$
fi
rm -f /tmp/smoke_psql_err.$$
[[ "$n0001" == "$n_active" ]] && pass "业务租户（…0001）供应商投影 = ${n0001}（与在册数一致）" \
  || fail "业务租户供应商投影 = ${n0001:-<空>}（在册 ${n_active:-<空>}，期望相等）"

echo "== 5. 事件流"
# 口令从 .env 的 REDIS_URL 取（redis://:<pass>@host:port），不依赖 /tmp 下的临时文件
RP="$(grep -E '^REDIS_URL' "$ENV_FILE" 2>/dev/null | sed -E 's#.*redis://[^:]*:([^@]*)@.*#\1#' | head -1)"
rcl() {
  if command -v timeout >/dev/null 2>&1; then
    timeout 5 redis-cli -a "$RP" --no-auth-warning "$@"
  else
    redis-cli -a "$RP" --no-auth-warning "$@"
  fi
}
if ! rcl PING 2>/dev/null | grep -q PONG; then
  fail "redis PING 失败（ENV_FILE=${ENV_FILE}），事件流断言跳过"
fi
STREAM="topems:stream:events:SearchableEntityChanged"
GROUP="search-group"
consumers="$(rcl XINFO CONSUMERS "$STREAM" "$GROUP" 2>/dev/null | grep -c '^name$')"
pending="$(rcl XPENDING "$STREAM" "$GROUP" 2>/dev/null | head -1 | tr -dc '0-9')"
lag="$(rcl XINFO GROUPS "$STREAM" 2>/dev/null | paste - - | grep -w lag | awk '{print $2}' | tr -dc '0-9')"
[[ "$consumers" == "1" ]] && pass "${GROUP} 消费者数 = 1" || fail "${GROUP} 消费者数 = ${consumers}（期望 1）"
[[ "${pending:-0}" == "0" ]] && pass "pending = 0" || fail "pending = ${pending:-?}"
[[ "${lag:-0}" == "0" ]] && pass "lag = 0" || fail "lag = ${lag:-?}"

echo "== 6. 供应商列表接口字段"
LIST="$(curl -s --max-time 15 -H "Authorization: Bearer ${EMS_TOKEN}" -H "x-tenant-id: ${TENANT}" \
  "${GW}/api/master-data/suppliers?page=1&page_size=50")"
CAT_ALLOWED="$(proj "SELECT string_agg(DISTINCT x, ',') FROM (SELECT code AS x FROM master_data.mdm_supplier_categories UNION SELECT name_zh FROM master_data.mdm_supplier_categories UNION SELECT '未分类' UNION SELECT '原材料' UNION SELECT 'raw_material') t WHERE x IS NOT NULL;")"
export CAT_ALLOWED
echo "$LIST" | python3 -c '
import json, sys
d = json.load(sys.stdin)
items = ((d.get("data") or {}).get("items")) or []
print("  INFO  列表返回 %d 条" % len(items))
if not items:
    print("  FAIL  供应商列表 0 条")
    sys.exit(1)
domain = {"AAA", "AA", "A", "BBB", "BB"}
bad = [i for i in items if i.get("credit_rating") not in domain]
if bad:
    print("  FAIL  %d 条信用等级越域：%s → %r"
          % (len(bad), bad[0].get("supplier_no"), bad[0].get("credit_rating")))
    sys.exit(1)
import os
# 分类契约：NULL 允许（新建未分类），但非空值必须是字典名/字典码，不能漏出未翻译的原始码
allowed = {x for x in (os.environ.get("CAT_ALLOWED") or "").split(",") if x}
nocat = [i for i in items if not (i.get("category") or i.get("category_code"))]
unknown = [i for i in items
           if (i.get("category") or i.get("category_code"))
           and (i.get("category") or i.get("category_code")) not in allowed]
if unknown:
    print("  FAIL  %d 条分类未命中字典：%s → %r（允许值见 mdm_supplier_categories）"
          % (len(unknown), unknown[0].get("supplier_no"), unknown[0].get("category")))
    sys.exit(1)
if nocat:
    print("  INFO  %d 条未分类（NULL，前端显示 -）：%s"
          % (len(nocat), ", ".join(str(i.get("supplier_no")) for i in nocat[:3])))
print("  PASS  信用等级均在域内、分类字段齐全（示例：%s → %s / %s）"
      % (items[0].get("supplier_no"), items[0].get("category"), items[0].get("credit_rating")))
' || FAIL=$((FAIL + 1))

echo
if (( FAIL == 0 )); then
  echo "SMOKE OK"
  exit 0
fi
echo "SMOKE FAILED (${FAIL} 项)"
exit 1
