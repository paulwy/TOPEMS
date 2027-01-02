#!/usr/bin/env python3
"""
门禁：shell 脚本里「$变量」后紧跟中文标点的写法。

背景
----
bash（实测 macOS 自带 3.2）会把中文字符的 UTF-8 字节并入未加花括号的变量名。
`set -u` 下运行到该行直接报 `unbound variable`，而这类写法几乎总出现在错误提示里，
于是真实失败原因被掩盖成一句 unbound variable。shellcheck 不报这一类。

规则（刻意保持窄）
------------------
只命中：`$NAME` 后面**紧接**一个中文标点。
- `${NAME}` 显式界定变量名，安全，不在范围内；
- 位置/特殊参数（`$1`、`$?`、`$@` 等）不会被 bash 吞掉标点，不在范围内；
- 整行注释跳过（不是可执行代码）；
- 反斜杠转义的 `\\$NAME` 跳过。

中文标点：，。；：！？、（）【】《》〈〉「」『』〔〕…—～·“”‘’

用法
----
  python3 scripts/ci/check-bash-var-cjk-punct.py                # 全量：scripts/ 下 shell 脚本
  python3 scripts/ci/check-bash-var-cjk-punct.py --changed-only # 仅暂存区变更
  python3 scripts/ci/check-bash-var-cjk-punct.py --selftest     # 自证（8 条样本，判红/放行双向）

退出码：0 无命中；1 有命中；2 参数或 git 环境错误。
"""

import re
import subprocess
import sys

PUNCT = "，。；：！？、（）【】《》〈〉「」『』〔〕…—～·“”‘’"
PATTERN = re.compile(r"\$([A-Za-z_][A-Za-z0-9_]*)([" + re.escape(PUNCT) + r"])")
SHEBANG = re.compile(r"^#!.*\b(bash|sh|zsh|dash)\b")


def git_lines(args):
    try:
        out = subprocess.run(
            ["git", *args], check=True, capture_output=True, text=True
        )
    except (subprocess.CalledProcessError, FileNotFoundError) as exc:
        print(f"✗ 无法读取 git 文件列表：{exc}", file=sys.stderr)
        sys.exit(2)
    return [line for line in out.stdout.splitlines() if line]


def shell_files(paths):
    result = []
    for path in paths:
        if not path.startswith("scripts/"):
            continue
        if path.endswith(".sh"):
            result.append(path)
            continue
        # 无扩展名但带 shell shebang 的脚本（如 scripts/topemctl）
        try:
            with open(path, encoding="utf-8", errors="replace") as fh:
                first = fh.readline()
        except OSError:
            continue
        if SHEBANG.match(first):
            result.append(path)
    return result


def scan_lines(lines):
    """纯文本扫描（自证复用同一套规则，避免两处实现漂移）。"""
    hits = []
    for lineno, line in enumerate(lines, 1):
        if line.lstrip().startswith("#"):
            continue
        for match in PATTERN.finditer(line):
            prefix = line[: match.start()]
            backslashes = len(prefix) - len(prefix.rstrip("\\"))
            if backslashes % 2 == 1:
                continue
            hits.append((lineno, match.group(1), match.group(2), line.strip()))
    return hits


def scan(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            lines = fh.read().splitlines()
    except OSError as exc:
        print(f"✗ 无法读取 {path}：{exc}", file=sys.stderr)
        return []
    return [(path, n, var, p, line) for n, var, p, line in scan_lines(lines)]


# 自证样本：(标签, 行, 期望命中数)。判据是「双向」——该红的必须红，该放行的必须放行。
SELFTEST_CASES = [
    ("红/变量后紧跟全角括号", 'echo "错误：$SNAPSHOT_DIR（只提示）"', 1),
    ("红/变量后紧跟顿号", 'echo "失败：$fails、"', 1),
    ("红/两名并列", 'echo "$a（x）$b；"', 2),
    ("绿/花括号界定", 'echo "${SNAPSHOT_DIR}（只提示）"', 0),
    ("绿/整行注释", '# echo "$VAR（注释）"', 0),
    ("绿/反斜杠转义", 'echo "\\$VAR（转义）"', 0),
    ("绿/位置参数", 'echo "$1（位置参数）"', 0),
    ("绿/普通 ASCII 跟随", 'echo "$VAR ok"', 0),
]


def selftest():
    bad = 0
    for label, line, expect in SELFTEST_CASES:
        got = len(scan_lines([line]))
        ok = got == expect
        print(f"  {'PASS' if ok else 'FAIL'}  {label:<22} 期望命中 {expect} 实得 {got}")
        if not ok:
            bad += 1
    if bad:
        print(f"selftest: FAIL（{bad}/{len(SELFTEST_CASES)} 项不符）")
        return 1
    print(f"selftest: {len(SELFTEST_CASES)}/{len(SELFTEST_CASES)} 全过（判红/放行双向）")
    return 0


def main(argv):
    mode = "full"
    if len(argv) > 1:
        arg = argv[1]
        if arg in ("-h", "--help"):
            print(__doc__.strip())
            return 0
        if arg == "--selftest":
            return selftest()
        if arg == "--changed-only":
            mode = "changed"
        elif arg != "--full":
            print(f"未知参数: {arg}", file=sys.stderr)
            return 2

    if mode == "changed":
        candidates = git_lines(["diff", "--cached", "--name-only", "--diff-filter=ACM"])
    else:
        candidates = git_lines(["ls-files", "scripts"])

    files = shell_files(candidates)
    if mode == "changed" and not files:
        print("[bash-var-cjk-punct] 无暂存 shell 脚本变更，跳过")
        return 0

    hits = []
    for path in files:
        hits.extend(scan(path))

    if not hits:
        print(f"[bash-var-cjk-punct] PASS 扫描 {len(files)} 个脚本，0 命中")
        return 0

    print(f"✗ [bash-var-cjk-punct] 命中 {len(hits)} 处（扫描 {len(files)} 个脚本）：")
    for path, lineno, var, punct, line in hits:
        print(f"  {path}:{lineno}: ${var}{punct}")
        print(f"       {line}")
    print("修复：把变量写成 ${VAR}，让中文标点与变量名显式分开。")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
