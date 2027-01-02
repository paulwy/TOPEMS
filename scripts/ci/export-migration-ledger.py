#!/usr/bin/env python3
"""导出 `public._sqlx_migrations` 账本快照（JSON），供评审侧离线对账。

为什么需要
----------
`check-migration-immutability.py`（I1）与 `check-migration-order.py`（R2）都要连库才真跑，
**CI 里没有接线**：`.github/workflows` 无引用，只有 lefthook pre-commit、`run-gate-selftests.sh
--selftest` 和本仓的 patrol。于是「改号」「改已应用迁移的字节 + 同步改 checksums.txt」这类
改动对 CI 是完全不可见的——checksums.txt 由 PR 自己改，校验是自证闭环。

2027-01-02 #2740（`20261228154651 → 20270102081600` 改号）即此形：`/pulls/2740/files` 报
`status=renamed`（不是 removed + added），checksums/manifest 自洽 → 任何只看仓库文件的判据都会
放行。唯一能反证的证据是**库里的账本**：旧号有没有 success 行。

因此把账本导成快照，让评审侧（没有 psql、也拿不到 prod 连接的机器）读快照做三件事：
  1. 该 PR 的版本号是否已在 success 集合里 → 在，说明是「改已应用迁移 / 新文件复用已用版本号」；
  2. `version > anchor` 的 success 行 checksum 与 head 文件 sha384 是否一致；
  3. 快照是否够新（陈旧快照只能标「未验证」，不能当证据）。

输入契约（psql 侧，见 patrol 的调用）
------------------------------------
    psql "$DSN" -tA -F'|' -c "select version::text, encode(checksum,'hex'), success::text,
                              installed_on::text from public._sqlx_migrations order by version"

每行 `version|checksum_hex|success|installed_on`。历史手工记账的 checksum 可能不是 48 字节
sha384（`manual-via-migrate-sh` 约定），这类行保留但标 `unbound: true`（与 I2「只 INFO 不判红」
同口径），不因此让导出失败。

用法
----
  ... | python3 scripts/ci/export-migration-ledger.py --source prod --out ops/patrol/ledger-latest.json
  python3 scripts/ci/export-migration-ledger.py --in /tmp/ledger.raw --out /tmp/ledger.json
  python3 scripts/ci/export-migration-ledger.py --selftest        # 五组夹具，逐条断言

退出码：0 正常；2 参数错；3 输入为空（库返回空说明账本/连接异常，调用方只能记 NOTE）。
"""
import argparse
import datetime
import hashlib
import json
import os
import sys

SCHEMA = "topems-migration-ledger/1"
# 版本 0 是 prod 基线里的 `create schemas` 行（见 database/baseline/prod_ledger_*.sql），必须收
MIN_VERSION = 0
SHA384_HEX_LEN = 96


def _now():
    local = datetime.datetime.now().astimezone()
    utc = local.astimezone(datetime.timezone.utc)
    return (local.isoformat(timespec="seconds"),
            utc.strftime("%Y-%m-%dT%H:%M:%SZ"))


def parse_rows(text):
    """账本文本 → (rows, warns)。rows 按 version 升序且去重（重复版本记 warn，保留首条）。"""
    rows, warns, seen = [], [], set()
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("--"):
            continue
        parts = line.split("|")
        if len(parts) < 3:
            warns.append("第 %d 行字段不足 3 段，已跳过：%s" % (lineno, line[:80]))
            continue
        ver_s, ck_s, ok_s = parts[0].strip(), parts[1].strip().lower(), parts[2].strip().lower()
        try:
            ver = int(ver_s)
        except ValueError:
            warns.append("第 %d 行 version 不是整数，已跳过：%s" % (lineno, ver_s[:40]))
            continue
        if ver < MIN_VERSION:
            warns.append("第 %d 行 version=%d 非法（< %d），已跳过" % (lineno, ver, MIN_VERSION))
            continue
        if ver in seen:
            warns.append("version %d 重复出现，保留首条" % ver)
            continue
        seen.add(ver)
        unbound = not (len(ck_s) == SHA384_HEX_LEN and all(c in "0123456789abcdef" for c in ck_s))
        if unbound:
            warns.append("version %d 的 checksum 不是 48 字节 sha384（历史手工记账），标 unbound" % ver)
        rows.append({
            "version": ver,
            "checksum": ck_s,
            "success": ok_s in ("t", "true", "1"),
            "unbound": unbound,
        })
    rows.sort(key=lambda r: r["version"])
    return rows, warns


def build_doc(rows, warns, source, generated_at, generated_at_utc):
    digest_src = "\n".join("%d|%s|%d" % (r["version"], r["checksum"], 1 if r["success"] else 0)
                           for r in rows)
    doc = {
        "schema": SCHEMA,
        "generated_at": generated_at,
        "generated_at_utc": generated_at_utc,
        "source": source,
        "rows_count": len(rows),
        "success_count": sum(1 for r in rows if r["success"]),
        "max_version": rows[-1]["version"] if rows else 0,
        "min_version": rows[0]["version"] if rows else 0,
        "digest": hashlib.sha256(digest_src.encode("utf-8")).hexdigest(),
        "rows": rows,
    }
    if warns:
        doc["warns"] = warns
    return doc


def write_json(path, doc):
    tmp = path + ".tmp.%d" % os.getpid()
    with open(tmp, "w", encoding="utf-8") as fh:
        json.dump(doc, fh, ensure_ascii=False, separators=(",", ":"))
        fh.write("\n")
    os.replace(tmp, path)


def run_selftest():
    cases = []

    def check(name, cond, detail=""):
        cases.append((name, cond, detail))

    text_ok = "\n".join([
        "0|fe3706b48a94e665a1014ab0598b019eac23ed88fff70d996db0cc925e8f1969"
        "5f59195f58bc19857287657552203d3d|t|2026-10-26 14:01:29+08",
        "20261210170000|" + "a" * 96 + "|t|2026-12-10 17:00:00+08",
        "20261229170844|" + "b" * 96 + "|f|2026-12-29 17:08:44+08",
    ])
    rows, warns = parse_rows(text_ok)
    check("正常三行 → 三行全收、无 warn", len(rows) == 3 and not warns, str(warns))
    check("max_version 取最大版本", rows[-1]["version"] == 20261229170844, rows[-1])
    check("version=0 的基线行可收（prod 账本首行就是 0）", rows[0]["version"] == 0, rows[0])
    check("success=f 判为 False", rows[-1]["success"] is False, rows[-1])

    doc = build_doc(rows, warns, "prod", "t", "t")
    check("digest 稳定且 64 hex", len(doc["digest"]) == 64, doc["digest"])
    check("success_count 只数 success", doc["success_count"] == 2, doc["success_count"])

    text_bad = "\n".join([
        "not-a-version|x|t|now",
        "20261210170000|short|t|now",
        "20261210170000|" + "c" * 96 + "|t|now",
        "|  |",
        "20261212170000|" + "d" * 96 + "|t|now",
    ])
    rows2, warns2 = parse_rows(text_bad)
    check("非法 version 行跳过并记 warn",
          len(rows2) == 2 and any("不是整数" in w for w in warns2), warns2)
    check("重复版本只留首条并记 warn", any("重复" in w for w in warns2), warns2)
    check("非 sha384 checksum 标 unbound",
          rows2[0]["unbound"] is True and rows2[1]["unbound"] is False, rows2)

    rows3, _ = parse_rows("")
    check("空输入 → 空 rows（调用方按退出码 3 处理）", rows3 == [], rows3)

    bad = 0
    for name, cond, detail in cases:
        print("%s %s" % ("✓ PASS" if cond else "✗ FAIL", name))
        if not cond:
            bad += 1
            print("   实际：%s" % (detail,))
    print("自证结果：%d/%d 通过" % (len(cases) - bad, len(cases)))
    return 0 if bad == 0 else 1


def main():
    ap = argparse.ArgumentParser(description="导出 _sqlx_migrations 账本快照（JSON）")
    ap.add_argument("--in", dest="infile", default="", help="psql -tA -F'|' 输出文件；不给则读 stdin")
    ap.add_argument("--out", default="", help="输出 JSON 路径（原子写）；给了才落盘")
    ap.add_argument("--source", default="unknown", help="来源标签，例如 prod / staging / drill")
    ap.add_argument("--selftest", action="store_true", help="离线自证（不连库、不读 stdin）")
    args = ap.parse_args()

    if args.selftest:
        return run_selftest()

    text = ""
    if args.infile:
        try:
            with open(args.infile, "r", encoding="utf-8", errors="replace") as fh:
                text = fh.read()
        except OSError as exc:
            print("读取 %s 失败：%s" % (args.infile, exc), file=sys.stderr)
            return 2
    else:
        text = sys.stdin.read()

    rows, warns = parse_rows(text)
    if not rows:
        print("账本为空（psql 无输出或 _sqlx_migrations 无记录）：不生成快照，避免下游把空账本当"
              "「什么都没应用」来判", file=sys.stderr)
        return 3

    gen, gen_utc = _now()
    doc = build_doc(rows, warns, args.source, gen, gen_utc)
    if args.out:
        write_json(args.out, doc)
        print("wrote %s rows=%d max=%d success=%d warns=%d"
              % (args.out, doc["rows_count"], doc["max_version"], doc["success_count"],
                 len(warns)))
    else:
        print(json.dumps(doc, ensure_ascii=False, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
