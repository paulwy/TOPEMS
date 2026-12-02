# cargo audit 忽略登记表（Audit Ignore Registry）

本表登记 `.cargo/audit.toml` 中所有 `[advisories].ignore` 条目，供审查与追溯。
新增/删除 ignore 必须同步更新本表与 `.cargo/audit.toml`。

| ID | 日期 | Crate | 漏洞类型 | 忽略理由 | 关联修复/补丁 |
|---|---|---|---|---|---|
| RUSTSEC-2023-0071 | 2026-10-22 | rsa 0.9.x | Timing side-channel（Marvin Attack） | 见下 | `vendor/rsa` 私有补丁（implicit rejection） |
| RUSTSEC-2026-0253 | 2026-10-07 | lru 0.16.4 | unsound（catch_unwind+panic Drop 路径） | 本仓无触发用法，随 async-graphql 滚动消除 | — |
| RUSTSEC-2026-0387 | 2026-10-28 | crypto-bigint 0.5.5 | Timing（常数时间操作差异） | ES 算法零使用（仅 RS256/HS256/None），见下 | 待 jsonwebtoken 滚动升级 |
| RUSTSEC-2026-0459 | 2026-11-19 | libsqlite3-sys 0.30.1 | SQLite 未初始化页缓存内存读取（CVE-2026-119375） | sqlite 后端未启用，仅 lock 惰性解析、不编译不链接，见下 | 待 sqlx 改用 libsqlite3-sys >=0.39 |
| RUSTSEC-2026-0620 | 2026-11-29 | curve25519-dalek 4.1.3 | AVX-512 后端标量乘错误 | 仅 nightly+AVX-512IFMA/VL 触达，本项目 stable 默认 serial/simd；无 patched 版本 | 待 ed25519-dalek 升级 curve25519-dalek 修复版 |
| RUSTSEC-2026-0543 | 2026-11-26 | chrono 0.4.x | unmaintained（无已知漏洞） | 无 patched 版本；跨 26 服务时间类型迁移需专项，见下 | 完成 jiff/time 迁移 |

## RUSTSEC-2026-0620 详细理由（curve25519-dalek 4.1.3，2026-11-29）

- **引入链**：`jsonwebtoken 10.4.0` → `ed25519-dalek 2.2.0` → `curve25519-dalek 4.1.3`。
- **公告范围**：RUSTSEC-2026-0620 覆盖 `1.1.0–5.0.0` 全部版本，暂无 patched 版本；
  `ed25519-dalek 2.2.0` 约束 `curve25519-dalek = "^4"`，无法单独升级到 5.x。
- **暴露面为空**：仅 AVX-512 后端受影响；4.x 需要 nightly 工具链且运行 CPU 具备
  `avx512ifma + avx512vl` 才会启用该后端。本项目 CI 与发布均使用 stable，
  默认走 `serial` / `simd`（AVX2），不触达受影响路径；`x25519` 不受影响。
- **解除条件**：`ed25519-dalek` 升级到依赖并启用 curve25519-dalek 修复版本后，
  删除 `.cargo/audit.toml`、`deny.toml` 与本表条目。

## RUSTSEC-2026-0459 详细理由（libsqlite3-sys 0.30.1，2026-11-19）

- **引入链**：`sqlx 0.9.1` →（可选后端）`sqlx-sqlite 0.9.1` → `libsqlite3-sys 0.30.1`。
- **实际利用面为空**：`Cargo.toml` 中 sqlx 仅启用 `postgres` 特性
  （runtime-tokio / postgres / chrono / uuid / macros / bigdecimal / rust_decimal）；
  全仓无任何 crate 启用 `sqlite` 特性（`tools/migration-sdk` 亦注明「仅 postgres 避免 sqlite 冲突」）。
  该 crate 仅被解析进 `Cargo.lock`，**不参与编译、不链接进任何二进制**。
- **触发条件**：本地打开攻击者构造的 SQLite 库文件与其同名 `-wal` 文件（页大小不一致），
  属本地文件攻击；本仓无任何 sqlite 读写路径。
- **解除路径**：下游 `sqlx 0.9.1` 精确锁定 `sqlx-sqlite =0.9.1`（进而锁定 0.30.1），
  需 sqlx 发布改用 `libsqlite3-sys >=0.39` 的版本后才可消除；当前无可用的同 minor 修复。

## RUSTSEC-2026-0543 详细理由（chrono 0.4.x，2026-11-26）

- **公告性质**：chrono 维护者停止维护，RustSec 标记为 `unmaintained`，**无已知安全漏洞**，
  也无 patched 版本；`cargo audit` 仅作为 warning，`cargo deny` 默认将其视为拒绝项。
- **为何不在本轮升级**：chrono 已贯穿 26 个服务与共享库（模型时间字段、SQLx `chrono` 特性、
  serde 序列化、JWT 过期时间、审计时间戳）。迁移 jiff/time 属跨服务类型契约改造，
  与 f64→Decimal、UUID/时间字段统一同级别，需独立专项与全量回归，不能作为 CI 收口动作。
- **暴露面**：运行时不处理不可信时区/日历输入；时间解析入口统一为 chrono 的 RFC3339 /
  NaiveDate，无自定义日历算术。
- **解除条件**：完成 jiff/time 迁移专项后，删除本 ignore 并同步删除 `deny.toml` 条目。

## RUSTSEC-2023-0071 详细理由

- **无法升级修复**：上游 RustCrypto/RSA 至今无修复版本（RUSTSEC `patched=[]`，
  2026-09-12 复核；缓解 PR #680/#702 未合入），升级路径不存在。
- **实际利用面为空**：本项目经 `jsonwebtoken`（rust_crypto 后端）使用 rsa 仅用于
  JWT RS/PS 算法**签名验证**（`SigningKey` / `BlindedSigningKey` / `Pkcs1v15Sign` / `Pss`），
  **解密路径零调用**；Marvin Attack 仅影响 PKCS#1 v1.5 解密（RSAES-PKCS1-v1_5）
  的错误区分计时侧信道，与本项目使用方式无关。
- **已引入纵深防御**：`[patch.crates-io] rsa = { path = "vendor/rsa" }`（版本仍为
  0.9.10 以匹配依赖约束），移植上游 PR #702 的 implicit rejection 缓解——解密
  padding 无效时返回 KDF（HMAC-SHA256，私钥指数派生）伪随机消息而非错误，
  消除错误区分计时侧信道；若未来误用解密路径，仍受保护。

## RUSTSEC-2026-0387 详细理由（crypto-bigint 0.5.5，2026-10-28）

- **引入链**：`jsonwebtoken 10.4.0`（rust_crypto feature）→ `p256 0.13.2` → `ecdsa` →
  `elliptic-curve 0.13.8` → `crypto-bigint 0.5.5`；修复需 jsonwebtoken 11.x
  （10→11 存在 API breaking，未评估引入）。
- **实际利用面为空**：项目 JWT 仅使用 `RS256`（4 处，rsa 已 vendor 补丁）、`HS256`
  （10 处，HMAC 不经 crypto-bigint）、`None`（3 处，allow none 场景）。
  `p256/p384`（ES256/ES384）**零调用**——`lib/shared-auth/src/auth.rs` 复核无任何
  ES 算法使用；该链仅作为编译依赖存在于依赖树。
- **处置**：登记忽略 + 跟踪项；未来启用 ES 算法或 jsonwebtoken 生态滚动升级时消除。

## 验证记录

- `vendor/rsa` 单测 61 通过（含 4 项新增：ct_lt_u16/u32 常数时间比较 2 万随机样本、
  KDF 确定性、有效/无效 padding 输出不可区分）。
- `cargo check --workspace` 通过（补丁版 rsa 全仓库编译）。
- `cargo audit --db /tmp/rustsec-advisory-db`：0 vulnerability，4 allowed warnings
  （unmaintained/unsound，另行跟踪）。

## 机械校验（2026-11-19 新增，取代"文档承诺"）

此前每一条豁免都只靠"文档里写着零暴露"保证——这属于**人工判断**，会随代码演进腐化：
只要有人加一行 `Algorithm::ES256`、或在某个 Cargo.toml 的 sqlx 特性里加上 `sqlite`，
对应的 advisory 立刻变成真实风险，而 `cargo audit` 仍因 ignore 全绿。

现由 `scripts/ci/check-rust-audit-invariants.py` 把每条豁免的前提变成断言（pre-push 与
CI `rust-audit` job 都要过）：

| 不变量 | 对应 ignore | 断言内容 |
|---|---|---|
| `sqlite-off` | RUSTSEC-2026-0459 | 任何 Cargo.toml 的 sqlx 特性都不含 sqlite；源码无 `sqlx::sqlite` / `SqlitePool` / `SqliteConnectOptions` |
| `no-ecdsa` | RUSTSEC-2026-0387 | 源码无 `Algorithm::ES256/ES384/EdDSA`，无 `p256::`/`p384::`/`k256::` 直接引用 |
| `rsa-vendored` | RUSTSEC-2023-0071 | `[patch.crates-io] rsa` 指向存在目录，且 `Cargo.lock` 中 rsa 条目无 `source`（确为本地补丁版） |
| `registry-sync` | 全部 | `.cargo/audit.toml` 的 ignore 集合与本表 ID 严格双向一致（新增/删除都必须同步） |

任一不变量被打破 → push/CI 直接失败，强制回头复核：要么恢复零暴露，要么移除 ignore 并真正升级依赖。
