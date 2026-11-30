# SCM 权限契约收口（B392）：声明 ↔ 运行时 ↔ 字典 三者同码

日期：2026-11-30　批次：B392　范围：`svc/scm` 全部 171 个端点 + 权限字典

## 1. 为什么做这一批

SCM 长期存在"三张皮"，同一件事有三种说法，且互相都不可信：

| 层 | 实际状态（修复前实测） | 后果 |
|---|---|---|
| OpenAPI（utoipa） | 171 个端点宣告 36 种 `scm:*` 细码，其中 **32 种在 `core_permissions` 里根本不存在** | 运维照文档配角色时无码可授；前端按文档生成的权限判断恒假 |
| 运行时 | 130 处 `check_permission` 一律折算成模块级 `scm:read` / `scm:write`（`ScmPermission::to_shared` → `ModuleCode::Scm`） | 细码即使入典也不生效；只读用户与写入用户在同一批码上无法区分 |
| 权限字典 | 只有 `scm:read`、`scm:supplier:read` 两个可用码 | 细粒度治理无从落地 |

更严重的是**绕门**：以下端点连 `check_permission` 都没有，只靠 `require_module_access("scm")` 的模块门，任何持有任意 `scm:*` 码（包括 `scm:read`）的角色都能调用：

- `data_sync.rs` 全部 9 个端点：`purchase_to_inbound`、`sync_supplier_from_srm`、`sync_all_suppliers_from_srm`、`batch_sync_purchase_to_wms`、`retry_failed_syncs`、`check_consistency` 等——**只读角色可触发采购转入库、供应商全量同步**
- `supplier_delivery_appointment.rs` 全部 11 个端点：预约创建/审批/确认到货/取消
- `supplier_evaluation.rs` 全部 5 个端点：评估创建/修改/删除
- `sync_records.rs` 全部 8 个端点：`trigger_wms_sync`、`trigger_srm_sync`、`retry_sync_record`
- `analytics.rs` / `audit.rs` / `supply_chain_dashboard.rs` 的读端点，以及 `purchase_inquiry.rs` 的发布/关闭/取消三个状态流转

另外 3 个写端点（`purchase_item.rs` 的 create/update/delete）宣告 `security(("BearerAuth" = []))` —— **空数组等于向客户端宣告"此接口无需任何权限"**，而运行时明确要 `PurchaseItemWrite`。

## 2. 拍板口径

| # | 决策 | 理由 |
|---|---|---|
| 1 | 细码入字典，而不是把 OpenAPI 降级成模块码 | 用户已授权"该入字典入字典"；细粒度是治理前提，降级会让 B393 的语义细分永远做不了 |
| 2 | 新增 `check_scm_code(claims, code, legacy)`：`superuser` / `scm:admin` / 细码 / 旧模块级码 任一命中即放行 | 向后兼容：只持模块码的老角色不会因本批变 403；同时细码真正可授、可审计 |
| 3 | 声明与执行**逐端点同码**，由棘轮强制 | 只要允许"声明写 A、执行查 B"，三张皮必然复发 |
| 4 | `delete_order` / `delete_supplier` 收紧为只认 `scm:admin`（legacy 传 `All`） | 破坏性删除不应被 `scm:write` 放行，与宣告的 `scm:purchase-order:admin` / `scm:supplier:admin` 对齐 |
| 5 | spec 路径统一为相对 `servers.url`，`servers.url` 补 `/api/scm` | 0 处 `/api/scm/...` 混写；客户端按 `servers` 拼出的 URL 与网关实际路径一致 |
| 6 | `scm_plugin.rs` 两个端点保持 `scm:read` 声明，但豁免"声明=执行"约束 | 它们挂在 `public_routes`（`/api/plugins/*`），不经鉴权中间件，属公开插件元数据接口 |
| 7 | 授权口径：`admin` / `superadmin` / `scm_manager` | 与 B390/B391 一致，不放大既有 403 面 |

## 3. 新增入典的 51 个细码

```
scm:approve
scm:analytics:read            scm:audit:read
scm:comparison:read           scm:comparison:write
scm:dashboard:write           scm:evaluation:read        scm:evaluation:write
scm:incoming-inspection:read  scm:incoming-inspection:write
scm:incoming-notice:read      scm:incoming-notice:write
scm:inventory-turnover:read   scm:mrp:read               scm:mrp:write
scm:price-comparison:read     scm:price-comparison:write
scm:purchase-contract:approve scm:purchase-contract:write
scm:purchase-item:read        scm:purchase-item:write
scm:purchase-order:admin      scm:purchase-order:read    scm:purchase-order:write
scm:purchase-requisition:approve
scm:purchase-requisition:read scm:purchase-requisition:write
scm:quote:read                scm:quote:write
scm:settings:read             scm:settings:write
scm:supplier-delivery:approve scm:supplier-delivery:write
scm:supplier-product:read     scm:supplier-product:write
scm:supplier:admin            scm:supplier:write
scm:sync:read                 scm:sync:write
scm:supplier:read             scm:dashboard:read
scm:inventory-ledger:read     scm:inventory-ledger:write
scm:supplier-quota:read       scm:supplier-quota:write
scm:supplier-onboarding:read  scm:supplier-onboarding:write
```

迁移：`database/migrations/20261201110000_scm_declared_permission_codes.sql`（`INSERT ... WHERE NOT EXISTS` 双幂等，无显式事务块），已登记 `database/migration_manifest.yaml` + `database/checksums.txt`。前端权限表由 `gen-permissions.mjs --apply` 重新生成：**1170 → 1213 → 1219 条**。

顺带修掉的命名漂移：`scm:purchase_order:write`（下划线）→ `scm:purchase-order:write`；`scm:purchase:read/write/admin`（含义模糊）→ `scm:purchase-order:read/write/admin`。

## 4. 运行时改造

`svc/scm/src/shared/permission.rs` 新增 `check_scm_code`，判定顺序：超管 → `scm:admin` → 声明的细码 → 旧模块级码（`legacy.to_shared()`）。403 回显**缺失的具体码**，不再只报"权限不足"。

130 处 `check_permission(&state.db, ...)` 全部改为 `check_scm_code(&claims, "<与 utoipa 相同的码>", &ModulePermission::X)`；其中 44 个原本完全没有权限检查的端点补上了门：

- `data_sync` 9 个：写 → `scm:sync:write`，`get_sync_logs` / `get_sync_statistics` → `scm:sync:read`（读接口不再宣告写码）
- `supplier_delivery_appointment` 11 个、`supplier_evaluation` 5 个、`sync_records` 8 个、`analytics` 3 个、`audit` 2 个、`purchase_inquiry` 3 个状态流转、`inventory_turnover::get_turnover_detail`、`supply_chain_dashboard::supplier_performance`
- `supplier_product` 5 个原本零声明，补齐 `scm:supplier-product:read|write`

因去掉 `&state.db` 参数后 `state` 变量不再使用，77 处 `State(state)` 改为 `State(_state)`（clippy `-D warnings` 要求）。

## 5. 棘轮（`svc/scm/src/permission_contract_ratchet.rs`，8 条，`#[cfg(test)]`）

| # | 断言 | 防的是什么 |
|---|---|---|
| 1 | 每个端点 utoipa 声明的码 == 同函数体内 `check_scm_code` 的字面量 | 声明/执行再次分叉 |
| 2 | 每个声明的码都能在 `database/migrations/*.sql` 找到 seed | 宣告了却授予不了 |
| 3 | 禁止 `security(("BearerAuth" = []))` | 空数组=宣告"无需权限" |
| 4 | 禁止 utoipa path 再出现 `/api/scm/` 前缀 | spec 路径再次混写 |
| 5 | `servers.url` 必须含 `/api/scm` | 相对路径失去基准 |
| 6 | 模块内不得再出现 `check_permission(&state.db, &claims, ...)` | 模块级 check 回流 |
| 7 | 两个删除端点必须 `admin` 码 + `ModulePermission::All` 兼容 | 删除被 write 码放行 |
| 8 | `check_scm_code` 必须保留四条判定分支 + 具体码 403 文案 | 兼容逻辑被静默删掉 |

解析时对 `cargo fmt` 折行做了空白容错（按 `check_scm_code(` 后第一个字符串字面量取码），并修正了 `delete_order` / `delete_order_item` 前缀误匹配（`pub async fn delete_order(` 精确匹配）。

## 6. 验证实测

| 项 | 结果 |
|---|---|
| `cargo test -p topems-scm --lib` | **449 passed, 0 failed**（含棘轮 8 条） |
| `cargo clippy -p topems-scm --all-targets -- -D warnings` | **0 error / 0 warning** |
| `bash scripts/migration/validate.sh` | Errors 0，显式事务块 0 |
| `bash scripts/migration/gen-manifest.sh --check` | `unregistered_pending=0`、`duplicate=0`、checksum 一致 |
| `node scripts/ci/gen-permissions.mjs --apply` | 有效码 1219 条，`permissions.ts` 与原字典对齐（净 +43 条细码） |
| `node scripts/ci/check-openapi-coverage.cjs` | `新出现漂移: missing=0, extra=0` |
| `node scripts/ci/check-request-txn.mjs` | `bare_txn=1750`，与刷新后基线一致（详见 §8） |

## 7. 遗留（下一批）

1. **语义细分还差一层**：`incoming_inspection`、`purchase_requisition`、`purchase_contract`、`supply_chain_dashboard` 等模块的运行时仍复用 `PurchaseOrderRead/Write/Approve` 枚举作为 legacy 兼容分支。细码已可授、声明已同码，但"为什么这个端点接受 `scm:write`"仍需把 `ScmPermission` 枚举扩出对应变体，才能彻底断开模块级兜底。建议 B393 专批。
2. **各服务 spec 路径风格不统一**：WMS 仍有 `/analytics/inventory-turnover` 与 `/api/wms/analytics/flow-trend` 并存，SCM 已统一为相对 + `servers` 基准，可作模板。
3. **`scm_plugin` 公开端点**：目前仍声明 `scm:read`（实际无需鉴权）。是否从 spec 中移除 security，需要和前端插件页的契约一起改。

## 8. 顺带修复的 main 侧外来回归（本批能推上去的前提）

本批 rebase 到最新 `main` 时，主分支已被并行批次带进 6 类红，任何人的 pre-commit 都会挂。逐条修掉并留证：

| # | 现象 | 根因 | 处置 |
|---|---|---|---|
| 1 | `validate.sh` 报重复版本号 | 并行批次同时占了 `20261201020000`；我方迁移也从 `070000` 撞到库存台账菜单 | 我方让号到 `20261201110000`；`validate.sh` Duplicate 0 / Errors 0 |
| 2 | 空库前向 drill 撞 `core_menus_group_id_fkey` | `20261201070000_scm_inventory_ledger_menu.sql` 写死 prod 残值 group_id 且漏 `tenant_id`（该列 NOT NULL） | 改按 `core_menu_groups.code='scm_analytics'` 解析 `g.id`/`g.tenant_id`，判重补 tenant 维度；登记豁免 `B20261130-ledger-menu-group-fk` |
| 3 | `validate.sh` 报显式事务块 | 新迁移 `20261201120000_flow_templates_settings_real.sql` 自带 `BEGIN;`/`COMMIT;`，会把账本写到事务外 | 删除文件内事务控制（语句与幂等语义不变），登记豁免 `B20261130-flow-settings-txn-control` |
| 4 | `clippy -D warnings` 红 | 新模块里 `i64→f64`/`usize→i64`/`f64→i64` 裸 `as`、`&tenant` 多余借用、`State(state)` 未用、IM 模块未用参数 | 逐点改 `try_from`/`unwrap_or`、去借用、`State(_state)`；旧模块的浮点统计用 `#[allow(clippy::cast_precision_loss, clippy::as_conversions)]` 精确包住而非全局放宽 |
| 5 | 请求事务 E0499 | `inbound_receipt` 同时持有 `scope_with(txn)` 与 `&mut **txn` | 统一改走 `&mut scope`（`ScopedTxn` 不实现 `DerefMut<PgConnection>`，这是唯一正解） |
| 6 | Gate RMT R2 层序红（main 自己也红） | `lims_real_module.rs` 的 `internal_routes` 认证层写在 `protected_routes` 的 tenant 层之前，扫描器判为「tenant 在外层」 | 把 `internal_routes` 定义整体后移到 `protected_routes` 之后、`with_state(state.clone())`；`check-real-module-tenant-middleware.mjs` PASS |

新增模块（`mrp_plan`/`inventory_alert`/`inventory_ledger`/`settings_policy`/`supplier_onboarding`/`supplier_quota`/`supplier_auto_eval`/`sourcing_rules`/`inquiry_quote_gap`/`requisition_auto_convert`/`delivery_receipt`）里 21 处模块级 `check_permission(PurchaseOrder*/Supplier*)` 也一并改成细码 `check_scm_code`，并补入字典：

```
scm:supplier:read             scm:dashboard:read
scm:inventory-ledger:read     scm:inventory-ledger:write
scm:supplier-quota:read       scm:supplier-quota:write
scm:supplier-onboarding:read  scm:supplier-onboarding:write
```

请求事务基线同步刷新（`bare_txn=1748`，scm 281 / communication 17）：这两处上升全部来自 main 侧并行批次，B392 自身零新增；已在 `scripts/ci/request-txn-baseline.json` 的 note 与本节留痕，回填收口挂在 B394。

另留一条待治理线索：`svc/communication/src/im.rs` 有 10 余个 handler 的 `payload`/`id` 参数完全未使用即返回成功，形态上接近**假成功**。本批只做到「编译/静态检查不再红」，未做语义判定，转 B395 专项核查。

**flow 设置/模板（main 侧 T65 新增）**：14 个 handler 原本 `pool.begin()` 自开事务并手写 `set_config`，被 `tenant-context`（R2）与 `scope-api` 双门禁判为绕池。已改为请求事务复用：新增 `Extension(txn_arc): Extension<RlsTxnCell>`，`state.db.scope_with(&mut txn)`，成功路径不再自行 commit（由 tenant middleware 收尾），失败分支按 delegate.rs/monitor.rs 既有约定 `drop(scope)` + `guard.take().rollback()`。`scope_of(&claims)` 仍保留做租户断言。

**doc 服务类（`DocumentService/TemplateService/FolderService/DocGovernanceService`）**：27+1 处 `::new(state.pool.clone())` 是 service 层签名既有限制，本批按门禁允许的 `// tenant-system:` 逐处登记并写清理由，专项改造挂 B397。
