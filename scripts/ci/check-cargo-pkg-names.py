#!/usr/bin/env python3
"""[Gate CPN] cargo -p 包名必须存在于 workspace。

背景（2026-12-12）：`scripts/dev/preflight.sh --rust` 按目录名拼包名
（`cargo clippy -p unified-core`），但 `svc/unified-core` 的包名是
`topems-unified-core`，整条预检报「package ID specification `unified-core`
did not match any packages」，把真实结论（#1553 少个逗号）埋在工具错误里。

这类错不是「脚本写错一次」的问题：目录名与包名在 28 个 svc + 10 个 lib 上
普遍不一致（topems- 前缀、下划线化），只要有人照目录名写 -p 就会复发。
本门禁把「脚本里出现的 cargo -p 字面量」与 workspace 真实包名集合比对，
写错即红。包名集合直接从各 Cargo.toml 的 [package] name 读取（不依赖
cargo metadata，离线可跑）。

判据边界：
- 只校验**字面量**（`-p topems-server`）；`-p "$p"` / `-p ${pkg}` / `-p <pkg>`
  视为动态，不校验（无法静态得知）。
- 扫描范围：scripts/ 下的 .sh/.py/.cjs/.mjs、lefthook.yml、.github/workflows/*.yml。
- 历史遗留的错误包名如确需保留，登记到 scripts/ci/cargo-pkg-name-allowlist.json，
  必须带理由；不允许为了变绿直接加名字。

用法：
  python3 scripts/ci/check-cargo-pkg-names.py            # 校验
  python3 scripts/ci/check-cargo-pkg-names.py --selftest # 自证（含错包名必红）
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

REPO = os.environ.get("GATE_CPN_REPO") or os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

TOML_DIRS = ("svc", "lib", "tools")
SCAN_GLOBS = (
    ("scripts", (".sh", ".py", ".cjs", ".mjs")),
)
SCAN_FILES = ("lefthook.yml",)

# 只认「真调用」：`cargo <子命令> ... -p <字面量>`，或 `cargo -p <字面量>`。
# 不认 `- name: Run cargo -p package name gate` 这类步骤名（第一个词不是子命令）。
CARGO_RE = re.compile(r"\bcargo\b")
PKG_RE = re.compile(r"\s(?:-p|--package)\s+['\"]?([A-Za-z][A-Za-z0-9_-]*)")
CARGO_SUBCMDS = frozenset({
    "check", "build", "clippy", "test", "nextest", "run", "doc", "tree",
    "metadata", "fix", "bench", "rustc", "install", "update", "add", "remove",
})
ALLOWLIST = "scripts/ci/cargo-pkg-name-allowlist.json"


def workspace_packages(root: str) -> set[str]:
    """扫 svc/lib/tools 各自的 Cargo.toml，取 [package] name。"""
    names: set[str] = set()
    # lib/ 与 svc/ 的根 crate 也要收（lib/Cargo.toml 的包名 topems-shared 不在 lib/* 下）
    tomls = [os.path.join(root, "lib", "Cargo.toml")]
    for base in TOML_DIRS:
        d = os.path.join(root, base)
        if not os.path.isdir(d):
            continue
        for entry in sorted(os.listdir(d)):
            tomls.append(os.path.join(d, entry, "Cargo.toml"))
    for toml in tomls:
        if not os.path.isfile(toml):
            continue
        with open(toml, encoding="utf-8", errors="ignore") as f:
            in_pkg = False
            for line in f:
                s = line.strip()
                if s.startswith("["):
                    in_pkg = s.startswith("[package]")
                    continue
                if not (in_pkg and s.startswith("name")):
                    continue
                m = re.match(r'name\s*=\s*"([^"]+)"', s)
                if m:
                    names.add(m.group(1))
                    break
    return names


def iter_files(root: str):
    yield from (p for p in SCAN_FILES)

    for sub, exts in SCAN_GLOBS:
        d = os.path.join(root, sub)
        for dirpath, _, files in os.walk(d):
            for fn in files:
                if fn.endswith(exts):
                    yield os.path.relpath(os.path.join(dirpath, fn), root)

    wf = os.path.join(root, ".github", "workflows")
    if os.path.isdir(wf):
        for fn in sorted(os.listdir(wf)):
            if fn.endswith((".yml", ".yaml")):
                yield os.path.relpath(os.path.join(wf, fn), root)


def load_allowlist(root: str) -> dict[str, str]:
    path = os.path.join(root, ALLOWLIST)
    if not os.path.isfile(path):
        return {}
    try:
        data = json.load(open(path, encoding="utf-8"))
    except json.JSONDecodeError:
        return {}
    return {k: (v if isinstance(v, str) else "") for k, v in (data.get("allowed_unknown") or {}).items()}


COMMENT_RE = re.compile(r"^\s*(#|//)")


def scan(root: str, pkgs: set[str], allow: dict[str, str]):
    """返回 [(file, lineno, name, line)]，只含真实违规。

    跳过自身（本文件含「反例」字符串）、注释行（示例不是调用）、
    以及带 `cpn-ignore` 的行内豁免（必须同行为什么豁免写清楚）。
    """
    bad = []
    self_rel = os.path.relpath(os.path.abspath(__file__), root)
    for rel in iter_files(root):
        if rel == self_rel:
            continue
        path = os.path.join(root, rel)
        if not os.path.isfile(path):
            continue
        try:
            lines = open(path, encoding="utf-8", errors="ignore").read().splitlines()
        except OSError:
            continue
        for no, line in enumerate(lines, 1):
            if COMMENT_RE.match(line) or "cpn-ignore" in line:
                continue
            # YAML 步骤名/展示键里出现 `cargo -p` 是文字，不是调用
            if re.match(r"\s*-?\s*(name|description|comment):\s", line):
                continue
            for cm in CARGO_RE.finditer(line):
                seg = line[cm.end(): cm.end() + 240]
                words = seg.split()
                if not words:
                    continue
                # 子命令白名单；`cargo -p x`（无子命令）也合法
                if not words[0].startswith("-") and words[0] not in CARGO_SUBCMDS:
                    continue
                m = PKG_RE.search(seg)
                if not m:
                    continue
                name = m.group(1)
                if name in pkgs or name in allow:
                    continue
                # 动态/占位：-p $p、-p ${pkg}、-p <pkg>、-p topems-<svc>
                if "$" in m.group(0) or "<" in seg[:m.start() + 40]:
                    continue
                bad.append((rel, no, name, line.strip()[:160]))
    return bad


def run_selftest() -> int:
    tmp = tempfile.mkdtemp(prefix="cpn-selftest-")
    fails = 0
    os.environ["GATE_CPN_REPO"] = tmp
    try:
        # 夹具：一个真实 crate + 一份脚本
        os.makedirs(os.path.join(tmp, "svc", "unified-core"))
        open(os.path.join(tmp, "svc", "unified-core", "Cargo.toml"), "w").write(
            '[package]\nname = "topems-unified-core"\n\n[lib]\nname = "unified_core"\n'
        )
        os.makedirs(os.path.join(tmp, "scripts"))
        script = os.path.join(tmp, "scripts", "x.sh")

        def run_case(desc, body, want_rc):
            nonlocal fails
            open(script, "w").write("#!/usr/bin/env bash\n" + body + "\n")
            rc = subprocess.run(
                [sys.executable, os.path.abspath(__file__)],
                capture_output=True, text=True, env={**os.environ, "GATE_CPN_REPO": tmp},
            ).returncode
            ok = rc == want_rc
            print(f"  {'ok  ' if ok else 'FAIL'} {desc}（rc={rc}，期望 {want_rc}）")
            if not ok:
                fails += 1

        run_case("真实包名放行", "cargo clippy -p topems-unified-core --all-targets -- -D warnings", 0)
        run_case("目录名当包名必须红", "cargo clippy -p unified-core --all-targets -- -D warnings", 1)
        run_case("动态变量跳过", 'cargo check -p "$pkg"', 0)
        run_case("占位跳过", "cargo check -p <pkg>", 0)

        # allowlist 放行
        os.makedirs(os.path.join(tmp, "scripts", "ci"))
        open(os.path.join(tmp, "scripts", "ci", "cargo-pkg-name-allowlist.json"), "w").write(
            json.dumps({"allowed_unknown": {"legacy-name": "历史脚本，已登记"}}, ensure_ascii=False)
        )
        run_case("allowlist 登记放行", "cargo build -p legacy-name", 0)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    if fails:
        print(f"[cpn-selftest] FAIL：{fails} 个用例不符合预期")
        return 1
    print("[cpn-selftest] SELFTEST PASS：真实包名放行 / 目录名置红 / 动态与占位跳过 / allowlist 放行")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if args.selftest:
        return run_selftest()

    pkgs = workspace_packages(REPO)
    if not pkgs:
        print(f"[Gate CPN] ERROR：读不到任何 Cargo.toml 包名（REPO={REPO}）")
        return 2
    allow = load_allowlist(REPO)
    bad = scan(REPO, pkgs, allow)

    if args.json:
        print(json.dumps({"packages": sorted(pkgs), "violations": bad}, ensure_ascii=False, indent=2))
        return 1 if bad else 0

    if bad:
        print(f"[Gate CPN] FAIL：{len(bad)} 处 cargo -p 包名不在 workspace 内（共 {len(pkgs)} 个包）")
        for rel, no, name, line in bad:
            print(f"  {rel}:{no}  -p {name} | {line}")
        print("  修法：包名从该 crate 的 Cargo.toml [package] name 取；")
        print("        脚本内请用 scripts/lib/crate-pkg.sh 的 crate_pkg_name。")
        print(f"        确需保留的历史名字登记到 {ALLOWLIST} 并写理由。")
        return 1

    print(f"[Gate CPN] PASS：cargo -p 字面量全部命中 workspace 包名（{len(pkgs)} 个包）"
          + (f"；allowlist {len(allow)} 条" if allow else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
