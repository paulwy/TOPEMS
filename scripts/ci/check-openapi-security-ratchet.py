#!/usr/bin/env python3
"""Gate OA: OpenAPI 空 security 占位棘轮（12-06-04）。

空占位 `security(("BearerAuth" = []))` 在 OpenAPI 语义里是「无需认证」，与运行时
权限门相反。12-06 已回填三批（重复空行 29 / finance 188 / mes·lims·erp 139），
本门把剩余计数锁在基线：**超过即 FAIL，下降时提示可下调**，防止新端点继续沿用空占位。

分类参考 docs/audit/2026-12/2026-12-06-openapi-security-回填审计.md：
剩余主要是 `_doc_` 文档占位函数（无真实 handler）与无模块码的 portal/communication，
需人工定性，不允许脚本再造码。

用法：
  python3 scripts/ci/check-openapi-security-ratchet.py --check
  python3 scripts/ci/check-openapi-security-ratchet.py --update
"""
import argparse
import glob
import json
import os
import sys

BASELINE = "config/openapi-security-ratchet.json"
NEEDLE = 'security(("BearerAuth" = []))'


def count_placeholders():
    total = 0
    per = {}
    for f in glob.glob("svc/*/src/**/*.rs", recursive=True):
        src = open(f, encoding="utf-8", errors="ignore").read()
        c = src.count(NEEDLE)
        if not c:
            continue
        total += c
        mod = f.split("/")[1]
        per[mod] = per.get(mod, 0) + c
    return total, per


def selftest():
    """临时仓库里造「空 security 占位」端点：基线 1 条时放行，2 条即 FAIL。"""
    import subprocess
    import tempfile

    fails = []
    with tempfile.TemporaryDirectory() as tmp:
        svc = os.path.join(tmp, "svc", "demo", "src")
        os.makedirs(svc, exist_ok=True)
        os.makedirs(os.path.join(tmp, "config"), exist_ok=True)
        doc = os.path.join(svc, "routes.rs")
        base = os.path.join(tmp, "config", "openapi-security-ratchet.json")

        def write(n):
            body = "\n".join('    %s' % NEEDLE for _ in range(n))
            open(doc, "w", encoding="utf-8").write("fn routes() {\n%s\n}\n" % body)

        def json_baseline(n):
            json.dump({"baseline": n, "per_module": {}}, open(base, "w", encoding="utf-8"))

        def run():
            return subprocess.run(
                [sys.executable, os.path.abspath(__file__), "--check"],
                cwd=tmp,
                capture_output=True,
                text=True,
            )

        # 1) 持平 → PASS
        write(1); json_baseline(1)
        r = run()
        if r.returncode != 0:
            fails.append("基线内占位未放行 exit=%d" % r.returncode)
        # 2) 超基线 → FAIL
        write(2)
        r = run()
        if r.returncode != 1:
            fails.append("超基线未置红 exit=%d" % r.returncode)
        # 3) 下降 → 仍 PASS（并提示可下调）
        write(0); json_baseline(1)
        r = run()
        if r.returncode != 0:
            fails.append("计数下降未放行 exit=%d" % r.returncode)
        elif "可下调" not in r.stdout:
            fails.append("下降未提示可下调")

    if fails:
        print("[openapi-security-ratchet-selftest] SELFTEST FAIL")
        for f in fails:
            print("  - " + f)
        return 1
    print("[openapi-security-ratchet-selftest] SELFTEST PASS：持平/下降放行，超基线置红")
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--update", action="store_true", help="把基线下调/更新为当前计数")
    ap.add_argument("--selftest", action="store_true", help="自证：反证棘轮两向生效")
    args = ap.parse_args()

    if args.selftest:
        sys.exit(selftest())

    total, per = count_placeholders()
    if not os.path.exists(BASELINE):
        print("[Gate OA] FAIL: 缺少基线 %s" % BASELINE)
        sys.exit(1)
    data = json.load(open(BASELINE, encoding="utf-8"))
    base = int(data.get("baseline", 0))
    detail = " ".join("%s=%d" % (k, v) for k, v in sorted(per.items(), key=lambda x: -x[1]))

    if args.update:
        data["baseline"] = total
        data["per_module"] = per
        json.dump(data, open(BASELINE, "w", encoding="utf-8"), ensure_ascii=False, indent=2)
        open(BASELINE, "a", encoding="utf-8").write("\n")
        print("[Gate OA] 基线已更新为 %d" % total)
        return

    if total > base:
        print("[Gate OA] FAIL: 空 security 占位 %d > 基线 %d" % (total, base))
        print("  明细：%s" % detail)
        print("  新增端点请写具体权限码；确需豁免的，在 PR 说明后下调基线（--update）。")
        sys.exit(1)

    state = "可下调" if total < base else "持平"
    print("[Gate OA] PASS: 空 security 占位 %d / 基线 %d（%s）" % (total, base, state))
    print("  明细：%s" % detail)


if __name__ == "__main__":
    main()
