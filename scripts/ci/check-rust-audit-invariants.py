#!/usr/bin/env python3
"""Rust 审计豁免的"零暴露"不变量守卫。

`cargo audit` 的 ignore 是**人工判断**，会随时间腐化：今天"ES 算法零使用"成立，
明天有人加一行 `Algorithm::ES256` 就失效，而门禁仍然绿。本脚本把每条 ignore
的前提写成可执行的断言，前提一旦不成立即阻断，强制回头复核豁免是否还有效。

覆盖的不变量（与 docs/security/audit-ignore-registry.md 一一对应）：

| 不变量 | 对应 ignore | 断言 |
|---|---|---|
| sqlite-off | RUSTSEC-2026-0459 (libsqlite3-sys) | 无任何 Cargo.toml 在 sqlx 特性里开 sqlite；源码无 `sqlx::sqlite`/`SqlitePool`/`sqlite::` |
| no-ecdsa | RUSTSEC-2026-0387 (crypto-bigint) | 源码无 `Algorithm::ES256/ES384/EdDSA`，无 `p256::`/`p384::`/`k256::` 直接引用 |
| rsa-vendored | RUSTSEC-2023-0071 (rsa) | `[patch.crates-io] rsa` 指向存在目录，且 Cargo.lock 的 rsa 条目无 `source`（确为本地补丁版） |
| registry-sync | 全部 | `.cargo/audit.toml` 的 ignore 集合与 registry 表格行严格双向一致 |

用法：python3 scripts/ci/check-rust-audit-invariants.py
退出码：0 全部成立；1 有不变量被打破（说明豁免需要重新评估）。
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# 源码扫描范围（不含 vendor：补丁源码本身不是调用点）
SOURCE_DIRS = ["lib", "svc", "tools", "apps/desktop/src-tauri/src"]

CARGO_MANIFESTS_GLOB = "Cargo.toml"


def iter_source_files() -> list[Path]:
    files: list[Path] = []
    for rel in SOURCE_DIRS:
        base = ROOT / rel
        if not base.exists():
            continue
        files.extend(p for p in base.rglob("*.rs") if "target" not in p.parts)
    return files


def check_sqlite_off(failures: list[str]) -> None:
    for manifest in ROOT.rglob("Cargo.toml"):
        if "target" in manifest.parts or "node_modules" in manifest.parts:
            continue
        for lineno, line in enumerate(manifest.read_text(encoding="utf-8").splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("#"):
                continue
            if "sqlx" in stripped and "sqlite" in stripped:
                rel = manifest.relative_to(ROOT)
                failures.append(
                    f"[sqlite-off] {rel}:{lineno} sqlx 启用了 sqlite 特性 → "
                    "RUSTSEC-2026-0459 的豁免前提失效，必须移除该 ignore 并升级 libsqlite3-sys"
                )
    for src in iter_source_files():
        text = src.read_text(encoding="utf-8", errors="ignore")
        for needle in ("sqlx::sqlite", "SqlitePool", "SqliteConnectOptions"):
            if needle in text:
                rel = src.relative_to(ROOT)
                failures.append(
                    f"[sqlite-off] {rel} 出现 {needle} → sqlite 后端被实际使用，"
                    "RUSTSEC-2026-0459 豁免不再成立"
                )


def check_no_ecdsa(failures: list[str]) -> None:
    for src in iter_source_files():
        text = src.read_text(encoding="utf-8", errors="ignore")
        for alg in ("Algorithm::ES256", "Algorithm::ES384", "Algorithm::EdDSA"):
            if alg in text:
                rel = src.relative_to(ROOT)
                failures.append(
                    f"[no-ecdsa] {rel} 使用 {alg} → p256/p384/ed25519 路径被激活，"
                    "RUSTSEC-2026-0387(crypto-bigint) 豁免不再成立"
                )
        for crate in ("p256::", "p384::", "k256::"):
            if crate in text and "use " in text:
                rel = src.relative_to(ROOT)
                failures.append(
                    f"[no-ecdsa] {rel} 直接引用 {crate} → 同上，crypto-bigint 豁免失效"
                )


def check_rsa_vendored(failures: list[str]) -> None:
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    patch = (cargo.get("patch") or {}).get("crates-io") or {}
    rsa_patch = patch.get("rsa")
    if not rsa_patch or "path" not in rsa_patch:
        failures.append(
            "[rsa-vendored] Cargo.toml 缺少 [patch.crates-io] rsa 本地补丁 → "
            "Marvin 缓解丢失，RUSTSEC-2023-0071 豁免不再成立"
        )
        return
    path = ROOT / rsa_patch["path"]
    if not path.exists():
        failures.append(f"[rsa-vendored] patch 路径不存在：{rsa_patch['path']}")

    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    blocks = re.split(r"\n\[\[package\]\]\n", lock)
    for block in blocks:
        if re.search(r'name = "rsa"', block):
            if "source = " in block:
                failures.append(
                    "[rsa-vendored] Cargo.lock 中 rsa 仍来自 registry（未被 patch 覆盖）→ "
                    "vendor/rsa 的 implicit rejection 补丁未生效"
                )
            break
    else:
        failures.append("[rsa-vendored] Cargo.lock 中找不到 rsa 条目")


def check_registry_sync(failures: list[str]) -> None:
    audit_toml = ROOT / ".cargo" / "audit.toml"
    if not audit_toml.exists():
        return
    text = audit_toml.read_text(encoding="utf-8")
    # 只取 ID 本体（不带引号）：注释里出现同样的 ID 不影响一致性判断
    ids_in_toml = sorted(set(re.findall(r"RUSTSEC-\d{4}-\d{4}", text)))

    registry = ROOT / "docs" / "security" / "audit-ignore-registry.md"
    if not registry.exists():
        failures.append("[registry-sync] 缺少 docs/security/audit-ignore-registry.md")
        return
    ids_in_registry = sorted(set(re.findall(r"RUSTSEC-\d{4}-\d{4}", registry.read_text(encoding="utf-8"))))

    missing_in_registry = [i for i in ids_in_toml if i not in ids_in_registry]
    missing_in_toml = [i for i in ids_in_registry if i not in ids_in_toml]
    if missing_in_registry:
        failures.append(f"[registry-sync] 登记表缺少：{', '.join(missing_in_registry)}")
    if missing_in_toml:
        failures.append(f"[registry-sync] audit.toml 已无对应 ignore（登记表需清理）：{', '.join(missing_in_toml)}")


def selftest() -> int:
    """反证四组不变量：先造一个「全部成立」的假仓库，再逐项打破。

    这些断言的形态都是「全仓搜不到某个东西」——搜不到永远为真，所以必须有
    「故意放进去一件就必须红」的证据，否则无法区分「真的零暴露」与「扫描根写错」。
    """
    import tempfile

    global ROOT

    bad: list[str] = []
    tmp = Path(tempfile.mkdtemp(prefix="rust-inv-"))
    old_root = ROOT
    try:
        (tmp / "lib").mkdir(parents=True)
        (tmp / "vendor" / "rsa").mkdir(parents=True)
        (tmp / ".cargo").mkdir(parents=True)
        (tmp / "docs" / "security").mkdir(parents=True)
        (tmp / "Cargo.toml").write_text(
            '[workspace]\nmembers = []\n\n[patch.crates-io]\nrsa = { path = "vendor/rsa" }\n',
            encoding="utf-8",
        )
        (tmp / "Cargo.lock").write_text(
            '[[package]]\nname = "rsa"\nversion = "0.9.6"\n\n[[package]]\nname = "sqlx"\nversion = "0.8.0"\n',
            encoding="utf-8",
        )
        (tmp / "lib" / "a.rs").write_text("pub fn ping() -> &'static str { \"pong\" }\n", encoding="utf-8")
        (tmp / ".cargo" / "audit.toml").write_text('[advisories]\nignore = ["RUSTSEC-2023-0071"]\n', encoding="utf-8")
        (tmp / "docs" / "security" / "audit-ignore-registry.md").write_text(
            "| RUSTSEC-2023-0071 | rsa | 本地补丁 |\n", encoding="utf-8"
        )

        ROOT = tmp

        def run() -> list[str]:
            fs: list[str] = []
            check_sqlite_off(fs)
            check_no_ecdsa(fs)
            check_rsa_vendored(fs)
            check_registry_sync(fs)
            return fs

        if fs := run():
            bad.append(f"干净假仓库被误判：{fs[:2]}")

        (tmp / "lib" / "b.rs").write_text("fn f() { let _ = SqlitePool::connect(\"x\"); }\n", encoding="utf-8")
        if not any("sqlite-off" in x for x in run()):
            bad.append("源码出现 SqlitePool 未命中 sqlite-off")
        (tmp / "lib" / "b.rs").unlink()

        (tmp / "lib" / "c.rs").write_text("fn f() { use p256::SecretKey; }\n", encoding="utf-8")
        if not any("no-ecdsa" in x for x in run()):
            bad.append("直接引用 p256:: 未命中 no-ecdsa")
        (tmp / "lib" / "c.rs").unlink()

        (tmp / "Cargo.lock").write_text(
            '[[package]]\nname = "rsa"\nversion = "0.9.6"\nsource = "registry+https://x"\n',
            encoding="utf-8",
        )
        if not any("rsa-vendored" in x for x in run()):
            bad.append("rsa 仍来自 registry 未命中 rsa-vendored")
        (tmp / "Cargo.lock").write_text(
            '[[package]]\nname = "rsa"\nversion = "0.9.6"\n', encoding="utf-8"
        )

        (tmp / "docs" / "security" / "audit-ignore-registry.md").write_text("| 无 | - | - |\n", encoding="utf-8")
        if not any("registry-sync" in x for x in run()):
            bad.append("登记表缺 ID 未命中 registry-sync")
    finally:
        ROOT = old_root
        import shutil

        shutil.rmtree(tmp, ignore_errors=True)

    if bad:
        print("[Gate RUST-AUDIT-INV] SELFTEST FAIL", file=sys.stderr)
        for b in bad:
            print(f"  - {b}", file=sys.stderr)
        return 1
    print("[Gate RUST-AUDIT-INV] SELFTEST PASS：干净放行 / sqlite·ecdsa·registry 版本·登记表同步 四处各命中")
    return 0


def main() -> int:
    failures: list[str] = []
    check_sqlite_off(failures)
    check_no_ecdsa(failures)
    check_rsa_vendored(failures)
    check_registry_sync(failures)

    if failures:
        print("[FAIL] Rust 审计豁免的零暴露前提被打破：")
        for item in failures:
            print(f"  - {item}")
        print("\n修复：要么恢复零暴露（移除触发代码/特性），要么移除对应 ignore 并真正升级依赖。")
        return 1

    print("[OK] 4 组不变量成立：sqlite-off / no-ecdsa / rsa-vendored / registry-sync")
    return 0


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    sys.exit(main())
