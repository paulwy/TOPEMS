# B3 rebase 执行记录（2026-12-04）

- 分支：`feat/b3-ar-collection-writeback` → 工作分支 `rebase/b3-2026-12-04` → 推送 `main`
- 结果：`5032a014b..454c345fa`，远端 main 现为 `454c345fa`，与本地一致
- 安全网：`backup/b3-before-rebase`（指向 rebase 前 `eb72a3cb5`）

## 一、为什么要 rebase 四轮

| 轮次 | 起因 | 结果 |
|---|---|---|
| 1 | 基准 `2af151078` | 78 → 55 提交，冲突 24 文件按口径处理 |
| 2 | paulwy 推 18 个（12:54–13:31），含 4 个 150000–181000 迁移 | 增量重放，finance 无重叠 |
| 3 | 再推 3 个（pdm B2、T157、inventory） | 仅清单/统计冲突 |
| 4 | push 期间又被推到 `5032a014b` | 追平后推送成功 |

期间另有一并行会话在同一仓库改迁移号（`0010 → 190000 → 200000`），最终以 `20261204200000` 定版，避开 TMS 的 `190000`。该改号已随提交进 main，`manifest`/`checksums` 一致。

## 二、冲突处置（按默认口径）

| 类型 | 文件 | 处置 |
|---|---|---|
| 线上事实优先 | `20261203171000` 迁移登记的 `status=applied` + 上产证据 | 取 main（分支旧态 `to_apply` 丢弃） |
| main 独占能力 | `ensure_receivable_from_invoice`、`settle_receivable` 测试、`due_date` 列、`--audit-all` 参数、`${_arg}` 写法 | 取 main，分支同义实现不进原 hunk |
| 生成物 | openapi.json、openapi.d.ts、vocab 基线、module-service-map、README 统计、docs 索引、inventory、状态目录/候选/确认单 | 一律重生成，不手工合并 |
| 分支独有增量 | 迁移 `20261204200000`（核销明细表 + 预收台账 + applied/remaining + partial） | 保留，note 取 main 的上产证据 |
| 重复 patch | 23 个 patch-id 等价 + 2 个合并后变空 | 丢弃 |

**未逐条签字**：按你给的四条默认口径执行，`collection.rs`/`receivable.rs` 的实际差异是 main 侧已有完整实现、分支侧为空，属"两侧等价"，故取 main，未产生需要业务拍板的分叉。核销主路径采用 main 的锁读 + 条件更新实现。

## 三、门禁

| 项 | 结果 |
|---|---|
| `cargo check -p topems-finance` | 通过 |
| `cargo check -p topems-unified-core` | 通过（修掉 rebase 带来的 `checkout_document`/`release_checkout` 重复注册） |
| `cargo check --workspace` | 通过（需 `SWAGGER_UI_DOWNLOAD_URL=file://…/vendor/swagger-ui-v5.32.6.zip`，否则构建脚本联网失败） |
| migration-validate | 无漂移（manifest / 磁盘 / checksums 三者一致） |
| status-catalog / candidates / confirm / scope / sibling / dead-columns / flow | 全部 PASS |
| TOKEN-LAYERS / WMS 锁预算 / WMS 提交后发布 | PASS |
| **openapi-gate** | **FAIL，但 origin/main 同样 FAIL（缺口 45 条，本分支 38 条）**，属既存问题 |

## 四、遗留

1. **openapi-gate 是既存红线**：main 自身 38–45 条 live 路由未登记，需单独批次补注或登记假缺口，不在本 rebase 处理。
2. **main 冻结未被执行**：宣布冻结后仍被推 25+ 个提交，四次 rebase 全为此付出。要真正冻结，得在 GitHub 侧加保护或让 paulwy 停手。
3. **migration_manifest.yaml 在 main 上本身 YAML 不合法**（`已同步补强` 那行游离文本，非本次引入），解析类门禁会报；建议单独修。
4. **发布未做**：解除冻结还差"正式链路发布成功一次 + RELEASES.md 留痕"。
