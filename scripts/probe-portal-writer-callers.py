#!/usr/bin/env python3
"""用编译器定论 portal 内存态模块的写入链路（C2 收尾证据）。

问题
----
`--writers` 文本启发式已被证伪：`from_str`/`as_str` 这类通用名在十几个模块里同名，
通配导入让「文件 import 了该模块 + 出现同名调用」极易成立，第一版把 25 个模块里
17 个误判成「有内部数据源」。要定论只能问编译器。

做法
----
1. 在 17 个内存态模块里找出「写 store 的 pub fn」：函数体同时含锁获取
   （`.lock()` / `.write()` / `.get_mut(`）与变更操作（`.push(` `.insert(` …）；
2. 给这些函数临时加 `#[deprecated(note = "writer-probe")]`，跑一次
   `cargo check -p topems-portal --all-targets`——每个**真实调用点**都会产生一条
   deprecation 警告（对 pub 项、跨模块、跨 crate 都生效），文本误判在这里不存在；
3. 解析警告的 `文件:行`，按「是否落在该模块自己的文件里」分成自循环 / 外部；
4. 还原所有被改动的源文件（原文先备份在内存，结束时写回，不做 git 操作）。

安全
----
- 只改工作区文件，不 git add / commit；结束必定写回原文（try/finally）。
- 若 cargo check 失败，仍然还原，并把编译错误原文带出来。

用法
----
  python3 scripts/probe-portal-writer-callers.py              # 全量 17 模块
  python3 scripts/probe-portal-writer-callers.py --json       # 机器可读
  python3 scripts/probe-portal-writer-callers.py --only ai_ops,deep_federation
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODS_DIR = ROOT / "svc/portal/src/modules"

MEMORY_MODULES = [
    "adaptive_execution",
    "ai_ops",
    "deep_federation",
    "deployment_manager",
    "edge_computing",
    "gateway_monitoring",
    "gateway_security",
    "intelligent_gateway",
    "orchestration",
    "persisted_query",
    "query_optimizer",
    "realtime_processing",
    "schema_versioning",
    "security_v1",
    "streaming_processing",
    "subscription_manager",
    "version_control",
]

LOCK_PAT = re.compile(r"\.lock\(\)|\.write\(\)|\.get_mut\(")
WRITE_PAT = re.compile(
    r"\.push\(|\.insert\(|\.extend\(|\.truncate\(|\.retain\(|\.remove\(|\.clear\("
    r"|\.append\(|\.entry\(|\.drain\(|\.sort\w*\(|\*?\w+\s*\+=|\*?\w+\s*-="
)
FN_PAT = re.compile(r"^(?P<indent>[ \t]*)pub (?:async )?fn (?P<name>\w+)", re.MULTILINE)
ITEM_PAT = re.compile(
    r"^(?P<indent>[ \t]*)pub (?P<kw>struct|enum|trait|const|static|type|union) (?P<name>\w+)",
    re.MULTILINE,
)
MARK = '#[deprecated(note = "writer-probe")]'


def module_files(mod: str) -> list[Path]:
    single = MODS_DIR / f"{mod}.rs"
    if single.is_file():
        return [single]
    d = MODS_DIR / mod
    if d.is_dir():
        return sorted(p for p in d.rglob("*.rs"))
    return []


def skip_string(text: str, i: int) -> int:
    """i 指向开引号，返回字符串结束后的下标。"""
    # raw string: r"..." / r#"..."# / br#"..."#
    m = re.search(r'(?:b?r)(#*)"', text[max(0, i - 8) : i + 2])
    if text[i] == "r" or (text[i] == "b" and text[i + 1 : i + 2] == "r"):
        pass
    if text.startswith('r"', i) or text.startswith('r#"', i) or re.match(r'r#+"', text[i:]):
        mm = re.match(r'b?r(#+)"', text[i:])
        if mm:
            hashes = mm.group(1)
            close = '"' + hashes
            end = text.find(close, i + mm.end())
            return len(text) if end < 0 else end + len(close)
    j = i + 1
    n = len(text)
    while j < n:
        c = text[j]
        if c == "\\":
            j += 2
            continue
        if c == '"':
            return j + 1
        j += 1
    return n


def find_body(text: str, sig_start: int) -> tuple[int, int] | None:
    """从函数签名起点找函数体区间 [open_brace, close_brace]。"""
    n = len(text)
    i = sig_start
    # 跳过签名，直到遇到第一个 '{'（字符串/字符字面量不在签名里出现）
    while i < n and text[i] != "{":
        if text[i] == ";":
            return None  # trait 声明，无体
        i += 1
    if i >= n:
        return None
    depth = 0
    j = i
    while j < n:
        c = text[j]
        if c == '"':
            j = skip_string(text, j)
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return (i, j + 1)
        j += 1
    return None


def is_writer(body: str) -> bool:
    return bool(LOCK_PAT.search(body)) and bool(WRITE_PAT.search(body))


def collect_writers(path: Path, all_pub: bool = False, all_items: bool = False) -> list[dict]:
    text = path.read_text(encoding="utf-8")
    out = []
    for m in FN_PAT.finditer(text):
        span = find_body(text, m.end())
        if not span:
            continue
        body = text[span[0] : span[1]]
        if all_pub or all_items or is_writer(body):
            out.append(
                {
                    "name": m.group("name"),
                    "offset": m.start(),
                    "line": text.count("\n", 0, m.start()) + 1,
                }
            )
    if all_items:
        for m in ITEM_PAT.finditer(text):
            out.append(
                {
                    "name": m.group("name"),
                    "offset": m.start(),
                    "line": text.count("\n", 0, m.start()) + 1,
                }
            )
    return out


def instrument(files: dict[Path, str], writers: dict[str, list[dict]]) -> dict[Path, str]:
    """返回改了属性的新文本（按文件聚合，从后往前插入避免偏移）。"""
    out = {}
    by_file: dict[Path, list[int]] = {}
    for mod, ws in writers.items():
        for w in ws:
            by_file.setdefault(Path(w["file"]), []).append(w["offset"])
    for path, origin in files.items():
        offsets = sorted(set(by_file.get(path, [])), reverse=True)
        text = origin
        for off in offsets:
            # 行首缩进对齐（属性与 fn 同缩进）
            line_start = text.rfind("\n", 0, off) + 1
            indent = text[line_start:off]
            text = text[:line_start] + indent + MARK + "\n" + text[line_start:]
        out[path] = text
    return out


WARN_PAT = re.compile(r"^(?P<path>[^\s].*?\.rs):(?P<line>\d+):(?P<col>\d+): warning: use of deprecated")
FUNC_PAT = re.compile(r"use of deprecated (?:associated )?(?:function|method|struct|constant) `(?P<f>[^`]+)`")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--only", default="")
    ap.add_argument(
        "--all-pub",
        action="store_true",
        help="标注模块内全部 pub fn（不限于写 store 的），用来找『模块被外部用到的全部符号』",
    )
    ap.add_argument(
        "--all-items",
        action="store_true",
        help="连 pub struct/enum/trait/const/static/type 一起标（查 glob 导入实际用到的符号）",
    )
    args = ap.parse_args()

    mods = MEMORY_MODULES
    if args.only:
        wanted = {s.strip() for s in args.only.split(",") if s.strip()}
        mods = [m for m in MEMORY_MODULES if m in wanted]
        if not mods:
            print(f"[probe] 未知模块：{args.only}", file=sys.stderr)
            return 2

    # 1) 发现写函数
    writers: dict[str, list[dict]] = {}
    files: dict[Path, str] = {}
    for mod in mods:
        ws = []
        for f in module_files(mod):
            files[f] = f.read_text(encoding="utf-8")
            for w in collect_writers(f, all_pub=args.all_pub, all_items=args.all_items):
                w["module"] = mod
                w["file"] = str(f)
                ws.append(w)
        writers[mod] = ws

    total_writers = sum(len(v) for v in writers.values())
    print(f"[probe] 模块 {len(mods)} 个，写 store 的 pub fn {total_writers} 个", file=sys.stderr)

    # 2) 打标记（try/finally 保证还原）
    instrumented = instrument(files, writers)
    changed = {p: t for p, t in instrumented.items() if t != files[p]}
    try:
        for p, t in changed.items():
            p.write_text(t, encoding="utf-8")
        proc = subprocess.run(
            [
                "cargo",
                "check",
                "-p",
                "topems-portal",
                "--all-targets",
                "--message-format=short",
            ],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
        )
    finally:
        for p, t in files.items():
            p.write_text(t, encoding="utf-8")

    out_text = (proc.stdout or "") + (proc.stderr or "")
    compile_ok = proc.returncode == 0

    # 3) 解析调用点
    calls: list[dict] = []
    for line in out_text.splitlines():
        m = WARN_PAT.match(line.strip())
        if not m:
            continue
        fm = FUNC_PAT.search(line)
        calls.append(
            {
                "path": m.group("path"),
                "line": int(m.group("line")),
                "func": fm.group("f") if fm else "",
            }
        )

    # 4) 归类：每个写函数的外部调用点
    mem_files = {
        str(p.resolve()) for m in MEMORY_MODULES for p in module_files(m)
    }

    def classify(path: str) -> str:
        name = Path(path).name
        if name.startswith("graphql_"):
            return "graphql"
        if name in {"embedded.rs", "main.rs"}:
            return "router"
        if str(Path(path).resolve()) in mem_files:
            return "peer"
        return "other"

    report = []
    for mod in mods:
        own = {str(f) for f in module_files(mod)}
        own_resolved = {str(Path(p).resolve()) for p in own}
        rows = []
        for w in writers[mod]:
            # deprecated 消息里的名字是 `mod::Type::fn` 或 `Type::fn`，取末段比对
            # 必须按「模块全路径 + 函数名」双条件匹配：只比末段会被同名方法污染
            # （十几个模块都有 as_str / from_str / new，只比名字会把 peer 的调用点算到本模块头上）
            prefix = f"modules::{mod}::"
            hits = [
                c
                for c in calls
                if prefix in c["func"] and c["func"].split("::")[-1] == w["name"]
            ]
            seen = set()
            outside = []
            for c in hits:
                key = (c["path"], c["line"])
                if key in seen:
                    continue
                seen.add(key)
                if c["path"] in own or str(Path(c["path"]).resolve()) in own_resolved:
                    continue
                outside.append(
                    {"path": c["path"], "line": c["line"], "class": classify(c["path"])}
                )
            rows.append(
                {
                    "fn": w["name"],
                    "line": w["line"],
                    "calls": len(hits),
                    "outside": outside,
                }
            )
        ext = [r for r in rows if r["outside"]]
        classes = {o["class"] for r in ext for o in r["outside"]}
        if "graphql" in classes or "router" in classes:
            verdict = "live-entry"
        elif "peer" in classes:
            verdict = "peer-only"
        elif classes:
            verdict = "other-only"
        else:
            verdict = "dead"
        report.append(
            {
                "module": mod,
                "writers": len(rows),
                "self_only": len(rows) - len(ext),
                "external": sum(len(r["outside"]) for r in ext),
                "classes": sorted(classes),
                "rows": rows,
                "verdict": verdict,
            }
        )

    if args.json:
        print(
            json.dumps(
                {
                    "compile_ok": compile_ok,
                    "modules": report,
                    "raw_warnings": calls,
                    "tail": out_text.splitlines()[-15:] if not compile_ok else [],
                },
                ensure_ascii=False,
                indent=2,
            )
        )
    else:
        print(f"\ncompile_ok={compile_ok}  all_pub={args.all_pub}  all_items={args.all_items}")
        head = "pub fn 数" if args.all_pub else "写函数"
        print(f"{'模块':<26}{head:>10}{'无外部':>7}{'外部':>6}  判定")
        for r in report:
            print(
                f"{r['module']:<26}{r['writers']:>10}{r['self_only']:>7}{r['external']:>6}  "
                f"{r['verdict']}{' / ' + ','.join(r['classes']) if r['classes'] else ''}"
            )
            for row in r["rows"]:
                if row["outside"]:
                    print(
                        f"    {row['fn']} ← "
                        + ", ".join(
                            f"{o['path'].replace('svc/portal/src/', '')}:{o['line']}[{o['class']}]"
                            for o in row["outside"]
                        )
                    )
        if not compile_ok:
            print("\n[cargo 输出尾部]\n" + "\n".join(out_text.splitlines()[-15:]), file=sys.stderr)

    return 0 if compile_ok else 1


if __name__ == "__main__":
    sys.exit(main())
