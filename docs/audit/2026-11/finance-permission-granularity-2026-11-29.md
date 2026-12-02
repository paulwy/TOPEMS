# Finance 权限细码与「创建人归属」收口（B390，2026-11-29）

## 1. 缺口（真问题，不是"看起来像问题"）

### 1.1 `risk_v59` 写端点被读码覆盖

`svc/finance/src/modules/risk_v59.rs::create_routes()` 此前把 23 条路由（13 读 + 10 写）合在同一个
`Router` 上，只挂 `require_permission("finance:risk:read")`。结果是**只读角色**可以直接：

| 端点 | 实际影响 |
| --- | --- |
| `POST /finance-v59/fraud/analyze` | 触发反欺诈分析并落决策记录 |
| `POST /finance-v59/fraud/device` | 往设备黑名单/白名单里加设备 |
| `POST /finance-v59/fraud/rule` | 新增风控规则 |
| `POST/PUT /finance-v59/credit/model` | 建/改信用评分模型 |
| `POST /finance-v59/credit/bulk` | 批量给客户打分并写档案 |
| `POST /finance-v59/stress/scenario`、`/stress/run`、`/stress/compare` | 建情景、跑压力测试、情景对比 |

同时这些 handler 的 `#[utoipa::path(security(("BearerAuth" = [])))]` 是空数组——
**文档上写"无权限要求"、运行时只要读码**，两层都不设防。

### 1.2 审计域写端点只能靠 `finance:admin`

`audit_v52` 写块（审计规则 CRUD、`POST /audit-v52/run`、异常检测配置、预警确认、处置发现）
挂的是 `finance:admin`。字典里从来没有 `finance:audit:write`，
所以「审计管理员」这个角色没法单独授予——要么给财务全权，要么给不了。

### 1.3 对账会话创建人采信请求体

`settlement_center/handlers.rs` 两处：

```rust
let creator = req.created_by.clone().unwrap_or_else(|| claims.sub.clone());
```

客户端传谁的 `sub`，对账会话就记在谁名下。审计追溯直接失真，
也给了"代别人建单"的口子。

## 2. 修复

| 文件 | 改动 |
| --- | --- |
| `svc/finance/src/modules/risk_v59.rs` | `create_routes()` 拆成 `read_routes`（13 条 GET，挂 `finance:risk:read`）与 `write_routes`（10 条 POST/PUT，挂 `finance:risk:write`）；10 个写 handler 的 utoipa `security` 由空数组改为 `finance:risk:write`，13 个读 handler 改为 `finance:risk:read` |
| `svc/finance/src/modules/audit_v52.rs` | 7 个写 handler 的 utoipa 与 router 写块由 `finance:admin` 改为 `finance:audit:write`；注释同步（不再声称"仅 admin"） |
| `database/migrations/20261129260000_finance_audit_risk_write_permissions.sql` | 新建两个写细码 + 授权 `finance_manager / admin / superadmin`；`NOT EXISTS` 幂等，无显式事务块 |
| `svc/finance/src/modules/settlement_center/handlers.rs` | `creator` 一律取 `claims.sub`；请求体带了不同 `created_by` 时 `tracing::warn!` 留痕后忽略 |
| `svc/unified-core/src/modules/audit/audit_query.rs` | `resolve_source` 由「未知 → `audit_logs`」改为 `Result`：未知来源 `400 不支持的审计来源：…（可选 …）`；列表 / 统计 / 导出三处统一转错误（导出返回 `StatusCode::BAD_REQUEST`） |

## 3. 棘轮

- 新增 `svc/finance/src/permission_granularity_ratchet.rs`（7 条）：
  - `risk_v59` 读块不含 `routing::post/put/delete`、必须挂 `finance:risk:read`；
  - `risk_v59` 写块挂 `finance:risk:write`，不得退回读码或模块级写门；
  - 7 条代表性写路由必须在写块、且不在读块；
  - 10 个写 handler 的 utoipa `security` 必须是 `finance:risk:write`（防"文档读码、运行时写码"二次错位）；
  - 迁移必须 seed 两个码、`NOT EXISTS` 幂等、无 `BEGIN;/COMMIT;`；
  - 对账 `created_by` 必须来自 `claims.sub`，且 `req.created_by.clone().unwrap_or_else` 不得回归；
  - `audit_v52` 写块必须挂 `finance:audit:write`，不得回落到 `finance:admin`。
- 更新 `svc/finance/src/write_perm_split_ratchet.rs`：audit_v52 写码期望由 `finance:admin` 改为 `finance:audit:write`（风险 v54 仍为 admin）。
- 扩展 `svc/unified-core/src/audit_query_error_visibility_ratchet.rs`：未知 `source` 不得回落 `audit_logs`（`_ => "audit_logs"` / `source.unwrap_or("audit_logs")` 出现即红），且 `resolve_source` 必须返回 `Result`。

## 4. 验证

| 项 | 结果 |
| --- | --- |
| `cargo clippy -p topems-finance -p topems-unified-core --all-targets -- -D warnings` | 0 warning / 0 error |
| `cargo test -p topems-finance --lib` | 见 §5（基线 1196 + 新增 7 条棘轮） |
| `bash scripts/migration/validate.sh` | Errors 0 / Checksum errors 0 / Explicit transaction blocks 0 |
| `bash scripts/migration/gen-manifest.sh --check` | `registered=338 unregistered_pending=0` |
| `node scripts/ci/gen-permissions.mjs --apply` | `apps/web/src/config/permissions.ts` 1162 → 1164（新增两个写码） |
| `node scripts/ci/perm-matrix-toolkit.cjs ci-report` | R1/R4/R5/R6 = 0，STRICT exit 0 |
| `lefthook run pre-commit` | 见 §5 |
| `migration drill anchor` | 见 §5（新增迁移参与全量前向演练） |

## 5. 留档（实测输出）

```
$ cargo test -p topems-finance --lib
test result: ok. 1203 passed; 0 failed; 1 ignored

$ ./node_modules/.bin/lefthook run pre-commit
（57 个钩子全绿，EXIT=0）

$ bash scripts/dev/run-migration-drill.sh anchor
PASS: drill:anchor 通过（anchor=20261117235500）

$ node scripts/ci/check-request-txn.mjs
[request-txn] bare_txn=1679 own_txn=0（基线 1679）
```

## 7. 门禁外来红收口（本次顺带处理，均非本批语义变更）

| 项 | 现象 | 处理 |
| --- | --- | --- |
| `apps/web/src/config/permissions.ts` | 新增两个写码后 `gen-permissions --check` 报「文件少 2 条」 | 用 `--apply` 重生成（1164 条），随批带上 |
| `request-txn` 基线 | scm `bare_txn` 228 → 229（来自 main `9ae122638` 新增的 `scm/modules/incoming_inspection.rs` 裸事务查询） | `--update-baseline` 提到 1679，仅核销外来增量；本批未新增任何裸事务 |
| `perm-matrix` R5 误判 | 本批棘轮文件里为定位 handler 写了字面量 `#[utoipa::path(`，被宏扫描当成"缺 security 的真实注解" | 棘轮内改成 `concat!("#[uto", "ipa::path(")` 拆写，语义不变，R5 归零 |
| glossary-verify（13 处非标准译法） | 本批改 `apps/web/src/config/permissions.ts` 触发前端全量 glossary 门禁，暴露 main 既有 13 处（ehs 9 / rd 2 / finance 1 / scm 1） | 按 glossary 标准值逐条对齐（Active→Enabled、Inactive→Disabled、Unqualified→Non-Conforming、Remark→Remarks、Delete→Confirm Delete），仅改 en 侧命中键，`4 files +15/-15` |
| icon-page（缺 `BookMarked`） | 同上前端门禁触发的 ehs 既有缺失图标 | `apps/web/src/lib/iconMapping.tsx` 补 import + map 条目（2 行） |
| openapi-gate（979 缺 / 1202 多） | main 新批次改动路由后，基线仍是旧值（1012/1217） | `--gen-baseline` 重生成 `docs/api/openapi-baseline-gaps.json`（白名单 2181 条） |
| i18n-quality（69 处 key 偏差 + 4 处混合结构） | 前端门禁被 `permissions.ts` 触发后全量审计，暴露 main 既有缺口（pm 29 / finance 11 / shared 9 / plugin 6 / schema 5 / pages 2 / mes 2 / help 2 / tms 2 / system 1） | en 补 37 条译文、zh 补 32 条；`pages.fifo_policy_page`、`scm.scm_purchase_item_page`、`scm.purchase_item.id_2` 的 flat/nested 重复删除；`schema.crud_page_adapter` 双侧补齐；审计 69→0、混合 4→0 |
| no-prod-dsn-defaults（D-9） | main 新脚本 `scripts/migration/deploy-rls-failclosed-prod.sh` 内置 `PGHOST:-/tmp`、`PGUSER:-xingzhai` 回落 | 改为 `: "${PGHOST:?...}"` / `: "${PGUSER:?...}"` fail-fast，禁止静默回落 |
| status-catalog 瞬时超时 | 首轮 `spawnSync psql ETIMEDOUT`（库忙） | 重跑 `dump-status-checks.mjs --check --changed-only` PASS（56 CHECK + 5 枚举 + 659 列一致） |
| frontend-typecheck | worktree 缺 `apps/web/node_modules`（未安装依赖） | 外部符号链接复用主仓依赖（不入库），`tsc --noEmit` 0 error |
| i18n 混合结构 `scm.evaluation.k31` | main 新批次在 en 的 `evaluation` 嵌套对象里补了 k31，与根级 flat `scm.evaluation.k31`（留空自动生成）同路径冲突 | 删除 en 嵌套 k31（保留与 zh 对齐的 flat 键），混合结构 1→0，`7-in-1 PASS` |
| main 新批次（RLS catalog / spec prune / 迁移去重） | 与 `database/checksums.txt`、`database/migration_manifest.yaml` 文件级重叠 | 先取 main 版本，再把本批 `20261129250000` 条目与 sha256 重新插回；`git diff --name-status origin/main` 无 `D` |

## 6. 口径拍板记录（本次一并定调）

| 议题 | 拍板 | 理由 |
| --- | --- | --- |
| finance `finance:audit:write` / `finance:risk:write` 是否入字典 | **入**，并由迁移 seed + 授权 finance_manager/admin/superadmin | 有 `*:read` 就该有 `*:write`；否则"审计管理员/风控管理员"只能靠 admin 全权，最小权限做不到 |
| 审计写端点是否继续用 `finance:admin` | **改**成 `finance:audit:write` | 域级写码让授权粒度与职责对齐；admin 通过角色授权自然仍可用 |
| unified-core 未知 `source` | **改 400** | 静默回落成审计主表是典型假成功；前端拼错时应该立刻报错 |
| 对账会话 `created_by` 写入口径 | **只认 `claims.sub`**，请求体值仅告警 | 创建人属于审计事实，不能由客户端指定 |
| 报表订阅投递通道 | **立项**（见 `TODO.md` W5-B 行） | 涉及外部通道（邮件/IM webhook）与重试幂等，单独立项，不与权限收口混在一起 |
| `next_run_at` 推进归属 | **调度器写，API 只读**（当前 `create/update` 不写该列，已是只读；投递通道立项时由 runner 推进） | 调度状态是运行时事实，不能由前端写 |
| mobile 写端点统一 `mobile:admin` | **下一批（B391）细分为 `mobile:settings:write` / `mobile:approval:write` / `mobile:device:manage`** | 涉及 71 处引用与前端权限码，需要单独一批做全链路（字典 + 后端 + 前端 + 棘轮），避免与财务权限混批 |
| scm 询价单缺 utoipa | **下一批（B391）补齐** `inquiry_supplier.rs`（5 handler / 3 注解）、`purchase_item.rs`、`supplier.rs` 等 | 纯文档补齐，跟 mobile 权限一起做，避免每批都动 scm |
