#!/usr/bin/env python3
"""两份 workflow 里同名 paths-filter 定义必须逐条一致。

为什么需要它
------------
`gate_scripts`（"门禁脚本 + workflow + composite action" 这一维输入）在
`.github/workflows/ci.yml` 与 `.github/workflows/ci-heavy.yml` 各写了一份：AST 门在 ci.yml，
spec / runtime SQL / migration 在 ci-heavy。两份定义必须同步——但没有任何自证，
只改一处就悄悄漂移，后果是「一侧省下来了、另一侧照排」或者反向漏跑（#2309 评审）。

判据
----
只比**条目集合**，不比注释与缩进：把两个 workflow 的 `filters: |` 块各自解析成
{名称: [模式...]}，取指定 filter（默认 `gate_scripts`）的模式列表，排序后比较。
注释行（`#` 开头）与空行不参与比较——它们是解释，本来就该各写各的。

防的是「只改一侧」：包括一侧把 `scripts/ci/**` 改成 `scripts/ci/*` 这种语义改写——字符串变了，
集合就不同，会报。**不防**「两侧一起改成同一个新语义」：那本来就不是漂移，属于改口径，由
review 与 Gate ST 兜。另外，条目里出现 `!` 否定模式时会额外打一行警告：dorny/paths-filter 在
`predicate-quantifier: some` 下「全量 + !」失效（实测记录见 `ci-heavy.yml` 的 docs_contract 段），
否定条目写进去等于没写，这里把它当可疑而非错误。

判据二：「门 × 真输入」全覆盖
----------------------------
只比两份定义是否一致，防不住「两侧一起漏」——2026-12-28 的评审阻断就是这种：
`gate_scripts` 收 `scripts/ci/**`，而 runtime SQL 门实跑的是
`scripts/dev/check-runtime-sql-contract.py`、migration 门实跑 `scripts/check-migrations.mjs` 等，
收窄后这些路径不在任何参与 `if` 的维度里，改 checker 不会触发 → 「把门禁改弱」可以静默合入。

所以第二条判据从 workflow 自己取事实，不另外维护一份名单：切出 `jobs:` 下的作业块，取其中
引用了 `gate_scripts` 且有 `if:` 的作业，扫它们 `steps` 里出现的 `scripts/*.py|sh|mjs|cjs|js|ts`
路径（注释行不计），逐条要求被本文件的 `gate_scripts` 条目覆盖。另外要求
`scripts/ci/**` 必须作为**整目录条目**存在：拆成逐条名单就等于回到「漏枚举就是漏检」。
新增门禁脚本只要写进某个门作业的 `steps`，这条判据就会替你把「过滤器没收」拦下来。

用法::

    python3 scripts/ci/check-workflow-filter-parity.py            # 打印两份定义 + 覆盖报告
    python3 scripts/ci/check-workflow-filter-parity.py --check    # 任一判据不过即 FAIL（退出码 1）
    python3 scripts/ci/check-workflow-filter-parity.py --selftest # 反证两条判据本身

退出码：0 通过 / 1 不一致（含覆盖漏点） / 2 读不到定义（解析失败也算 2——不能「解析不出来就当一致」）。
"""

from __future__ import annotations

import re
import sys
import tempfile


DEFAULT_FILTER = "gate_scripts"
DEFAULT_FILES = [
    ".github/workflows/ci.yml",
    ".github/workflows/ci-heavy.yml",
]


def filters_block(path: str) -> dict[str, list[str]]:
    """取 workflow 里第一处 `filters: |` 的块内容并解析成 {名称: [模式]}。"""
    with open(path, encoding="utf-8") as fh:
        lines = fh.read().splitlines()

    start = None
    for i, line in enumerate(lines):
        if re.match(r"^\s*filters:\s*\|", line):
            start = i + 1
            break
    if start is None:
        raise ValueError(f"{path}: 找不到 `filters: |` 块")

    base_indent = None
    body: list[str] = []
    for line in lines[start:]:
        if not line.strip():
            body.append("")
            continue
        indent = len(line) - len(line.lstrip())
        if base_indent is None:
            base_indent = indent
        if indent < base_indent:
            break
        body.append(line[base_indent:])

    # 不依赖 PyYAML：filters 块只有「<名称>:」+「- '<模式>'」两种行，手解足够，
    # 且出错时必须显式报错（退出码 2），不能退回「解析不出来就当一致」。
    out: dict[str, list[str]] = {}
    current: str | None = None
    for raw in body:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("- "):
            if current is None:
                raise ValueError(f"{path}: filters 块里出现孤立的列表项：{line}")
            item = line[2:].strip()
            if len(item) >= 2 and item[0] == item[-1] and item[0] in "'\"":
                item = item[1:-1]
            out[current].append(item)
            continue
        if line.endswith(":"):
            current = line[:-1].strip()
            out[current] = []
            continue
        raise ValueError(f"{path}: 无法解析的 filters 行：{line}")

    if not out:
        raise ValueError(f"{path}: filters 块为空")
    return out


def compare(files: list[str], name: str) -> tuple[bool, str]:
    """返回 (是否一致, 报告文本)。"""
    if len(files) < 2:
        return False, f"至少需要两份 workflow，收到 {len(files)} 份"
    seen: dict[str, dict[str, list[str]]] = {}
    for path in files:
        try:
            blocks = filters_block(path)
        except (OSError, ValueError) as exc:
            return False, f"解析失败：{exc}"
        if name not in blocks:
            return False, f"{path} 没有 `{name}` 过滤器"
        seen[path] = blocks

    ref_path = files[0]
    ref = sorted(seen[ref_path][name])
    report = [f"基准 {ref_path} 的 `{name}`（{len(ref)} 条）：", *[f"  {p}" for p in ref]]
    ok = True
    for path in files[1:]:
        cur = sorted(seen[path][name])
        report.append(f"对照 {path} 的 `{name}`（{len(cur)} 条）：")
        report.extend(f"  {p}" for p in cur)
        only_ref = [p for p in ref if p not in cur]
        only_cur = [p for p in cur if p not in ref]
        if only_ref or only_cur:
            ok = False
            for p in only_ref:
                report.append(f"  - 只在 {ref_path}：{p}")
            for p in only_cur:
                report.append(f"  - 只在 {path}：{p}")
    negatives = sorted({p for ps in seen.values() for p in ps[name] if p.startswith("!")})
    if negatives:
        report.append(
            "  ! 存在否定模式（dorny 在 predicate-quantifier: some 下『全量 + !』失效，"
            f"写进去等于没写）：{', '.join(negatives)}"
        )
    report.append(f"`{name}` 一致" if ok else f"`{name}` 不一致（两份必须逐条同步）")
    return ok, "\n".join(report)


def _strip_filters_block(text: str) -> str:
    """把 `filters: |` 块整段抹掉：那里写的是过滤器定义本身，不是门禁作业的 run 内容。"""
    out: list[str] = []
    in_block = False
    base = 0
    for line in text.splitlines():
        if not in_block and re.match(r"^\s*filters:\s*\|", line):
            in_block = True
            base = len(line) - len(line.lstrip())
            continue
        if in_block:
            if not line.strip():
                continue
            indent = len(line) - len(line.lstrip())
            if indent <= base:
                in_block = False
            else:
                continue
        out.append(line)
    return "\n".join(out)


def job_blocks(path: str) -> dict[str, str]:
    """按 `jobs:` 下 2 空格缩进的键切作业块（不依赖 PyYAML）。"""
    with open(path, encoding="utf-8") as fh:
        lines = fh.read().splitlines()

    start = None
    for i, line in enumerate(lines):
        if re.match(r"^jobs:\s*$", line):
            start = i + 1
            break
    if start is None:
        raise ValueError(f"{path}: 找不到 `jobs:` 顶层键")

    idx = [i for i in range(start, len(lines)) if re.match(r"^  [A-Za-z0-9_.\-]+:\s*$", lines[i])]
    if not idx:
        raise ValueError(f"{path}: `jobs:` 下没有任何作业")
    out: dict[str, str] = {}
    for k, i in enumerate(idx):
        end = idx[k + 1] if k + 1 < len(idx) else len(lines)
        out[lines[i].strip()[:-1]] = _strip_filters_block("\n".join(lines[i:end]))
    return out


# 门禁作业实跑的脚本：`python3 scripts/dev/x.py`、`bash scripts/migration/y.sh`、`node scripts/z.mjs`…
GATE_SCRIPT_RE = re.compile(r"scripts/[A-Za-z0-9_.\-/]+\.(?:py|sh|mjs|cjs|js|ts)")
WHOLE_DIR_ENTRY = "scripts/ci/**"


def glob_to_re(pat: str) -> str:
    """把 dorny 风格 glob 转成正则：`**` 跨目录，`*`/`?` 不跨 `/`。"""
    out = []
    i = 0
    while i < len(pat):
        if pat.startswith("**", i):
            out.append(".*")
            i += 2
        elif pat[i] == "*":
            out.append("[^/]*")
            i += 1
        elif pat[i] == "?":
            out.append("[^/]")
            i += 1
        else:
            out.append(re.escape(pat[i]))
            i += 1
    return "".join(out)


def gate_inputs(path: str) -> dict[str, list[str]]:
    """取「参与 gate_scripts 判定的作业」各自实跑的 scripts 路径。

    判据只看作业块里是否引用 `gate_scripts` 这一维——`changes` 作业只是产出该维度，
    它的 filters 块已被抹掉，不会把条目自己算成输入。
    """
    out: dict[str, list[str]] = {}
    for name, body in job_blocks(path).items():
        if "gate_scripts" not in body:
            continue
        if not re.search(r"^\s*if:", body, re.MULTILINE):
            # 没有 if 的作业 unconditional 跑，不需要这一维兜
            continue
        found = set()
        for line in body.splitlines():
            if line.strip().startswith("#"):
                continue
            found.update(GATE_SCRIPT_RE.findall(line))
        out[name] = sorted(found)
    return out


def coverage(files: list[str], name: str = DEFAULT_FILTER) -> tuple[bool, str]:
    """每个门禁作业实跑的 scripts 路径都必须被同名过滤器的条目覆盖。"""
    ok = True
    report: list[str] = []
    for path in files:
        try:
            pats = filters_block(path)[name]
            jobs = gate_inputs(path)
        except (OSError, ValueError) as exc:
            return False, f"解析失败：{exc}"
        if WHOLE_DIR_ENTRY not in pats:
            ok = False
            report.append(f"  - {path}: `{name}` 缺整目录条目 `{WHOLE_DIR_ENTRY}`（不许拆成名单）")
        regs = [re.compile("^" + glob_to_re(p) + "$") for p in pats if not p.startswith("!")]
        for job in sorted(jobs):
            missing = [f for f in jobs[job] if not any(r.match(f) for r in regs)]
            if missing:
                ok = False
                report.append(f"  - {path} / {job}: 实跑但过滤器不覆盖 -> {', '.join(missing)}")
        report.insert(0, f"{path}: {len(jobs)} 个门禁作业，实跑脚本 {sum(len(v) for v in jobs.values())} 处")
    report.append("门 × 真输入 全覆盖" if ok else "门 × 真输入 有漏点（改 checker 会静默不触发）")
    return ok, "\n".join(report)


def selftest() -> int:
    """反证判据：一致 / 只差一条 / 只差注释 / 缺过滤器 / 缺块，五种情形各一条。"""

    def wf(path: str, block: str) -> None:
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(
                "name: x\non: push\njobs:\n  changes:\n    steps:\n"
                "      - uses: dorny/paths-filter@v4\n        with:\n"
                "          filters: |\n"
                + block
            )

    cases = [
        (
            "两份逐条一致 -> 通过",
            True,
            "            gate_scripts:\n              - 'scripts/ci/**'\n              - '.github/workflows/**'\n",
            "            gate_scripts:\n              - 'scripts/ci/**'\n              - '.github/workflows/**'\n",
        ),
        (
            "只差一条 -> 不一致",
            False,
            "            gate_scripts:\n              - 'scripts/ci/**'\n              - '.github/workflows/**'\n",
            "            gate_scripts:\n              - 'scripts/ci/**'\n",
        ),
        (
            "只差注释 -> 仍一致（注释不参与比较）",
            True,
            "            gate_scripts:\n              # 说明\n              - 'scripts/ci/**'\n",
            "            gate_scripts:\n              - 'scripts/ci/**'\n              # 另一种说明\n",
        ),
        (
            "一侧缺该过滤器 -> 不一致",
            False,
            "            gate_scripts:\n              - 'scripts/ci/**'\n",
            "            docs:\n              - 'docs/**'\n",
        ),
    ]

    fails = 0
    for name, want_ok, a, b in cases:
        with tempfile.TemporaryDirectory() as tmp:
            pa, pb = f"{tmp}/a.yml", f"{tmp}/b.yml"
            wf(pa, a)
            wf(pb, b)
            got_ok, _ = compare([pa, pb], DEFAULT_FILTER)
        if got_ok == want_ok:
            print(f"  [ok]   {name}")
        else:
            fails += 1
            print(f"  [FAIL] {name}（want {'一致' if want_ok else '不一致'}）")

    # 解析失败必须退成「不一致」，不能默默当通过。
    with tempfile.TemporaryDirectory() as tmp:
        pc = f"{tmp}/c.yml"
        with open(pc, "w", encoding="utf-8") as fh:
            fh.write("name: x\non: push\n")
        got_ok, _ = compare([pc], DEFAULT_FILTER)
    if got_ok is False:
        print("  [ok]   缺 filters 块 -> 不一致（不当成通过）")
    else:
        fails += 1
        print("  [FAIL] 缺 filters 块却判一致")

    # 覆盖判据（门 × 真输入）三条反证：漏覆盖 / 覆盖 / 拆掉整目录条目。
    cov_cases = [
        (
            "门实跑 scripts/dev 但过滤器不覆盖 -> 不一致",
            False,
            "            gate_scripts:\n              - 'scripts/ci/**'\n",
            "  runtime-sql-contract-gate:\n    if: needs.changes.outputs.gate_scripts == 'true'\n"
            "    steps:\n      - run: python3 scripts/dev/check-runtime-sql-contract.py\n",
        ),
        (
            "门实跑 scripts/dev 且过滤器覆盖 -> 通过",
            True,
            "            gate_scripts:\n              - 'scripts/ci/**'\n"
            "              - 'scripts/dev/check-runtime-sql-contract.py'\n",
            "  runtime-sql-contract-gate:\n    if: needs.changes.outputs.gate_scripts == 'true'\n"
            "    steps:\n      - run: python3 scripts/dev/check-runtime-sql-contract.py\n",
        ),
        (
            "整目录条目被拆成名单 -> 不一致",
            False,
            "            gate_scripts:\n              - 'scripts/ci/check-a.py'\n",
            "  runtime-sql-contract-gate:\n    if: needs.changes.outputs.gate_scripts == 'true'\n"
            "    steps:\n      - run: python3 scripts/ci/check-a.py\n",
        ),
    ]
    for cname, want_ok, block, jobs_body in cov_cases:
        with tempfile.TemporaryDirectory() as tmp:
            pc = f"{tmp}/c.yml"
            with open(pc, "w", encoding="utf-8") as fh:
                fh.write(
                    "name: x\non: push\njobs:\n  changes:\n    steps:\n"
                    "      - uses: dorny/paths-filter@v4\n        with:\n"
                    "          filters: |\n" + block + jobs_body
                )
            got_ok, _ = coverage([pc])
        if got_ok == want_ok:
            print(f"  [ok]   {cname}")
        else:
            fails += 1
            print(f"  [FAIL] {cname}（want {'一致' if want_ok else '不一致'}）")
    # 汇总行必须带 SELFTEST 字样：Gate ST 的 run() 是双判据（退出码 + 输出命中
    # SELFTEST_MARK_RE），少了它这一条会被判成「疑似空转」；退出码也必须随断言结果变，
    # 否则断言不符时只打印 [FAIL] 而 rc=0，等于自证不能失败。
    total = len(cases) + 1 + len(cov_cases)
    print(f"[filter-parity] SELFTEST {'PASS' if fails == 0 else 'FAIL'}：{total} 例（不符 {fails} 例）")
    return 1 if fails else 0

def main(argv: list[str]) -> int:
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = {a for a in argv[1:] if a.startswith("--")}

    if "--selftest" in flags:
        return selftest()

    name = DEFAULT_FILTER
    files = args or DEFAULT_FILES
    ok, report = compare(files, name)
    print(report)
    cov_ok, cov_report = coverage(files, name)
    print(cov_report)
    if "--check" in flags:
        return 0 if (ok and cov_ok) else 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
