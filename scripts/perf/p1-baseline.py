import json
import os
import statistics
import time
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8099"
N = 7
BACKEND = "/api/mes/work-orders"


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
    req = urllib.request.Request(BASE + path, headers={"Authorization": "Bearer " + tok})
    s = time.perf_counter()
    with urllib.request.urlopen(req, timeout=90) as r:
        payload = r.read()
    return (time.perf_counter() - s) * 1000.0, payload


tok = login()

# 取首页游标（第 2 页起点），keyset 续页固定从这一页开始，保证可比
_, payload = call(BACKEND + "?page=1&page_size=20", tok)
first = json.loads(payload)["data"]
cursor = first.get("next_cursor")
rows_first = len(first.get("work_orders") or [])
total = first.get("total")
if not cursor:
    raise SystemExit("no next_cursor (list shorter than page_size)")

cases = [
    ("health", "/api/mes/health"),
    ("size1_day", BACKEND + "?page=1&page_size=1&planned_from=2026-12-07&planned_to=2026-12-07"),
    ("size20_plain", BACKEND + "?page=1&page_size=20"),
    ("size20_range", BACKEND + "?page=1&page_size=20&planned_from=2026-08-01&planned_to=2026-12-01"),
    ("offset_p500", BACKEND + "?page=500&page_size=20"),
    ("offset_p4996", BACKEND + "?page=4996&page_size=20"),
]
keyset_path = BACKEND + "?page_size=20&cursor=" + urllib.parse.quote(cursor, safe="")

samples = {k: [] for k, _ in cases}
samples["keyset_page2"] = []
loads = []

for i in range(N):
    for k, p in cases:
        dt, _ = call(p, tok)
        samples[k].append(dt)
    dt, _ = call(keyset_path, tok)
    samples["keyset_page2"].append(dt)
    loads.append(os.getloadavg()[0])

out = {
    "meta": {
        "tenant": "qa26_admin",
        "total": total,
        "first_page_rows": rows_first,
        "rounds": N,
        "load_avg_samples": [round(x, 2) for x in loads],
        "load_avg_median": round(statistics.median(loads), 2),
        "load_avg_max": round(max(loads), 2),
    },
    "results_ms": {},
}
for k, v in samples.items():
    v = sorted(v)
    out["results_ms"][k] = {
        "p50": round(statistics.median(v), 1),
        "p90": round(v[int(len(v) * 0.9) - 1], 1),
        "min": round(min(v), 1),
        "max": round(max(v), 1),
    }
print(json.dumps(out, ensure_ascii=False, indent=2))
