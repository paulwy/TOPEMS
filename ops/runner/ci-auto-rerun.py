#!/usr/bin/env python3
"""CI 自动重跑：只把「基础设施类」失败重跑一次，真失败保持红。

判定：
  失败 job 的失败 step 属于 setup/checkout 阶段，或标注文本命中网络/镜像/action 下载关键词
  -> 视为 infra；全部失败 job 都是 infra 才重跑（--failed），每个 run 最多 2 次。
真失败（业务断言、编译错、聚合器级联）一律不动，保持红灯。
"""
import json, os, subprocess, sys, datetime

REPO = "paulwy/TOPEMS"
GH = "/usr/local/bin/gh"
STATE = os.path.expanduser("~/.local/state/ci-auto-rerun.json")
LOG = os.path.expanduser("~/.local/state/ci-auto-rerun.log")
MAX_ATTEMPTS = 2
MAX_PER_CYCLE = 6
WINDOW_H = float(os.environ.get("CI_AR_WINDOW_H", "8"))
DEBUG = "--debug" in sys.argv
DRY = "--dry-run" in sys.argv or DEBUG

INFRA_STEPS = ("Set up job", "Initialize containers", "Run actions/checkout")
INFRA_KW = (
    "lost communication", "i/o timeout", "connection reset", "too slow",
    "could not resolve", "unable to access", "early eof", "rpc failed",
    "the remote end hung up", "docker pull failed", "failed to initialize container",
    "failed to resolve action download info", "unable to download action",
    "502 bad gateway", "503 service unavailable", "tls handshake timeout",
    "temporary failure in name resolution", "no such host",
)
# 强证据：即便 step 为空（job 在起跑/收尾阶段被判死，steps 里没有失败项）也足以判定 infra
STRONG_KW = (
    "lost communication", "i/o timeout", "connection reset", "early eof",
    "the remote end hung up", "proxy connect aborted", "docker pull failed",
    "failed to resolve action download info", "unable to download action",
)
# 聚合器：它们红只是把上游红汇总，不单独构成 infra 判据
AGGREGATORS = ("Quality Gate", "ci-fast", "Frontend Gate",
               "Gate · 静态检查合并组", "Gate L · 汇总")


def log(msg):
    line = "%s %s" % (datetime.datetime.now().isoformat(timespec="seconds"), msg)
    print(line)
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    with open(LOG, "a") as f:
        f.write(line + "\n")


def gh(args, parse=True):
    for _ in range(3):
        try:
            p = subprocess.run([GH] + args, capture_output=True, text=True, timeout=150)
        except subprocess.TimeoutExpired:
            continue
        if p.returncode == 0:
            if not parse:
                return p.stdout
            try:
                return json.loads(p.stdout) if p.stdout.strip() else None
            except Exception:
                return None
    return None


def load_state():
    try:
        with open(STATE) as f:
            return json.load(f)
    except Exception:
        return {"runs": {}}


def save_state(st):
    os.makedirs(os.path.dirname(STATE), exist_ok=True)
    tmp = STATE + ".tmp"
    with open(tmp, "w") as f:
        json.dump(st, f, ensure_ascii=False, indent=1)
    os.replace(tmp, STATE)


def parse_ts(s):
    return datetime.datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ").replace(
        tzinfo=datetime.timezone.utc)


def list_runs(now):
    """按创建时间取窗口内的 run（gh run list 有 100 条上限，一次只覆盖几分钟，不能用）。"""
    since = (now - datetime.timedelta(hours=WINDOW_H)).strftime("%Y-%m-%dT%H:%M:%SZ")
    out = []
    for page in range(1, 4):
        data = gh(["api",
                   "repos/%s/actions/runs?per_page=100&page=%d&created=%%3E%%3D%s" % (REPO, page, since)])
        if not data:
            break
        batch = data.get("workflow_runs", [])
        for r in batch:
            out.append({
                "databaseId": r["id"],
                "status": r.get("status"),
                "conclusion": r.get("conclusion"),
                "headBranch": r.get("head_branch"),
                "headSha": r.get("head_sha"),
                "workflowName": (r.get("name") or ""),
                "createdAt": r.get("created_at"),
            })
        if len(batch) < 100:
            break
    return out


def main():
    now = datetime.datetime.now(datetime.timezone.utc)
    st = load_state()
    runs = list_runs(now)
    if not runs:
        log("WARN 取 run 列表失败，跳过本轮")
        return 0

    newest = {}
    for r in runs:
        key = (r.get("headBranch"), r.get("workflowName"))
        try:
            ts = parse_ts(r["createdAt"])
        except Exception:
            continue
        if key not in newest or ts > newest[key]:
            newest[key] = ts

    acted = 0
    for r in runs:
        if r.get("status") != "completed" or r.get("conclusion") != "failure":
            continue
        try:
            created = parse_ts(r["createdAt"])
        except Exception:
            continue
        age_h = (now - created).total_seconds() / 3600.0
        if age_h > WINDOW_H:
            continue
        rid = str(r["databaseId"])
        rec = st["runs"].get(rid, {})
        if rec.get("attempts", 0) >= MAX_ATTEMPTS:
            continue
        key = (r.get("headBranch"), r.get("workflowName"))
        if newest.get(key) and newest[key] > created:
            continue  # 已被新 run 取代

        jobs = gh(["api", "repos/%s/actions/runs/%s/jobs?per_page=100" % (REPO, rid)])
        if not jobs:
            continue
        failed = [j for j in jobs.get("jobs", []) if j.get("conclusion") == "failure"]
        if not failed:
            continue

        infra, real = [], []
        for j in failed:
            step = ""
            for s in j.get("steps", []):
                if s.get("conclusion") == "failure":
                    step = s.get("name", "")
            ann = gh(["api", "repos/%s/check-runs/%s/annotations" % (REPO, j["id"])]) or []
            text = json.dumps(ann, ensure_ascii=False).lower()
            is_agg = any(a in j["name"] for a in AGGREGATORS)
            strong = any(k in text for k in STRONG_KW)
            # step 为空（cancelled / 未起跑）时，只有强证据（掉线/超时/代理/拉取）才判 infra
            if not is_agg and ((step and (step.startswith(INFRA_STEPS) or any(k in text for k in INFRA_KW)))
                               or (not step and strong)):
                infra.append("%s/%s" % (j["name"][:32], (step or "无 step")[:24]))
            else:
                real.append("%s/%s" % (j["name"][:32], step[:24] or "-"))

        if real or not infra:
            if DEBUG:
                log("SKIP  run=%s branch=%s wf=%s real=[%s] infra=[%s]" % (
                    rid, r.get("headBranch"), r.get("workflowName"),
                    ";".join(real[:3]), ";".join(infra[:3])))
            continue
        if acted >= MAX_PER_CYCLE:
            break
        n = rec.get("attempts", 0) + 1
        log("RERUN run=%s branch=%s wf=%s infra=%s attempt=%d%s" % (
            rid, r.get("headBranch"), r.get("workflowName"),
            ";".join(infra[:3]), n, " (dry-run)" if DRY else ""))
        if not DRY:
            if gh(["run", "rerun", rid, "--failed", "-R", REPO], parse=False) is None:
                log("ERROR rerun 调用失败 run=%s" % rid)
                continue
        st["runs"][rid] = {"attempts": n, "branch": r.get("headBranch"),
                           "at": now.isoformat(timespec="seconds"),
                           "infra": infra[:5]}
        acted += 1
        if n >= MAX_ATTEMPTS:
            log("ALERT run=%s 已重跑 %d 次仍红，需人工看：infra=%s" % (rid, n, ";".join(infra[:3])))

    # 清 7 天前的记录
    cutoff = (now - datetime.timedelta(days=7)).isoformat(timespec="seconds")
    st["runs"] = {k: v for k, v in st["runs"].items() if v.get("at", "") > cutoff}
    if not DRY:
        save_state(st)
    log("DONE 本轮处理 %d 个 run（窗口 %dh，单 run 上限 %d 次）" % (acted, WINDOW_H, MAX_ATTEMPTS))
    return 0


if __name__ == "__main__":
    sys.exit(main())
