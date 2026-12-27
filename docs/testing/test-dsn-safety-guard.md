# 测试 DSN 安全边界（P0）

> 适用于所有会连数据库的测试，尤其是 `#[sqlx::test]`。
> 结论：**测试只允许连 `TEST_DATABASE_URL`，任何情况下都不允许回退到 `DATABASE_URL`。**

## 真实事故案例（2026-11-18）

一次落点测试（audit landing）在本地执行时，`.env` 中的 `DATABASE_URL` 仍指向 `topems_prod`。
`#[sqlx::test]` 在测试体执行前读取的正是 `DATABASE_URL`，于是测试进程直接连到生产库并：

1. `CREATE SCHEMA ut_audit_landing`；
2. 写入 1 行测试数据；
3. `DROP SCHEMA ut_audit_landing CASCADE`。

事后核查无残留，但这是一次**实际发生的生产写入**。同一根因还导致 `ledger-ddl-drift` 门禁把
「账本为空」误判了一次——测试/门禁读到的是生产连接，而不是测试库。

### 为什么不能依赖 `DATABASE_URL`

- `DATABASE_URL` 是**运行时配置**，`.env` 里默认就是生产连接串；测试进程和业务进程共用它。
- `#[sqlx::test]` 的连接串解析发生在测试体之前，测试代码内部再做任何断言都来不及。
- sqlx 使用 `dotenvy` 读取环境变量：**进程里已存在的 `DATABASE_URL` 优先**，`.env` 只在缺失时兜底。
  因此只要有人忘记覆盖，测试就会静默连生产。
- `#[sqlx::test]` 会在目标连接上创建/删除临时数据库。它不仅能写数据，还能执行 DDL。

所以：**生产连接串不能作为测试的默认值存在。测试 DSN 必须是独立、显式、可校验的。**

## 护栏设计

新增 crate [lib/test-support](../../lib/test-support/src/lib.rs)，提供：

| 能力 | 行为 |
| --- | --- |
| DSN 来源 | 只读进程环境变量 `TEST_DATABASE_URL`；不读 `.env`，不读 `DATABASE_URL` |
| 未设置/为空 | 进程启动即 panic（`SIGABRT`），明确提示如何设置（**只枚举用例清单阶段除外**，见下节） |
| 生产库名 | `topems_prod`、`topems_prod_*`、`*_prod`、`prod`、`production` → panic |
| 生产角色 | `topems_prod`、`prod` → panic |
| 生产主机 | `192.168.110.115` 或主机名含 `prod` → panic |
| 报错内容 | 打印来源、打码后的实际 DSN、解析出的 user/host/port/database |
| 通过后 | 把进程内 `DATABASE_URL` 覆盖为同一 DSN，确保 sqlx 只连测试库 |
| 生效时机 | 测试二进制启动期（`init_array` / `__mod_init_func` / `.CRT$XCU`），早于任何测试 |

### 守卫放行的两个阶段（2026-12-27）

守卫挂在 `init_array`，在执行 `main` 之前就校验 DSN。而 `cargo nextest` 起步会先让**每个**测试
二进制跑一次 `--list --format terse` 来枚举用例；只要某个二进制链接了守卫（`svc/*/src` 里的
`#[cfg(test)] mod tests`、或 `tests/*.rs` 都会链接），且当时 `TEST_DATABASE_URL` 为空，进程就会在
列表阶段 `SIGABRT`，与用例本身是否跳过无关。

2026-12-26 起 CI 的「无库段」步骤本就要求 DSN 为空（否则直连库用例会在 schema 回放前 42P01），
两者互相打死：main run `52080291606` / job `161060519657` 实测
`for topems-finance::bin/topems-finance … --list … aborted with signal 6`。

因此 `__sqlx_dsn_guard_entry` 对「只枚举清单」放行，判据两条任一命中：

1. `NEXTEST_EXECUTION_MODE=list`（cargo-nextest 在枚举阶段设置）；
2. 命令行含 `--list` 这个**完整**参数（读 `/proc/self/cmdline`；`init_array` 阶段不能依赖
   `std::env::args()`，它的 `ARGV` 要到 `lang_start` 才填）。

只放行枚举、不放行执行：真跑用例时上述两条都不成立，缺失 DSN 依旧硬失败，生产特征拦截不受影响。

**第二道放行：显式声明的「无库段」**（`TOPEMS_TEST_DSN_GUARD=off`）

仅列清单放行还不够。CI 的「无库段」步骤既要跑用例、又必须没有 DSN，于是进程一启动就被
`init_array` 守卫 abort——连纯静态用例（finance 的棘轮 / 聚合 roundtrip）都跑不成：
2026-12-27 job `161157470727` 实测 `topems-finance` 16 条纯用例 `SIGABRT`，
`6166 passed / 16 failed / 526 skipped`，整步判红。

因此该步骤显式设 `TOPEMS_TEST_DSN_GUARD=off`，守卫在该进程内直接返回：

- 只有 CI 的「Run unit tests with nextest (no database required)」会设置它；
- 该段没有 `TEST_DATABASE_URL`，需要库的用例走 `try_test_database_url()` → `None` → SKIP；
- 有库的步骤（db 分片、集成步骤）不设该变量，守卫照旧强校验，缺 DSN / 命中生产特征仍然硬失败。

在本地跑单测时不要设它——设了等于关掉这道生产库护栏。

接入方式：在包含 `#[sqlx::test]` 的测试目标里增加一行

```rust
topems_test_support::sqlx_dsn_guard!();
```

本轮已接入全部 57 个使用 `#[sqlx::test]` 的测试文件。

## 使用方式

```bash
export TEST_DATABASE_URL="postgres://topems_test_runner@localhost:5432/topems_test_runner"
cargo test -p <crate> --test <test-target>
```

验证时建议同时清掉 `DATABASE_URL`，确认测试不依赖它：

```bash
env -u DATABASE_URL TEST_DATABASE_URL="postgres://topems_test_runner@localhost:5432/topems_test_runner" \
  cargo test -p <crate> --test <test-target>
```

## 实际报错样例

未设置 `TEST_DATABASE_URL`（且 `DATABASE_URL` 仍指向生产）：

```text
[test-dsn] 拒绝启动：进程环境变量 TEST_DATABASE_URL 未设置或为空。
  #[sqlx::test] 只允许使用 TEST_DATABASE_URL，不会回退到 DATABASE_URL（后者可能指向生产库）。
  示例：export TEST_DATABASE_URL=postgres://topems_test_runner@localhost:5432/topems_test_runner
```

`TEST_DATABASE_URL` 指向生产：

```text
[test-dsn] 拒绝连接生产环境：进程环境变量 TEST_DATABASE_URL 命中生产特征（database=topems_prod）。
  来源：进程环境变量 TEST_DATABASE_URL
  实际值：postgres://topems_prod:***@192.168.110.115:5432/topems_prod
  解析结果：user=topems_prod host=192.168.110.115 port=5432 database=topems_prod
  请把 TEST_DATABASE_URL 指向专用测试库（例如 topems_test_runner），测试不会回退到 DATABASE_URL。
```

## 硬编码 DSN 的收敛

原先把 `postgres://topems:topems_secret@localhost:5432/topems` 写死在测试里的 17 个文件，
已统一改为：

```rust
fn test_database_url() -> String {
    std::env::var("TEST_DATABASE_URL").expect(
        "[test-dsn] 未设置 TEST_DATABASE_URL：测试库 DSN 必须显式提供，禁止回退到 DATABASE_URL 或硬编码开发库",
    )
}
```

缺失环境变量时直接失败，不再静默回退到开发库。

## 迁移侧同口径（D-9，2026-11-20）

测试侧只认 `TEST_DATABASE_URL`；迁移侧只认调用方显式给出的连接（`--dsn` / 既有显式变量），
两侧都**不再有 socket 回落与内置默认值**，缺参数即失败。

### 改动清单

| 文件 | 改动 |
| --- | --- |
| [scripts/migration/apply-forward.sh](../../scripts/migration/apply-forward.sh) | `--db` 模式要求显式 `PGHOST`/`PGUSER`，删除 `/tmp` 与内置用户的回落 |
| [scripts/dev/run-migration-drill.sh](../../scripts/dev/run-migration-drill.sh) | DSN 只认 `MIGRATION_DRILL_DB_URL` → `TEST_DATABASE_URL`；删除 `.env`/`DATABASE_URL`/`postgresql:///postgres` 回落与「无口令即转 socket」分支 |
| [scripts/migration/check-pending-ddl.mjs](../../scripts/migration/check-pending-ddl.mjs) | 删除 `.env` 的 `MIGRATE_URL` 回落；`--db`/`MIGRATION_DDL_DB_URL`/`DATABASE_URL` 缺失即退出 2 |
| [scripts/migration/rebuild-from-baseline.sh](../../scripts/migration/rebuild-from-baseline.sh) | `PGHOST`/`PGUSER` 改为必填 |
| [scripts/migration/rebuild-verify-classified.sh](../../scripts/migration/rebuild-verify-classified.sh) | `PGHOST`/`PGUSER` 改为必填 |
| [scripts/migration/gen-baseline.sh](../../scripts/migration/gen-baseline.sh) | 对照链差集要求显式 `PGHOST`/`PGUSER` |
| [scripts/db/drop-shadow-tables-step2.sh](../../scripts/db/drop-shadow-tables-step2.sh) | 删除内置 DSN 默认值，`DSN` 必填 |
| [scripts/test/run-iam-tests.sh](../../scripts/test/run-iam-tests.sh) | 探活改用 `TEST_DATABASE_URL`，未设置即失败 |
| [scripts/test/run-core-tests.sh](../../scripts/test/run-core-tests.sh) | 探活改用 `TEST_DATABASE_URL`，未设置即失败 |
| [scripts/ci/check-no-prod-dsn-defaults.sh](../../scripts/ci/check-no-prod-dsn-defaults.sh) | 新增第 5 段：扫描迁移/测试入口的 `PGHOST/PGUSER/PGDATABASE` 回落与内置 DSN 默认值，命中即失败 |

### 不在本次范围

| 文件 | 原因 |
| --- | --- |
| `scripts/dev/web_smoke_precommit.sh`、`scripts/mobile_smoke_precommit.sh` | 使用专用 smoke 库，已有非生产边界；不连测试库也不连生产 |
| `scripts/db/provision-env.sh` | 建库/授权工具，socket 是其显式入参；调用 `apply-forward --db` 时已显式传 `PGHOST`/`PGUSER` |
| `scripts/lib/common.sh`、`scripts/lib/db.sh` 等开发运行时助手 | 面向本地开发库，不属于测试/迁移入口 |

### CI 与本地同一判定

- CI 由 workflow 显式导出 `TEST_DATABASE_URL`；本地由 `.env` 或 shell 导出同名变量。
- 两条路径都走同一个 `sqlx_dsn_guard!()` 启动期校验；缺失或命中生产特征同样是硬失败。
- 迁移脚本在两种环境下同样只接受显式 DSN/连接参数，不再存在「本地有默认、CI 没有」的分叉。

## 已知残留

- 大量非 `#[sqlx::test]` 的集成测试仍有 `if !ensure_db_available() { return; }` 之类的
  「环境缺失即早退」写法；本轮按计划未改动，见
  [test-ignore-triage-2026-11-18](../audit/2026-11/test-ignore-triage-2026-11-18.md)。
- 新增 `#[sqlx::test]` 文件时必须手动加 `sqlx_dsn_guard!();`；后续可考虑宏化封装。
