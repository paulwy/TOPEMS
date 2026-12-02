#!/usr/bin/env python3
"""IM 端到端联调：为本机 scratch 库自签 HS256 联调 token 并落会话行。

- 密钥复用仓库 `.env` 的 JWT_SECRET（与服务进程同一 secret，本地验签才能通过）。
- A/B 走 REST（发消息/已读），需在 core_sessions 登记 token 哈希，否则 auth_middleware
  会话存在性校验 fail-closed 拒绝；C 仅用于 WS 非成员拒订，不经 REST，不登记会话。
- is_superuser=true 短路服务端权限回查（授权表在空种子库为空，避免 503/403 假失败）。

产物：同目录 `im-e2e.tokens.json`（供 REST/WS 客户端读取；不回显 secret）。
"""
import base64
import hashlib
import hmac
import json
import os
import subprocess
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent

TENANT = "00000000-0000-0000-0000-000000000001"
USERS = {
    "A": {"id": "00000000-0000-0000-0000-0000000000a1", "username": "e2e_a"},
    "B": {"id": "00000000-0000-0000-0000-0000000000b2", "username": "e2e_b"},
    "C": {"id": "00000000-0000-0000-0000-0000000000c3", "username": "e2e_c"},
}
ROOM = "00000000-0000-0000-0000-0000000000aa"
# A/B 登记会话；C 不登记
REGISTER_SESSION = {"A", "B"}

DEFAULT_DSN = "postgres:///topems_im_test?host=/tmp&user=xingzhai"


def load_env() -> dict:
    env = {}
    env_file = ROOT / ".env"
    if env_file.exists():
        for line in env_file.read_text().splitlines():
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip().strip('"').strip("'")
    return env


def b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()


def sign_jwt(claims: dict, secret: str) -> str:
    header = {"alg": "HS256", "typ": "JWT"}
    h = b64url(json.dumps(header, separators=(",", ":")).encode())
    p = b64url(json.dumps(claims, separators=(",", ":")).encode())
    signing_input = f"{h}.{p}".encode()
    sig = hmac.new(secret.encode(), signing_input, hashlib.sha256).digest()
    return f"{h}.{p}.{b64url(sig)}"


def main() -> None:
    env = load_env()
    secret = os.environ.get("JWT_SECRET") or env.get("JWT_SECRET") or ""
    if len(secret) < 32:
        raise SystemExit("JWT_SECRET 缺失或不足 32 位（与服务进程不一致会验签失败）")

    now = int(time.time())
    exp = now + 86400 * 7
    tokens = {"tenant": TENANT, "room": ROOM, "users": {}}

    dsn = os.environ.get("DATABASE_URL", DEFAULT_DSN)

    for label, u in USERS.items():
        claims = {
            "sub": u["id"],
            "username": u["username"],
            "role": "admin",
            "roles": ["admin"],
            "permissions": [],
            "is_superuser": True,
            "exp": exp,
            "iat": now,
            "email": None,
            "department": None,
            "tenant_id": TENANT,
            "department_id": None,
            "position_id": None,
            "position_code": None,
            "must_change_password": False,
        }
        token = sign_jwt(claims, secret)
        entry = {"id": u["id"], "username": u["username"], "token": token}
        tokens["users"][label] = entry

        if label in REGISTER_SESSION:
            token_hash = hashlib.sha256(token.encode()).hexdigest()
            sql = (
                "DELETE FROM public.core_sessions WHERE user_id = '%(uid)s'; "
                "INSERT INTO public.core_sessions "
                "(user_id, token_hash, tenant_id, expires_at, created_at, last_active_at, deleted_at) "
                "VALUES ('%(uid)s', '%(hash)s', '%(tenant)s', now() + interval '7 days', now(), now(), NULL);"
            ) % {
                "uid": u["id"],
                "hash": token_hash,
                "tenant": TENANT,
            }
            subprocess.run(
                ["psql", dsn, "-v", "ON_ERROR_STOP=1", "-q", "-c", sql],
                check=True,
            )

    out = HERE / "im-e2e.tokens.json"
    out.write_text(json.dumps(tokens, indent=2, ensure_ascii=False) + "\n")
    print(f"[ok] tokens written: {out}")
    for label in USERS:
        print(f"  {label} {USERS[label]['id']} session={'yes' if label in REGISTER_SESSION else 'no'}")


if __name__ == "__main__":
    main()
