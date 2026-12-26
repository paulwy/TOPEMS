#!/usr/bin/env python3
"""pre-push 门禁自证覆盖率账本。

为什么需要它
------------
第五十四到五十六条门禁是「门禁自己也有 bug」暴露出来的：恒 SKIP、假红、空转。
补 `--selftest` 是解法，但「我补了 40 条」这种数字靠人工数必漂移——脚本改个名、
换条命令路径，计数就悄悄变。所以把覆盖率本身也做成判据：

  * 每条 pre-push 门禁 → 找到它实际调用的脚本；
  * 该脚本支持 `--selftest` / `--probe`，或由 `selftest-status-generators.py` 反证，
    记为「有自证」；
  * 覆盖率不得低于基线（`--check`）。补了新的会自动涨，涨了要手动提基线才能往下走。

用法::

    python3 scripts/ci/gate-selftest-coverage.py              # 打印明细
    python3 scripts/ci/gate-selftest-coverage.py --json       # 机读
    python3 scripts/ci/gate-selftest-coverage.py --write-baseline
    python3 scripts/ci/gate-selftest-coverage.py --check      # 覆盖率低于基线即 FAIL

退出码：0 通过 / 1 覆盖率下降或基线缺失（--check 时）。
"""

from __future__ import annotations

import json
import os
import re
import sys

ROOT = os.environ.get("GATE_COV_ROOT") or os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
)
LEFTHOOK = os.path.join(ROOT, "lefthook.yml")
CI_YML = os.path.join(ROOT, ".github/workflows/ci.yml")
# [2026-12-24] 长跑作业迁到 ci-heavy.yml 后，只读 ci.yml 会让被迁走的门禁脚本从 CI scope
# 里整体消失（实测 ci_total 75 → 72，低于基线直接 FAIL）。那不是「覆盖变差」，是统计口径
# 漏了一整个 workflow。拆分子 workflow 与主 workflow 同等扫描。
CI_WORKFLOWS = [
    os.path.join(ROOT, ".github/workflows/ci.yml"),
    os.path.join(ROOT, ".github/workflows/ci-heavy.yml"),
]
BASELINE = os.path.join(ROOT, "scripts/ci/gate-selftest-coverage-baseline.json")
PROXY = "scripts/ci/selftest-status-generators.py"

# 环境型：反证成本等于跑一整套工具（编译 / 全仓扫描 / 起容器），
# 不靠 --selftest 证明，靠「命令不存在或工具装错时必须红」这条独立探针覆盖。
ENV_TYPE_PREFIXES = (
    "cargo", "clippy", "gitleaks", "shellcheck", "drill", "domain-probe",
    "fmt-ownership", "migration-drill",
    # 需真实 DB / 活服务：自证成本=造一套假库或起服务，按环境型登记（不许静默转普通缺口）
    "migration-state-db", "status-dead-columns", "status-legacy-schema",
    "status-default-conflict", "resource-read-gaps", "rls-coverage", "plugin-token-enforce",
)

# 需真实 DB / 活服务的审计型环境门禁（env 抽查的对象）；工具型（cargo/clippy/…）不在其列
ENV_DB_GATES = (
    "migration-state-db", "status-dead-columns", "status-legacy-schema",
    "status-default-conflict", "resource-read-gaps", "rls-coverage", "plugin-token-enforce",
)

# 末尾加 (?![A-Za-z0-9])：否则 `--baseline=…/a-baseline.json` 里的 ".json"
# 会被 `.js` 分支吃掉后缀，把一个数据文件当门禁脚本算进分母。
SCRIPT_RE = re.compile(
    r"(?:scripts|svc|apps|lib)/[A-Za-z0-9_./-]+\.(?:py|mjs|cjs|js|sh)(?![A-Za-z0-9])"
)

# CI 侧（非 pre-push）同样有大量门禁脚本，它们是 PR 的必经关卡。
# 但这里不能把「工具/生成器」算进门禁分母，否则数字永远追不上：
# 生成器（一次产生产物）、审计工具（人工触发）、自证 runner（本机制自身）都不属于门禁。
# *.json 基线数据文件不会再进分母（SCRIPT_RE 末尾的 (?![A-Za-z0-9]) 已挡住），
# 所以历史上为 a11y / design-tokens 基线加的两条豁免键已删除——它们本来就是在给正则 bug 打补丁。
CI_SCOPE_EXCLUDE = {
    "scripts/ci/run-gate-selftests.sh": "自证 runner 自身（编排已覆盖的门禁）",
    "scripts/ci/gen-permissions.mjs": "权限码生成器（产物由门禁校验）",
    "scripts/ci/compare-api-modules.cjs": "人工比对工具",
    "scripts/ci/page-audit.cjs": "人工页面审计工具",
    "scripts/ci/perm-matrix-toolkit.cjs": "人工权限矩阵工具",
    "scripts/ci/run-cargo-check.sh": "cargo wrapper（判据在 cargo 自身）",
    "scripts/ci/check-i18n-quality.cjs": "薄包装（判据在 check-i18n.cjs，已自证）",
    "scripts/ci/check-api-audit.cjs": "薄包装（判据在 check-api.cjs，已自证）",
    "scripts/ci/check-api-coverage.cjs": "薄包装（判据在 check-api.cjs，已自证）",
}


# 孤儿门禁：scripts/ci/check-* 写了却没有任何执行点（不在 ci.yml / lefthook / runner）。
# 它们不是「没自证」，是「根本不会跑」——比没自证更隐蔽：数字里看不见，事故时才想起它。
# 存量逐条评估后，能接的接（带 selftest），不能接的必须在这里写清楚原因。
ORPHAN_EXCLUDE = {
    "scripts/ci/check-dead-table-references.mjs":
        "迁移投放前闸门，需 --check-file <迁移文件> 显式入口，不适合常规 CI",
    "scripts/ci/check-openapi-routes-runtime.cjs":
        "运行时校验，需起服务 + 活 DSN（语义 404 / 405 才能被发现），不进静态门禁",
    "scripts/ci/check-api-call-sites.mjs":
        "人工 triage 工具：产出 docs/design/fe-api-unused-methods-triage.md 的"
        "「导出面无人用」清单，无判定阈值；硬接进门禁只会造出恒绿假门禁（#911）",
    "scripts/ci/check-rls-grant-replay.sh":
        "RLS 授权链 A/B 重放需真实迁移库与 app.rls_system 系统通道，由夜间门禁 "
        "run-nightly-gates.sh 与手动 apply-forward 流程执行，不进静态 push/CI",
    "scripts/ci/check-prod-ledger-drift.py":
        "生产账本与 SQL 字节的只读漂移审计，需 prod 只读 ssh 通道或离线 ledger 快照"
        "（--ledger-json），发布前手动执行，不进静态 push/CI",
    "scripts/ci/check-merge-protection.mjs":
        "合并约束核对（required contexts / admin 旁路 / 审批 / CODEOWNERS / 线程解决 / 强推）。"
        "2026-12-26 起改读 ruleset（GET /rulesets/{id}，非 admin 可读），不再依赖 admin token；"
        "但接入 CI 需要给 job 配 contents:read 之外的规则读权限，尚未验证 GITHUB_TOKEN 可达，"
        "故执行点仍为本地 scripts/dev/preflight.sh（改 pr-merge / 本脚本时自动跑）与人工巡检（K59）",
}


def orphan_gates(included: set[str]) -> list[str]:
    """check-* 里既没有执行点、也没登记豁免的脚本。"""
    d = os.path.join(ROOT, "scripts", "ci")
    try:
        names = os.listdir(d)
    except OSError:
        return []
    out = []
    for name in sorted(names):
        if not name.startswith("check-"):
            continue
        rel = f"scripts/ci/{name}"
        if rel in included or rel in ORPHAN_EXCLUDE or rel in CI_SCOPE_EXCLUDE:
            continue
        out.append(rel)
    return out


def load_commands() -> dict:
    import yaml

    with open(LEFTHOOK, encoding="utf-8") as fh:
        data = yaml.safe_load(fh)
    return data.get("pre-push", {}).get("commands", {}) or {}


def scripts_of(run: str) -> list[str]:
    seen: list[str] = []
    for m in SCRIPT_RE.finditer(run or ""):
        p = m.group(0)
        if p not in seen:
            seen.append(p)
    return seen


def read(path: str) -> str:
    try:
        with open(os.path.join(ROOT, path), encoding="utf-8") as fh:
            return fh.read()
    except OSError:
        return ""


# 判自证不能只 grep 字符串：脚本注释里写「以后可以补 --selftest」也会被算成有自证。
# 必须是「带引号的开关字面量」且源码里出现 argv —— 即真的在读参数。
# 2026-12-07 修正：`--probe` 不再算自证。踩过的坑：audit_migration_state.py 的 `--probe`
# 是「打印 pending 逐条效应」的业务参数（add_argument('--probe')），账本却把它当自证来源，
# 导致 12 条 gate 实跑 `--selftest` 直接 unrecognized，账面上却 67/67 全绿。
# 自证开关只认 `--selftest`；确需以 --probe 自证的脚本进 PROBE_TRUSTED 白名单（带理由）。
# 少数脚本确实用 `--probe` 做自证（注入违规 → 断言判红），这类列入白名单并写明理由；
# 其余 `--probe` 一律按业务参数处理（见上方 2026-12-07 的坑）。
PROBE_TRUSTED = {
    "scripts/ci/check-shell-pipefail-grepq.py": "注入 pipefail + git|grep -q 违规，断言判红",
    "scripts/ci/check-migration-txn-blocks.py": "注入未豁免 BEGIN/COMMIT，断言判红",
    "scripts/audit-status-code-vs-check.py": "离线自证 SET/INSERT 越界双向",
    "scripts/audit-wms-post-commit-publish.py": "注入未挂提交后的发布点，断言判红",
}
PROBE_RE = re.compile(r"""["']--selftest["']""")
# bash 没有 argv，判参数就是 `[ "$1" = "--selftest" ]` / `case "$1" in`。
# 不认这种形态，wrapper 类门禁（如 check-migration-insert-shape.sh）补了自测也永远算未覆盖。
SHELL_PROBE_RE = re.compile(r"""\[\[?\s[^\]]*--selftest[^\]]*\]\]?""")
# bash 另一种常见写法是 case 分支：`--selftest) MODE=... ;;`（无引号，SHELL_PROBE_RE 不认）
CASE_PROBE_RE = re.compile(r"^\s*--selftest\)", re.M)


def has_probe(script: str, proxy_src: str) -> tuple[bool, str]:
    src = read(script)
    if not src:
        return False, "脚本不存在"
    if script in PROBE_TRUSTED:
        return True, f"--probe 白名单（{PROBE_TRUSTED[script]}）"
    # 注释行先剔掉：`# 以后可以补 --selftest` 与 `# [ "$1" = "--selftest" ] 待接` 都不是自证。
    code = "\n".join(l for l in src.splitlines() if not l.lstrip().startswith("#"))
    # 真解析的形态：
    #   Python/Node —— `sys.argv`/`process.argv` 判断、argparse 的 add_argument / parse_args
    #   bash        —— `[ "$1" = "--selftest" ]` 之类的开关比较
    parses = any(k in code for k in ("argv", "add_argument", "parse_args"))
    shell_parses = bool(SHELL_PROBE_RE.search(code))
    case_branch = bool(CASE_PROBE_RE.search(code))
    # 开关字面量：Python/Node 用引号（"--selftest"），bash case 分支无引号（--selftest)）
    if (PROBE_RE.search(code) and (parses or shell_parses)) or case_branch:
        return True, "--selftest/--probe"
    if proxy_src and script in proxy_src:
        return True, "由 selftest-status-generators.py 反证"
    return False, ""


def ci_scripts() -> list[str]:
    """收集各 CI workflow 的 job `run:` 步骤里调用的 scripts/ci 脚本（去重，排除工具类）。"""
    import yaml

    seen: list[str] = []
    for wf in CI_WORKFLOWS:
        if not os.path.exists(wf):
            continue
        with open(wf, encoding="utf-8") as fh:
            data = yaml.safe_load(fh) or {}
        for job in (data.get("jobs") or {}).values():
            if not isinstance(job, dict):
                continue
            for step in job.get("steps") or []:
                run = step.get("run") if isinstance(step, dict) else None
                if not run:
                    continue
                for p in scripts_of(run):
                    if not p.startswith("scripts/ci/"):
                        continue
                    if p in CI_SCOPE_EXCLUDE:
                        continue
                    if p not in seen:
                        seen.append(p)
    return seen


FAKE_SELFTEST_RE = re.compile(
    r'(?:node|python3|bash)\s+(scripts/[A-Za-z0-9_./-]+\.(?:py|mjs|cjs|js|sh))'
    r'[^\n]*?--selftest')


def fake_runner_selftests(runner_src: str, covered_by_script: dict) -> list:
    """runner 里用 `--selftest` 调用的脚本，若账本判定它无自证 → runner 那项在空转。"""
    out: list[str] = []
    for m in FAKE_SELFTEST_RE.finditer(runner_src):
        script = m.group(1)
        if (script in covered_by_script and not covered_by_script[script]
                and script not in out):
            out.append(script)
    return out


# 「能外部注入坏输入」的门禁 = 源码里读 GATE_* / *_ROOT 环境钩子的门禁脚本。
# 这类门禁才能做 mutation 抽查（外部坏输入必须判红），所以构成抽查的分母。
# 判据只降不增：新增一条带钩子的门禁却没进抽查，mutation_missing 就多一条 → 红。
# 2026-12-07 起 mutation-spot-check.py 增 8 类；池内 19 条，覆盖 8 条，其余 11 条如实入账。
INJECT_RE = re.compile(
    r"process\.env\.(GATE_[A-Z0-9_]+)"
    r"|os\.environ\.get\(\s*['\"](GATE_[A-Z0-9_]+|[A-Z0-9_]*ROOT)"
)


# 自证机制自身：它会读 GATE_COV_ROOT（e2e 反证要用），但抽查它等于自指——它的严谨性
# 由自己的 --selftest 反证，不进 mutation 分母。
INJECT_EXCLUDE = {
    "scripts/ci/gate-selftest-coverage.py": "自证机制自身（读数钩子只为 e2e 反证，抽查它等于自指）",
}


def injectable_gates() -> list[str]:
    """扫门禁脚本池（scripts/ 下全部 py/cjs/mjs/js），返回带外部注入钩子的。

    2026-12-07 起扫描范围从「scripts/ci/check-* + scripts/audit_*.py」放宽到 scripts/ 全量：
    盘点显示现存钩子脚本无一遗漏，放宽的价值是兜住「未来把门禁放到 scripts/foo.py 这类
    非 check-* 路径」的情形——否则它会静默逃过抽查。
    """
    import glob
    out: list[str] = []
    for pat in ("scripts/**/*.py", "scripts/**/*.cjs",
                "scripts/**/*.mjs", "scripts/**/*.js"):
        for full in sorted(glob.glob(os.path.join(ROOT, pat), recursive=True)):
            rel = os.path.relpath(full, ROOT)
            if rel in INJECT_EXCLUDE:
                continue
            if INJECT_RE.search(read(rel)):
                out.append(rel)
    return out


def mutation_covered() -> list[str]:
    """抽查覆盖了哪些门禁——唯一真相在 mutation-spot-check.py 的 CASE_GATES，不另维护副本。"""
    import subprocess
    script = os.path.join(ROOT, "scripts/ci/mutation-spot-check.py")
    if not os.path.exists(script):
        return []
    proc = subprocess.run([sys.executable, script, "--covers-json"],
                          capture_output=True, text=True, timeout=120)
    if proc.returncode != 0:
        return []
    try:
        return sorted(json.loads(proc.stdout).get("gates", []))
    except ValueError:
        return []


def env_mutation_covered() -> list[str]:
    """env 抽查覆盖了哪些环境型门禁（需真实 DB，只在本地跑）。"""
    import subprocess
    script = os.path.join(ROOT, "scripts/ci/mutation-spot-check.py")
    if not os.path.exists(script):
        return []
    proc = subprocess.run([sys.executable, script, "--env-covers-json"],
                          capture_output=True, text=True, timeout=120)
    if proc.returncode != 0:
        return []
    try:
        return sorted(json.loads(proc.stdout).get("gates", []))
    except ValueError:
        return []


def build() -> dict:
    commands = load_commands()
    proxy_src = read(PROXY)
    # env 抽查的覆盖面（唯一真相仍是 mutation-spot-check.py 的 ENV_CASES）。
    # 需真实 DB 的门禁进不了 CI runner，它的自证入口是本地 `--env` 通道。这里按
    # 「gate ∈ ENV_DB_GATES 且其脚本已被 env 抽查覆盖」记 **env-only 自证**：
    # 与 runner 型的 --selftest 等价入账，但允许不出现在 run-gate-selftests.sh。
    env_cov = set(env_mutation_covered())
    rows = []
    covered = 0
    for name, cfg in commands.items():
        run = cfg.get("run", "") if isinstance(cfg, dict) else str(cfg)
        scripts = scripts_of(run)
        env_type = name.startswith(ENV_TYPE_PREFIXES)
        verdicts = []
        ok = False
        for s in scripts:
            hit, how = has_probe(s, proxy_src)
            verdicts.append({"script": s, "probe": hit, "how": how})
            ok = ok or hit
        env_only = name in ENV_DB_GATES and any(
            v["script"] in env_cov for v in verdicts if v["script"] != "(inline)")
        if env_only:
            ok = True
        if not scripts:
            # 纯内联命令（git diff / grep 之类）：无脚本可反证，单列一类
            verdicts.append({"script": "(inline)", "probe": False, "how": "内联命令，无脚本载体"})
        if ok:
            covered += 1
        rows.append({
            "gate": name,
            "env_type": env_type,
            "env_only": env_only,
            "covered": ok,
            "scripts": verdicts,
        })
    total = len(rows)

    # CI 侧 scope：ci.yml 调用的门禁脚本，逐脚本判自证（同一个 has_probe）。
    ci_rows = []
    ci_covered = 0
    for script in ci_scripts():
        hit, how = has_probe(script, proxy_src)
        if hit:
            ci_covered += 1
        ci_rows.append({"script": script, "probe": hit, "how": how})

    # 「有自证」不等于「自证会跑」：没挂进 run-gate-selftests.sh 的 --selftest 是死代码。
    # 这一域不设基线：目标恒为「分母里的每条都必须出现在 runner」。
    runner_src = read("scripts/ci/run-gate-selftests.sh")
    runner_scripts = set(SCRIPT_RE.findall(runner_src))
    ci_runner_missing = [r["script"] for r in ci_rows if r["script"] not in runner_scripts]
    # pre-push 域同样要「自证真的被执行」：covered 的门禁，其脚本一个都不在 runner 里即列缺口。
    prepush_runner_missing = []
    for r in rows:
        if not r["covered"] or r["env_only"]:
            # env-only 自证不要求进 runner（runner 无库），执行点在 --env 通道
            continue
        ss = [s["script"] for s in r["scripts"] if s["script"] != "(inline)"]
        if ss and not any(x in runner_scripts for x in ss):
            # 代理反证的 gate（脚本写在 selftest-status-generators.py 里）：代理进 runner 即视为已执行
            proxied = any(x in proxy_src for x in ss) and PROXY in runner_scripts
            if not proxied:
                prepush_runner_missing.append(r["gate"])

    # runner 空转守卫：runner 里写了 `--selftest`，但脚本根本没实现该参数（main 静默忽略
    # 未知参数 → rc=0 假绿）。账本里这类脚本 covered=False，runner 却把它当「已执行」。
    # 2026-12-07 实测：scripts/audit_menu_consistency.py 的 runner 行就是这种空转。
    covered_by_script: dict[str, bool] = {}
    for r in rows:
        for s in r["scripts"]:
            if s["script"] == "(inline)":
                continue
            covered_by_script[s["script"]] = (
                covered_by_script.get(s["script"], False) or r["covered"])
    runner_fake_selftest = fake_runner_selftests(runner_src, covered_by_script)

    # 执行点并集：ci.yml 调用 + lefthook 调用 + runner 调用
    executed = set(ci_scripts()) | set(SCRIPT_RE.findall(read("lefthook.yml"))) | runner_scripts
    orphans = orphan_gates(executed)

    # mutation 抽查覆盖面：分母 = 带外部注入钩子的门禁
    mut_cov = set(mutation_covered())
    # 分母 = env 钩子门禁 ∪ 已被抽查的脚本：后者含「参数注入型」（--check-file/--paths），
    # 它们同样可外部喂坏输入，正则认不出来，但一旦进了抽查就必须留在分母里（否则删 case 不降反升）。
    injectable = sorted(set(injectable_gates()) | mut_cov)

    # env 抽查：分母 = 环境型门禁的脚本（需真实 DB，只能本机跑，不进 CI runner）
    # env_cov 已在函数开头取过一次（env-only 自证要用），这里复用，避免重复起子进程。
    # 只算「需真实 DB」的审计门禁：cargo/clippy/gitleaks 这类工具型不属于可注入调查对象
    env_scripts = sorted({s["script"] for r in rows if r["gate"] in ENV_DB_GATES
                          for s in r["scripts"] if s["script"] != "(inline)"})
    env_covered = [g for g in env_scripts if g in env_cov]
    mut_covered = [g for g in injectable if g in mut_cov]
    env_only_gates = [r["gate"] for r in rows if r["env_only"]]

    return {
        "total": total,
        "covered": covered,
        "ratio": round(covered / total, 4) if total else 0.0,
        "env_type_total": sum(1 for r in rows if r["env_type"]),
        "env_type_uncovered": [r["gate"] for r in rows if r["env_type"] and not r["covered"]],
        # 账本只许降：无自证的门禁集合（基线冻结，新增一条即红）
        "uncovered_gates": [r["gate"] for r in rows if not r["covered"]],
        "gates": rows,
        "ci_total": len(ci_rows),
        "ci_covered": ci_covered,
        "ci_ratio": round(ci_covered / len(ci_rows), 4) if ci_rows else 0.0,
        "ci_scripts": ci_rows,
        "ci_runner_covered": len(ci_rows) - len(ci_runner_missing),
        "ci_runner_missing": ci_runner_missing,
        "prepush_runner_missing": prepush_runner_missing,
        "runner_fake_selftest": runner_fake_selftest,
        "orphan_gates": orphans,
        "mutation_injectable_total": len(injectable),
        "mutation_covered": len(mut_covered),
        "mutation_missing": sorted(set(injectable) - mut_cov),
        "mutation_covered_gates": mut_covered,
        "env_mutation_injectable_total": len(env_scripts),
        "env_mutation_covered": len(env_covered),
        "env_mutation_missing": sorted(set(env_scripts) - env_cov),
        "env_mutation_covered_gates": env_covered,
        # env-only 自证：需真实 DB 的门禁在 --env 通道成立即计入 covered，
        # 但执行点不在 runner。集合只许降不增（新增 env 门禁必须先接 env 抽查）。
        "env_only_gates": env_only_gates,
    }


def _check_e2e() -> list[str]:
    """端到端反证 --check 本身：新增门禁无自证 / 有自证但未进 runner / 比率下降，都必须红。

    只在函数层断言不够——旧 `--check` 的漏洞正是「只看分子」，函数层测试若照抄同一
    思路也会一起错。这里用 GATE_COV_ROOT 搭一个最小仓（lefthook + ci.yml + runner +
    基线），子进程重入 `--check`，按真实退出码判定。
    """
    import json as _json
    import shutil
    import subprocess
    import tempfile

    probe_src = "const on = process.argv.includes('--selftest');\n"
    plain_src = "console.log('gate only');\n"
    base = {"total": 1, "covered": 1, "ratio": 1.0,
            "ci_total": 1, "ci_covered": 1, "ci_ratio": 1.0, "ci_runner_covered": 1}
    bad: list[str] = []

    def mk(root: str, ci: dict, runner: list, lefthook: dict, extra: tuple = (),
           raw: dict | None = None) -> None:
        ci_dir = os.path.join(root, "scripts", "ci")
        os.makedirs(ci_dir, exist_ok=True)
        for name, has in ci.items():
            with open(os.path.join(ci_dir, name), "w", encoding="utf-8") as fh:
                fh.write(probe_src if has else plain_src)
        # 只落盘、不被任何执行点引用 —— 用来造「孤儿门禁」
        for name in extra:
            with open(os.path.join(ci_dir, name), "w", encoding="utf-8") as fh:
                fh.write(probe_src)
        # raw：按真实源码落盘（用来造「带 GATE_* 钩子」的门禁，测 mutation 覆盖缺口）
        for name, src in (raw or {}).items():
            with open(os.path.join(ci_dir, name), "w", encoding="utf-8") as fh:
                fh.write(src)
        wf_dir = os.path.join(root, ".github", "workflows")
        os.makedirs(wf_dir, exist_ok=True)
        with open(os.path.join(wf_dir, "ci.yml"), "w",
                  encoding="utf-8") as fh:
            fh.write("jobs:\n  gate:\n    steps:\n")
            for name in ci:
                fh.write(f"      - run: node scripts/ci/{name}\n")
        with open(os.path.join(root, "lefthook.yml"), "w", encoding="utf-8") as fh:
            fh.write("pre-push:\n  commands:\n")
            for key, name in lefthook.items():
                fh.write(f"    {key}:\n      run: node scripts/ci/{name}\n")
        with open(os.path.join(ci_dir, "run-gate-selftests.sh"), "w",
                  encoding="utf-8") as fh:
            for name in runner:
                fh.write(f'run "{name}" node scripts/ci/{name} --selftest\n')
        with open(os.path.join(ci_dir, "gate-selftest-coverage-baseline.json"), "w",
                  encoding="utf-8") as fh:
            _json.dump(base, fh)

    cases = [
        ("基线一致 → 放行", 0,
         {"a.mjs": True}, ["a.mjs"], {"one": "a.mjs"}, None),
        ("新增门禁且带自证并进 runner → 放行", 0,
         {"a.mjs": True, "b.mjs": True}, ["a.mjs", "b.mjs"], {"one": "a.mjs"}, None),
        ("新增门禁无 --selftest → 比率下降必红 / mutation 覆盖缺口必红", 1,
         {"a.mjs": True, "b.mjs": False}, ["a.mjs"], {"one": "a.mjs"}, "比率下降"),
        ("有自证但未挂进 runner → 必红", 1,
         {"a.mjs": True, "b.mjs": True}, ["a.mjs"], {"one": "a.mjs"}, "未挂进"),
        ("pre-push 新增无自证门禁 → 必红", 1,
         {"a.mjs": True}, ["a.mjs"], {"one": "a.mjs", "two": "c.mjs"}, "比率下降"),
        ("已覆盖门禁的自证被删 → 必红", 1,
         {"a.mjs": False}, ["a.mjs"], {"one": "a.mjs"}, "自证覆盖 0 < 基线"),
        ("check-* 写了却没有执行点 → 必红", 1,
         {"a.mjs": True}, ["a.mjs"], {"one": "a.mjs"}, "没有任何执行点", ("check-orphan.mjs",)),
        ("带注入钩子的门禁未进 mutation 抽查 → 必红", 1,
         {"a.mjs": True}, ["a.mjs"], {"one": "a.mjs"}, "未被 mutation 抽查覆盖", (),
         {"check-hook.cjs": "const r = process.env.GATE_WEB_ROOT || '';\n"}),
    ]

    for case in cases:
        desc, want = case[0], case[1]
        ci, runner, lefthook, must = case[2], case[3], case[4], case[5]
        extra = case[6] if len(case) > 6 else ()
        raw = case[7] if len(case) > 7 else None
        root = tempfile.mkdtemp(prefix="gate-cov-e2e-")
        try:
            mk(root, ci, runner, lefthook, extra, raw)
            env = dict(os.environ, GATE_COV_ROOT=root)
            proc = subprocess.run(
                [sys.executable, os.path.abspath(__file__), "--check"],
                capture_output=True, text=True, env=env, timeout=120,
            )
            out = proc.stdout + proc.stderr
            if proc.returncode != want:
                bad.append(f"{desc}：期望 rc={want}，实际 rc={proc.returncode}")
            elif must and must not in out:
                bad.append(f"{desc}：输出未包含「{must}」")
        finally:
            shutil.rmtree(root, ignore_errors=True)
    return bad


def _case_strength() -> list[str]:
    """抽查 case 的强度体检：覆盖面只证明「有 case」，这里证明 case 还在断言。

    两类 case 的判据相同：函数体至少 2 处 `returncode` 比较、必须有真实 `run(...)`
    调用；数量与登记表对齐（env ↔ ENV_DB_GATES，普通 ↔ CASES/CASE_GATES 键集合）。
    这样 `return ("x", True, True, "")` 这类空壳化会在账本自证里当场红。
    """
    import ast

    src = read("scripts/ci/mutation-spot-check.py")
    if not src:
        return ["mutation-spot-check.py 不存在，抽查 case 强度无法校验"]
    try:
        tree = ast.parse(src)
    except SyntaxError as exc:
        return [f"mutation-spot-check.py 语法错误：{exc}"]

    def dict_keys(name: str) -> list[str] | None:
        for node in tree.body:
            if isinstance(node, ast.Assign) and node.targets and \
                    isinstance(node.targets[0], ast.Name) and node.targets[0].id == name:
                if isinstance(node.value, ast.Dict):
                    return [k.value for k in node.value.keys
                            if isinstance(k, ast.Constant)]
        return None

    out: list[str] = []
    cases_keys = dict_keys("CASES")
    gates_keys = dict_keys("CASE_GATES")
    if cases_keys is None or gates_keys is None:
        out.append("mutation-spot-check.py 缺少 CASES / CASE_GATES 字典")
        cases_keys, gates_keys = cases_keys or [], gates_keys or []
    elif sorted(cases_keys) != sorted(gates_keys):
        out.append("CASES 与 CASE_GATES 键集合不同步（漏登门禁）")

    groups = (
        ("env_case_", len(ENV_DB_GATES), "ENV_DB_GATES"),
        ("case_", len(cases_keys), "CASES"),
    )
    for prefix, want, label in groups:
        funcs = [n for n in tree.body
                 if isinstance(n, ast.FunctionDef) and n.name.startswith(prefix)]
        if len(funcs) != want:
            out.append(f"{prefix}* 函数 {len(funcs)} 个，与 {label} {want} 条不一致")
        for node in funcs:
            body = ast.get_source_segment(src, node) or ""
            if body.count("returncode") < 2:
                out.append(f"{node.name} 断言强度不足：rc 比较少于 2 处（可能被写成恒真空壳）")
            if "run(" not in body:
                out.append(f"{node.name} 没有实际执行被测门禁（缺 run(...) 调用）")
    return out


def selftest() -> int:
    """反证 has_probe 本身：它误判一次，整张覆盖率账就是假的。"""
    import tempfile

    d = tempfile.mkdtemp(prefix="gate-selftest-cov-")
    bad = []
    try:
        hit = os.path.join(d, "hit.mjs")
        with open(hit, "w", encoding="utf-8") as fh:
            fh.write("const on = process.argv.includes('--selftest');\n")
        miss = os.path.join(d, "miss.py")
        with open(miss, "w", encoding="utf-8") as fh:
            fh.write("# 以后可以补 --selftest（写在注释里，不算自证）\nprint(1)\n")
        proxy_only = os.path.join(d, "proxy.py")
        with open(proxy_only, "w", encoding="utf-8") as fh:
            fh.write("print('no probe here')\n")
        hit_sh = os.path.join(d, "hit.sh")
        with open(hit_sh, "w", encoding="utf-8") as fh:
            fh.write('if [ "${1:-}" = "--selftest" ]; then exit 0; fi\n')
        hit_case = os.path.join(d, "hit-case.sh")
        with open(hit_case, "w", encoding="utf-8") as fh:
            fh.write('while [[ $# -gt 0 ]]; do case "$1" in\n  --selftest) exit 0 ;;\nesac; done\n')
        probe_only = os.path.join(d, "probe-only.py")
        with open(probe_only, "w", encoding="utf-8") as fh:
            fh.write("import argparse\nap = argparse.ArgumentParser()\nap.add_argument('--probe', action='store_true')\n")
        miss_sh = os.path.join(d, "miss.sh")
        with open(miss_sh, "w", encoding="utf-8") as fh:
            fh.write('# 待接：以后用 [ "$1" = "--selftest" ] 判参数\necho ok\n')

        if has_probe("scripts/ci/x-baseline.json", "")[0]:
            bad.append("数据文件（*.json）被误判成门禁脚本")
        if not has_probe(hit, "")[0]:
            bad.append("真读 argv 的 --selftest 未被识别")
        if has_probe(miss, "")[0]:
            bad.append("注释里提 --selftest 被误判为有自证")
        if not has_probe("scripts/audit-status-evidence.py", "python3 scripts/audit-status-evidence.py --check")[0]:
            bad.append("由 selftest-status-generators.py 反证的脚本未被识别")
        if has_probe(proxy_only, "")[0]:
            bad.append("既无开关又不在代理清单里的脚本被误判")
        if not has_probe(hit_sh, "")[0]:
            bad.append("bash 形态的参数开关（[ \"$1\" = \"--selftest\" ]）未被识别")
        if not has_probe(hit_case, "")[0]:
            bad.append("bash case 分支形态（--selftest)）未被识别")
        if has_probe(miss_sh, "")[0]:
            bad.append("bash 注释里提 --selftest 被误判为有自证")
        if has_probe(probe_only, "")[0]:
            bad.append("业务参数 --probe（add_argument('--probe')）被误判为自证")
        if not has_probe("scripts/ci/check-migration-txn-blocks.py", "")[0]:
            bad.append("PROBE_TRUSTED 白名单（真 --probe 自证）未被识别")
        runner_line = 'run "x" python3 scripts/ci/fake.py --selftest\n'
        if fake_runner_selftests(runner_line, {"scripts/ci/fake.py": False}) != ["scripts/ci/fake.py"]:
            bad.append("runner 跑 --selftest 但脚本无自证（空转）未被识别")
        if fake_runner_selftests(runner_line, {"scripts/ci/fake.py": True}) != []:
            bad.append("runner 项有自证却被误判为空转")
        # env-only 自证：需真实 DB 的门禁由 --env 通道入账。这里断言真实仓里
        # 7 条 ENV_DB_GATES 全部成立——新增一条 env 门禁却没接 env 抽查，selftest 就红。
        rep = build()
        env_db = set(ENV_DB_GATES)
        if set(rep["env_only_gates"]) != env_db:
            bad.append("env-only 自证未覆盖全部 ENV_DB_GATES：缺 "
                       + "、".join(sorted(env_db - set(rep["env_only_gates"]))))
        for g in rep["env_only_gates"]:
            row = next((r for r in rep["gates"] if r["gate"] == g), None)
            if row is None or not row["covered"] or not row["env_only"]:
                bad.append(f"env-only 判定不一致：{g}")
        # 抽查 case 强度：覆盖面只证明「有 case」，不证明 case 真的在断言。
        # env 与普通两类都体检（≥2 处 rc 比较 + 真跑门禁 + 数量对齐）。
        bad.extend(_case_strength())
    finally:
        import shutil

        shutil.rmtree(d, ignore_errors=True)

    bad.extend(_check_e2e())

    if bad:
        print("[gate-selftest] SELFTEST FAIL", file=sys.stderr)
        for b in bad:
            print(f"  - {b}", file=sys.stderr)
        return 1
    print("[gate-selftest] SELFTEST PASS：真解析识别（python/node/bash）/ 注释不算 / 业务 --probe 不算 /"
          " 代理清单识别 / 无关脚本不误判 / 新增无自证必红 / 有自证未进 runner 必红 / 比率下降必红 /"
          " env-only 自证覆盖全部 ENV_DB_GATES / 抽查 case 强度（env+普通，每个 case ≥2 处 rc 比较 + 真跑门禁）")
    return 0


def main() -> int:
    argv = set(sys.argv[1:])
    if "--selftest" in argv:
        return selftest()
    report = build()

    if "--json" in argv:
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0

    print(f"[gate-selftest] pre-push 门禁 {report['total']} 条；有自证 {report['covered']} 条"
          f"（{report['ratio'] * 100:.0f}%）；环境型未覆盖 {len(report['env_type_uncovered'])} 条"
          f"；其中 env-only 自证 {len(report['env_only_gates'])} 条（本机 --env 通道）")
    print(f"[gate-selftest] mutation 抽查：可注入门禁 {report['mutation_injectable_total']} 条，"
          f"已覆盖 {report['mutation_covered']} 条，未覆盖 {len(report['mutation_missing'])} 条（入账）")

    print(f"[gate-selftest] CI-only 门禁脚本 {report['ci_total']} 个；有自证 {report['ci_covered']} 个"
          f"（{report['ci_ratio'] * 100:.0f}%）；缺 {report['ci_total'] - report['ci_covered']} 个")
    for r in report["ci_scripts"]:
        if not r["probe"]:
            print(f"  CI ✗ {r['script']}")
    for o in report["orphan_gates"]:
        print(f"  孤儿 ✗ {o}（无执行点）")

    missing = [r for r in report["gates"] if not r["covered"]]
    for r in missing:
        tag = "ENV " if r["env_type"] else "    "
        detail = "；".join(f"{s['script']}（{s['how'] or '无自证'}）" for s in r["scripts"])
        print(f"  {tag}✗ {r['gate']}  —— {detail}")

    if "--write-baseline" in argv:
        with open(BASELINE, "w", encoding="utf-8") as fh:
            json.dump({k: report[k] for k in (
                "total", "covered", "ratio", "ci_total", "ci_covered", "ci_ratio",
                "ci_runner_covered", "uncovered_gates", "env_type_uncovered",
                "prepush_runner_missing", "runner_fake_selftest",
                "mutation_covered", "mutation_injectable_total", "mutation_missing",
                "mutation_covered_gates",
                "env_mutation_covered", "env_mutation_injectable_total",
                "env_mutation_missing", "env_mutation_covered_gates",
                "env_only_gates",
            )}, fh,
                      ensure_ascii=False, indent=2)
            fh.write("\n")
        print(f"[gate-selftest] 基线已写入 {os.path.relpath(BASELINE, ROOT)}")
        return 0

    if "--check" in argv:
        return do_check(report)

    return 0


def do_check(report: dict) -> int:
    """覆盖率守卫：比率不得下降 + 自证必须真的被执行。

    只比分子是漏洞：新增一个无 --selftest 的门禁时分子不动（52 < 52 为假），
    分母却从 52 涨到 53，实际上覆盖率从 100% 掉到 98%——旧判据放行。
    改成比率比较（交叉乘法，避免浮点误差），新增门禁无自证必红。
    """
    if not os.path.exists(BASELINE):
        print("[gate-selftest] FAIL 缺基线，先跑 --write-baseline", file=sys.stderr)
        return 1
    with open(BASELINE, encoding="utf-8") as fh:
        base = json.load(fh)

    fails: list[str] = []
    if report["covered"] < base.get("covered", 0):
        fails.append(f"pre-push 自证覆盖 {report['covered']} < 基线 {base.get('covered')}")
    if report["ci_covered"] < base.get("ci_covered", 0):
        fails.append(f"CI 门禁自证覆盖 {report['ci_covered']} < 基线 {base.get('ci_covered')}")

    def ratio_drop(label: str, covered: int, total: int, bcovered: int, btotal: int) -> None:
        if btotal and total and covered * btotal < bcovered * total:
            fails.append(
                f"{label}自证比率下降：{covered}/{total} < 基线 {bcovered}/{btotal}"
                f"（新增门禁没有 --selftest，或被改坏了）"
            )

    ratio_drop("pre-push ", report["covered"], report["total"],
               base.get("covered", 0), base.get("total", 0))
    ratio_drop("CI 门禁 ", report["ci_covered"], report["ci_total"],
               base.get("ci_covered", 0), base.get("ci_total", 0))

    if report["ci_runner_missing"]:
        fails.append(
            f"{len(report['ci_runner_missing'])} 个 CI 门禁有 --selftest 但未挂进"
            f" scripts/ci/run-gate-selftests.sh（自证不会执行）："
            + "、".join(report["ci_runner_missing"])
        )

    base_env_uncovered = set(base.get("env_type_uncovered", []) or [])
    new_env_uncovered = sorted(set(report["env_type_uncovered"]) - base_env_uncovered)
    if new_env_uncovered:
        fails.append(
            f"{len(new_env_uncovered)} 个环境型门禁新增未覆盖（只许降不增）："
            + "、".join(new_env_uncovered)
        )

    base_prun = set(base.get("prepush_runner_missing", []) or [])
    new_prun = sorted(set(report["prepush_runner_missing"]) - base_prun)
    if new_prun:
        fails.append(
            f"{len(new_prun)} 个 pre-push 门禁有自证但未进 runner（只许降不增）："
            + "、".join(new_prun)
        )

    base_fake = set(base.get("runner_fake_selftest", []) or [])
    new_fake = sorted(set(report["runner_fake_selftest"]) - base_fake)
    if new_fake:
        fails.append(
            f"{len(new_fake)} 个 runner 项在跑 --selftest 但脚本没有该自证（空转假绿，只许降不增）："
            + "、".join(new_fake)
        )

    base_uncovered = set(base.get("uncovered_gates", []) or [])
    new_uncovered = sorted(set(report["uncovered_gates"]) - base_uncovered)
    if new_uncovered:
        fails.append(
            f"{len(new_uncovered)} 个 pre-push 门禁新增无自证（账本只许降不增）："
            + "、".join(new_uncovered)
        )

    base_mis = set(base.get("mutation_missing", []) or [])
    new_mis = sorted(set(report["mutation_missing"]) - base_mis)
    if new_mis:
        fails.append(
            f"{len(new_mis)} 个可外部注入门禁未被 mutation 抽查覆盖（只许降不增）："
            + "、".join(new_mis)
        )
    bmc = base.get("mutation_covered", 0)
    bmt = base.get("mutation_injectable_total", 0)
    mc = report["mutation_covered"]
    mt = report["mutation_injectable_total"]
    if bmt and mt and mc * bmt < bmc * mt:
        fails.append(f"mutation 抽查覆盖率下降：{mc}/{mt} < 基线 {bmc}/{bmt}")

    base_emis = set(base.get("env_mutation_missing", []) or [])
    new_emis = sorted(set(report["env_mutation_missing"]) - base_emis)
    if new_emis:
        fails.append(
            f"{len(new_emis)} 个环境型门禁未被本机 env 抽查覆盖（只许降不增）："
            + "、".join(new_emis)
        )
    be_c = base.get("env_mutation_covered", 0)
    be_t = base.get("env_mutation_injectable_total", 0)
    e_c = report["env_mutation_covered"]
    e_t = report["env_mutation_injectable_total"]
    if be_t and e_t and e_c * be_t < be_c * e_t:
        fails.append(f"env 抽查覆盖率下降：{e_c}/{e_t} < 基线 {be_c}/{be_t}")

    # env-only 自证一旦成立就不许丢：丢了说明 --env 抽查不再覆盖该 gate（case 被删或改名），
    # 而它又没有 --selftest，等于自证彻底消失。
    gone_env_only = sorted(set(base.get("env_only_gates", []) or [])
                           - set(report["env_only_gates"]))
    if gone_env_only:
        fails.append(
            f"{len(gone_env_only)} 个 env-only 自证丢失（--env 抽查不再覆盖，且无 --selftest）："
            + "、".join(gone_env_only)
        )

    if report["orphan_gates"]:
        fails.append(
            f"{len(report['orphan_gates'])} 个 check-* 门禁没有任何执行点（ci.yml / pre-push /"
            f" runner 都没有），接入或登记 ORPHAN_EXCLUDE："
            + "、".join(report["orphan_gates"])
        )

    if fails:
        print("[gate-selftest] FAIL", file=sys.stderr)
        for f in fails:
            print(f"  - {f}", file=sys.stderr)
        return 1

    if report["covered"] > base.get("covered", 0):
        print(f"[gate-selftest] 提示：覆盖已升到 {report['covered']}，可 --write-baseline 提基线"
              f"（不提也不阻断）")
    print(f"[gate-selftest] PASS 自证覆盖 pre-push {report['covered']}/{report['total']}"
          f"；CI 脚本 {report['ci_covered']}/{report['ci_total']}"
          f"；runner 已执行 {report['ci_runner_covered']}/{report['ci_total']}"
          f"；mutation 抽查 {report['mutation_covered']}/{report['mutation_injectable_total']}"
          f"（缺口 {len(report['mutation_missing'])} 条入账）；env 抽查 "
          f"{report['env_mutation_covered']}/{report['env_mutation_injectable_total']}"
          f"（缺口 {len(report['env_mutation_missing'])} 条入账）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
