#!/usr/bin/env python3
"""WMS 领域事件「提交后发布」门禁（B 路线配套）。

背景
----
DEC-WMS-B-01 把 W-01..W-10 十处写路径从「独立短事务」迁进请求事务。迁移前，handler 内
`publisher.publish_event(...)` 执行时数据已提交；迁移后提交发生在 handler 返回之后的中间件
阶段，handler 内立即发布就会让下游「先收到事件、后看到数据」。

规则
----
`svc/wms/src/modules/**` 内出现领域事件发布调用时，必须满足其一：
  1. 所在函数名包含 `after_commit`（即已通过 `shared::publish::publish_all_after_commit`
     或等价的 defer 封装挂到提交后）；
  2. 在调用点上方 6 行内带 `post-commit-exempt: <理由>` 注释，理由需说明「为什么提前
     发布是安全的」（例如 handler 内已显式 commit、缓存失效类事件、后台任务无请求事务）。

用法
----
  python3 scripts/audit-wms-post-commit-publish.py --check     # 门禁模式（默认）
  python3 scripts/audit-wms-post-commit-publish.py --list      # 打印全部发布点与判定
  python3 scripts/audit-wms-post-commit-publish.py --probe     # 反向探针：注入违规后必须 FAIL
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCAN_DIR = ROOT / "svc" / "wms" / "src"

# 领域事件发布调用（不含 shared/publish.rs 自身的 helper 实现）
PUBLISH_PATTERNS = [
    re.compile(r"\bpublish_event\("),
    re.compile(r"\bpublish_cache_invalidated\("),
    re.compile(r"\bpublish_shipping_order_requested\("),
    re.compile(r"\bpublish_(?!one\b|all_after_commit\b)[a-z_]+\("),
]

FN_PATTERN = re.compile(r"^\s*(?:pub\s+)?(?:async\s+)?fn\s+([a-zA-Z0-9_]+)")
EXEMPT_PATTERN = re.compile(r"post-commit-exempt:\s*(\S.*)")

LOOKBACK_FN = 200
LOOKBACK_EXEMPT = 6


def iter_sources() -> list[Path]:
    """只扫请求处理路径（svc/wms/src/modules/**）。

    - `event_handlers/**` 是后台消费者/服务侧发布封装，本身无请求事务，不属本门禁范围；
    - `shared/publish.rs` 是实现本体。
    """
    files = sorted((SCAN_DIR / "modules").rglob("*.rs"))
    return files


def analyze() -> tuple[list[dict], int]:
    findings: list[dict] = []
    file_count = 0
    for path in iter_sources():
        file_count += 1
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        for idx, line in enumerate(lines):
            stripped = line.strip()
            if stripped.startswith("//") or stripped.startswith("///"):
                continue
            if not any(p.search(line) for p in PUBLISH_PATTERNS):
                continue
            # 排除定义/导入行，以及已经走提交后封装的调用点
            if stripped.startswith("use ") or "fn publish" in stripped:
                continue
            if "_after_commit(" in stripped or "_with_retry(" in stripped:
                continue

            fn_name = "<top-level>"
            for back in range(idx, max(-1, idx - LOOKBACK_FN), -1):
                m = FN_PATTERN.match(lines[back])
                if m:
                    fn_name = m.group(1)
                    break

            exempt_reason = None
            for back in range(idx, max(-1, idx - LOOKBACK_EXEMPT - 1), -1):
                m = EXEMPT_PATTERN.search(lines[back])
                if m:
                    exempt_reason = m.group(1).strip()
                    break

            is_wrapper = fn_name.endswith("_with_retry") or fn_name.endswith("_after_commit")
            ok = "after_commit" in fn_name or is_wrapper or exempt_reason is not None
            findings.append(
                {
                    "file": str(path.relative_to(ROOT)),
                    "line": idx + 1,
                    "fn": fn_name,
                    "exempt": exempt_reason,
                    "ok": ok,
                    "text": stripped[:110],
                }
            )
    return findings, file_count


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="门禁模式（默认）")
    ap.add_argument("--list", action="store_true", dest="list_all", help="列出全部发布点")
    ap.add_argument("--probe", action="store_true", help="反向探针：临时注入违规点必须被判失败")
    args = ap.parse_args()

    if args.probe:
        return run_probe()

    findings, file_count = analyze()
    bad = [f for f in findings if not f["ok"]]

    if args.list_all:
        for f in findings:
            flag = "OK  " if f["ok"] else "FAIL"
            reason = f"fn={f['fn']}" + (f"，exempt={f['exempt']}" if f["exempt"] else "")
            print(f"[{flag}] {f['file']}:{f['line']}  {reason}")
            print(f"        {f['text']}")

    print(
        f"[Gate WMS-POST-COMMIT-PUBLISH] 扫描 {file_count} 个文件，"
        f"领域事件发布点 {len(findings)} 处，未挂提交后 {len(bad)} 处"
    )
    if bad:
        for f in bad:
            print(f"  ✗ {f['file']}:{f['line']}（fn={f['fn']}）{f['text']}")
        print(
            "修法：改用 crate::shared::publish::publish_all_after_commit(...) 把发布挂到请求事务提交后；"
            "确属安全的提前发布（handler 内已显式 commit / 缓存失效 / 无请求上下文的后台任务）"
            "在调用点上方 6 行内加 `// post-commit-exempt: <理由>`。"
        )
        return 1

    print("[Gate WMS-POST-COMMIT-PUBLISH] PASS")
    return 0


def run_probe() -> int:
    """反向探针：注入一处未豁免的发布调用，门禁必须变红；随后还原。"""
    target = SCAN_DIR / "modules" / "warehouse.rs"  # 请求路径模块，探针落点
    original = target.read_text(encoding="utf-8")
    marker = "// PROBE-WMS-POST-COMMIT"
    if marker in original:
        print("[probe] 目标文件已有探针残留，先清理后重试", file=sys.stderr)
        return 2

    injected = original.replace(
        "async fn publish_cache_invalidated_with_retry(",
        marker
        + "\nasync fn probe_violation_placeholder(p: &Arc<EventPublisher>) {\n"
        + "    let _ = p.publish_event(topems_shared_event::event::EventType::StockInbound, ());\n"
        + "}\n\nasync fn publish_cache_invalidated_with_retry(",
        1,
    )
    assert injected != original, "探针注入失败：未找到锚点"
    try:
        target.write_text(injected, encoding="utf-8")
        findings, _ = analyze()
        bad = [f for f in findings if not f["ok"]]
        if bad:
            print(f"[probe] 注入违规后门禁变红（{len(bad)} 处未挂提交后）→ 探针有效")
            return 0
        print("[probe] ✗ 注入违规后门禁仍然通过 → 门禁无效", file=sys.stderr)
        return 1
    finally:
        target.write_text(original, encoding="utf-8")
        print("[probe] 已还原 warehouse.rs")


if __name__ == "__main__":
    sys.exit(main())
