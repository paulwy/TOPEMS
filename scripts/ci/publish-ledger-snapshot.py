#!/usr/bin/env python3
"""把账本快照发布到 `ops/ledger-snapshot` 分支（单文件、强制更新），供没有 psql 的机器读取。

为什么需要
----------
快照由连得上库的机器导出（patrol 宿主），但消费方在别处（评审机没有 psql，也不该拿 prod
连接）。所以落一份到仓库的**专用分支**：不碰 main、不进 PR、不产生 review 噪声，评审侧用
`gh api repos/<slug>/contents/ledger.json?ref=ops/ledger-snapshot` 或 raw URL 直接读。

设计要点
--------
- 只走 `gh api`（REST），由 gh 负责鉴权，脚本自己不碰令牌。
- 分支不存在就新建，存在就 force 更新到新 commit（单文件分支，保留 parent 便于追溯最后一次
  成功发布）；**永不 force main**，分支名以 `ops/` 前缀白名单校验。
- 写完回读 ref 比对 sha，确认发布生效才返回 0（避免「以为发了、其实没发」）。
- `--selftest` 用临时目录里的假 `gh` 断言调用序列与载荷，不联网、不需要真令牌。

用法
----
  scripts/ci/publish-ledger-snapshot.py --file ops/patrol/ledger-latest.json --selftest
  scripts/ci/publish-ledger-snapshot.py --file ops/patrol/ledger-latest.json --dry-run
  scripts/ci/publish-ledger-snapshot.py --file ops/patrol/ledger-latest.json

退出码：0 已发布并回读一致；2 参数/文件错；4 gh 调用失败；5 回读不一致。
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

ALLOWED_BRANCH_PREFIX = "ops/"
MAX_BYTES = 4 * 1024 * 1024  # 快照约 150KB；超过 4MB 说明抓错了东西，别往仓库里推


def slug():
    return os.environ.get("TOPEMS_REPO") or "paulwy/TOPEMS"


def gh_api(path, method="GET", payload=None, gh="gh"):
    cmd = [gh, "api", path]
    if method != "GET":
        cmd += ["-X", method]
    if payload is not None:
        cmd += ["--input", "-"]
    try:
        out = subprocess.run(cmd, input=(json.dumps(payload) if payload is not None else None),
                             capture_output=True, text=True, timeout=60)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return 4, "", "调用 gh 失败：%s" % exc
    if out.returncode != 0:
        return out.returncode, "", (out.stderr or out.stdout).strip()[:400]
    return 0, out.stdout, ""


def _jget(text, key, default=None):
    try:
        return json.loads(text).get(key, default)
    except (ValueError, AttributeError):
        return default


def publish(args):
    if not args.branch.startswith(ALLOWED_BRANCH_PREFIX):
        print("拒绝发布：分支名必须以 %s 开头（防手滑推到 main）" % ALLOWED_BRANCH_PREFIX,
              file=sys.stderr)
        return 2
    try:
        with open(args.file, "rb") as fh:
            blob = fh.read()
    except OSError as exc:
        print("读取 %s 失败：%s" % (args.file, exc), file=sys.stderr)
        return 2
    if len(blob) > MAX_BYTES:
        print("拒绝发布：%s 有 %d 字节，超过 %d" % (args.file, len(blob), MAX_BYTES), file=sys.stderr)
        return 2
    try:
        doc = json.loads(blob.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as exc:
        print("拒绝发布：%s 不是合法 JSON（%s）" % (args.file, exc), file=sys.stderr)
        return 2
    if doc.get("schema") != "topems-migration-ledger/1" or not doc.get("rows"):
        print("拒绝发布：schema 不是 topems-migration-ledger/1 或 rows 为空", file=sys.stderr)
        return 2

    s = slug()
    steps = []
    ref_path = "repos/%s/git/ref/heads/%s" % (s, args.branch)
    rc, out, err = gh_api(ref_path, gh=args.gh)
    parent, exists = None, rc == 0
    if exists:
        parent = _jget(out, "object", {}).get("sha")
        steps.append("GET ref %s -> %s" % (args.branch, (parent or "?")[:12]))
    else:
        rc2, out2, err2 = gh_api("repos/%s/git/ref/heads/%s" % (s, args.base), gh=args.gh)
        if rc2 != 0:
            print("取 base 分支 %s 失败：%s" % (args.base, err2), file=sys.stderr)
            return 4
        parent = _jget(out2, "object", {}).get("sha")
        steps.append("GET ref %s（分支不存在，从 %s 起步）-> %s"
                     % (args.branch, args.base, (parent or "?")[:12]))

    rc, out, err = gh_api("repos/%s/git/blobs" % s, "POST",
                          {"content": blob.decode("utf-8"), "encoding": "utf-8"}, gh=args.gh)
    if rc != 0:
        print("建 blob 失败：%s" % err, file=sys.stderr)
        return 4
    blob_sha = _jget(out, "sha")
    steps.append("POST blob -> %s" % (blob_sha or "?")[:12])

    rc, out, err = gh_api("repos/%s/git/trees" % s, "POST",
                          {"tree": [{"path": args.path, "mode": "100644",
                                     "type": "blob", "sha": blob_sha}]}, gh=args.gh)
    if rc != 0:
        print("建 tree 失败：%s" % err, file=sys.stderr)
        return 4
    tree_sha = _jget(out, "sha")
    steps.append("POST tree -> %s" % (tree_sha or "?")[:12])

    msg = ("chore(ledger-snapshot): 账本快照 max=%s rows=%s generated_at=%s"
           % (doc.get("max_version"), doc.get("rows_count"), doc.get("generated_at")))
    parents = [parent] if parent else []
    rc, out, err = gh_api("repos/%s/git/commits" % s, "POST",
                          {"message": msg, "tree": tree_sha, "parents": parents}, gh=args.gh)
    if rc != 0:
        print("建 commit 失败：%s" % err, file=sys.stderr)
        return 4
    commit_sha = _jget(out, "sha")
    steps.append("POST commit -> %s" % (commit_sha or "?")[:12])

    if exists:
        rc, out, err = gh_api("repos/%s/git/refs/heads/%s" % (s, args.branch), "PATCH",
                              {"sha": commit_sha, "force": True}, gh=args.gh)
        steps.append("PATCH ref %s (force) -> %s" % (args.branch, commit_sha or "?"[:12]))
    else:
        rc, out, err = gh_api("repos/%s/git/refs" % s, "POST",
                              {"ref": "refs/heads/%s" % args.branch, "sha": commit_sha},
                              gh=args.gh)
        steps.append("POST ref %s -> %s" % (args.branch, commit_sha or "?"[:12]))
    if rc != 0:
        print("更新分支失败：%s" % err, file=sys.stderr)
        return 4

    rc, out, err = gh_api(ref_path, gh=args.gh)
    got = _jget(out, "object", {}).get("sha") if rc == 0 else None
    steps.append("GET ref(verify) -> %s" % (got or "?")[:12])
    if got != commit_sha:
        print("发布后回读不一致：期望 %s，读到 %s" % (commit_sha, got), file=sys.stderr)
        return 5

    payload = "\n".join(steps)
    if args.dry_run:
        print("[dry-run] 以下调用序列不会执行，仅说明将发生什么：")
    print(payload)
    print("published %s@%s max=%s rows=%s" % (args.branch, (commit_sha or "?")[:12],
                                             doc.get("max_version"), doc.get("rows_count")))
    return 0


def run_selftest():
    """用假 gh 断言调用序列：①分支不存在→POST ref；②分支存在→PATCH force；③坏文件/坏分支拒发。"""
    cases, bad = [], 0

    def mk_stub(tmp):
        stub = os.path.join(tmp, "gh")
        log = os.path.join(tmp, "gh.log")
        pay = os.path.join(tmp, "gh.payload")
        cnt = os.path.join(tmp, "gh.cnt")
        with open(stub, "w", encoding="utf-8") as fh:
            fh.write("""#!/usr/bin/env bash
echo "$@" >> "%(log)s"
body="$(cat)"
[ -n "$body" ] && printf '%%s\n' "$body" >> "%(pay)s"
args="$*"
case "$args" in
  *"git/ref/heads/ops/ledger-snapshot"*)
     n=$(cat "%(cnt)s" 2>/dev/null || echo 0); n=$((n+1)); echo "$n" > "%(cnt)s"
     if [ "$n" -eq 1 ]; then
       if [ -n "${STUB_REF_EXISTS:-}" ]; then echo '{"object":{"sha":"aaaa1111"}}'
       else echo '{"message":"Not Found"}' >&2; exit 1; fi
     else echo '{"object":{"sha":"eeee5555"}}'; fi ;;
  *"git/ref/heads/main"*) echo '{"object":{"sha":"bbbb2222"}}' ;;
  *"git/blobs"*) echo '{"sha":"cccc3333"}' ;;
  *"git/trees"*) echo '{"sha":"dddd4444"}' ;;
  *"git/commits"*) echo '{"sha":"eeee5555"}' ;;
  *) echo '{"object":{"sha":"eeee5555"}}' ;;
esac
""" % {"log": log, "pay": pay, "cnt": cnt})
        os.chmod(stub, 0o755)
        return stub, log, pay, cnt

    snap = {"schema": "topems-migration-ledger/1", "generated_at": "t", "source": "prod",
            "rows_count": 1, "max_version": 1, "rows": [{"version": 1, "checksum": "a" * 96,
                                                         "success": True, "unbound": False}]}
    with tempfile.TemporaryDirectory() as tmp:
        stub, log, pay, cnt = mk_stub(tmp)
        good = os.path.join(tmp, "snap.json")
        with open(good, "w", encoding="utf-8") as fh:
            json.dump(snap, fh)

        class A:
            file, branch, path, base, gh, dry_run = good, "ops/ledger-snapshot", "ledger.json", "main", stub, False

        os.path.exists(cnt) and os.remove(cnt)
        rc = publish(A())
        seq = open(log, encoding="utf-8").read()
        body = open(pay, encoding="utf-8").read() if os.path.exists(pay) else ""
        cases.append(("首次发布返回 0（回读一致）", rc == 0, rc))
        cases.append(("分支不存在 → POST git/refs", "/git/refs -X POST" in seq, seq))
        cases.append(("POST ref 载荷带 refs/heads/ops/ledger-snapshot",
                      '"ref": "refs/heads/ops/ledger-snapshot"' in body, body))
        cases.append(("首次发布 parents 用 base(main) 头", '"parents": ["bbbb2222"]' in body, body))
        cases.append(("先建 blob 再建 tree", seq.find("/git/blobs") < seq.find("/git/trees"), seq))
        cases.append(("最后回读 ref 校验", seq.count("git/ref/heads/ops/ledger-snapshot") >= 2, seq))

        open(log, "w").close()
        open(pay, "w").close()
        os.path.exists(cnt) and os.remove(cnt)
        os.environ["STUB_REF_EXISTS"] = "1"
        rc = publish(A())
        seq = open(log, encoding="utf-8").read()
        body = open(pay, encoding="utf-8").read()
        cases.append(("分支已存在 → 返回 0", rc == 0, rc))
        cases.append(("分支已存在 → PATCH force", "/git/refs/heads/ops/ledger-snapshot -X PATCH" in seq, seq))
        cases.append(("PATCH 载荷 force=true", '"force": true' in body, body))
        cases.append(("已存在时 parents 用旧 tip", '"parents": ["aaaa1111"]' in body, body))
        del os.environ["STUB_REF_EXISTS"]

        class Bad(A):
            file = os.path.join(tmp, "bad.json")

        with open(Bad.file, "w", encoding="utf-8") as fh:
            json.dump({"schema": "x", "rows": []}, fh)
        cases.append(("schema/rows 不对 → 拒发 rc=2", publish(Bad()) == 2, ""))

        class BadBranch(Bad):
            file, branch = good, "main"

        cases.append(("分支不在 ops/ 前缀 → 拒发 rc=2", publish(BadBranch()) == 2, ""))

        class BadJson(Bad):
            file = os.path.join(tmp, "notjson.json")

        with open(BadJson.file, "w", encoding="utf-8") as fh:
            fh.write("{not json")
        cases.append(("非法 JSON → 拒发 rc=2", publish(BadJson()) == 2, ""))

    for name, cond, detail in cases:
        print("%s %s" % ("✓ PASS" if cond else "✗ FAIL", name))
        if not cond:
            bad += 1
            print("   实际：%s" % (detail,))
    print("自证结果：%d/%d 通过" % (len(cases) - bad, len(cases)))
    return 0 if bad == 0 else 1


def main():
    ap = argparse.ArgumentParser(description="发布账本快照到 ops/ledger-snapshot 分支")
    ap.add_argument("--file", default="", help="快照 JSON 路径（export-migration-ledger.py 的产出）")
    ap.add_argument("--branch", default="ops/ledger-snapshot")
    ap.add_argument("--path", default="ledger.json", help="分支内文件名")
    ap.add_argument("--base", default="main", help="分支不存在时从哪个 ref 起步")
    ap.add_argument("--gh", default=shutil.which("gh") or "gh")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return run_selftest()
    if not args.file:
        print("必须给 --file（或 --selftest）", file=sys.stderr)
        return 2
    if args.dry_run:
        # dry-run 只做静态校验与调用序列推演，不触网
        try:
            with open(args.file, encoding="utf-8") as fh:
                doc = json.load(fh)
        except (OSError, ValueError) as exc:
            print("读取/解析失败：%s" % exc, file=sys.stderr)
            return 2
        print("[dry-run] %s -> %s:%s（max=%s rows=%s）"
              % (args.file, args.branch, args.path, doc.get("max_version"), doc.get("rows_count")))
        return 0
    return publish(args)


if __name__ == "__main__":
    sys.exit(main())
