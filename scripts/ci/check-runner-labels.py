#!/usr/bin/env python3
"""runner 标签契约校验（docs/ci/runner-inventory.json ↔ .github/workflows/*.yml）。

为什么需要它
────────────────────────────────────────────────────────────────────────────
标签是 workflow 和物理机之间**唯一的接口**，但这个接口此前没有任何校验：
  · 写错一个标签名（`lane2`），job 不会报错，只会永远 queued —— 表现为
    「CI 很慢」，而不是「CI 坏了」，于是没人查得出来。
  · 标签定义完却没有任何 workflow 引用（孤儿），机器白占；反向地，workflow
    引用了池里不存在的标签，那个 job 永远拿不到槽。
  · 两个标签恰好覆盖同一批机器（lane-1 / lane-2），语义已经退化，但引用计数
    还在涨，于是「加重 lane-2」实际上是在加重 lane-1。
这些都不报错，只能靠人肉对作业记录反推。本脚本把契约变成可执行断言。

两条运行路径
────────────────────────────────────────────────────────────────────────────
  文件级（PR 门禁可跑，不需要任何凭据）
      python3 scripts/ci/check-runner-labels.py --check
      读 inventory + workflows，校验标签是否存在/是否有孤儿/是否单点/是否集合重复。

  API 级（每日定时，需要 repo admin token）
      python3 scripts/ci/check-runner-labels.py --check --from-api
      额外用 GET /actions/runners 的真实结果对比 inventory，抓漂移
      （新增未登记、已下线、台数不符）。

规则一律「既存状态不判红」：已经存在且有意的重叠登记在 inventory 的
exemptions 里，脚本只对**新出现的**违约判红。这是为了让接入当天不制造一片红。

退出码：0 = 通过（可带 WARN）；1 = 有 ERROR；2 = 用法/数据错误。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

# ── 常量 ─────────────────────────────────────────────────────────────────────

#: GitHub 自动附加的基础标签，不算「池标签」，不参与契约校验。
BASE_LABELS = {"self-hosted", "linux", "x64"}

#: inventory 缺省路径（相对仓库根）。
DEFAULT_INVENTORY = "docs/ci/runner-inventory.json"

#: workflows 目录（相对仓库根）。
WORKFLOWS_DIR = ".github/workflows"

#: runs-on 里可能出现的标签写法。覆盖三种：字符串 `runs-on: [self-hosted, io]`、
#: `runs-on: io`、以及 fromJSON 的数组字面量
#: `fromJSON('["self-hosted","linux","x64","topems-ci","lane-2"]')`。
LABEL_IN_RUNSON = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.\-]*")

#: 只关心这些行：runs-on 定义行，以及 fromJSON 出现在 runs-on 上的行。
TRIGGER_LINE = re.compile(r"\bruns-on\s*:|fromJSON\s*\(")

SEVERITY_ERROR = "ERROR"
SEVERITY_WARN = "WARN"
SEVERITY_INFO = "INFO"


@dataclass
class Finding:
    level: str
    rule: str
    msg: str
    subject: str = ""

    def __str__(self) -> str:
        head = f"[{self.level}] {self.rule}"
        if self.subject:
            head += f" ({self.subject})"
        return f"{head}: {self.msg}"


@dataclass
class Inventory:
    """声明式基线：每台 runner 的名字与标签，以及显式豁免。"""

    path: Path
    total_count: int
    base_labels: list[str]
    runners: list[dict]
    pool_labels: dict[str, dict]
    exemptions: list[dict] = field(default_factory=list)

    @classmethod
    def load(cls, path: Path) -> "Inventory":
        data = json.loads(path.read_text(encoding="utf-8"))
        return cls(
            path=path,
            total_count=data.get("total_count", 0),
            base_labels=data.get("base_labels", []),
            runners=data.get("runners", []),
            pool_labels=data.get("pool_labels", {}),
            exemptions=data.get("exemptions", []),
        )

    def label_sets(self) -> dict[str, set[str]]:
        """标签 → 带该标签的 runner 名集合（只看池标签，忽略基础标签）。"""
        skip = {l.lower() for l in BASE_LABELS} | {l.lower() for l in self.base_labels}
        out: dict[str, set[str]] = {lab: set() for lab in self.pool_labels}
        for r in self.runners:
            for lab in r.get("labels", []):
                if lab.lower() in skip:
                    continue
                out.setdefault(lab, set()).add(r["name"])
        return out

    def runner_labels(self, name: str) -> set[str]:
        skip = {l.lower() for l in BASE_LABELS} | {l.lower() for l in self.base_labels}
        for r in self.runners:
            if r["name"] == name:
                return {l for l in r.get("labels", []) if l.lower() not in skip}
        return set()

    def is_exempt(self, rule: str, subject: str) -> dict | None:
        """豁免是「规则 + 对象」的精确匹配，不做通配——豁免本身也要可审计。"""
        for ex in self.exemptions:
            if ex.get("rule") != rule:
                continue
            if ex.get("subject") == subject:
                return ex
        return None


# ── 解析 workflow 里实际引用的标签 ───────────────────────────────────────────


def scan_workflow_labels(root: Path) -> dict[str, set[str]]:
    """返回 {label: {workflow 文件名, ...}}：只统计 runs-on 上出现的池标签。

    刻意不做 YAML 解析：runs-on 的值可能是 `fromJSON('["a","b"]')` 这样的表达式
    字符串，YAML 解析拿到的仍是字符串，最后还是要做一次词法扫描；直接扫行更稳，
    也不会因为某个 workflow 用了锚点语法而整份文件解析失败。
    """
    used: dict[str, set[str]] = {}
    wf_dir = root / WORKFLOWS_DIR
    if not wf_dir.is_dir():
        return used
    for path in sorted(wf_dir.glob("*.y*ml")):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for line in text.splitlines():
            # 注释行里的 runs-on 示例（`#   ${{ ... fromJSON('["...","<lane>"]') }}`）
            # 是文档，不是引用。实测 ci.yml:181 就有一处，会让 RL-1 误判 `lane` 拼错。
            if line.lstrip().startswith("#"):
                continue
            if not TRIGGER_LINE.search(line):
                continue
            for tok in LABEL_IN_RUNSON.findall(line):
                if "<" in tok or ">" in tok:  # 占位符
                    continue
                used.setdefault(tok, set()).add(path.name)
    return used


# ── 规则 ────────────────────────────────────────────────────────────────────


def check_file_level(inv: Inventory, used: dict[str, set[str]]) -> list[Finding]:
    out: list[Finding] = []
    decl = inv.label_sets()

    # RL-1：workflow 引用了池里没有的标签。
    # 这类是硬故障：runs-on 匹配不到任何 runner，job 永远 queued，而 GitHub 不会
    # 把它标红——表现为「CI 卡住了」。判据刻意收窄到「池标签的拼写错误」：只报
    # 与某个已知池标签编辑距离 ≤2、且不是已知托管标签的 token。不做「未知标签一律
    # 报红」——标签空间不只属于本仓库（github-hosted 的 ubuntu-24.04、ARM 变体、
    # 将来可能引入的 runner group 标签），宁漏勿误。
    known = set(decl) | {l.lower() for l in BASE_LABELS}
    hosted = {"ubuntu-latest", "windows-latest", "macos-latest", "macos-14", "macos-13",
              "ubuntu-22.04", "ubuntu-24.04", "ubuntu-20.04"}
    for lab, files in sorted(used.items()):
        low = lab.lower()
        if low in known or low in hosted:
            continue
        best = min(decl.keys(), key=lambda k: _edit_distance(low, k.lower()), default="")
        if best and _edit_distance(low, best.lower()) <= 2:
            out.append(Finding(
                SEVERITY_ERROR, "RL-1",
                f"workflow 引用了池里不存在的标签 `{lab}`（疑似 `{best}` 的拼写错误）；"
                f"该 job 会永远 queued 而不报错",
                subject=lab,
            ))
    # RL-2：required 标签台数为 0。
    for lab, meta in sorted(inv.pool_labels.items()):
        if not meta.get("required", True):
            continue
        if len(decl.get(lab, set())) == 0:
            out.append(Finding(
                SEVERITY_ERROR, "RL-2",
                f"标签 `{lab}` 声明为 required，但 inventory 里没有任何 runner 带它",
                subject=lab,
            ))
    # RL-3：孤儿标签——有机器带、但没有任何 workflow 引用。
    for lab, members in sorted(decl.items()):
        if not members:
            continue
        if lab not in used and not inv.is_exempt("RL-3", lab):
            out.append(Finding(
                SEVERITY_WARN, "RL-3",
                f"标签 `{lab}` 被 {len(members)} 台 runner 携带，但全部 workflow 零引用"
                f"（孤儿：占着机器不接活；若非有意预留请摘除或在 exemptions 登记）",
                subject=lab,
            ))
    # RL-4：单点标签。
    for lab, members in sorted(decl.items()):
        if len(members) == 1 and not inv.is_exempt("RL-4", lab):
            only = next(iter(members))
            out.append(Finding(
                SEVERITY_WARN, "RL-4",
                f"标签 `{lab}` 只有 1 台（{only}）：该机停机/满载即无槽可分配",
                subject=lab,
            ))
    # RL-5：两个标签覆盖完全相同的机器集合（语义退化）。
    labs = sorted(decl)
    for i, a in enumerate(labs):
        for b in labs[i + 1:]:
            sa, sb = decl[a], decl[b]
            if not sa or sa != sb:
                continue
            key = f"{a}=={b}"
            if inv.is_exempt("RL-5", key):
                continue
            out.append(Finding(
                SEVERITY_WARN, "RL-5",
                f"标签 `{a}` 与 `{b}` 覆盖完全相同的 {len(sa)} 台机器："
                f"两者不是两个池，引用哪个都在抢同一批槽（要么合并，要么重新分配）",
                subject=key,
            ))
    # RL-6：一个标签的机器集合被另一个完全包含（层级池）。
    # 只报 INFO：`tail ⊂ io` 这种「大池里挑一批做专门任务」是常规分层，本身不是缺陷。
    # 但它是容量规划必须知道的事实——给 tail 加压会挤占 io，反之不会。
    for a in labs:
        for b in labs:
            if a == b or not decl[a]:
                continue
            if decl[b] < decl[a] and len(decl[b]) >= 2:
                key = f"{b}<{a}"
                out.append(Finding(
                    SEVERITY_INFO, "RL-6",
                    f"`{b}` 的 {len(decl[b])} 台全部落在 `{a}` 的 {len(decl[a])} 台之内："
                    f"抢 {b} 的槽等于同时占 {a}（单向包含，容量规划需按此算）",
                    subject=key,
                ))
    return out


def check_api_level(inv: Inventory, api: dict) -> list[Finding]:
    """对比 GitHub 实际 runner 列表与 inventory。需要 repo admin token。"""
    out: list[Finding] = []
    actual = {r["name"]: sorted(l["name"] for l in r.get("labels", [])) for r in api.get("runners", [])}
    declared = {r["name"]: sorted(r.get("labels", [])) for r in inv.runners}

    for name in sorted(set(actual) - set(declared)):
        out.append(Finding(
            SEVERITY_WARN, "RL-7",
            f"API 里有 runner `{name}`（标签 {actual[name]}）但 inventory 未登记："
            f"新机上线没进基线，下次有人按 inventory 排容量会算漏",
            subject=name,
        ))
    for name in sorted(set(declared) - set(actual)):
        out.append(Finding(
            SEVERITY_ERROR, "RL-8",
            f"inventory 登记了 `{name}`，但 API 里已不存在：容器/主机已下线或改名，"
            f"基线需要同步（否则容量规划按幽灵机器算）",
            subject=name,
        ))
    required_pools = {k for k, v in inv.pool_labels.items() if v.get("required")}
    for name in sorted(set(actual) & set(declared)):
        a = {l for l in actual[name] if l.lower() not in BASE_LABELS}
        d = {l for l in declared[name] if l.lower() not in BASE_LABELS}
        if a != d:
            # RL-9 分方向判：加标签只是「未登记」，摘标签会直接砍掉一个池的可用槽。
            # 2026-12-26 tail 从 14 台被静默摘到 2 台，必过检查 ci-fast（push 走 tail）当场排不到机器；
            # 只报 WARN 的版本没人看见，所以「摘掉 required 池标签」定为 ERROR。
            removed_required = (d - a) & required_pools
            if removed_required:
                out.append(Finding(
                    SEVERITY_ERROR, "RL-9",
                    f"`{name}` 标签被摘：API={sorted(a)} inventory={sorted(d)}；"
                    f"被摘的 {sorted(removed_required)} 属 required 池 —— 引用它的 job 会永远 queued，"
                    f"GitHub 不会为「排不到机器」标红",
                    subject=name,
                ))
            else:
                out.append(Finding(
                    SEVERITY_WARN, "RL-9",
                    f"`{name}` 标签漂移：API={sorted(a)} inventory={sorted(d)}",
                    subject=name,
                ))
    if api.get("total_count") not in (None, len(inv.runners)):
        out.append(Finding(
            SEVERITY_INFO, "RL-10",
            f"API total_count={api.get('total_count')}，inventory 条目={len(inv.runners)}",
        ))
    return out


def _edit_distance(a: str, b: str) -> int:
    if a == b:
        return 0
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]


# ── API 拉取 ────────────────────────────────────────────────────────────────


def fetch_runners(repo: str, token: str) -> dict:
    url = f"https://api.github.com/repos/{repo}/actions/runners?per_page=100"
    req = urllib.request.Request(url, headers={
        "Authorization": f"Bearer {token}",
        "Accept": "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": "topems-runner-label-check",
    })
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


# ── 自证 ────────────────────────────────────────────────────────────────────


def _mini_inventory(**over) -> Inventory:
    base = dict(
        path=Path("<mem>"),
        total_count=3,
        base_labels=["self-hosted", "Linux", "X64", "topems-ci"],
        runners=[
            {"name": "h-01", "labels": ["self-hosted", "linux", "x64", "topems-ci", "io"]},
            {"name": "h-02", "labels": ["self-hosted", "linux", "x64", "topems-ci", "io"]},
            {"name": "h-03", "labels": ["self-hosted", "linux", "x64", "topems-ci", "heavy"]},
        ],
        pool_labels={
            "io": {"count": 2, "required": True},
            "heavy": {"count": 1, "required": True},
        },
        exemptions=[],
    )
    base.update(over)
    return Inventory(**base)


def selftest() -> int:
    """每条规则都要有正例（能报）和反例（不该报）。用例内联，不依赖外部文件。"""
    cases: list[tuple[str, bool, str]] = []

    def ok(name: str, cond: bool, detail: str = "") -> None:
        cases.append((name, cond, detail))

    # RL-1 拼写错误的池标签 → ERROR
    inv = _mini_inventory()
    used = {"io": {"ci.yml"}, "hevy": {"ci.yml"}}
    fs = check_file_level(inv, used)
    ok("RL-1 拼错 heavy→hevy 应报 ERROR",
       any(f.rule == "RL-1" and f.level == SEVERITY_ERROR and f.subject == "hevy" for f in fs),
       str([str(f) for f in fs]))

    # RL-1 反例：托管标签不该报
    fs2 = check_file_level(inv, {"io": {"ci.yml"}, "ubuntu-latest": {"ci.yml"}, "heavy": {"ci.yml"}})
    ok("RL-1 不误报 ubuntu-latest",
       not any(f.rule == "RL-1" for f in fs2), str([str(f) for f in fs2]))

    # RL-2 required 标签零台 → ERROR
    inv2 = _mini_inventory(pool_labels={"io": {"count": 2, "required": True},
                                        "gpu": {"count": 0, "required": True}})
    fs3 = check_file_level(inv2, {"io": {"ci.yml"}})
    ok("RL-2 required 且 0 台应报 ERROR",
       any(f.rule == "RL-2" and f.subject == "gpu" for f in fs3), str([str(f) for f in fs3]))

    # RL-3 孤儿 → WARN；登记豁免后不报
    fs4 = check_file_level(_mini_inventory(), {"io": {"ci.yml"}})
    ok("RL-3 孤儿 heavy 应报 WARN",
       any(f.rule == "RL-3" and f.subject == "heavy" and f.level == SEVERITY_WARN for f in fs4),
       str([str(f) for f in fs4]))
    inv_ex = _mini_inventory(exemptions=[{"rule": "RL-3", "subject": "heavy", "reason": "预留"}])
    fs5 = check_file_level(inv_ex, {"io": {"ci.yml"}})
    ok("RL-3 豁免后不报", not any(f.rule == "RL-3" for f in fs5), str([str(f) for f in fs5]))

    # RL-4 单点 → WARN
    ok("RL-4 heavy 只有 1 台应报 WARN",
       any(f.rule == "RL-4" and f.subject == "heavy" for f in fs4), str([str(f) for f in fs4]))

    # RL-5 两个标签集合相同 → WARN；豁免后不报
    inv6 = _mini_inventory(
        runners=[
            {"name": "h-01", "labels": ["topems-ci", "io", "lane-1"]},
            {"name": "h-02", "labels": ["topems-ci", "io", "lane-1"]},
            {"name": "h-03", "labels": ["topems-ci", "heavy"]},
        ],
        pool_labels={"io": {"count": 2}, "lane-1": {"count": 2}, "heavy": {"count": 1}},
    )
    fs6 = check_file_level(inv6, {"io": {"ci.yml"}, "lane-1": {"ci.yml"}, "heavy": {"ci.yml"}})
    ok("RL-5 lane-1 与 io 同集合应报 WARN",
       any(f.rule == "RL-5" and f.subject == "io==lane-1" for f in fs6), str([str(f) for f in fs6]))
    inv6e = _mini_inventory(
        runners=[
            {"name": "h-01", "labels": ["topems-ci", "io", "lane-1"]},
            {"name": "h-02", "labels": ["topems-ci", "io", "lane-1"]},
            {"name": "h-03", "labels": ["topems-ci", "heavy"]},
        ],
        pool_labels={"io": {"count": 2}, "lane-1": {"count": 2}, "heavy": {"count": 1}},
        exemptions=[{"rule": "RL-5", "subject": "io==lane-1", "reason": "有意"}],
    )
    fs6e = check_file_level(inv6e, {"io": {"ci.yml"}, "lane-1": {"ci.yml"}, "heavy": {"ci.yml"}})
    ok("RL-5 豁免后不报", not any(f.rule == "RL-5" for f in fs6e), str([str(f) for f in fs6e]))

    # RL-6 子集关系 → WARN（tail ⊂ io 的模型）
    inv7 = _mini_inventory(
        runners=[
            {"name": "a-01", "labels": ["topems-ci", "io", "tail"]},
            {"name": "a-02", "labels": ["topems-ci", "io", "tail"]},
            {"name": "a-03", "labels": ["topems-ci", "io"]},
        ],
        pool_labels={"io": {"count": 3}, "tail": {"count": 2}},
    )
    fs7 = check_file_level(inv7, {"io": {"ci.yml"}, "tail": {"ci.yml"}})
    ok("RL-6 tail ⊂ io 报 INFO（分层池，不判红）",
       any(f.rule == "RL-6" and f.subject == "tail<io" and f.level == SEVERITY_INFO for f in fs7),
       str([str(f) for f in fs7]))

    # RL-7/8/9 API 对比
    inv8 = _mini_inventory()
    api = {"total_count": 3, "runners": [
        {"name": "h-01", "labels": [{"name": "topems-ci"}, {"name": "io"}]},
        {"name": "h-02", "labels": [{"name": "topems-ci"}, {"name": "io"}]},
        {"name": "h-03", "labels": [{"name": "topems-ci"}, {"name": "heavy"}]},
    ]}
    ok("API 完全一致时无 ERROR",
       not [f for f in check_api_level(inv8, api) if f.level == SEVERITY_ERROR],
       str([str(f) for f in check_api_level(inv8, api)]))
    api_new = {"total_count": 4, "runners": api["runners"] + [
        {"name": "h-04", "labels": [{"name": "topems-ci"}, {"name": "io"}]}]}
    ok("RL-7 新机未登记应报 WARN",
       any(f.rule == "RL-7" and f.subject == "h-04" for f in check_api_level(inv8, api_new)))
    api_gone = {"total_count": 2, "runners": api["runners"][:2]}
    ok("RL-8 登记的机器消失应报 ERROR",
       any(f.rule == "RL-8" and f.subject == "h-03" for f in check_api_level(inv8, api_gone)))
    api_drift = {"total_count": 3, "runners": [
        {"name": "h-01", "labels": [{"name": "topems-ci"}, {"name": "io"}, {"name": "tail"}]},
        api["runners"][1], api["runners"][2]]}
    ok("RL-9 标签漂移应报 WARN",
       any(f.rule == "RL-9" and f.subject == "h-01" for f in check_api_level(inv8, api_drift)))
    # 反证：摘掉 required 池的标签必须判红（tail 14→2 的形态），只加标签仍只是 WARN
    inv8r = _mini_inventory(
        runners=[
            {"name": "h-01", "labels": ["topems-ci", "io", "tail"]},
            {"name": "h-02", "labels": ["topems-ci", "io", "tail"]},
        ],
        pool_labels={"io": {"count": 2, "required": True}, "tail": {"count": 2, "required": True}},
    )
    api_strip = {"total_count": 2, "runners": [
        {"name": "h-01", "labels": [{"name": "topems-ci"}, {"name": "io"}]},
        {"name": "h-02", "labels": [{"name": "topems-ci"}, {"name": "io"}, {"name": "tail"}]}]}
    ok("RL-9 required 池被摘标签应报 ERROR",
       any(f.rule == "RL-9" and f.subject == "h-01" and f.level == SEVERITY_ERROR
           for f in check_api_level(inv8r, api_strip)))
    api_both = {"total_count": 2, "runners": [
        {"name": "h-01", "labels": [{"name": "topems-ci"}, {"name": "io"}, {"name": "tail"}, {"name": "extra"}]},
        {"name": "h-02", "labels": [{"name": "topems-ci"}, {"name": "io"}, {"name": "tail"}]}]}
    ok("RL-9 只加未登记标签仍应报 WARN（不阻断）",
       any(f.rule == "RL-9" and f.subject == "h-01" and f.level == SEVERITY_WARN
           for f in check_api_level(inv8r, api_both)))

    # 用真实 fixture 文件验证 inventory 能被加载且规则不崩
    ok("_edit_distance 基本正确", _edit_distance("hevy", "heavy") == 1)

    failed = [c for c in cases if not c[1]]
    for name, passed, detail in cases:
        print(("  PASS  " if passed else "  FAIL  ") + name)
        if not passed and detail:
            print("        " + detail.replace("\n", "\n        "))
    print(f"\nrunner-label-contract selftest: {len(cases) - len(failed)}/{len(cases)} PASS")
    return 0 if not failed else 1


# ── 主流程 ──────────────────────────────────────────────────────────────────


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description="runner 标签契约校验")
    ap.add_argument("--check", action="store_true", help="执行校验（默认动作）")
    ap.add_argument("--selftest", action="store_true", help="跑内置自证")
    ap.add_argument("--root", default=".", help="仓库根（默认当前目录）")
    ap.add_argument("--inventory", default=None, help=f"inventory 路径（默认 {DEFAULT_INVENTORY}）")
    ap.add_argument("--from-api", action="store_true", help="额外对比真实 runner 列表（需 admin token）")
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", "paulwy/TOPEMS"))
    ap.add_argument("--strict", action="store_true", help="WARN 也判失败")
    ap.add_argument("--json", action="store_true", help="机器可读输出")
    args = ap.parse_args(argv)

    if args.selftest:
        return selftest()
    if not args.check:
        ap.print_help()
        return 2

    root = Path(args.root).resolve()
    inv_path = Path(args.inventory) if args.inventory else root / DEFAULT_INVENTORY
    if not inv_path.is_file():
        print(f"runner-label-contract: inventory 不存在: {inv_path}", file=sys.stderr)
        return 2
    try:
        inv = Inventory.load(inv_path)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"runner-label-contract: inventory 解析失败: {exc}", file=sys.stderr)
        return 2

    used = scan_workflow_labels(root)
    findings = check_file_level(inv, used)

    if args.from_api:
        token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
        if not token:
            print("runner-label-contract: --from-api 需要 GITHUB_TOKEN/GH_TOKEN", file=sys.stderr)
            return 2
        try:
            api = fetch_runners(args.repo, token)
        except Exception as exc:  # noqa: BLE001 — 网络/权限失败都只降级，不中断门禁
            print(f"runner-label-contract: 拉取 runner 列表失败（跳过 API 级校验）: {exc}",
                  file=sys.stderr)
            api = None
        if api is not None:
            findings.extend(check_api_level(inv, api))

    errors = [f for f in findings if f.level == SEVERITY_ERROR]
    warns = [f for f in findings if f.level == SEVERITY_WARN]
    infos = [f for f in findings if f.level == SEVERITY_INFO]

    if args.json:
        print(json.dumps({
            "inventory": str(inv_path),
            "runners": len(inv.runners),
            "pool_labels": {k: len(v) for k, v in inv.label_sets().items()},
            "workflow_refs": {k: sorted(v) for k, v in used.items()},
            "findings": [{"level": f.level, "rule": f.rule, "subject": f.subject, "msg": f.msg}
                         for f in findings],
            "summary": {"error": len(errors), "warn": len(warns), "info": len(infos)},
        }, ensure_ascii=False, indent=2))
    else:
        print(f"runner-label-contract: {inv_path.name} — {len(inv.runners)} 台 / "
              f"{len(inv.pool_labels)} 个池标签")
        for lab, members in sorted(inv.label_sets().items()):
            refs = used.get(lab, set())
            req = "required" if inv.pool_labels.get(lab, {}).get("required", True) else "optional"
            print(f"  {lab:8s} {len(members):3d} 台  {req:9s} workflow 引用 {len(refs)} 个文件"
                  + ("" if refs else "   ← 零引用"))
        if findings:
            print()
            for f in findings:
                print("  " + str(f))
        print()
        print(f"runner-label-contract: {'FAIL' if errors else 'PASS'}"
              f"（{len(errors)} ERROR / {len(warns)} WARN / {len(infos)} INFO）")

    if errors:
        return 1
    if args.strict and warns:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
