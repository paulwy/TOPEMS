#!/usr/bin/env python3
"""并发策略判据：长跑作业不得待在「会取消它」的 workflow 里。

背景（K77 的代价，2026-12-24 量化）
────────────────────────────────────────────────────────────────────────────
ci.yml 的 concurrency 是

    cancel-in-progress: ${{ github.event_name == 'pull_request' }}

而取消是 **run 级**的：PR 分支每次 push（含自动 rebase 的 force-push）都会取消同分支
整条在跑的 run，不区分 job。长跑作业（timeout ≥ 40 分钟：Rust Tests 120 / Rust Coverage 110 /
DB Tests 120 / Migration Up-Down-Up 45 …）因此**永远拿不到结论**——2026-12-24 采样 6 条
`Rust Tests`：3 cancelled + 3 skipped、0 条跑完；`#2165` 那条在 Build tests 上跑了 90 分钟后
整条 run 被 cancel。

后果不止白烧算力：`quality-gate` / `ci-converge` 的 needs 里有这些长跑作业，于是 PR 的 run
**永不收敛**，队列里堆满无法结束的 run（同期 40 次 run 查询只拿到 11 个已完成 run）。

为什么按 workflow 判、不按 job 判
────────────────────────────────────────────────────────────────────────────
`cancel-in-progress` 只有 workflow 与 job 两级，且 run 级取消会连带取消该 run 的全部 job。
想靠解析 job 的 `if` 判断「这条作业在 PR 上到底跑不跑」是走不通的：ci.yml 里 rust-test 的
条件是

    ... && (github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository)

那是 fork 守卫，PR 上照样跑；纯文本匹配 `!= 'pull_request'` 会把它误判成「PR 不跑」而放过
最危险的那条。故本判据只做**可静态确证**的 workflow 级判定。

规则
────────────────────────────────────────────────────────────────────────────
R1  含长跑作业（显式 timeout-minutes ≥ LONG_THRESHOLD）的 workflow：
      cancel-in-progress 恒为 true   → ERROR（push 侧也会被取消，任何事件都拿不到结论）
      cancel-in-progress 仅 PR 为 true → WARN（PR 侧会取消；配套做法是把长跑迁到分片
                                        workflow，迁完把 WARN 收紧成 ERROR，见 --strict）
R2  分片 workflow（HEAVY_WORKFLOWS）必须显式 `cancel-in-progress: false`，且
    concurrency.group 必须按 ref / head_ref 区分（否则不同分支互相排队或互相踩）。
    —— 分片的存在意义就是「不取消、只跑最新」，破这条等于白拆。
R3  分片 workflow 里每条作业都必须声明 timeout-minutes（无界作业会一直占槽）。
R4  任何 workflow 的每条作业都必须显式声明 timeout-minutes（整数）。未声明时 GitHub 按
    360 分钟计，本质就是一条长跑作业，与 R1 的前提自相矛盾。历史上这里只打 INFO（理由是
    「本仓多数秒级 job 也没写」），2027-01-02 把 11 条缺声明的作业补齐后基线归零，故收紧为
    ERROR —— 否则一条新加的无界作业可以静默占满一个 lane 六小时。
R5  timeout-minutes 必须是 [1, MAX_TIMEOUT] 内的整数（默认上限 240 = 本仓现有最大值）。
    0 / 负数会被 GitHub 判为无效；≥ 360（= 默认值）等于没写。非整数字面量（如 "30"、表达式）
    也算未声明，由 R4 报。

退出码：0 = 无 ERROR（非 --strict 时 WARN 不判红）；1 = 有 ERROR；2 = 用法 / 解析错误。
"""

from __future__ import annotations

import argparse
import sys
import tempfile
from pathlib import Path

LONG_THRESHOLD = 40
MAX_TIMEOUT = 240
HEAVY_WORKFLOWS = ("ci-heavy.yml",)


def _yaml():
    try:
        import yaml  # noqa: PLC0415
    except ModuleNotFoundError:
        sys.stderr.write("concurrency-policy: 需要 PyYAML（pip install pyyaml）\n")
        raise SystemExit(2)
    return yaml


def cancel_risk(conc) -> str:
    """把 concurrency.cancel-in-progress 归一成 never / pr_only / always / absent。"""
    if not isinstance(conc, dict):
        return "absent"
    v = conc.get("cancel-in-progress", False)
    if v is False:
        return "never"
    low = str(v).strip().lower()
    if low == "false":
        return "never"
    if "pull_request" in low:
        return "pr_only"
    # 表达式无法静态定论时按「会取消」处理：宁可要求显式声明，不留静默取消的口子。
    return "always"


def timeout_of(job):
    t = job.get("timeout-minutes")
    if isinstance(t, bool):
        return None
    if isinstance(t, int):
        return t
    return None


def group_is_ref_scoped(conc) -> bool:
    if not isinstance(conc, dict):
        return False
    g = str(conc.get("group") or "")
    return ("head_ref" in g) or ("head.ref" in g) or ("github.ref" in g)


def triggers_on_branch_or_pr(doc) -> bool:
    """workflow 是否会被「日常活动」触发（PR 或分支 push）。

    只由 tag / schedule / workflow_dispatch 触发的 workflow，`cancel-in-progress: true`
    是**刻意的替换语义**（同一 tag 重推取消旧的，不同 tag 走不同 group 互不影响），
    不属于「长跑被打断」缺陷——`openapi-aggregated.yml`（240 分钟、仅 v* tag）就是这种。
    yaml 会把 `on:` 解析成布尔键 True，要兼容。
    """
    on = doc.get("on")
    if on is None:
        on = doc.get(True)
    if isinstance(on, str):
        return on in ("pull_request", "pull_request_target", "push")
    if isinstance(on, list):
        return any(str(x) in ("pull_request", "pull_request_target", "push") for x in on)
    if isinstance(on, dict):
        keys = {str(k) for k in on.keys()}
        if keys & {"pull_request", "pull_request_target"}:
            return True
        if "push" in keys:
            push = on.get("push")
            # `push:` 无 filters = 所有分支；带 branches 才算分支 push。
            if not isinstance(push, dict):
                return True
            if "branches" in push or "branches-ignore" in push:
                return True
    return False


def scan(path: Path):
    """返回 (findings, rows)。

    findings: [(level, rule, msg)]，level ∈ {ERROR, WARN, INFO}
    rows:     [(file, job, timeout, cancel_risk)]    供 --check 打印现状表
    """
    yaml = _yaml()
    try:
        doc = yaml.safe_load(path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        return [("ERROR", "R0", f"YAML 解析失败：{exc}")], []
    if not isinstance(doc, dict):
        return [("ERROR", "R0", "workflow 顶层不是映射")], []

    jobs = {k: v for k, v in (doc.get("jobs") or {}).items() if isinstance(v, dict)}
    conc = doc.get("concurrency")
    risk = cancel_risk(conc)
    heavy = path.name in HEAVY_WORKFLOWS
    findings = []
    rows = [(path.name, n, timeout_of(j), risk) for n, j in jobs.items()]

    long_jobs = [(n, timeout_of(j)) for n, j in jobs.items() if (timeout_of(j) or 0) >= LONG_THRESHOLD]
    untyped = [n for n, j in jobs.items() if timeout_of(j) is None]

    # ── R1 ──
    # 分片 workflow 的取消语义由 R2 承担，这里不重复报同一根因。
    routine = triggers_on_branch_or_pr(doc)
    if long_jobs and not heavy and routine:
        names = "、".join(f"{n}({t}min)" for n, t in long_jobs)
        if risk == "always":
            findings.append(
                (
                    "ERROR",
                    "R1",
                    f"cancel-in-progress 恒为 true，但本 workflow 含 {len(long_jobs)} 个长跑作业（{names}）："
                    "任何 push 都会取消它们，永远拿不到结论",
                )
            )
        elif risk == "pr_only":
            findings.append(
                (
                    "WARN",
                    "R1",
                    f"PR 侧 cancel-in-progress 为 true，本 workflow 含 {len(long_jobs)} 个长跑作业（{names}）："
                    f"PR 上一 push 就取消；配套做法是迁到 {HEAVY_WORKFLOWS[0]}，迁完用 --strict 收紧",
                )
            )
        elif risk == "absent":
            # 没有 concurrency：不取消，安全。
            pass

    # ── R2 / R3 ──
    if heavy:
        if not isinstance(conc, dict):
            findings.append(("ERROR", "R2", "分片 workflow 缺 concurrency 块（必须显式 cancel-in-progress: false）"))
        else:
            if risk != "never":
                findings.append(("ERROR", "R2", f"分片 workflow 的 cancel-in-progress 求值 {risk}，必须显式 false"))
            if not group_is_ref_scoped(conc):
                findings.append(("ERROR", "R2", "concurrency.group 未按 ref / head_ref 区分"))
        for n in untyped:
            findings.append(("ERROR", "R3", f"分片 workflow 的作业 `{n}` 缺 timeout-minutes（无界占槽）"))
    else:
        for n in untyped:
            findings.append(
                ("ERROR", "R4", f"作业 `{n}` 未声明 timeout-minutes（GitHub 默认 360 分钟，等于无界）")
            )

    # ── R5：值域（对所有作业，含分片）──
    for n, j in jobs.items():
        t = timeout_of(j)
        if t is None:
            continue  # 缺失/非整数由 R3/R4 报，不重复
        if t < 1:
            findings.append(("ERROR", "R5", f"作业 `{n}` 的 timeout-minutes={t} 非法（必须 ≥ 1）"))
        elif t > MAX_TIMEOUT:
            findings.append(
                (
                    "ERROR",
                    "R5",
                    f"作业 `{n}` 的 timeout-minutes={t} 超过上限 {MAX_TIMEOUT}（≥360 等于默认值/无界）",
                )
            )

    return findings, rows


def collect(root: Path):
    wf_dir = root / ".github" / "workflows"
    if not wf_dir.is_dir():
        sys.stderr.write(f"concurrency-policy: 找不到 {wf_dir}\n")
        raise SystemExit(2)
    findings = []
    rows = []
    files = sorted(wf_dir.glob("*.yml"))
    for p in files:
        f, r = scan(p)
        findings.extend((p.name, *x) for x in f)
        rows.extend(r)
    return findings, rows, len(files)


def do_check(root: Path, strict: bool) -> int:
    findings, rows, nfiles = collect(root)
    errors = [f for f in findings if f[1] == "ERROR"]
    warns = [f for f in findings if f[1] == "WARN"]
    infos = [f for f in findings if f[1] == "INFO"]

    print(f"concurrency-policy: 扫描 {nfiles} 个 workflow，长跑线 = timeout ≥ {LONG_THRESHOLD} min")
    long_rows = [r for r in rows if (r[2] or 0) >= LONG_THRESHOLD]
    if long_rows:
        print("  显式声明的长跑作业：")
        w = max(len(r[1]) for r in long_rows)
        for f, n, t, risk in sorted(long_rows, key=lambda x: -x[2]):
            print(f"    {f:<22} {n:<{w}} timeout={t:>4}min  cancel={risk}")
    print()

    for level, bucket in (("ERROR", errors), ("WARN", warns)):
        if not bucket:
            continue
        print(f"{level}: {len(bucket)}")
        for name, _lvl, rule, msg in bucket:
            print(f"  {'❌' if level == 'ERROR' else '⚠️ '} [{rule}] {name}: {msg}")
        print()
    if infos:
        # 兼容：R4 升 ERROR 后正常不会有 INFO，留着以便将来加纯提示类规则。
        print(f"INFO: {len(infos)} 条")
        for name, _lvl, rule, msg in infos:
            print(f"  ·  [{rule}] {name}: {msg}")
        print()

    if errors:
        print(f"concurrency-policy: FAIL（{len(errors)} ERROR）")
        return 1
    if strict and warns:
        print(f"concurrency-policy: FAIL --strict（{len(warns)} WARN 视同 ERROR）")
        return 1
    print("concurrency-policy: PASS（0 ERROR" + ("，WARN 降级）" if warns else "）"))
    return 0


# ── 自证 ────────────────────────────────────────────────────────────────────
# (fixture 文件名, 内容, 期望 ERROR 数, 期望 WARN 数, 实际落地文件名)
CASES = [
    (
        "always_cancel",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: true
jobs:
  long:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "always_cancel.yml",
    ),
    (
        "never_cancel",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: false
jobs:
  long:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        0,
        "never_cancel.yml",
    ),
    (
        "pr_gated_with_long",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.head_ref || github.ref }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
jobs:
  long:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        1,
        "pr_gated_with_long.yml",
    ),
    (
        "short_only_cancel_true",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: true
jobs:
  quick:
    timeout-minutes: 10
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        0,
        "short_only_cancel_true.yml",
    ),
    (
        "no_concurrency_block",
        """\
name: t
jobs:
  long:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        0,
        "no_concurrency_block.yml",
    ),
    (
        "tag_only_cancel_true",
        """\
name: t
on:
  push:
    tags: ['v*']
  workflow_dispatch:
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: true
jobs:
  long:
    timeout-minutes: 240
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        0,
        "tag_only_cancel_true.yml",
    ),
    (
        "heavy_ok",
        """\
name: CI Heavy
on:
  pull_request:
    branches: [main]
concurrency:
  group: ci-heavy-${{ github.head_ref || github.ref }}
  cancel-in-progress: false
jobs:
  rust_test:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        0,
        0,
        "ci-heavy.yml",
    ),
    (
        "heavy_cancel_pr",
        """\
name: CI Heavy
on:
  pull_request:
    branches: [main]
concurrency:
  group: ci-heavy-${{ github.head_ref || github.ref }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
jobs:
  rust_test:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "ci-heavy.yml",
    ),
    (
        "heavy_missing_timeout",
        """\
name: CI Heavy
on:
  pull_request:
    branches: [main]
concurrency:
  group: ci-heavy-${{ github.head_ref || github.ref }}
  cancel-in-progress: false
jobs:
  rust_test:
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "ci-heavy.yml",
    ),
    (
        "heavy_group_not_scoped",
        """\
name: CI Heavy
on:
  pull_request:
    branches: [main]
concurrency:
  group: ci-heavy
  cancel-in-progress: false
jobs:
  rust_test:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "ci-heavy.yml",
    ),
    (
        "heavy_no_concurrency",
        """\
name: CI Heavy
on:
  pull_request:
    branches: [main]
jobs:
  rust_test:
    timeout-minutes: 120
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "ci-heavy.yml",
    ),
    (
        "plain_missing_timeout",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: false
jobs:
  quick:
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "plain_missing.yml",
    ),
    (
        "plain_over_max",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: false
jobs:
  long:
    timeout-minutes: 360
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "plain_over.yml",
    ),
    (
        "plain_zero_timeout",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: false
jobs:
  quick:
    timeout-minutes: 0
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "plain_zero.yml",
    ),
    (
        "plain_string_timeout",
        """\
name: t
on:
  push:
    branches: [main]
concurrency:
  group: g-${{ github.ref }}
  cancel-in-progress: false
jobs:
  quick:
    timeout-minutes: "30"
    runs-on: ubuntu-latest
    steps: [{run: "true"}]
""",
        1,
        0,
        "plain_string.yml",
    ),
]


def do_selftest() -> int:
    print("== concurrency-policy selftest ==")
    fails = 0
    with tempfile.TemporaryDirectory() as td:
        wf = Path(td) / ".github" / "workflows"
        wf.mkdir(parents=True)
        for label, body, want_e, want_w, fname in CASES:
            target = wf / fname
            target.write_text(body, encoding="utf-8")
            findings, _ = scan(target)
            got_e = sum(1 for f in findings if f[0] == "ERROR")
            got_w = sum(1 for f in findings if f[0] == "WARN")
            ok = (got_e == want_e) and (got_w == want_w)
            if not ok:
                fails += 1
            print(
                f"  {'PASS' if ok else 'FAIL'}  {label:<24} 期望 E{want_e}/W{want_w}"
                f"  实得 E{got_e}/W{got_w}"
                + ("" if ok else f"  -> {findings}")
            )
            target.unlink()
    # 正反两跑一遍 --check 的退出码语义
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        (root / ".github" / "workflows").mkdir(parents=True)
        (root / ".github" / "workflows" / "x.yml").write_text(CASES[0][1], encoding="utf-8")
        rc_err = do_check_quiet(root, strict=False)
        if rc_err != 1:
            fails += 1
            print(f"  FAIL  --check 有 ERROR 时退出码应为 1，实得 {rc_err}")
        else:
            print("  PASS  --check 有 ERROR 时退出码 = 1")
        (root / ".github" / "workflows" / "x.yml").write_text(CASES[2][1], encoding="utf-8")
        rc_warn = do_check_quiet(root, strict=False)
        rc_strict = do_check_quiet(root, strict=True)
        if rc_warn != 0 or rc_strict != 1:
            fails += 1
            print(f"  FAIL  WARN 语义应为 非strict=0/strict=1，实得 {rc_warn}/{rc_strict}")
        else:
            print("  PASS  WARN 语义：非 strict 放行、strict 判红")
    total = len(CASES) + 2
    if fails:
        print(f"selftest: {fails}/{total} 例失败")
        return 1
    print(f"selftest: {total}/{total} 全过（R1 分级 + R2/R3 分片 + R4 缺声明判红 + R5 值域 + 退出码语义）")
    return 0


def do_check_quiet(root: Path, strict: bool) -> int:
    import contextlib
    import io

    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        return do_check(root, strict)


def main() -> int:
    ap = argparse.ArgumentParser(description="长跑作业 / 分片 workflow 的并发策略判据")
    ap.add_argument("--check", action="store_true", help="扫描 .github/workflows 并判红")
    ap.add_argument("--selftest", action="store_true", help="自证（不读仓库）")
    ap.add_argument("--strict", action="store_true", help="WARN 也判红（长跑迁完后开启）")
    ap.add_argument("--root", default=None, help="仓库根目录，默认从脚本位置推断")
    args = ap.parse_args()

    if args.selftest:
        return do_selftest()
    root = Path(args.root) if args.root else Path(__file__).resolve().parents[2]
    if args.check:
        return do_check(root, args.strict)
    ap.print_help()
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
