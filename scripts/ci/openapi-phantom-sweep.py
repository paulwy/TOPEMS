#!/usr/bin/env python3
"""OpenAPI 契约「幻影路径」巡检。

背景：契约基线 docs/api/openapi.json 由 openapi_gen 以「已有基座 + 各模块 utoipa 合并」
生成，基座优先——一旦某个端点进了基座，即使路由后来被删/改名，再跑生成器也不会消失，
前端与外部集成方会照着契约调到 404。本脚本逐条向运行中的服务发请求，找出
「契约里有、运行时没有」的路径/方法。

用法：
    python3 scripts/ci/openapi-phantom-sweep.py \
        --base http://127.0.0.1:8099 \
        --spec docs/api/openapi.json \
        --user reviewer --password Topems@2026 \
        --tenant 00000000-0000-0000-0000-000000000001

判定口径（不写数据，安全）：
    1. 路径级：对每条声明了写方法的路径发 OPTIONS，返回 404「接口不存在」= 幻影。
    2. 方法级：只对声明了 requestBody 的写方法、且不带 body 发送
       → 415/422 = 方法存在且校验生效；405 = 路径在但该动词没挂；404 = 幻影。
       无 requestBody 的动作型端点（无 body 真能执行）不探测，避免误触发写操作。

退出码：发现幻影返回 1，便于接进 CI。
"""
import argparse
import json
import queue
import re
import sys
import threading
import urllib.error
import urllib.request
import uuid

WRITE_METHODS = ("post", "put", "patch", "delete")


def build_caller(base, tenant, token_holder):
    def call(method, path, body=None, with_body=True):
        data = json.dumps(body).encode() if (with_body and body is not None) else None
        req = urllib.request.Request(base + path, data=data, method=method)
        if data is not None:
            req.add_header("Content-Type", "application/json")
        tok = token_holder.get("token")
        if tok:
            req.add_header("Authorization", "Bearer " + tok)
        if tenant:
            req.add_header("X-Tenant-Id", tenant)
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                return resp.status, resp.read().decode(errors="replace")
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode(errors="replace")
        except Exception as e:  # noqa: BLE001
            return -1, repr(e)

    return call


def login(call, user, password):
    st, txt = call("POST", "/api/core/iam/auth/login", {"username": user, "password": password})
    if st != 200:
        raise SystemExit(f"登录失败: HTTP {st} {txt[:200]}")
    return json.loads(txt)["data"]["access_token"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="http://127.0.0.1:8099")
    ap.add_argument("--spec", default="docs/api/openapi.json")
    ap.add_argument("--user", required=True)
    ap.add_argument("--password", required=True)
    ap.add_argument("--tenant", default="")
    ap.add_argument("--concurrency", type=int, default=2)
    args = ap.parse_args()

    holder = {}
    call = build_caller(args.base.rstrip("/"), args.tenant, holder)
    holder["token"] = login(call, args.user, args.password)

    with open(args.spec, encoding="utf-8") as fh:
        spec = json.load(fh)

    path_targets, method_targets = [], []
    for path, ops in spec.get("paths", {}).items():
        verbs = [m for m in ops if m.lower() in WRITE_METHODS]
        if not verbs:
            continue
        concrete = re.sub(r"\{[^}]+\}", str(uuid.uuid4()), path)
        path_targets.append((concrete, verbs))
        for v in verbs:
            if ops[v].get("requestBody"):
                method_targets.append((v.upper(), concrete))

    phantom_paths, phantom_methods, alive = [], [], 0
    q = queue.Queue()
    for t in path_targets:
        q.put(("path", t))
    for t in method_targets:
        q.put(("method", t))
    lock = threading.Lock()

    def worker():
        nonlocal alive
        while True:
            try:
                kind, payload = q.get_nowait()
            except queue.Empty:
                return
            if kind == "path":
                concrete, _ = payload
                st, txt = call("OPTIONS", concrete)
                with lock:
                    if st == 404 and "接口不存在" in txt:
                        phantom_paths.append(concrete)
                    else:
                        alive += 1
            else:
                verb, concrete = payload
                # 不带 body、不带 content-type：有 Json/Bytes 提取器的处理器会 415/422，
                # 不会真的写数据。
                st, txt = call(verb, concrete, None, with_body=False)
                with lock:
                    if st == 404 and "接口不存在" in txt:
                        phantom_methods.append((verb, concrete))
                    elif st == 405:
                        phantom_methods.append((verb, concrete))
                    else:
                        alive += 1

    threads = [threading.Thread(target=worker) for _ in range(max(1, args.concurrency))]
    for t in threads:
        t.start()
    for t in threads:
        t.join()

    print(f"探测：路径 {len(path_targets)} 条，写方法 {len(method_targets)} 个，存活响应 {alive}")
    print(f"幻影路径 {len(phantom_paths)}：")
    for p in phantom_paths:
        print("  -", p)
    print(f"幻影写方法 {len(phantom_methods)}：")
    for m, p in phantom_methods:
        print("  -", m, p)
    return 1 if (phantom_paths or phantom_methods) else 0


if __name__ == "__main__":
    sys.exit(main())
