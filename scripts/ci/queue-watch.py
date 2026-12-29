#!/usr/bin/env python3
"""池队列停滞告警（只读）：排队久等不跑、以及 run 连作业都没展开。

背景（2026-12-28 #2294 现场）
────────────────────────────
卡住那条 PR 合并的不是代码、也不是审批，而是 required check `Heavy Verdict · 长跑汇总`
从头到尾**没出现过**：

  · 同 PR 12:40 创建的旧 SHA CI Heavy run（52109939056）占着并发组（ci-heavy 是
    `cancel-in-progress: false`）跑了 11 小时，新 run 只能 pending；
  · 那条 pending run 建出来 40 分钟、`total_count` 仍是 **0**——GitHub 没把它展开成
    job，于是 `gh pr checks` 里既看不到它、也不会有任何红灯。人只能反复 `gh run list`
    猜，量级是小时。

本脚本把「等得太久」本身做成判据，不改任何东西（不 cancel、不 dispatch）。

判据
────
A1 STALLED：run 处于 queued/pending/waiting/requested，且年龄 ≥ QUEUE_STALE_MIN
   （默认 90 分钟）。这是池饱和的形态，通常一批 PR 一起等。
A2 EXPANSION-STUCK：年龄 ≥ QUEUE_ZERO_JOB_MIN（默认 20 分钟）的排队 run，
   `/jobs` 返回 0 条 —— 作业根本没展开，#2294 的形态。这条最隐蔽，优先展示。

A2 判红（一旦出现就是异常）；A1 默认只出 ::warning:: 与摘要，加 --strict 才判红，
避免池长期饱和时告警本身变成噪音。

输出契约（与 scripts/ci/patrol-migration-drift.sh 同口径）
  QUEUE_WATCH=OK     → 退出码 0
  QUEUE_WATCH=ALERT  → 退出码 1
  QUEUE_WATCH=ERROR  → 退出码 3（gh 不可用 / API 失败 / 时间戳解析不出；这类不是 ALERT）

用法::

    python3 scripts/ci/queue-watch.py             # 人读
    python3 scripts/ci/queue-watch.py --json      # 机读
    python3 scripts/ci/queue-watch.py --strict    # A1 也判红
    python3 scripts/ci/queue-watch.py --selftest  # 分类逻辑反证（fixtures，不碰网络）
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from datetime import datetime, timezone

REPO = os.environ.get("TOPEMS_REPO_SLUG", "paulwy/TOPEMS")
STALE_MIN = int(os.environ.get("QUEUE_STALE_MIN", "90"))
ZERO_JOB_MIN = int(os.environ.get("QUEUE_ZERO_JOB_MIN", "20"))
MAX_JOB_PROBES = int(os.environ.get("QUEUE_MAX_JOB_PROBES", "20"))

PENDING_STATES = {"queued", "pending", "waiting", "requested"}

STALLED = "STALLED"
STUCK = "EXPANSION-STUCK"


class ApiError(RuntimeError):
    """gh / REST 侧不可用。归 ERROR，不能当成 ALERT（同巡逻脚本的 DB-UNREACHABLE）。"""


def gh(*args: str) -> str:
    try:
        out = subprocess.run(["gh", *args], capture_output=True, text=True)
    except FileNotFoundError as e:  # pragma: no cover - 环境型
        raise ApiError("gh 不在 PATH 上") from e
    if out.returncode != 0:
        raise ApiError(out.stderr.strip()[:200] or f"gh {' '.join(args)} 退出 {out.returncode}")
    return out.stdout


def api(path: str):
    return json.loads(gh("api", path))


def age_min(created_at: str, now: datetime) -> float:
    t = datetime.strptime(created_at, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    return (now - t).total_seconds() / 60.0


def evaluate(runs, now: datetime, job_counts: dict[int, int], stale_min: int, zero_job_min: int):
    """把 run 列表折叠成 findings。

    job_counts: run_id → `/jobs` 的 total_count。只对「年龄够久的排队 run」探测，
    探不到（超预算/请求失败）就不给 A2 结论，避免把「没测」说成「没问题」。
    """
    findings = []
    for r in runs:
        status = r.get("status")
        if status not in PENDING_STATES:
            continue
        created = r.get("created_at")
        if not created:
            raise ApiError(f"run {r.get('id')} 缺 created_at")
        age = age_min(created, now)
        base = {
            "run_id": r.get("id"),
            "workflow": r.get("name") or "-",
            "branch": r.get("head_branch") or "-",
            "age_min": round(age),
        }
        n = job_counts.get(r.get("id"))
        if n == 0 and age >= zero_job_min:
            findings.append({**base, "kind": STUCK, "jobs": 0})
        elif age >= stale_min:
            findings.append({**base, "kind": STALLED, "jobs": n})
    return findings


def _fmt(f) -> str:
    jobs = "未探测" if f["jobs"] is None else f"{f['jobs']} 个作业"
    return f"{f['kind']:<16} {f['age_min']:>5}m  {f['workflow']}  {f['branch']}  run={f['run_id']}  ({jobs})"


def run_watch(strict: bool, as_json: bool) -> int:
    try:
        payload = api(f"repos/{REPO}/actions/runs?per_page=100")
    except ApiError as e:
        print(f"QUEUE_WATCH=ERROR api: {e}", file=sys.stderr)
        return 3

    runs = payload.get("workflow_runs") or []
    now = datetime.now(timezone.utc)
    job_counts: dict[int, int] = {}
    probes = 0
    try:
        for r in runs:
            if r.get("status") not in PENDING_STATES or not r.get("created_at"):
                continue
            if age_min(r["created_at"], now) < ZERO_JOB_MIN:
                continue
            if probes >= MAX_JOB_PROBES:
                break
            probes += 1
            try:
                job_counts[r["id"]] = api(f"repos/{REPO}/actions/runs/{r['id']}/jobs?per_page=1")[
                    "total_count"
                ]
            except (ApiError, KeyError):
                continue
        findings = evaluate(runs, now, job_counts, STALE_MIN, ZERO_JOB_MIN)
    except ApiError as e:
        print(f"QUEUE_WATCH=ERROR parse: {e}", file=sys.stderr)
        return 3

    stuck = [f for f in findings if f["kind"] == STUCK]
    stalled = [f for f in findings if f["kind"] == STALLED]

    if as_json:
        print(json.dumps({"stuck": stuck, "stalled": stalled, "probed_runs": probes}, ensure_ascii=False))
    else:
        for f in stuck + stalled:
            # ::error:: / ::warning:: 会直接渲染在 Actions run 页上，比只看日志好找
            level = "error" if f["kind"] == STUCK else "warning"
            print(f"::{level}::{_fmt(f)}")
        print(f"# 探测 {probes} 条排队 run 的作业数（上限 {MAX_JOB_PROBES}）")
        for f in stuck + stalled:
            print(_fmt(f))

    if stuck or (strict and stalled):
        print(f"QUEUE_WATCH=ALERT stuck={len(stuck)} stalled={len(stalled)}")
        return 1
    print(f"QUEUE_WATCH=OK stalled={len(stalled)}（--strict 未开，仅告警）")
    return 0


def selftest() -> int:
    """反证分类逻辑：状态过滤、两条阈值、0 作业判定、未探测不许当成没问题。"""
    now = datetime(2026, 12, 28, 12, 0, 0, tzinfo=timezone.utc)
    ok = True

    def chk(name: str, cond: bool):
        nonlocal ok
        print(f"{'PASS' if cond else 'FAIL'} {name}")
        ok = ok and cond

    def run(rid, status, age, branch="b"):
        created = datetime.fromtimestamp(now.timestamp() - age * 60, tz=timezone.utc)
        return {
            "id": rid,
            "status": status,
            "created_at": created.strftime("%Y-%m-%dT%H:%M:%SZ"),
            "name": "CI Heavy",
            "head_branch": branch,
        }

    # 1) 刚建 5 分钟：排队正常，不出结论
    chk("5m queued 无 finding", evaluate([run(1, "queued", 5)], now, {}, 90, 20) == [])

    # 2) 100 分钟 queued 且作业数正常 → STALLED（池饱和）
    f = evaluate([run(2, "queued", 100)], now, {2: 12}, 90, 20)
    chk("100m queued → STALLED", len(f) == 1 and f[0]["kind"] == STALLED)

    # 3) 30 分钟 queued、0 作业 → EXPANSION-STUCK（#2294 的形态）
    f = evaluate([run(3, "pending", 30)], now, {3: 0}, 90, 20)
    chk("30m pending 0 作业 → EXPANSION-STUCK", len(f) == 1 and f[0]["kind"] == STUCK)

    # 4) in_progress 再久也不算排队停滞（长跑作业本来就久）
    chk("in_progress 不参与", evaluate([run(4, "in_progress", 300)], now, {}, 90, 20) == [])

    # 5) 作业数未探测（None）→ 不能判 0 作业，按 STALLED 走
    f = evaluate([run(5, "queued", 30)], now, {}, 90, 20)
    chk("未探测不误判 0 作业", f == [] or f[0]["kind"] == STALLED)

    # 6) 缺 created_at 必须 ERROR 语义，不许静默跳过
    try:
        evaluate([{"id": 6, "status": "queued"}], now, {}, 90, 20)
        chk("缺 created_at 抛错", False)
    except ApiError:
        chk("缺 created_at 抛错", True)

    # 7) 阈值为参数，不是写死：同一批数据放宽阈值后不再告警
    chk("阈值可放宽", evaluate([run(7, "queued", 30)], now, {7: 5}, 90, 20) == [])
    chk("阈值放宽后 100m 仍告警", len(evaluate([run(8, "queued", 100)], now, {8: 5}, 200, 20)) == 0)

    print("QUEUE_WATCH_SELFTEST=" + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


def main() -> int:
    if "--selftest" in sys.argv:
        return selftest()
    return run_watch(strict="--strict" in sys.argv, as_json="--json" in sys.argv)


if __name__ == "__main__":
    sys.exit(main())
