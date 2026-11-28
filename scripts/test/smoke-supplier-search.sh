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
cd "$ROOT"

GW="${GW:-http://127.0.0.1:8099}"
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
  EMS_TOKEN="$(curl -s -X POST "${IAM}/api/core/iam/auth/login" \
    -H 'Content-Type: application/json' \
    -d '{"username":"'"${EMS_USER:-test_admin}"'","password":"'"${EMS_PASS:-admin123}"'"}' \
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
    print("  FAIL  供应商检索 0 条")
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
' || FAIL=$((FAIL + 1))

echo "== 4. 投影行数"
PW="$(grep -E '^MIGRATE_URL' .env | sed -E 's#.*topems_owner:([^@]*)@.*#\1#')"
proj() {
  PGPASSWORD="$PW" psql -h 127.0.0.1 -U topems_owner -d topems -tAc "$1" 2>/dev/null | tr -d ' '
}
n0000="$(proj "SELECT count(*) FROM public.search_entity_projections WHERE entity_type='supplier' AND tenant_id='00000000-0000-0000-0000-000000000000';")"
n0001="$(proj "SELECT count(*) FROM public.search_entity_projections WHERE entity_type='supplier' AND tenant_id='00000000-0000-0000-0000-000000000001';")"
[[ "$n0000" == "1" ]] && pass "公共行（…0000）供应商投影 = 1" || fail "公共行供应商投影 = ${n0000:-<空>}（期望 1）"
[[ "$n0001" == "287" ]] && pass "业务租户（…0001）供应商投影 = 287" || fail "业务租户供应商投影 = ${n0001:-<空>}（期望 287）"

echo "== 5. 事件流"
# 口令从 .env 的 REDIS_URL 取（redis://:<pass>@host:port），不依赖 /tmp 下的临时文件
RP="$(grep -E '^REDIS_URL' .env 2>/dev/null | sed -E 's#.*redis://[^:]*:([^@]*)@.*#\1#' | head -1)"
RC=(redis-cli -a "$RP" --no-auth-warning)
STREAM="topems:stream:events:SearchableEntityChanged"
GROUP="search-group"
consumers="$("${RC[@]}" XINFO CONSUMERS "$STREAM" "$GROUP" 2>/dev/null | grep -c '^name$')"
pending="$("${RC[@]}" XPENDING "$STREAM" "$GROUP" 2>/dev/null | head -1 | tr -dc '0-9')"
lag="$("${RC[@]}" XINFO GROUPS "$STREAM" 2>/dev/null | paste - - | grep -w lag | awk '{print $2}' | tr -dc '0-9')"
[[ "$consumers" == "1" ]] && pass "${GROUP} 消费者数 = 1" || fail "${GROUP} 消费者数 = ${consumers}（期望 1）"
[[ "${pending:-0}" == "0" ]] && pass "pending = 0" || fail "pending = ${pending:-?}"
[[ "${lag:-0}" == "0" ]] && pass "lag = 0" || fail "lag = ${lag:-?}"

echo "== 6. 供应商列表接口字段"
LIST="$(curl -s --max-time 15 -H "Authorization: Bearer ${EMS_TOKEN}" -H "x-tenant-id: ${TENANT}" \
  "${GW}/api/master-data/suppliers?page=1&page_size=50")"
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
nocat = [i for i in items if not (i.get("category") or i.get("category_code"))]
if nocat:
    print("  FAIL  %d 条缺分类：%s" % (len(nocat), nocat[0].get("supplier_no")))
    sys.exit(1)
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
