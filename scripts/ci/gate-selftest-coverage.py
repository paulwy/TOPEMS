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

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LEFTHOOK = os.path.join(ROOT, "lefthook.yml")
CI_YML = os.path.join(ROOT, ".github/workflows/ci.yml")
BASELINE = os.path.join(ROOT, "scripts/ci/gate-selftest-coverage-baseline.json")
PROXY = "scripts/ci/selftest-status-generators.py"

# 环境型：反证成本等于跑一整套工具（编译 / 全仓扫描 / 起容器），
# 不靠 --selftest 证明，靠「命令不存在或工具装错时必须红」这条独立探针覆盖。
ENV_TYPE_PREFIXES = (
    "cargo", "clippy", "gitleaks", "shellcheck", "drill", "domain-probe",
    "fmt-ownership", "migration-drill",
)

SCRIPT_RE = re.compile(r"(?:scripts|svc|apps|lib)/[A-Za-z0-9_./-]+\.(?:py|mjs|cjs|js|sh)")

# CI 侧（非 pre-push）同样有大量门禁脚本，它们是 PR 的必经关卡。
# 但这里不能把「工具/生成器」算进门禁分母，否则数字永远追不上：
# 生成器（一次产生产物）、审计工具（人工触发）、自证 runner（本机制自身）都不属于门禁。
CI_SCOPE_EXCLUDE = {
    "scripts/ci/run-gate-selftests.sh": "自证 runner 自身（编排已覆盖的门禁）",
    "scripts/ci/gen-permissions.mjs": "权限码生成器（产物由门禁校验）",
    "scripts/ci/compare-api-modules.cjs": "人工比对工具",
    "scripts/ci/page-audit.cjs": "人工页面审计工具",
    "scripts/ci/perm-matrix-toolkit.cjs": "人工权限矩阵工具",
    "scripts/ci/run-cargo-check.sh": "cargo wrapper（判据在 cargo 自身）",
    "scripts/ci/a11y-baseline.js": "a11y 基线数据文件（不是门禁，由 check-a11y.cjs 读取）",
    "scripts/ci/design-tokens-baseline.js": "design-token 基线数据文件（不是门禁，由 check-design-tokens.cjs 读取）",
    "scripts/ci/check-i18n-quality.cjs": "薄包装（判据在 check-i18n.cjs，已自证）",
    "scripts/ci/check-api-audit.cjs": "薄包装（判据在 check-api.cjs，已自证）",
    "scripts/ci/check-api-coverage.cjs": "薄包装（判据在 check-api.cjs，已自证）",
}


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
PROBE_RE = re.compile(r"""["']--(?:selftest|probe)["']""")
# bash 没有 argv，判参数就是 `[ "$1" = "--selftest" ]` / `case "$1" in`。
# 不认这种形态，wrapper 类门禁（如 check-migration-insert-shape.sh）补了自测也永远算未覆盖。
SHELL_PROBE_RE = re.compile(r"""\[\[?\s[^\]]*--(?:selftest|probe)[^\]]*\]\]?""")
# bash 另一种常见写法是 case 分支：`--selftest) MODE=... ;;`（无引号，SHELL_PROBE_RE 不认）
CASE_PROBE_RE = re.compile(r"^\s*--(?:selftest|probe)\)", re.M)


def has_probe(script: str, proxy_src: str) -> tuple[bool, str]:
    src = read(script)
    if not src:
        return False, "脚本不存在"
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
    """收集 ci.yml 各 job `run:` 步骤里调用的 scripts/ci 脚本（去重，排除工具类）。"""
    import yaml

    with open(CI_YML, encoding="utf-8") as fh:
        data = yaml.safe_load(fh)
    seen: list[str] = []
    for job in (data.get("jobs") or {}).values():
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


def build() -> dict:
    commands = load_commands()
    proxy_src = read(PROXY)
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
        if not scripts:
            # 纯内联命令（git diff / grep 之类）：无脚本可反证，单列一类
            verdicts.append({"script": "(inline)", "probe": False, "how": "内联命令，无脚本载体"})
        if ok:
            covered += 1
        rows.append({
            "gate": name,
            "env_type": env_type,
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

    return {
        "total": total,
        "covered": covered,
        "ratio": round(covered / total, 4) if total else 0.0,
        "env_type_total": sum(1 for r in rows if r["env_type"]),
        "env_type_uncovered": [r["gate"] for r in rows if r["env_type"] and not r["covered"]],
        "gates": rows,
        "ci_total": len(ci_rows),
        "ci_covered": ci_covered,
        "ci_ratio": round(ci_covered / len(ci_rows), 4) if ci_rows else 0.0,
        "ci_scripts": ci_rows,
    }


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
        miss_sh = os.path.join(d, "miss.sh")
        with open(miss_sh, "w", encoding="utf-8") as fh:
            fh.write('# 待接：以后用 [ "$1" = "--selftest" ] 判参数\necho ok\n')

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
    finally:
        import shutil

        shutil.rmtree(d, ignore_errors=True)

    if bad:
        print("[gate-selftest] SELFTEST FAIL", file=sys.stderr)
        for b in bad:
            print(f"  - {b}", file=sys.stderr)
        return 1
    print("[gate-selftest] SELFTEST PASS：真解析识别（python/node/bash）/ 注释不算 / 代理清单识别 / 无关脚本不误判")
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
          f"（{report['ratio'] * 100:.0f}%）；环境型未覆盖 {len(report['env_type_uncovered'])} 条")

    print(f"[gate-selftest] CI-only 门禁脚本 {report['ci_total']} 个；有自证 {report['ci_covered']} 个"
          f"（{report['ci_ratio'] * 100:.0f}%）；缺 {report['ci_total'] - report['ci_covered']} 个")
    for r in report["ci_scripts"]:
        if not r["probe"]:
            print(f"  CI ✗ {r['script']}")

    missing = [r for r in report["gates"] if not r["covered"]]
    for r in missing:
        tag = "ENV " if r["env_type"] else "    "
        detail = "；".join(f"{s['script']}（{s['how'] or '无自证'}）" for s in r["scripts"])
        print(f"  {tag}✗ {r['gate']}  —— {detail}")

    if "--write-baseline" in argv:
        with open(BASELINE, "w", encoding="utf-8") as fh:
            json.dump({k: report[k] for k in (
                "total", "covered", "ratio", "ci_total", "ci_covered", "ci_ratio"
            )}, fh,
                      ensure_ascii=False, indent=2)
            fh.write("\n")
        print(f"[gate-selftest] 基线已写入 {os.path.relpath(BASELINE, ROOT)}")
        return 0

    if "--check" in argv:
        if not os.path.exists(BASELINE):
            print("[gate-selftest] FAIL 缺基线，先跑 --write-baseline", file=sys.stderr)
            return 1
        with open(BASELINE, encoding="utf-8") as fh:
            base = json.load(fh)
        if report["covered"] < base.get("covered", 0):
            print(f"[gate-selftest] FAIL 自证覆盖 {report['covered']} < 基线 {base.get('covered')}"
                  f"（门禁新增了却没有反证，或被改坏了）", file=sys.stderr)
            return 1
        if report["ci_covered"] < base.get("ci_covered", 0):
            print(f"[gate-selftest] FAIL CI 门禁自证覆盖 {report['ci_covered']} < 基线 {base.get('ci_covered')}"
                  f"（CI 新增/改坏了门禁脚本却没有反证）", file=sys.stderr)
            return 1
        if report["covered"] > base.get("covered", 0):
            print(f"[gate-selftest] 提示：覆盖已升到 {report['covered']}，可 --write-baseline 提基线"
                  f"（不提也不阻断）")
        print(f"[gate-selftest] PASS 自证覆盖 pre-push {report['covered']}/{report['total']}"
              f"；CI 脚本 {report['ci_covered']}/{report['ci_total']}")
        return 0

    return 0


if __name__ == "__main__":
    sys.exit(main())
