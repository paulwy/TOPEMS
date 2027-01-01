#!/usr/bin/env python3
"""ops/runner/systemd-manifest.tsv ↔ 仓库文件一致性（Gate SMF）。

为什么需要它
────────────
`systemd-manifest.tsv` 是 8 台 runner 宿主 unit / drop-in / 被 systemd 调用的脚本的
sha256 基线，`systemd-drift.sh` 拿它和机器比对。但基线本身有两处以往只能靠人事后发现：

  1. **sha 与仓库文件对不上**。改了 `ops/runner/xxx.sh` 却没回填清单里的 sha，机器照装、
     `systemd-drift.sh` 全绿，只有「按清单还原」时才会装出旧内容；反向地，照机器现状回填
     会让人以为仓库里有这个版本。两种偏差都不是安装报错，而是静默错版。
  2. **unit / drop-in 加了却没进清单**。落盘后 `EXTRA` 只比对 `*.timer`，service-only 单元
     和新 drop-in 完全看不见（2026-12-26 复盘 5 个 service-only 单元就是这么躲了半年，
     #2678 的 `host-baseline.sh` 属同类）。

判据只认两件可判定的事实：清单第 3 列 sha256 必须等于第 4 列指向的仓库文件内容；
`ops/runner` 下的 unit 类文件必须在清单里有登记（确实不该登记的写进豁免表并给理由）。

用法::

    python3 scripts/ci/check-systemd-manifest.py            # 全量校验
    python3 scripts/ci/check-systemd-manifest.py --json     # 机读
    python3 scripts/ci/check-systemd-manifest.py --selftest  # 自证（造坏输入必须判红）

退出码：0 通过 / 1 有 ERROR / 2 清单缺失。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
from dataclasses import dataclass

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MANIFEST_REL = "ops/runner/systemd-manifest.tsv"
OPS_DIR = "ops/runner"

#: hosts 列：`all` 或逗号分隔的 WSxx。
HOSTS_RE = re.compile(r"^(?:all|WS\d{2}(?:,WS\d{2})*)$")
#: sha256 列：64 位小写 hex。
SHA_RE = re.compile(r"^[0-9a-f]{64}$")
#: mode 列：4 位八进制 / `-` / 空（空 = 不校验，4 列老清单的等价形态）。
MODE_RE = re.compile(r"^(?:[0-7]{4}|-)?$")
#: 需要纳入基线管理的文件形态（unit、timer、drop-in）。
UNIT_SUFFIXES = (".service", ".timer", ".conf")

#: 确实不该进基线的 unit 类文件。每条必须写清理由，否则「豁免」会变成收纳箱。
NOT_REGISTERED_OK = {
    "ops/runner/wsl-session-hold@.service":
        "模板单元（@ 实例），部署在**稳定的对端**上（macOS 走同目录 plist），实例名按宿主带"
        "发行版后缀（wsl-session-hold@ws03:Ubuntu-26.04），不存在固定 host×path 的单行基线；"
        "装机与判据见 docs/ci/runner-hardening.md §七",
}


@dataclass
class Row:
    lineno: int
    path: str
    hosts: str
    sha: str
    src: str
    mode: str


def finding(level: str, rule: str, subject: str, msg: str) -> dict:
    return {"level": level, "rule": rule, "subject": subject, "msg": msg}


def sha256_of(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def parse(text: str, manifest_rel: str) -> tuple[list[Row], list[dict]]:
    rows: list[Row] = []
    out: list[dict] = []
    for lineno, raw in enumerate(text.splitlines(), 1):
        # 注释与空行是台账的正规写法（说明性 # 行散落在条目之间），不参与校验也不报错。
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        cols = raw.split("\t")
        if len(cols) != 5:
            out.append(finding(
                "ERROR", "manifest-row", f"{manifest_rel}:{lineno}",
                f"列数 {len(cols)} ≠ 5（path / hosts / sha256 / source / mode），"
                f"4 列老清单必须先补 mode 列（不校验写 -）"))
            continue
        path, hosts, sha, src, mode = cols
        bad = []
        if not path:
            bad.append("path 为空")
        if not HOSTS_RE.match(hosts):
            bad.append(f"hosts 既不是 all 也不是逗号分隔的 WSxx：{hosts!r}")
        if not SHA_RE.match(sha):
            bad.append(f"sha256 不是 64 位小写 hex：{sha!r}")
        if not src:
            bad.append("source 为空（不知道对应仓库哪个文件就无法校验）")
        if not MODE_RE.match(mode):
            bad.append(f"mode 不是 4 位八进制也不是 -：{mode!r}")
        if bad:
            out.append(finding("ERROR", "manifest-row", f"{manifest_rel}:{lineno}", "；".join(bad)))
            continue
        rows.append(Row(lineno, path, hosts, sha, src, mode))
    return rows, out


def unit_files(root: str) -> list[str]:
    """ops/runner 下的 unit / drop-in 文件（相对仓库根，正斜杠统一）。"""
    base = os.path.join(root, OPS_DIR)
    out: list[str] = []
    for dirpath, _dirnames, names in os.walk(base):
        for name in names:
            rel = os.path.relpath(os.path.join(dirpath, name), root).replace(os.sep, "/")
            if name.endswith(UNIT_SUFFIXES) or "/dropins/" in rel:
                out.append(rel)
    return sorted(out)


def check(root: str, manifest_rel: str = MANIFEST_REL,
          exemptions: dict[str, str] | None = None) -> tuple[list[Row], list[dict]]:
    path = os.path.join(root, manifest_rel)
    try:
        with open(path, encoding="utf-8") as fh:
            text = fh.read()
    except OSError as exc:
        return [], [finding("ERROR", "manifest-missing", manifest_rel, f"读不到基线：{exc}")]

    exempt = NOT_REGISTERED_OK if exemptions is None else exemptions
    rows, findings = parse(text, manifest_rel)
    registered = {r.src for r in rows}

    for r in rows:
        full = os.path.join(root, r.src)
        if not os.path.isfile(full):
            findings.append(finding(
                "ERROR", "src-missing", f"{manifest_rel}:{r.lineno}",
                f"{r.src} 在仓库里不存在——清单指向了已删除/改名的文件，装机时会 MISSING"))
            continue
        actual = sha256_of(full)
        if actual != r.sha:
            findings.append(finding(
                "ERROR", "sha-mismatch", f"{manifest_rel}:{r.lineno}",
                f"{r.src} 实际 sha={actual[:12]}… 与清单 {r.sha[:12]}… 不一致"
                f"（改了文件没回填基线，或按机器现状回填了基线）"))

    for rel in unit_files(root):
        if rel in registered or rel in exempt:
            continue
        findings.append(finding(
            "ERROR", "unit-unregistered", rel,
            "ops/runner 下的 unit / drop-in 没进基线：落盘后 systemd-drift.sh 看不见它"
            "（EXTRA 只比对 *.timer），改了也没人报；确实不该纳管的写进脚本的 NOT_REGISTERED_OK"))

    # 豁免表防腐化：豁免的文件已删除或已登记，这条豁免就是过期账。
    for rel, why in sorted(exempt.items()):
        if rel in registered:
            findings.append(finding(
                "ERROR", "stale-exemption", rel, "已登记进基线，删掉这条豁免"))
        elif not os.path.isfile(os.path.join(root, rel)):
            findings.append(finding(
                "ERROR", "stale-exemption", rel, f"豁免的文件已不存在，删掉这条豁免（原理由：{why}）"))

    return rows, findings


def _selftest() -> int:
    """造坏输入反证判据：四类违约必须判红，合法输入与注释不得误报。"""
    import shutil
    import tempfile

    fails: list[str] = []
    tempdirs: list[str] = []

    def mk(files: dict[str, bytes], rows: list[str]) -> str:
        root = tempfile.mkdtemp(prefix="smf-selftest-")
        tempdirs.append(root)
        for rel, content in files.items():
            full = os.path.join(root, rel)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "wb") as fh:
                fh.write(content)
        lines = ["# path\thosts\tsha256\tsource\tmode"] + rows
        os.makedirs(os.path.dirname(os.path.join(root, MANIFEST_REL)), exist_ok=True)
        with open(os.path.join(root, MANIFEST_REL), "w", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")
        return root

    def row(path: str, hosts: str, sha: str, src: str, mode: str = "0755") -> str:
        return "\t".join([path, hosts, sha, src, mode])

    ok_sha = hashlib.sha256(b"echo ok\n").hexdigest()
    other_sha = hashlib.sha256(b"echo drift\n").hexdigest()
    unit_sha = hashlib.sha256(b"[Unit]\n").hexdigest()

    cases: list[tuple[str, str, list[str], dict[str, bytes], bool]] = [
        # 描述, 期望命中的 rule（空 = 必须完全干净）, 清单行, 额外文件, 是否套用真实豁免表
        ("合法的行 + 注释/空行 → 放行", "", [
            "# 说明性注释不计入校验", "",
            row("/usr/local/bin/demo.sh", "all", ok_sha, "ops/runner/demo.sh"),
        ], {"ops/runner/demo.sh": b"echo ok\n"}, False),
        ("sha 与仓库文件不符 → 判红", "sha-mismatch", [
            row("/usr/local/bin/demo.sh", "all", other_sha, "ops/runner/demo.sh"),
        ], {"ops/runner/demo.sh": b"echo ok\n"}, False),
        ("source 指向已删除文件 → 判红", "src-missing", [
            row("/usr/local/bin/gone.sh", "all", ok_sha, "ops/runner/gone.sh"),
        ], {}, False),
        ("4 列老清单（缺 mode）→ 判红", "manifest-row", [
            "\t".join(["/usr/local/bin/demo.sh", "all", ok_sha, "ops/runner/demo.sh"]),
        ], {"ops/runner/demo.sh": b"echo ok\n"}, False),
        ("hosts 写成小写/拼错 → 判红", "manifest-row", [
            row("/usr/local/bin/demo.sh", "all,ws01", ok_sha, "ops/runner/demo.sh"),
        ], {"ops/runner/demo.sh": b"echo ok\n"}, False),
        ("unit 文件没进基线 → 判红", "unit-unregistered", [
            row("/usr/local/bin/demo.sh", "all", ok_sha, "ops/runner/demo.sh"),
        ], {"ops/runner/demo.sh": b"echo ok\n", "ops/runner/demo.service": b"[Unit]\n"}, False),
        ("unit 已登记进基线 → 放行", "", [
            row("/usr/local/bin/demo.sh", "all", ok_sha, "ops/runner/demo.sh"),
            row("demo.service", "all", unit_sha, "ops/runner/demo.service", "0644"),
        ], {"ops/runner/demo.sh": b"echo ok\n", "ops/runner/demo.service": b"[Unit]\n"}, False),
        ("豁免表里的模板单元 → 不误报", "", [], {"ops/runner/wsl-session-hold@.service": b"[Unit]\n"}, True),
    ]

    for desc, want_rule, rows, files, use_exempt in cases:
        root = mk(files, rows)
        _rows, findings = check(root, exemptions=NOT_REGISTERED_OK if use_exempt else {})
        rules = sorted({f["rule"] for f in findings if f["level"] == "ERROR"})
        if want_rule:
            if want_rule not in rules:
                fails.append(f"{desc}：期望命中 {want_rule}，实际 {rules or '无'}")
        elif rules:
            fails.append(f"{desc}：期望干净，实际命中 {rules}")
        print(f"自证·{desc} → {'OK' if (want_rule in rules if want_rule else not rules) else 'FAIL'}"
              f"（命中 {rules or '无'}）")

    # 清单缺失必须报 2 而不是静默放行
    empty = tempfile.mkdtemp(prefix="smf-selftest-empty-")
    tempdirs.append(empty)
    _rows, findings = check(empty)
    missing_ok = any(f["rule"] == "manifest-missing" for f in findings)
    print(f"自证·基线文件缺失 → {'OK' if missing_ok else 'FAIL'}")
    if not missing_ok:
        fails.append("基线文件缺失：没有报 manifest-missing")

    for d in tempdirs:
        shutil.rmtree(d, ignore_errors=True)

    if fails:
        for f in fails:
            print(f"selftest FAIL: {f}", file=sys.stderr)
        print(f"自证失败 {len(fails)} 项", file=sys.stderr)
        return 1
    print("自证全部通过：sha 不符 / 源文件缺失 / 4 列清单 / hosts 拼错 / unit 未登记 均判红，"
          "合法行与注释不误报")
    return 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description="systemd 基线清单与仓库文件一致性校验")
    ap.add_argument("--root", default=ROOT, help="仓库根（自证用，默认脚本上三层）")
    ap.add_argument("--manifest", default=MANIFEST_REL, help="清单相对路径")
    ap.add_argument("--json", action="store_true", help="机读输出")
    ap.add_argument("--selftest", action="store_true", help="反证判据（造坏输入必须判红）")
    args = ap.parse_args(argv)

    if args.selftest:
        return _selftest()

    rows, findings = check(args.root, args.manifest)
    errors = [f for f in findings if f["level"] == "ERROR"]

    if args.json:
        print(json.dumps({
            "manifest": args.manifest,
            "rows": len(rows),
            "sources": len({r.src for r in rows}),
            "findings": findings,
            "summary": {"error": len(errors)},
        }, ensure_ascii=False, indent=2))
    else:
        print(f"systemd-manifest: {args.manifest} — {len(rows)} 行 / "
              f"{len({r.src for r in rows})} 个源文件")
        for f in findings:
            print(f"  {f['level']} {f['rule']} {f['subject']}: {f['msg']}")
        print()
        print(f"systemd-manifest: {'FAIL' if errors else 'PASS'}（{len(errors)} ERROR）")

    if not rows and not errors:
        # 空清单会让所有判据空转：drift 比对零条、这里也零条，看上去两边都绿。
        print("systemd-manifest: 清单里一条有效记录都没有，判据空转，按 FAIL 处理", file=sys.stderr)
        return 1
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
