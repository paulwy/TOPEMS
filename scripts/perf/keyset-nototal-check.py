#!/usr/bin/env python3
"""keyset 续页默认跳过 COUNT 的验证脚本。

用途：确认工单列表在 cursor 续页时默认不重算 total（响应 total=null、耗时下降），
显式 with_total=true 时仍返回精确总数。

用法（在生产机，需先 uptime 确认无 cargo/pgbench 占机）：
    python3 keyset-nototal-check.py
"""

import json
import statistics
import time
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8099"
FILTER = "planned_from=2026-08-01&planned_to=2026-12-01"


def login():
    body = json.dumps({"username": "qa26_admin", "password": "Topems@2026"}).encode()
    req = urllib.request.Request(
        BASE + "/api/core/iam/auth/login",
        data=body,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)["data"]["access_token"]


def call(path, tok):
    t0 = time.perf_counter()
    req = urllib.request.Request(BASE + path, headers={"Authorization": "Bearer " + tok})
    with urllib.request.urlopen(req, timeout=120) as r:
        body = json.load(r)
    return body["data"], (time.perf_counter() - t0) * 1000


def bench(path, tok, rounds=9):
    samples = []
    last = None
    for _ in range(rounds):
        last, ms = call(path, tok)
        samples.append(ms)
    return statistics.median(samples), min(samples), max(samples), last


def main():
    tok = login()

    # 深位置游标：offset 翻到第 500 页，取其 next_cursor（OFFSET 9980）
    d500, ms500 = call(f"/api/mes/work-orders?page=500&page_size=20&{FILTER}", tok)
    cur = d500.get("next_cursor")
    if not cur:
        print("拿到深位置游标失败：第 500 页没有 next_cursor")
        return 1
    print(f"page500 offset {ms500:.1f} ms  total={d500.get('total')}  cursor={cur[:36]}")

    q = f"/api/mes/work-orders?page_size=20&{FILTER}&cursor=" + urllib.parse.quote(cur)

    # 首页（offset 模式）必须仍带精确 total，供分页器计页
    d1, ms1 = call(f"/api/mes/work-orders?page=1&page_size=20&{FILTER}", tok)
    print(f"page1 offset {ms1:.1f} ms  total={d1.get('total')}  rows={len(d1.get('work_orders', []))}")

    p50, lo, hi, dl = bench(q, tok)
    print(
        "keyset 默认（不带 with_total）：p50 %.1f ms  min %.1f  max %.1f  total=%r  rows=%d"
        % (p50, lo, hi, dl.get("total"), len(dl.get("work_orders", [])))
    )

    p50t, lo_t, hi_t, dt = bench(q + "&with_total=true", tok)
    print(
        "keyset with_total=true：        p50 %.1f ms  min %.1f  max %.1f  total=%r  rows=%d"
        % (p50t, lo_t, hi_t, dt.get("total"), len(dt.get("work_orders", [])))
    )

    ok_basic = dl.get("total") is None
    ok_home = isinstance(d1.get("total"), int)
    ok_force = isinstance(dt.get("total"), int) and dt.get("total") == d500.get("total")
    print(
        "断言：首页 total 精确=%s；默认续页 total is null=%s；with_total 精确=%s；省时 %.1f ms（%.2f×）"
        % (ok_home, ok_basic, ok_force, p50t - p50, (p50t / p50) if p50 else 0.0)
    )
    return 0 if (ok_home and ok_basic and ok_force) else 2


if __name__ == "__main__":
    raise SystemExit(main())
