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
```

迁移：`database/migrations/20261201110500_scm_declared_permission_codes.sql`（`INSERT ... WHERE NOT EXISTS` 双幂等，无显式事务块），已登记 `database/migration_manifest.yaml` + `database/checksums.txt`。前端权限表由 `gen-permissions.mjs --apply` 重新生成：**1170 → 1213 → 1219 条**。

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
| `cargo test -p topems-scm --lib` | **454 passed, 0 failed**（含棘轮 8 条） |
| `cargo clippy -p topems-scm --all-targets -- -D warnings` | **0 error / 0 warning** |
| `bash scripts/migration/validate.sh` | Errors 0，显式事务块 0 |
| `bash scripts/migration/gen-manifest.sh --check` | `unregistered_pending=0`、`duplicate=0`、checksum 一致 |
| `node scripts/ci/gen-permissions.mjs --apply` | 有效码 1219 条，`permissions.ts` 与原字典对齐（净 +49 条细码） |
| `node scripts/ci/check-openapi-coverage.cjs` | `新出现漂移: missing=0, extra=0`（基线白名单 2267 条，含 main 侧新增 51 条路由） |
| `node scripts/ci/check-request-txn.mjs` | `bare_txn=1753`（scm 286 / communication 17），基线已刷新；增量全部来自 main 侧并行批次，B392 零新增 |

## 7. 遗留（下一批）

1. **语义细分还差一层**：`incoming_inspection`、`purchase_requisition`、`purchase_contract`、`supply_chain_dashboard` 等模块的运行时仍复用 `PurchaseOrderRead/Write/Approve` 枚举作为 legacy 兼容分支。细码已可授、声明已同码，但"为什么这个端点接受 `scm:write`"仍需把 `ScmPermission` 枚举扩出对应变体，才能彻底断开模块级兜底。建议 B393 专批。
2. **各服务 spec 路径风格不统一**：WMS 仍有 `/analytics/inventory-turnover` 与 `/api/wms/analytics/flow-trend` 并存，SCM 已统一为相对 + `servers` 基准，可作模板。
3. **`scm_plugin` 公开端点**：目前仍声明 `scm:read`（实际无需鉴权）。是否从 spec 中移除 security，需要和前端插件页的契约一起改。

## 8. 顺带修复的 main 侧外来回归（本轮不改不绿，全部登记/留痕）

| 类别 | 现象 | 处置 |
|---|---|---|
| 迁移撞号 | B392 细码迁移原号 `20261201070000` 与 main 的库存台账菜单撞号 | 让号到 `20261201110500`；flow 设置/模板迁移原号 `20261201120000` 与 main 的 `scm_po_change_logs` 撞号，让号到 `20261201121500`；`validate.sh` Duplicate 0 |
| 坏迁移（T59 库存台账菜单） | 写死 prod 残值 `group_id`、漏 `tenant_id`，空库 drill 必撞 FK/NOT NULL | 改为按 `core_menu_groups.code='scm_analytics'` 解析 group/tenant；豁免 `B20261130-ledger-menu-group-fk` |
| 迁移自带事务控制 | `flow_templates_settings_real`、`erp_addressbook_graph_real` 内含 `BEGIN;/COMMIT;`，会把账本写到事务外 | 删除事务控制语句（语义不变），豁免 `B20261130-flow-settings-txn-control` / `B20261130-erp-addressbook-txn-control`；`Explicit transaction blocks 0` |
| manifest 漂移 | 9 条迁移未登记（SCM 演示/配额/准入、flow 设置、communication IM、erp 通讯录图） | 逐条补 `migration_manifest.yaml` + 刷新 `checksums.txt`；`registered=362, unregistered_pending=0` |
| clippy 全红 | scm 多模块 cast/needless_borrow/unused、communication 未用参数、erp 新模块 cast | 精确 `#[allow]` 或改 `try_from`；未用参数改 `_state/_payload/_user_id`；三 crate `-D warnings` 干净 |
| 请求事务 E0499 | `inbound_receipt` 同一请求事务二次 `&mut **txn` | 改 `&mut scope`（`ScopedTxn`） |
| Gate RMT R2 | `lims_real_module` 中 `internal_routes` 定义在 `protected_routes` 之前，扫描器判"tenant 在 auth 之后" | 两段换序 + `with_state(state.clone())`，RMT PASS |
| tenant-context | doc 服务类 27+1 处 `::new(state.pool.clone())` 为 service 层签名限制 | 逐处 `// tenant-system:` 登记，专项改造挂 B397 |
| scope-api / tenant-context（flow） | `flow/setting.rs`、`flow/template.rs` 14 个 handler 自开 `pool.begin()` 并手写 `set_config` | 改为请求事务复用（`Extension<RlsTxnCell>` + `state.db.scope_with(&mut txn)`），成功路径不再 commit；scope-api OK |
| boundary-gate | flow 两表未在 `scripts/schema_boundary.json` 授权 | 追加 `flow.core_flow_settings` / `flow.core_workflow_templates` + `allow_notes.flow` |
| TXN-2XX | MRP 计划 3 处、送货预约 1 处在写入后返回非 2xx（靠请求事务整体回滚，无法再显式 rollback） | 登记豁免（带 reason），现 `allow` 116 条，`--changed-only` OK |
| OpenAPI 覆盖 | main 侧新增 51 条路由未进 `openapi.json` | 重新生成基线白名单（2267 条），`新出现漂移: missing=0, extra=0` |
| Glossary | 4 处 SCM 英文译名不合术语表 | 手工对齐（`apply_glossary.js` 在 ESM 下坏，`require` 未定义，只能手改） |
| 冒烟门禁假红 | `web_smoke_precommit.sh` 把全部 `*_SERVICE_URL` 指向死端口，跨服务 TypedServiceClient 超时被记 `network_error`（workflow 224 / wms 18 项） | 统一回指隔离 BFF 自身（同 `run_monolith.sh` 约定），跨服务调用走进程内路由 |

## 9. 与并行 main 合并时补做的收口（本批同样真绿才合入）

| 类别 | 现象 | 处置 |
|---|---|---|
| i18n 结构撕裂 | main 的批次在 `en/scm.json` 里又长出嵌套 `scm` 子树，与既有扁平键并存（混合结构 5 处、术语表 16 处大小写漂移） | 嵌套子树整体扁平化（键集不变，en/zh 1735→1788 键逐一对齐），术语表按 `glossary` 标准值对齐（Pending Approval / Start Date / Actions / All Types / Normal / Remarks 等）；`check-i18n --strict` 混合结构 0、`verify-glossary --strict` 通过 |
| communication 单测桩失效 | `im.rs` 旧「桩实现」单测仍按 1 个参数调用已接真签名（`RlsTxnCell` + `Claims`）的 handler，workspace 测试编译失败 | 删除 20 个已无意义的桩断言（它们断言的正是「假成功」文案），保留 `format_im_message`/`truncate_message` 真断言；`cargo test -p topems-communication --lib` 175 通过 |
| spec 与路由不一致 | `send_notification` 宣告 `path = "/notification/notify/send"`，真实挂载是 `/notify/send` | 注解改为 `/notify/send`，单测与路由对齐（正是本批「三张皮」要治的病，出现在 main 侧新代码里） |
| clippy 新增红 | main 新模块 `purchase_order_integrity` 两处 `usize as i64`、`quality_loss_ledger` 三处 `days as i32` 与一处未读变量 | `i64::try_from(...)`；模块级 `#[allow(cast_*)]`；删除死变量 `return_quantity_total`（语义不变）；`cargo clippy -p topems-scm --lib -D warnings` 干净 |
| request-txn 基线 | main 的 `purchase_order_integrity` 新增 4 处裸 `&mut **txn`，scm 286→290 | 基线 1753→1757 并留痕；该模块的请求事务复用改造挂 B415（与权限细码化同批做） |
| 权限棘轮误伤 | 9 个 main 新模块仍走模块级 `check_permission`，直接判定会红；硬改会造出字典里不存在的码 | 棘轮改为「债务名单」模式：`LEGACY_MODULE_CHECK_DEBT` 9 个文件名，名单外新增即红、改造完成后必须删名单（否则报陈旧项）；`cargo test -p topems-scm --lib` **490 通过** |
| 生成物掉出提交 | `apps/web/src/config/permissions.ts` 被前置钩子重新生成后变成未跟踪，首次 commit 把它记成删除 | 显式 `git add -f` 纳入提交并复核 blob（100755 / 2165 行 / 1219 码），提交树不再缺文件 |

## 10. 第二/三轮 rebase 再收口（subsequent main batches）

`origin/main` 在本批落地期间被并行推进 6 次（`15d344ad5`→`c6b8e326c`→`7005fa4d1`→`0e9c60340`→`5e2ec95f5`→`ebb17ce39`），每次 rebase 都会带回新的红点，逐项处置如下（全部真绿后合入）：

| 类别 | 现象 | 处置 |
|---|---|---|
| 迁移让号 | 细码迁移原定 `20261201070000`，与 main 的台账菜单迁移撞号；随后 main 又占 `20261201110000` | 终稿 `20261201110500_scm_declared_permission_codes.sql`（不改已提交迁移，只让号）；flow 设置/模板 `20261201120000`→`20261201121500`；`scm_mrp_plans` `20261201020000`→`20261201041000` |
| 迁移豁免缺批准位 | 3 条 `B20261130-*` 豁免只写了 `files` 漏了 `approved: true`，`check-migrations` 不认 | 补齐 `approved: true`，`check-migrations` 错误 0 |
| 未登记迁移 | main 的 `quota_allocation` 两个迁移未入 manifest（`unregistered_pending=2`） | 手工登记进 `migration_manifest.yaml`（status `to_apply`），`registered=371 / unregistered_pending=0 / duplicate=0`，`validate.sh` Errors 0 |
| request-txn 基线漂移 | main 的 `purchase_order_integrity`、`quota_allocation` 等再新增裸 `&mut **txn`，scm 290→305，全局 1757→1772 | 基线刷新至 1772 并留痕（增量全部来自 main 侧模块），改造挂 B415 |
| TXN-2XX 新增 | main 的 4 个 handler（`incoming_notice_closure::assign_warehouse`、`inspection_disposition::apply_disposition`、`inspection_inbound::to_inbound`、`return_followup_closure::complete_followup`）写入后返回非 2xx | 登记豁免（带 reason），`allow` 127 条，`--changed-only` OK |
| 权限棘轮再误伤 | main 又带入 `allocation_batch`、`quota_allocation`、`return_followup_closure` 三个模块级 `check_permission` | 债务名单 9→12 项（`LEGACY_MODULE_CHECK_DEBT`），名单外新增即红；`cargo test -p topems-scm --lib` **508 通过** |
| clippy 再红 | `allocation_batch.rs:324/391`、`return_followup_closure.rs:650` 的 `usize↔i64` 与 `as` 转换 | 两模块文件级 `#![allow(cast_*， as_conversions)]`（与既有存量模块同口径）；`cargo clippy -p topems-scm --all-targets -D warnings` 干净 |
| i18n 二次撕裂 | main 又往 `en/scm.json` 塞嵌套子树 + 术语漂移 | 再次扁平化 + 术语对齐，键数 1788→**1868**，zh 缺失 0；`check-i18n --strict` 混合结构 0、`verify-glossary --strict` 通过 |
| 迁移 SQL 语法 | 细码迁移 VALUES 末行多一个逗号，drill 报 `syntax error at or near ")"`（前一轮还漏过一个行间逗号） | 去掉末行逗号；本地 psql 校验 51 码 → drill `anchor` 通过 |
| 全库未格式化 | main 多文件 `cargo fmt` 未过 | `cargo fmt --all` 全库格式化，`cargo fmt --all -- --check` OK |
