# B2-1b 第二十九批：unified-core 路由组权限码门补齐

日期：2026-12-04
范围：`svc/unified-core`（:8000 / BFF `:8099` 的 `/api/core/*` 段）

## 一、问题：11 个路由组只有登录态，没有任何权限码

unified-core 的门模型与业务服务不同：它没有模块级 `require_module_write` 兜底，
而是在 `routes/mod.rs` 的 `core_protected_routes` 里逐组挂精确码
（`system:read`、`doc:read`、`workflow:write` 等）。外层只叠
`auth_middleware`（认证）+ `tenant_middleware` + `operation_audit_middleware`。

逐组扫描后发现 11 个组既没有组内 `require_permission`，也没有被任何父层码覆盖，
即**任何登录用户都能读写**：

| 组 | 端点 | 可达危害 |
| --- | --- | --- |
| `automation_routes` | `/automation/*` 35 条 | 改规则、触发运行、读变量明文（`/variables/{key}/reveal`） |
| `rate_limit_config_routes` | `/iam/v1/rate-limit/*` 4 条 | 改全租户限流与非重放配置 |
| `business_tools_routes` 主组 | `/business-tools/*` 5 条 | 以服务账号身份跨服务执行业务写（ERP/CRM/WMS…） |
| `permission_routes` | `/business-tools/permissions/*` 7 条 | 任意改租户内用户权限点 |
| `permission_batch_routes` | `/permissions/batch` | 批量增删改权限点 |
| `permission_export_import_routes` | `/permissions/export`、`/import` | 导出/导入全量权限配置 |
| `audit_log_routes` | `/permissions/audit-logs/*` 3 条 | 读全租户审计流水 |
| `audit_export_routes` | `/audit-logs/export` | 导出审计日志 |
| `audit_retention_routes` | `/audit-logs/retention/*` 3 条 | 改保留策略、立刻清理 |
| `audit_archive_routes` | `/audit-logs/archives/*` 4 条 | 归档、删除归档文件 |
| `audit_restore_routes` | `/audit-logs/archives/restore` | 用归档覆盖当前审计数据 |

其中 `audit-logs/archives/restore`、`archives/cleanup`、`permissions/bulk` 属数据破坏级，
此前只差一次登录。

`openapi_routes`（`/api/core/openapi.json` 等）保持公开：它是契约文档，并入
`public_routes`，属设计豁免，棘轮里单列。

## 二、定码：5 组 10 条三段码，读面 / 写面分开

| 组 | read | write |
| --- | --- | --- |
| automation | `system:automation:read` | `system:automation:write` |
| 限流配置 | `system:rate-limit:read` | `system:rate-limit:write` |
| 业务权限点 | `system:permission:read` | `system:permission:write` |
| 业务审计日志 | `system:audit-log:read` | `system:audit-log:write` |
| 业务工具 | `system:business-tool:read` | `system:business-tool:write` |

迁移 `20261204350000_unified_core_business_tools_permissions.sql`：
`NOT EXISTS(code)` 幂等建码，授 `system_manager` / `tenant_admin` / `admin`。
权限码总数 1606 → 1616。

**不改既有码**：`system:read`/`system:write`/`system:audit` 仍归原来的组
（system、settings、mdm_dlq、feature_flag、audit），语义与授权范围不动。

## 三、门实现：`require_permission_rw`（按方法分流）

`svc/unified-core/src/middleware/permission.rs` 新增
`require_permission_rw(read_code, write_code)`：

- `GET` / `HEAD` / `OPTIONS` → 只校验 `read_code`
- 其余方法（`POST`/`PUT`/`PATCH`/`DELETE`）→ 校验 `write_code`
- 401/403 响应体与 `require_permission` 完全一致；`<域>:admin` 伞码与 superuser
  仍由 `Claims::has_permission` 统一放行

选它而不是「每条路由拆成两个 Router」的理由：automation 单组 35 条、audit 五组
13 条，逐条拆分易错且后续新增路由容易漏挂；一层门 + 方法分流可以一次覆盖整组，
且与 `system.rs`/`mdm_dlq.rs` 已有的读写分离口径等价。

挂载点：
- `automation_routes`、`rate_limit_config_routes`、`business_tools_routes` 主组
  → 在 `merge` 子组**之前** `.layer(...)`，只包住本组自己的路由
- 8 个子组（permissions ×3、audit ×5）→ 各函数末尾 `.layer(...)`，
  签名由 `()` 改为 `(state: &AppState)` 以提前绑定 state

## 四、纯收紧：谁能通过

切门前：任何登录用户。切门后：

- `Claims::satisfied_by` 的匹配口径是「精确码 / `all` / `*` / `<域>:admin` 伞码」，
  **不按任意前缀合并**。因此：
  - 持 `system:admin` 可直接通过全部新门（伞码覆盖 `system:*` 所有细码）；
  - 持 `system:write` **不能**通过 `system:automation:write` 这类三段码，
    这是本批新建三段码的直接后果。
- 新增的 10 条码已授 `system_manager` / `tenant_admin` / `admin`。

生产影响：若线上有只持 `system:write` 的账号在调 automation / business-tools，
上线后会开始 403，需要给这类账号补授新码。dev 库 `core_roles` 为空，本机无法
验证生产角色清单（与第二十八批同一风险），已在挂账表登记。

## 五、棘轮（`svc/unified-core/src/route_gate_ratchet.rs`，6 条）

1. 10 个组源码必须同时含 `require_permission_rw(` 与 `state: &AppState`
2. 每处门的两条码必须同域、且第一条 `read` 第二条 `write`
3. 中间件必须短路 `GET`/`HEAD`/`OPTIONS`（否则读请求被判写）
4. business-tools 的 layer 必须出现在子组 merge 之前（否则子组被重复收紧）
5. 迁移必须落齐 10 条码且建码幂等
6. 豁免清单只许 `routes/openapi.rs`，且该组确实没挂码门；openapi 必须仍挂载

## 六、验证

- `cargo test -p topems-unified-core --lib`：596 passed
- `cargo clippy -p topems-unified-core --all-targets`：0 error
- `audit_permission_consistency --verify-db --gate`：PASS（三端一致，1616 码）
- `audit-resource-read-gaps --gate`：PASS（write-only 资源 0）
- `migration/gen-manifest.sh --check`：无漂移
- `check-openapi-coverage`：PASS（路由集合未变）
- perm-matrix R5 = 0
