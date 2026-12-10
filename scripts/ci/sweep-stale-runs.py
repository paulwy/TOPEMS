#!/usr/bin/env python3
"""清扫「已被同分支更新 run 取代」的 queued / pending run。

背景（K31）：某个 run 里只要有一个 job 排不到 runner，run 就停在 queued，
`cancel-in-progress` 只取消 in_progress，这些 queued 兄弟会一直占着并发组与队头，
让同 ref 的新 run 只能 pending。人会一直 push，旧 run 只会越积越多。

口径（保守，宁可漏杀）：
- 只看 status 为 queued / pending 的 run；
- 只杀「同一 workflow + 同一 head_branch 上已有更晚创建的 run（head sha 不同）」的旧 run；
- 每个分支的最新 run 永不杀（哪怕它自己也是 queued）；
- 创建不足 MIN_AGE_MIN 分钟的不动，避免和刚触发的派发抢；
- 默认 dry-run，只有 --apply 才真取消。

用法：
  python3 scripts/ci/sweep-stale-runs.py           # 只看，打印计划
  python3 scripts/ci/sweep-stale-runs.py --apply   # 执行取消
  MIN_AGE_MIN=30 python3 ... --apply               # 放宽起杀门槛
"""
import json, os, subprocess, sys
from datetime import datetime, timezone, timedelta

REPO = os.environ.get("TOPEMS_REPO_SLUG", "paulwy/TOPEMS")
APPLY = "--apply" in sys.argv
MIN_AGE_MIN = int(os.environ.get("MIN_AGE_MIN", "10"))


def gh(*args):
    out = subprocess.run(["gh", *args], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip()[:200])
    return out.stdout


def api(path):
    return json.loads(gh("api", path))


def cancel(run_id):
    """提交取消。409（已 completed/已在取消）与 404（已不存在）不算失败：
    排队抢占期间 run 自己跑完或被别处取消都是常态，整轮清扫不该因此中断。"""
    try:
        gh("api", "-X", "POST", f"repos/{REPO}/actions/runs/{run_id}/cancel")
        return "ok"
    except RuntimeError as e:
        if "HTTP 409" in str(e) or "HTTP 404" in str(e):
            return "raced"
        raise


def age_min(ts):
    t = datetime.strptime(ts, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    return (datetime.now(timezone.utc) - t) / timedelta(minutes=1)


candidates = []
for status in ("queued", "pending"):
    page = 1
    while True:
        data = api(f"repos/{REPO}/actions/runs?status={status}&per_page=100&page={page}")
        items = data.get("workflow_runs") or []
        candidates.extend(items)
        if len(items) < 100:
            break
        page += 1

# 去重（同一条 run 可能被两次查询命中）
uniq = {r["id"]: r for r in candidates}
plan, skipped = [], []

for run in uniq.values():
    if age_min(run["created_at"]) < MIN_AGE_MIN:
        skipped.append((run, f"太新（{age_min(run['created_at']):.0f} 分钟）"))
        continue
    siblings = api(
        f"repos/{REPO}/actions/workflows/{run['workflow_id']}/runs"
        f"?branch={run['head_branch']}&per_page=30"
    ).get("workflow_runs") or []
    newer = [s for s in siblings
             if s["created_at"] > run["created_at"] and s["head_sha"] != run["head_sha"]]
    if not newer:
        skipped.append((run, "同分支没有更新的 run（它是最新，或分支已停）"))
        continue
    plan.append((run, newer[0]["head_sha"][:10]))

print(f"仓库 {REPO}：queued/pending 共 {len(uniq)} 条，计划取消 {len(plan)} 条"
      f"（{'APPLY' if APPLY else 'DRY-RUN'}，MIN_AGE_MIN={MIN_AGE_MIN}）")
for run, newer_sha in plan:
    print(f"  ✗ #{run['id']} {run.get('name','?')} | {run['head_branch']} | "
          f"{run['head_sha'][:10]} → 已被 {newer_sha} 取代 | {run['created_at']}")
if not APPLY:
    print("（dry-run，不动手）")
else:
    done = raced = 0
    for run, _ in plan:
        rc = cancel(run["id"])
        if rc == "ok":
            done += 1
        else:
            raced += 1
    print(f"已提交取消 {done} 条" + (f"，{raced} 条在提交时已结束/已取消（不计失败）" if raced else ""))

if skipped and "-v" in sys.argv:
    print("\n未动：")
    for run, why in skipped:
        print(f"  · #{run['id']} {run['head_branch']} | {run['head_sha'][:10]} | {why}")
