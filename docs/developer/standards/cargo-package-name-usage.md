# Cargo 包名引用规范

**一句话：脚本里 `cargo ... -p` 后面永远写包名，不写目录名；包名从该 crate 的 `Cargo.toml [package] name` 取。**

## 为什么

目录名与包名系统性不一致，28 个 `svc/*` 全部带 `topems-` 前缀，子 crate 还会出现下划线：

| 目录 | 包名 |
|---|---|
| `svc/unified-core` | `topems-unified-core` |
| `svc/master-data` | `topems-master-data` |
| `lib/shared-core` | `topems-shared-core` |
| `lib` | `topems-shared` |
| `tools/route-graph` | `route-graph` |

按目录名拼 `-p unified-core` 不会编译出任何东西，只会得到
`package ID specification 'unified-core' did not match any packages`。
2026-12-12 的 `scripts/dev/preflight.sh --rust` 就是这样：一次真实的编译阻断（#1553 注解少个逗号）
被工具自身的包名错误盖住，多花了一轮排查。

## 怎么写

Shell 脚本按目录定位 crate 时，统一走 `scripts/lib/crate-pkg.sh`：

```bash
source scripts/lib/crate-pkg.sh
pkg="$(crate_pkg_name svc/unified-core)" || pkg="unified-core"   # 取不到才回退，并说明原因
cargo clippy -p "$pkg" --all-targets -- -D warnings
```

- 支持 `svc/x`、`lib/x`、`tools/x`、`lib` 自身，以及裸目录名（按 `svc` → `lib` → `tools` 探测）。
- 只读 `[package]` 段，不会误取 `[lib]` / `[[bin]]` 的 `name`。
- Node/Python 脚本如果需要包名，从同一份 `Cargo.toml` 读，不要维护第二张映射表。

## 门禁

`scripts/ci/check-cargo-pkg-names.py`（Gate CPN，pre-commit + CI 自证）扫
`scripts/`、`lefthook.yml`、`.github/workflows/*.yml` 里的 `cargo -p` 字面量，
与 workspace 真实包名集合比对，写错即红。

- 动态写法（`-p "$p"`、`-p ${pkg}`、`-p <pkg>`）跳过——静态无法判定。
- 历史遗留名字确需保留时登记到 `scripts/ci/cargo-pkg-name-allowlist.json`（`allowed_unknown`，每项写理由）。
- 注释行与同一行带 `cpn-ignore` 的写法不计入（示例不是调用）。

## 不要做的事

- 不要手写「目录 → 包名」映射表：新增 crate 必然漏。
- 不要让门禁按名字猜（例如去掉 `topems-` 前缀或把 `-` 换 `_`）：`lib` → `topems-shared` 这类映射猜不出来。
- 不要为了过门禁把错误包名塞进 allowlist。
