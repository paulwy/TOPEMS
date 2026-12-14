#!/usr/bin/env python3
"""清扫「已被同分支更新 run 取代」的 queued / pending run。

背景（K31）：某个 run 里只要有一个 job 排不到 runner，run 就停在 queued，
`cancel-in-progress` 只取消 in_progress，这些 queued 兄弟会一直占着并发组与队头，
让同 ref 的新 run 只能 pending。人会一直 push，旧 run 只会越积越多。

口径（保守，宁可漏杀）：
- 只看 status 为 queued / pending 的 run；
- 规则 A：杀「同一 workflow + 同一 head_branch 上已有更晚创建的 run」的旧 run；
  每个分支的最新 run 不因「过时」被杀（哪怕它自己也是 queued）；
  [K49] 不再要求「head sha 不同」：同 sha 的重复触发（push + dispatch、关旧 PR 再开同名 PR）
  也只有最新那条有人看，旧口径会永远放过它们；
- 规则 B（[K41] 2026-12-11 补）：分支**没有 open PR** 且不是 main、不是 release/hotfix
  这类受保护分支时，它的 queued/pending 一律杀掉 —— PR 合并/关闭后分支上的排队 run
  永远不会再有人看，却照样占队头。实测 97 条 queued 里这类占 60 条；
- 规则 C（[K43] 2026-12-11 补）：`pull_request` run 关联的 PR 状态读到 closed / merged 时直接杀，
  不看「每分支最新」保护。比规则 B 更准：能区分「已合并」与「已关闭」，也能覆盖
  `pr_state()` 读不到记 unknown，一律不动；
  [K49] 加守卫：分支上仍有 open PR 时不走规则 C —— 那条 open PR 可能复用同一 sha，需要这条 run
  的结论；此时交给规则 B（它不会杀有 open PR 的分支）。规则 C 于是只在「分支确无 open PR」
  的受保护分支上生效，正是规则 B 唯一放过的面；规则 B 保留，兜「`pull_requests` 为空（头分支被删后 GitHub 不再挂关联）」的那批 ——
  两条不重复判定：规则 C 只看 run 自己挂的 PR，规则 B 只看分支聚合后的 open PR 集合；
- 创建不足 MIN_AGE_MIN 分钟的不动，避免和刚触发的派发抢；
- 默认 dry-run，只有 --apply 才真取消。

实测（2026-12-11）：queued/pending 107 条时，规则 A 只能清 19 条；剩下 38 条是已关闭 PR
留下的「本分支最新 run」——在册开放 PR 只有 8 个，却排着 39 条 pull_request CI run，
规则 C 直接按 PR 状态判死。

用法：
  python3 scripts/ci/sweep-stale-runs.py             # 只看，打印计划
  python3 scripts/ci/sweep-stale-runs.py --apply     # 执行取消
  python3 scripts/ci/sweep-stale-runs.py --selftest  # 规则反证（fixtures，不碰网络）
  MIN_AGE_MIN=30 python3 ... --apply                 # 放宽起杀门槛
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


pr_state_cache = {}


def pr_state(number):
    """PR 状态（REST 只回 closed 布尔；merged 另查 merged_at）。返回 open/closed/merged/unknown。"""
    if number in pr_state_cache:
        return pr_state_cache[number]
    try:
        d = api(f"repos/{REPO}/pulls/{number}")
        st = "merged" if d.get("merged_at") else ("open" if d.get("state") == "open" else "closed")
    except Exception:
        st = "unknown"
    pr_state_cache[number] = st
    return st


# [K41] 受保护分支：即使没有 open PR 也不按规则 B 杀（长期分支上的排队可能有人在等结果）
PROTECTED = ("main", "master", "release/", "hotfix/", "revert-")


def open_pr_heads():
    heads, page = set(), 1
    while True:
        data = api(f"repos/{REPO}/pulls?state=open&per_page=100&page={page}")
        if not data:
            break
        heads.update(p["head"]["ref"] for p in data)
        if len(data) < 100:
            break
        page += 1
    return heads


def protected(branch):
    return branch in PROTECTED or any(branch.startswith(p) for p in PROTECTED)


def fetch_siblings(run):
    return api(
        f"repos/{REPO}/actions/workflows/{run['workflow_id']}/runs"
        f"?branch={run['head_branch']}&per_page=30"
    ).get("workflow_runs") or []


def classify(run, open_heads, pr_state_fn=None, siblings_fn=None):
    """判定单条 run：返回 (action, why)，action 为 'plan'（取消）或 'skip'（不动）。

    pr_state_fn / siblings_fn 只为反证用（--selftest 注入 fixtures），默认走真实 API。
    """
    pr_state_fn = pr_state_fn or pr_state
    siblings_fn = siblings_fn or fetch_siblings

    mins = age_min(run["created_at"])
    if mins < MIN_AGE_MIN:
        return "skip", f"太新（{mins:.0f} 分钟）"
    # head_branch 为空的 run（如 workflow_dispatch 在被删分支的残留）没有分支可比，直接不动，
    # 也避免 protected()/startswith 在 None 上炸 AttributeError。
    branch = run.get("head_branch") or ""
    if not branch:
        return "skip", "没有 head_branch"
    # 规则 C（[K43]）：这条 run 自己挂的 PR 已关闭/合并 → 结果没人会看。
    # 用 PR 的 state/merged_at 直查，比按分支反查准：能区分「已合并」与「已关闭」，
    # 也不会因为分支上还有别的 open PR 而放过。读不到（API 出错）记 unknown，一律不动。
    # [K49] 守卫：分支上还有 open PR（同名分支关旧开新、或同一分支重开）时不由 C 判死——
    # 那条 open PR 可能复用同一 sha，需要这条 run 的结论。留给规则 B（不会杀有 open PR 的分支）。
    if run.get("event") == "pull_request" and branch not in open_heads:
        prs = [pr.get("number") for pr in (run.get("pull_requests") or []) if pr.get("number")]
        states = [pr_state_fn(n) for n in prs]
        if states and all(st in ("closed", "merged") for st in states):
            tag = "合并" if "merged" in states else "关闭"
            return "plan", f"PR #{'/'.join(str(n) for n in prs)} 已{tag}"
    # 规则 B（[K41]）：分支没有 open PR 且不属受保护分支 → 排队无人再看。
    if not protected(branch) and branch not in open_heads:
        return "plan", "无 open PR：分支已合并/关闭，排队无人再看"
    # 规则 A：同 workflow + 同分支上已有更晚创建的 run。
    # [K49] 不再要求 sha 不同：同 sha 的重复触发（push + dispatch / 重开 PR）同样只有最新那条有人看，
    # 实测 `ci/k47-hermetic-rust-affected` 的同 sha 两条 queued run（#48781296697 / #48802841148）
    # 被旧口径的「sha 必须不同」永远放过，一直占槽。
    newer = [s for s in siblings_fn(run) if s["created_at"] > run["created_at"]]
    if not newer:
        return "skip", "同分支没有更新的 run（它是最新，或分支已停）"
    if newer[0]["head_sha"] == run["head_sha"]:
        return "plan", "同分支同 sha 的重复 run（保留最新那条）"
    return "plan", "已被 %s 取代" % newer[0]["head_sha"][:10]


def main():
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
    open_heads = open_pr_heads()
    print(f"open PR 分支 {len(open_heads)} 个")

    plan, skipped = [], []
    for run in uniq.values():
        action, why = classify(run, open_heads)
        (plan if action == "plan" else skipped).append((run, why))

    print(f"仓库 {REPO}：queued/pending 共 {len(uniq)} 条，计划取消 {len(plan)} 条"
          f"（{'APPLY' if APPLY else 'DRY-RUN'}，MIN_AGE_MIN={MIN_AGE_MIN}）")
    from collections import Counter
    why_count = Counter(why.split("：")[0] for _, why in plan)
    print("  原因分布：" + "；".join(f"{k} {v}" for k, v in why_count.most_common()))
    for run, why in plan[:30]:
        print(f"  ✗ #{run['id']} {run.get('name', '?')[:18]} | {run['head_branch'][:34]} | "
              f"{run['head_sha'][:10]} | {why}")
    if len(plan) > 30:
        print(f"  … 其余 {len(plan) - 30} 条同口径，不逐条打印")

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


def selftest():
    """反证规则 C/B/A 与两处守卫。全部 fixtures，不碰网络。"""
    old = (now_ts(), 60)
    ts, _ = old

    def mk(rid, branch="feat/x", event="pull_request", prs=None, created=None):
        return {"id": rid, "name": "CI", "head_branch": branch, "head_sha": "a" * 40,
                "created_at": created or ts, "event": event, "workflow_id": 1,
                "pull_requests": [{"number": n} for n in (prs or [])]}

    heads = {"feat/open"}
    no_sib = lambda run: []
    newer_sib = lambda run: [{"created_at": "2999-01-01T00:00:00Z", "head_sha": "b" * 40}]
    fresh = (datetime.now(timezone.utc) - timedelta(minutes=1)).strftime("%Y-%m-%dT%H:%M:%SZ")

    cases = [
        # 用受保护分支做 C 的样本：规则 B 不管 release/*，只有 C 能清这里的已关 PR。
        ("规则 C：关联 PR 已合并 → 杀（受保护分支）",
         mk(1, "release/x", prs=[42]), lambda n: "merged", no_sib, "plan"),
        ("规则 C：关联 PR 已关闭 → 杀（受保护分支）",
         mk(2, "release/x", prs=[43]), lambda n: "closed", no_sib, "plan"),
        ("规则 C：PR 仍 open → 不因 C 杀（分支有 open PR、无更新 run）",
         mk(3, "feat/open", prs=[44]), lambda n: "open", no_sib, "skip"),
        ("规则 C：PR 状态读不到（unknown）→ 不动",
         mk(4, "feat/open", prs=[45]), lambda n: "unknown", no_sib, "skip"),
        ("规则 B：分支无 open PR 且非受保护 → 杀",
         mk(5, "feat/gone"), lambda n: "open", no_sib, "plan"),
        ("规则 B 守卫：受保护分支（release/x）即便无 open PR 也不杀",
         mk(6, "release/x"), lambda n: "open", no_sib, "skip"),
        ("守卫：head_branch 为空 → 不炸、不动",
         mk(7, None), lambda n: "open", no_sib, "skip"),
        ("守卫：创建不足 MIN_AGE_MIN → 不动",
         mk(8, "feat/gone", created=fresh), lambda n: "open", no_sib, "skip"),
        ("规则 A：同分支已有更新的 run → 杀",
         mk(9, "feat/open", prs=[46]), lambda n: "open", newer_sib, "plan"),
        ("规则 C 守卫：PR 已关但分支仍有 open PR → 不因 C 杀",
         mk(10, "feat/open", prs=[47]), lambda n: "closed", no_sib, "skip"),
        ("规则 A：同分支同 sha 的重复 run → 杀（保留最新）",
         mk(11, "feat/open", prs=[48]), lambda n: "open",
         (lambda run: [{"created_at": "2999-01-01T00:00:00Z", "head_sha": run["head_sha"]}]), "plan"),
    ]

    failed = 0
    for title, run, pf, sf, want in cases:
        got, why = classify(run, heads, pr_state_fn=pf, siblings_fn=sf)
        ok = got == want
        failed += 0 if ok else 1
        print(f"  {'PASS' if ok else 'FAIL'} {title} → {got}（{why}）")
    if failed:
        print(f"SELFTEST_FAIL {failed}/{len(cases)}")
        return 1
    print(f"SELFTEST_OK {len(cases)}/{len(cases)}")
    return 0


def now_ts():
    return (datetime.now(timezone.utc) - timedelta(minutes=60)).strftime("%Y-%m-%dT%H:%M:%SZ")


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    main()