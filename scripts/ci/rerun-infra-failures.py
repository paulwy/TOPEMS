#!/usr/bin/env python3
"""基础设施类失败的自动重跑（每 run 最多 2 次）。

背景
────
2027-01-01 #2341 的 `Gate ST · 门禁自证` 挂在 `ERR_PNPM_ENOENT`：pnpm store 里
`react-transition-group` 的包文件丢了一个，`pnpm install` 拷不出来。代码一行没动，
重跑即绿。这类红不重跑就只能等人工点，一次白等 40 分钟；但**代码类红绝不能自动
重跑**——那会把真问题洗成一次「抖动」。

口径（保守，宁可漏跑，不许洗红）
────
- 只看最近 WINDOW_HOURS（默认 6 小时）内 `status=completed` 且
  `conclusion ∈ {failure, timed_out}` 的 run；排队中/未完成的一律不碰；
- `attempt >= MAX_ATTEMPT`（默认 3，GitHub 的 attempt 从 1 起、每次 rerun +1，
  即「最多重跑 2 次」）不再重跑，交给人工；
- 巡检类 workflow 自身（DENY_WORKFLOWS）不进，避免自我触发成死循环；
- 是否属于**基础设施类**，只用失败 job 的日志特征判（INFRA_PATTERNS）：
  **该 run 里每一个失败 job 都必须命中** infra 特征才重跑。`rerun-failed-jobs`
  的重跑粒度是整个 run 的所有失败 job，只要其中一个是代码类红，重跑就等于把它
  一起洗掉；所以「同 run 混红」一律按代码类处理、交人工。失败 job 数超过
  MAX_FAILED_JOBS_PER_RUN 时不逐个读日志，同样交人工；
- 日志读不到按「未知」处理、不重跑：「读不到」不等于「基础设施红」；
- 判不出基础设施特征的一律 skipped，并在输出里写明原因（留给人工定位）；
- 默认 dry-run，只有 `--apply` 才真的调 `rerun-failed-jobs`。

用法
────
    python3 scripts/ci/rerun-infra-failures.py            # 只看，打印计划
    python3 scripts/ci/rerun-infra-failures.py --apply    # 执行重跑
    python3 scripts/ci/rerun-infra-failures.py --selftest # 规则反证（fixtures，不碰网络）
    WINDOW_HOURS=12 MAX_ATTEMPT=3 python3 ... --apply

退出码：0 正常（含「无可重跑」）/ 1 有 run 处理失败（--apply 时 API 报错）
"""

import json
import os
import subprocess
import sys
from datetime import datetime, timedelta, timezone

REPO = os.environ.get("TOPEMS_REPO_SLUG", "paulwy/TOPEMS")
APPLY = "--apply" in sys.argv
VERBOSE = "-v" in sys.argv or "--verbose" in sys.argv
WINDOW_HOURS = float(os.environ.get("WINDOW_HOURS", "6"))
# GitHub 的 run.attempt 从 1 起，每次 rerun +1；3 表示已经重跑过 2 次
MAX_ATTEMPT = int(os.environ.get("MAX_ATTEMPT", "3"))
MAX_RUNS = int(os.environ.get("MAX_RUNS", "15"))
MAX_FAILED_JOBS_PER_RUN = 3  # 只读前 3 个失败 job 的日志，避免拉几十 MB

# 只认 PR 与 main push 两类事件：schedule / workflow_dispatch / tag 构建不重跑
EVENTS_OK = ("pull_request", "push")

# 巡检/清扫类 workflow 自身不进：它们的失败重跑没有意义，且会自我触发
DENY_WORKFLOWS = {
    "Sweep Stale Runs",
    "Rerun Infra Failures",
    "Queue Watch",
    "fmt-autofix",
}

# 基础设施类特征（小写子串匹配）。只收「宿主/store/网络/磁盘」这一档，
# 断言失败、编译错误、门禁判定红这些代码类特征一条都不收。
INFRA_PATTERNS = (
    "err_pnpm_enoent",
    "pnpm store",
    "the runner has received a shutdown signal",
    "lost communication with the server",
    # 「The operation was canceled」故意不收：它出现在被取消步骤的收尾里，不是 infra 的
    # 充分特征，收进来只会抬高误判（2027-01-02 评审建议 1）。
    "job timed out",
    "the job running on runner",
    "no space left on device",
    "cannot connect to the docker daemon",
    "could not resolve host",
    "connection reset by peer",
    "temporary failure in name resolution",
    "err_socket_timeout",
    "unable to connect to the database",
    # 仓库自己的「基础设施故障」约定：workflow 用 `::error title=infra-red::` 显式声明
    # 这条红不是代码结论（如 #2743 的 Migration job：宿主侧 `git fetch` 连续 3 次失败，
    # exit 128）。少了这条，这类自报 infra 的红一条都进不来。
    "title=infra-red",
)


def gh(*args):
    out = subprocess.run(["gh", *args], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip()[:200])
    return out.stdout


def api(path):
    return json.loads(gh("api", path))


def age_hours(ts):
    t = datetime.strptime(ts, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
    return (datetime.now(timezone.utc) - t) / timedelta(hours=1)


def jobs_of(run_id):
    return api(f"repos/{REPO}/actions/runs/{run_id}/jobs?per_page=100").get("jobs") or []


def log_of(job_id):
    """读单个 job 的日志文本。读不到直接抛，由调用方当「未知」处理。"""
    return gh("run", "view", "--repo", REPO, "--job", str(job_id), "--log")


_pr_head_cache = {}


def pr_head_sha(number):
    """某个 PR 当前的 head sha（同一轮里重复查询走缓存）。"""
    if number not in _pr_head_cache:
        _pr_head_cache[number] = api(f"repos/{REPO}/pulls/{number}")["head"]["sha"]
    return _pr_head_cache[number]


def infra_hit(text):
    low = text.lower()
    for p in INFRA_PATTERNS:
        if p in low:
            return p
    return None


def classify(run, jobs_fn=None, log_fn=None, pr_head_fn=None):
    """判定单条 run：返回 (action, why)，action ∈ {'rerun', 'skip'}。

    jobs_fn / log_fn / pr_head_fn 只为反证注入 fixtures，默认走真实 API。
    """
    jobs_fn = jobs_fn or jobs_of
    log_fn = log_fn or log_of
    pr_head_fn = pr_head_fn or pr_head_sha

    if run.get("status") != "completed":
        return "skip", f"未完成（status={run.get('status')}）"
    conclusion = run.get("conclusion")
    if conclusion not in ("failure", "timed_out"):
        return "skip", f"结论非失败（conclusion={conclusion}）"
    name = (run.get("name") or "").strip()
    if name in DENY_WORKFLOWS:
        return "skip", f"巡检类 workflow 自身（{name}）"
    # 评审建议 2：schedule / workflow_dispatch / tag 构建不重跑，避免给手工与发布 run 白烧配额
    event = run.get("event") or ""
    if event not in EVENTS_OK:
        return "skip", f"事件类型 {event} 不重跑（只认 pull_request / push）"
    attempt = int(run.get("run_attempt") or run.get("attempt") or 1)
    if attempt >= MAX_ATTEMPT:
        return "skip", f"已重跑 {attempt - 1} 次（attempt={attempt}），交人工"
    created = run.get("created_at") or ""
    try:
        age = age_hours(created)
    except Exception:
        return "skip", f"created_at 不可解析（{created}）"
    if age > WINDOW_HOURS:
        return "skip", f"超出 {WINDOW_HOURS:g}h 窗口（{age:.1f}h）"
    # 评审建议 2：head 已被新提交取代的 PR run 不再有人看，重跑等于白烧一轮配额
    if event == "pull_request":
        prs = run.get("pull_requests") or []
        if not prs:
            return "skip", "PR 关联已消失（已合并/关闭或头分支删除）"
        number = prs[0].get("number")
        try:
            head = pr_head_fn(number)
        except Exception as e:
            return "skip", f"读不到 PR #{number} 的当前 head（{e}）"
        if head != run.get("head_sha"):
            return "skip", f"head 已被新提交取代（PR #{number}）"

    try:
        jobs = jobs_fn(run["id"])
    except Exception as e:
        return "skip", f"读不到 job 列表（{e}）"
    failed = [j for j in jobs if j.get("conclusion") in ("failure", "timed_out")]
    cancelled = [j for j in jobs if j.get("conclusion") == "cancelled"]
    if not failed and not cancelled:
        return "skip", "无失败 job"
    if len(failed) > MAX_FAILED_JOBS_PER_RUN:
        return "skip", (f"失败 job {len(failed)} 个，超过逐个取证的 "
                        f"{MAX_FAILED_JOBS_PER_RUN} 个上限，交人工")
    # 逐个失败 job 取证：必须**全部**命中 infra 特征才能重跑，
    # 因为 rerun-failed-jobs 会把该 run 的所有失败 job 一起重跑。
    hits, unknown = [], []
    for j in failed:
        try:
            text = log_fn(j["id"])
        except Exception:
            # 日志取不到有两种来源：runner 掉线时 job 压根没跑起来（日志 blob 不存在，
            # 如 #2743 的 Frontend Build & Bundle Check），以及日志已过期。
            # 后者不可判，前者有「同 run 存在 cancelled job」这个旁证。
            unknown.append(j.get("name") or j.get("id"))
            continue
        hit = infra_hit(text)
        if not hit:
            return "skip", f"{j.get('name')} 不含 infra 特征（代码类红，交人工）"
        hits.append(f"{j.get('name')}「{hit}」")
    if unknown:
        if cancelled:
            return "rerun", (f"{len(unknown)} 个失败 job 日志缺失，但同 run 有 "
                             f"{len(cancelled)} 个 cancelled job（runner 掉线特征）："
                             + "、".join(map(str, unknown[:3])))
        return "skip", f"{unknown[0]} 日志读不到，按未知处理不重跑"
    if not hits:
        return "skip", "无失败 job"
    return "rerun", "全部失败 job 命中 infra 特征：" + "、".join(hits)


def rerun(run_id):
    gh("api", "-X", "POST", f"repos/{REPO}/actions/runs/{run_id}/rerun-failed-jobs")


def candidates():
    """候选 run。

    默认扫最近 100 条全仓 run；`TOPEMS_ONLY_BRANCHES=a,b` 时改为按分支查——仓繁忙时
    全局列表里最新 100 条可能根本不含目标 PR 的 run（#2743 就撞过），按分支查更准。
    """
    only = [b.strip() for b in os.environ.get("TOPEMS_ONLY_BRANCHES", "").split(",") if b.strip()]
    raw = []
    if only:
        for b in only:
            raw += api(f"repos/{REPO}/actions/runs?branch={b}&per_page=30").get("workflow_runs") or []
    else:
        raw = api(f"repos/{REPO}/actions/runs?per_page=100").get("workflow_runs") or []
    raw.sort(key=lambda r: r.get("created_at") or "", reverse=True)
    out = []
    for r in raw:
        if r.get("status") != "completed":
            continue
        if r.get("conclusion") not in ("failure", "timed_out"):
            continue
        out.append(r)
        if len(out) >= MAX_RUNS:
            break
    return out


def write_summary(lines):
    """把本轮结论写进 Actions 的 step summary：页面上一眼看出「跳过是因为代码红还是没发现」。"""
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if not path:
        return
    try:
        with open(path, "a", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    except OSError:
        pass


def main():
    runs = candidates()
    if not runs:
        print("无可重跑候选（最近 100 条 run 里没有失败）")
        write_summary(["### infra 自动重跑：无可重跑候选"])
        return 0
    print(f"候选 run {len(runs)} 条（窗口 {WINDOW_HOURS:g}h / 最多重跑 {MAX_ATTEMPT - 1} 次）")
    rc = 0
    done = 0
    rows = []
    for r in runs:
        action, why = classify(r)
        tag = "RERUN" if action == "rerun" else "skip "
        line = (f"  [{tag}] {r['id']} {r.get('name')} · {r.get('head_branch')} "
                f"· attempt={r.get('run_attempt') or 1} → {why}")
        print(line)
        rows.append(f"- `{r['id']}` {r.get('name')} · {r.get('head_branch')} → "
                    f"{'重跑' if action == 'rerun' else '跳过'}（{why}）")
        if action != "rerun":
            continue
        done += 1
        if not APPLY:
            continue
        try:
            rerun(r["id"])
            print(f"        → 已提交 rerun-failed-jobs")
        except RuntimeError as e:
            print(f"        ! 重跑失败：{e}")
            rc = 1
    print(f"计划重跑 {done} 条" + ("（已执行）" if APPLY else "（dry-run，加 --apply 执行）"))
    return rc


def selftest():
    """反证：基础设施红必须能重跑；代码类红、超次数、超窗口、巡检自身一律不重跑。"""
    now_run = {
        "id": 1, "name": "CI", "status": "completed", "conclusion": "failure",
        "run_attempt": 1, "event": "pull_request", "head_sha": "aaa",
        "pull_requests": [{"number": 7}],
        "created_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    head_ok = lambda _n: "aaa"
    jobs_fail = lambda _id: [{"id": 11, "name": "Gate ST · 门禁自证", "conclusion": "failure"}]
    log_infra = lambda _id: (
        "2027-01-01T01:35:11.0186681Z  ERR_PNPM_ENOENT  ENOENT: no such file or directory, "
        "copyfile '/opt/gh/pnpm-store/v3/files/4b/fc1673...'"
    )
    log_code = lambda _id: (
        "FAIL tests::money_type_rounding\n  assertion `left == right` failed\n"
        "  left: 1.0\n right: 2.0\n##[error]Process completed with exit code 1."
    )

    def boom(_id):
        raise RuntimeError("HTTP 410: log expired")

    cases = [
        ("基础设施红 → 重跑", dict(run=now_run, jobs_fn=jobs_fail, log_fn=log_infra), "rerun"),
        ("代码类红 → 不重跑", dict(run=now_run, jobs_fn=jobs_fail, log_fn=log_code), "skip"),
        ("日志读不到 → 不重跑（未知≠infra）",
         dict(run=now_run, jobs_fn=jobs_fail, log_fn=boom), "skip"),
        ("已重跑 2 次 → 不重跑",
         dict(run={**now_run, "run_attempt": 3}, jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("超窗口 → 不重跑",
         dict(run={**now_run, "created_at": "2026-12-20T00:00:00Z"},
              jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("巡检自身 → 不重跑",
         dict(run={**now_run, "name": "Sweep Stale Runs"},
              jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("未完成 → 不重跑",
         dict(run={**now_run, "status": "in_progress"},
              jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("结论成功 → 不重跑",
         dict(run={**now_run, "conclusion": "success"},
              jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("无失败 job → 不重跑",
         dict(run=now_run, jobs_fn=lambda _i: [{"id": 12, "conclusion": "success"}],
              log_fn=log_infra), "skip"),
        ("超时 job 命中 runner 掉线 → 重跑",
         dict(run={**now_run, "conclusion": "timed_out"},
              jobs_fn=lambda _i: [{"id": 13, "name": "Rust Tests", "conclusion": "timed_out"}],
              log_fn=lambda _i: "The runner has received a shutdown signal. This can happen "
                                "when the runner service is stopped"), "rerun"),
        # 重跑粒度是整条 run：同 run 混红时重跑会连代码类红一起洗掉，必须交人工
        ("同一 run 混红（infra + 代码类）→ 不重跑",
         dict(run=now_run,
              jobs_fn=lambda _i: [
                  {"id": 21, "name": "Gate ST · 门禁自证", "conclusion": "failure"},
                  {"id": 22, "name": "Rust Tests", "conclusion": "failure"}],
              log_fn=lambda jid: log_infra(None) if jid == 21 else log_code(None)), "skip"),
        ("多个失败 job 全部 infra → 重跑",
         dict(run=now_run,
              jobs_fn=lambda _i: [
                  {"id": 23, "name": "Gate ST · 门禁自证", "conclusion": "failure"},
                  {"id": 24, "name": "Frontend Build", "conclusion": "failure"}],
              log_fn=lambda _i: log_infra(None)), "rerun"),
        ("失败 job 超过取证上限 → 不重跑",
         dict(run=now_run,
              jobs_fn=lambda _i: [{"id": 30 + k, "name": f"Job{k}",
                                   "conclusion": "failure"} for k in range(4)],
              log_fn=lambda _i: log_infra(None)), "skip"),
        # workflow 自报 infra-red：本仓约定（::error title=infra-red::），如 #2743 的
        # Migration job（宿主侧 git fetch 连续 3 次失败，exit 128）
        ("workflow 自报 infra-red 注解 → 重跑",
         dict(run=now_run, jobs_fn=jobs_fail,
              log_fn=lambda _i: 'echo "::error title=infra-red::[infra-red] git fetch main '
                                '连续 3 次失败（宿主侧传输，不是代码结论）"'), "rerun"),
        # 「The operation was canceled」不收：它是被取消步骤的收尾文案，不是充分特征
        ("仅命中「operation was canceled」→ 不重跑",
         dict(run=now_run, jobs_fn=jobs_fail,
              log_fn=lambda _i: "##[error]The operation was canceled."), "skip"),
        ("schedule / 手工 dispatch run → 不重跑",
         dict(run={**now_run, "event": "schedule"},
              jobs_fn=jobs_fail, log_fn=log_infra), "skip"),
        ("PR head 已被新提交取代 → 不重跑",
         dict(run=now_run, jobs_fn=jobs_fail, log_fn=log_infra,
              pr_head_fn=lambda _n: "bbb"), "skip"),
        # runner 掉线时 job 可能压根没跑起来，日志 blob 不存在（#2743 的
        # Frontend Build & Bundle Check 即此）：同 run 存在 cancelled job 作旁证才放行
        ("日志缺失 + 同 run 有 cancelled job（runner 掉线）→ 重跑",
         dict(run=now_run,
              jobs_fn=lambda _i: [
                  {"id": 51, "name": "Frontend Build & Bundle Check", "conclusion": "failure"},
                  {"id": 52, "name": "Frontend Coverage (shard-3)", "conclusion": "cancelled"}],
              log_fn=boom), "rerun"),
    ]
    failed = 0
    for title, kwargs, want in cases:
        kwargs.setdefault("pr_head_fn", head_ok)
        got, why = classify(**kwargs)
        ok = got == want
        if not ok:
            failed += 1
        print(f"  [{'OK ' if ok else 'BAD'}] {title} → {got}（{why}）")
    if failed:
        print(f"SELFTEST_FAIL {failed}/{len(cases)}")
        return 1
    print(f"SELFTEST_OK {len(cases)}/{len(cases)}")
    return 0


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
