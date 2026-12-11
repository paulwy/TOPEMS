#!/usr/bin/env bash
# 安装 git hooks（lefthook install），并把生成的钩子改成 fail-closed + worktree 兜底。
#
# 背景一（fail-open）：lefthook 生成的钩子在找不到二进制时只打印
# "Can't find lefthook in PATH" 然后返回 0，git 会视为门禁通过并放行推送。曾有兜底路径
# 指向 /private/tmp 下 worktree，目录清理后所有推送在无门禁状态下静默通过。这里在安装
# 源头统一加护栏：任何找不到 lefthook 的钩子一律 exit 1。
#
# 背景二（worktree 误伤）：lefthook 模板只按 `$dir = git rev-parse --show-toplevel` 找
# `node_modules/lefthook-<os>-<arch>/bin/lefthook`。在 `git worktree add /tmp/xxx` 出来的
# 工作树里，--show-toplevel 是工作树根，那里没有 node_modules；此时即使主仓已 pnpm install
# 过，钩子仍然找不到二进制 → 被上面的 fail-closed 拦死（2026-12-12 实测：/tmp/topems-r2
# 里 commit 报 [FAIL-CLOSED]，换个 PATH 又能跑，表现成"时好时坏"）。
# 修法：在 fail-closed 之前插一段 [WORKTREE-FALLBACK]，用 `git rev-parse --git-common-dir`
# 的上一级（= 主仓根）再找一次二进制。worktree 与主仓共用 .git 与 node_modules，这才是
# 正确的解析基准。
#
# ⚠️ 脆弱点（仍在）：下层改写靠匹配 lefthook 生成的固定文案
# `echo "Can't find lefthook in PATH"` 定位；一旦升级 lefthook 后这句文案变化，会落空、
# 脚本打印"无需改动"并跳过。所以要按下面「失效如何发现」实测，不能只看它有没有报错。
# 失效如何发现：临时把 lefthook 二进制目录改名隐藏（如
# node_modules/.pnpm/lefthook-darwin-arm64@*），在 PATH 里也找不到它的情况下执行一次
# `git push`（可推到临时裸库）；期望被拒绝且输出含 [FAIL-CLOSED]，退出码非 0。
# 若打印 "Can't find lefthook in PATH" 后仍然推送成功，即说明本 patch 已失效，
# 需要先比对新的 lefthook 钩子模板文案再更新正则。
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

HOOKS_DIR="$(git rev-parse --git-path hooks)"
case "$HOOKS_DIR" in
  /*) ;;
  *) HOOKS_DIR="$ROOT/$HOOKS_DIR" ;;
esac

# lefthook install 在钩子已存在时会先备份成 <hook>.old；<hook>.old 已存在则直接报
# `could not replace the hook: can't rename pre-push to pre-push.old - file already exists`
# 并终止。这一段在 workspace 的 `prepare` 里跑，于是 `pnpm install` 每次重装都会失败——
# 表现为装完第一次成功、之后永久失败（2026-12-12 实测：快车道的前端构建连续多轮因此被
# 跳过，后端照发、前端停在旧产物）。备份文件本身没有价值，安装前统一清掉，保证幂等。
if [ -d "$HOOKS_DIR" ]; then
  find "$HOOKS_DIR" -maxdepth 1 -name '*.old' -type f -print -delete
fi

lefthook install

python3 - "$HOOKS_DIR" <<'PY'
import pathlib
import subprocess
import sys

hooks_dir = pathlib.Path(sys.argv[1])
ECHO = 'echo "Can\'t find lefthook in PATH"'
MARK = "# [WORKTREE-FALLBACK]"
FAIL = "[FAIL-CLOSED] 门禁无法执行：未找到 lefthook。请先 pnpm install 或设置 LEFTHOOK_BIN；禁止静默放行。"
patched = []
unmatched = []
errors = []


def fallback_lines(indent: str) -> list[str]:
    """worktree 兜底：用 git-common-dir 的上一级（主仓根）再找一次二进制。"""
    pad = indent
    raw = [
        f"{MARK} worktree 里 --show-toplevel 是工作树根（通常没有 node_modules），",
        "# 主仓根 = git-common-dir 的上一级，从这里兜底找二进制；否则 worktree 提交一律 fail-closed",
        'common_dir="$(git rev-parse --git-common-dir 2>/dev/null)"',
        'case "$common_dir" in',
        '  /*) ;;',
        '  *) common_dir="$(cd "$common_dir" 2>/dev/null && pwd)" ;;',
        "esac",
        'main_root=""',
        '[ -n "$common_dir" ] && main_root="$(dirname "$common_dir")"',
        'if [ -n "$main_root" ] && test -x "$main_root/node_modules/lefthook-${osArch}-${cpuArch}/bin/lefthook"; then',
        '  "$main_root/node_modules/lefthook-${osArch}-${cpuArch}/bin/lefthook" "$@"',
        'elif [ -n "$main_root" ] && test -x "$main_root/node_modules/@evilmartians/lefthook/bin/lefthook-${osArch}-${cpuArch}/lefthook"; then',
        '  "$main_root/node_modules/@evilmartians/lefthook/bin/lefthook-${osArch}-${cpuArch}/lefthook" "$@"',
        "else",
    ]
    return [pad + ln + "\n" for ln in raw]


for hook in sorted(hooks_dir.iterdir()):
    if not hook.is_file() or hook.name.endswith(".sample"):
        continue
    text = hook.read_text(encoding="utf-8", errors="replace")
    if "Can't find lefthook in PATH" not in text:
        # 不是 lefthook 生成的兜底分支（例如自定义钩子），不处理
        continue
    if MARK in text and FAIL in text:
        continue

    lines = text.splitlines(keepends=True)
    idx = None
    for i, line in enumerate(lines):
        if line.strip().startswith(ECHO):
            idx = i
            break
    if idx is None:
        unmatched.append(hook.name)
        continue

    indent = lines[idx][: len(lines[idx]) - len(lines[idx].lstrip())]
    # 找到属于这条兜底分支的 `exit 1`（允许 FAIL 行在它前面，原始模板可能没有）
    end = idx
    for j in range(idx, min(idx + 4, len(lines))):
        if lines[j].strip() == "exit 1":
            end = j
            break

    body = []
    needs_fallback = MARK not in text
    if needs_fallback:
        body += fallback_lines(indent)
    body += [
        f'{indent}echo "Can\'t find lefthook in PATH" >&2\n',
        f"{indent}echo \"{FAIL}\" >&2\n",
        f"{indent}exit 1\n",
    ]
    if needs_fallback:
        body.append(f"{indent}fi\n")  # 收掉上面新增的 if/elif/else

    lines[idx : end + 1] = body
    new_text = "".join(lines)
    try:
        subprocess.run(["sh", "-n", str(hook)], check=True, capture_output=True, text=True)
    except (OSError, subprocess.CalledProcessError) as exc:
        errors.append(f"{hook.name}: {exc}")
        continue
    hook.write_text(new_text, encoding="utf-8")
    patched.append(hook.name)

if patched:
    print(f"[install-git-hooks] 已加固 fail-closed + worktree 兜底: {', '.join(patched)}")

if unmatched:
    print(
        "[install-git-hooks] 错误：以下钩子含 lefthook 兜底文案，但没能定位到可加固的行，"
        f"当前仍是 fail-open：{', '.join(unmatched)}\n"
        "                请在隐藏 lefthook 二进制的环境下实测该钩子，"
        "并按新版模板更新本脚本的定位规则后再安装。",
        file=sys.stderr,
    )
    sys.exit(1)

if errors:
    print(
        "[install-git-hooks] 错误：加固后的钩子未通过 `sh -n` 语法检查，已跳过写入：\n  "
        + "\n  ".join(errors),
        file=sys.stderr,
    )
    sys.exit(1)

if not patched:
    print("[install-git-hooks] 所有钩子均已 fail-closed + worktree 兜底，无需改动")
PY

# 装完立刻自检：主仓根能找到二进制、且钩子里确实有兜底块，否则视为安装失败。
python3 - "$HOOKS_DIR" <<'PY'
import os
import pathlib
import shutil
import subprocess
import sys

hooks_dir = pathlib.Path(sys.argv[1])
missing = []
for hook in sorted(hooks_dir.iterdir()):
    if not hook.is_file() or hook.name.endswith(".sample"):
        continue
    text = hook.read_text(encoding="utf-8", errors="replace")
    if "Can't find lefthook in PATH" not in text:
        continue
    if "# [WORKTREE-FALLBACK]" not in text or "[FAIL-CLOSED]" not in text:
        missing.append(hook.name)
if missing:
    print(f"[install-git-hooks] 错误：这些钩子仍缺兜底/fail-closed：{', '.join(missing)}", file=sys.stderr)
    sys.exit(1)

# 把兜底路径算一遍，确认它指向真存在的二进制；找不到只提示不失败（LEFTHOOK_BIN / PATH 也是合法配置）。
try:
    common_dir = subprocess.run(
        ["git", "rev-parse", "--git-common-dir"], capture_output=True, text=True, check=True
    ).stdout.strip()
    main_root = os.path.dirname(os.path.abspath(common_dir))
    os_arch = subprocess.run(["uname"], capture_output=True, text=True, check=True).stdout.strip().lower()
    cpu_arch = subprocess.run(["uname", "-m"], capture_output=True, text=True, check=True).stdout.strip()
    cpu_arch = {"aarch64": "arm64", "x86_64": "x64"}.get(cpu_arch, cpu_arch)
    resolved = os.path.join(
        main_root, "node_modules", f"lefthook-{os_arch}-{cpu_arch}", "bin", "lefthook"
    )
except (OSError, subprocess.CalledProcessError):
    resolved = ""
if resolved and os.access(resolved, os.X_OK):
    print(f"[install-git-hooks] 自检通过：钩子已 fail-closed + worktree 兜底；兜底二进制 {resolved}")
elif resolved:
    print(
        f"[install-git-hooks] 提示：兜底路径 {resolved} 不存在。"
        "若靠 LEFTHOOK_BIN 或 PATH 提供二进制可忽略；否则 worktree 提交会被 fail-closed 拦住。"
    )
    if not shutil.which("lefthook"):
        print("[install-git-hooks] 错误：PATH 里也找不到 lefthook，这台机器上所有提交都会被拦。",
              file=sys.stderr)
        sys.exit(1)
PY
