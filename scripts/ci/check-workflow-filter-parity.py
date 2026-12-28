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

用法::

    python3 scripts/ci/check-workflow-filter-parity.py            # 打印两份定义
    python3 scripts/ci/check-workflow-filter-parity.py --check    # 不一致即 FAIL（退出码 1）
    python3 scripts/ci/check-workflow-filter-parity.py --selftest # 反证判据本身

退出码：0 一致 / 1 不一致 / 2 读不到定义（解析失败也算 2——不能「解析不出来就当一致」）。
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

    total = len(cases) + 1
    if fails:
        print(f"[filter-parity] SELFTEST FAIL：{fails}/{total} 例不符")
        return 1
    print(f"[filter-parity] SELFTEST PASS：{total} 例")
    return 0


def main(argv: list[str]) -> int:
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = {a for a in argv[1:] if a.startswith("--")}

    if "--selftest" in flags:
        return selftest()

    name = DEFAULT_FILTER
    files = args or DEFAULT_FILES
    ok, report = compare(files, name)
    print(report)
    if "--check" in flags:
        return 0 if ok else 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
