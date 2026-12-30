#!/usr/bin/env python3
"""从 lefthook.yml 生成门禁索引（docs/ci/gate-index.md）。

lefthook.yml 是门禁的唯一事实来源；本脚本只做投影，输出按 hook + tag 分组，
解决「200+ 个 check 脚本按记忆挑」的问题。

用法：
    python3 scripts/ci/gen-gate-index.py                # 重新生成 docs/ci/gate-index.md
    python3 scripts/ci/gen-gate-index.py --check        # 只读比对，漂移退 1
    python3 scripts/ci/gen-gate-index.py --repo R --out F

依赖 pyyaml（run-gate-board.py 同一依赖；缺失时 pip install pyyaml）。
退出码：0 一致或已写入；1 --check 漂移；2 参数/文件错误。
"""
from __future__ import annotations

import argparse
import pathlib
import sys

try:
    import yaml
except ImportError:  # pragma: no cover - 环境缺依赖时给出可执行提示
    sys.exit("需要 pyyaml：python3 -m pip install pyyaml")

DOC_REL = "docs/ci/gate-index.md"


# 同一脚本在两处入口判据不同时，投影只给命令首行会看不出差别 —— 这类注释在这里登记，
# 生成时挂在对应条目下面（键 = lefthook 的 command 名）。只登记「口径确实不同」的条目。
NOTES = {
    "sql-insert-param-order": (
        "pre-commit 走 `--changed-only`：只扫暂存区 `.rs`、不校验「基线只减不增」、不报 stale；"
        "CI 恒传 `--baseline-ref origin/<base>`：全仓口径 + 基线只减不增硬校验（ref 读不到即硬失败）"
    ),
}


def first_cmd_line(spec: dict) -> str:
    for line in str(spec.get("run", "")).splitlines():
        s = line.strip()
        if s and not s.startswith("#"):
            return s
    return ""


def render(repo: pathlib.Path) -> str:
    hook_file = repo / "lefthook.yml"
    if not hook_file.is_file():
        sys.exit(f"FAIL: 找不到 {hook_file}")

    data = yaml.safe_load(hook_file.read_text(encoding="utf-8")) or {}
    lines: list[str] = [
        "# CI 门禁索引（由 lefthook.yml 生成，勿手改）",
        "",
        f"本文件是 [`lefthook.yml`](../../lefthook.yml) 的机械投影，按 hook + tag 分组，",
        "用于按域定位门禁脚本。条数以生成时 `lefthook.yml` 实数为准，不要在别处写死。",
        "",
        "重新生成：`python3 scripts/ci/gen-gate-index.py`",
        "漂移校验：`python3 scripts/ci/gen-gate-index.py --check`（Derived Assets Drift 工作流每周巡检）。",
        "",
        "标记：⛁ 表示需要数据库 DSN（`TOPEMS_AUDIT_DSN` 或 `.env` 里的 `DATABASE_URL`）。",
        "",
    ]

    for hook in ("pre-commit", "pre-push"):
        cmds = (data.get(hook) or {}).get("commands") or {}
        lines.append(f"## {hook}（{len(cmds)} 条）")
        lines.append("")
        groups: dict[str, list[tuple[str, str, bool]]] = {}
        for name, spec in cmds.items():
            spec = spec or {}
            tag = " ".join((spec.get("tags") or "untagged").split())
            run = first_cmd_line(spec)
            needs_db = "TOPEMS_AUDIT_DSN" in run or "DATABASE_URL" in run
            groups.setdefault(tag, []).append((name, run, needs_db))
        for tag in sorted(groups):
            lines.append(f"### {tag}（{len(groups[tag])} 条）")
            lines.append("")
            for name, run, needs_db in groups[tag]:
                mark = " ⛁" if needs_db else ""
                lines.append(f"- `{name}`{mark} — `{run[:220]}`")
                if name in NOTES:
                    lines.append(f"  - 判据差异：{NOTES[name]}")
            lines.append("")

    return "\n".join(lines).rstrip() + "\n"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default="", help="仓库根；默认按脚本位置向上两级")
    ap.add_argument("--out", default="", help=f"输出路径；默认 <仓库根>/{DOC_REL}")
    ap.add_argument("--check", action="store_true", help="只读比对，有漂移退 1")
    args = ap.parse_args()

    repo = (
        pathlib.Path(args.repo).expanduser().resolve()
        if args.repo
        else pathlib.Path(__file__).resolve().parents[2]
    )
    out = pathlib.Path(args.out) if args.out else repo / DOC_REL

    text = render(repo)

    if args.check:
        if not out.is_file():
            print(f"FAIL: 缺少 {out}（先跑 python3 scripts/ci/gen-gate-index.py）", file=sys.stderr)
            return 1
        current = out.read_text(encoding="utf-8")
        if current != text:
            print(f"FAIL: {out} 与 lefthook.yml 不一致（跑 python3 scripts/ci/gen-gate-index.py）", file=sys.stderr)
            return 1
        print(f"PASS: {out} 与 lefthook.yml 一致")
        return 0

    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(text, encoding="utf-8")
    print(f"已写入 {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
