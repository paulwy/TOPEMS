#!/bin/bash
# 本地联调起服务脚本（日志与 token 都放在 worktree 的 .shots 下，/tmp 会被清）
set -u
SHOTS=/Users/air/tp-t149/.shots
mkdir -p "$SHOTS"
TARGET=/Users/air/topems-t90/target/debug

port_up() { curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$1/health" 2>/dev/null; }

if [ "$(port_up 8000)" != "200" ]; then
  ( cd /Users/air/TOPEMS && set -a && . ./.env && set +a && nohup "$TARGET/topems-unified-core" > "$SHOTS/core.log" 2>&1 & )
  for i in $(seq 1 25); do sleep 2; [ "$(port_up 8000)" = "200" ] && break; done
fi

if [ "$(port_up 8040)" != "200" ]; then
  ENVLINE=$(ps eww -p $(lsof -nP -iTCP:8000 -sTCP:LISTEN -t | head -1) | tr ' ' '\n' | grep -E '^(JWT_SECRET|JWT_REFRESH_SECRET|DATABASE_URL|REDIS_URL)=' | tr '\n' ' ')
  ( nohup env $ENVLINE "$TARGET/topems-scm" > "$SHOTS/scm.log" 2>&1 & )
  for i in $(seq 1 20); do sleep 2; [ "$(port_up 8040)" = "200" ] && break; done
fi

if [ "$(port_up 3103)" != "200" ]; then
  ( cd /Users/air/tp-t149/apps/web && nohup ./node_modules/.bin/vite --port 3103 --strictPort > "$SHOTS/vite.log" 2>&1 & )
  for i in $(seq 1 15); do sleep 2; [ "$(port_up 3103)" = "200" ] && break; done
fi

TOKEN=$(curl -s -X POST http://127.0.0.1:8000/api/core/iam/auth/login -H 'content-type: application/json' -d '{"username":"admin","password":"Topems@2026"}' | python3 -c 'import sys,json;print(json.load(sys.stdin)["data"]["access_token"])')
echo "$TOKEN" > "$SHOTS/jwt.txt"

echo "core=$(port_up 8000) scm=$(port_up 8040) vite=$(port_up 3103) token_len=${#TOKEN}"
