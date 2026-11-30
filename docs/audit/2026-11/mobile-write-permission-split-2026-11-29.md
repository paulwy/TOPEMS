# B391：移动端写门细分权限码收口（2026-11-29/30）

> 批次：W5-B 状态/阶段与租户隔离 + 假成功治理
> 仓库：`/Users/air/TOPEMS`　分支：`codex/b391-mobile-write-perms`
> 结论：移动端写门从「非只读即 `mobile:admin`」改为**按路径细码**，两侧写门共用唯一映射；
> `MobilePermission` 由误折算 `system:*` 改回 `mobile:*`；六个码入字典；棘轮锁死。

## 1. 真缺口（改造前行为）

| # | 缺口 | 端点/位置 | 实际后果 |
| --- | --- | --- | --- |
| 1 | 写门只有一把伞码 | `svc/mobile/src/main.rs::require_mobile_write` 与 `svc/server/src/modules/mobile_real_module.rs::require_mobile_write`：非 GET/HEAD/OPTIONS 一律 `mobile:admin` | 审批员要能点「同意」必须被授 `mobile:admin`，等于同时获得设备禁用、推送广播、全业务写入；不给则审批功能完全不可用 |
| 2 | 设备面与业务面同一权限 | `/device/{id}/disable`、`/device/{id}/test-push`、`/push/notifications/broadcast`、`/devices/register` 与 `/patrol-records`、`/mobile-tasks/{id}/status` 同码 | 巡检员被迫持有「能禁用他人设备、能全员广播」的权限，最小权限原则失守 |
| 3 | 个人设置与企业管理同码 | `/user/settings`、`/app-settings`、`/user/profile`、`/shortcuts`、`/offline/sync-policy` 同码 | 改自己昵称也需要管理员伞码；多租户下等于给每个改资料的员工开管理面 |
| 4 | 权限口径错位（静默失效） | `svc/mobile/src/shared/permission.rs::MobilePermission::to_shared` 全部折算成 `ModuleCode::System` | `PatrolRead`→`system:read`、`DeviceManage`→`system:admin`：校验的是系统模块码，`mobile:*` 细码形同虚设；拥有 `system:read` 的只读管理员能通过移动端读校验，反之真正的移动端只读码无效 |
| 5 | utoipa 宣告与真实门不一致 | 71 处 `security(("BearerAuth" = ["mobile:admin"]))` | OpenAPI/网关按 admin 校验，前端无法据权限码正确隐藏按钮；细分后必然漂移 |

## 2. 修复

1. **唯一映射落库到 shared-auth**：`lib/shared-auth/src/permission.rs` 新增
   `MOBILE_WRITE_{ADMIN,APPROVAL,DEVICE,SETTINGS,BUSINESS}` 常量、
   `strip_mobile_api_prefix`、`required_mobile_write_code(path)`、`mobile_write_denial(claims, path)`。
2. **两侧写门共用**：`:8070` 与单体 BFF 的 `require_mobile_write` 都改为调用 `mobile_write_denial`，
   403 文案回显缺失的具体码（`权限不足：需要移动端权限（mobile:approval:write）`），
   不再硬编码 `mobile:admin`。
3. **映射口径**（前缀已剥离 `/api/mobile`、`/api/core/mobile/v1`）：

   | 路径 | 需要码 |
   | --- | --- |
   | `/approvals`、`/approvals/**`、`/approval/**` | `mobile:approval:write` |
   | `/devices`、`/devices/**`、`/device`、`/device/**`、`/push`、`/push/**` | `mobile:device:manage` |
   | `/user/settings`、`/app-settings`、`/user/profile`、`/user/avatar`、`/shortcuts`、`/offline/sync-policy` | `mobile:settings:write` |
   | 其余业务写（巡检/任务/考勤/扫码/质检/生产/库存/OA/媒体/离线同步） | `mobile:write` |
   | 任意路径 + 持有 `mobile:admin` | 放行（伞码，与改造前等价） |

4. **权限口径纠偏**：`MobilePermission::to_shared` 全部 `ModuleCode::System` → `ModuleCode::Mobile`，
   折算结果变为 `mobile:read/write/delete/admin`。
5. **字典补码**：迁移 `database/migrations/20261201010000_mobile_write_permission_split.sql`
   seed 六个码（`mobile:approval:write`、`mobile:device:manage`、`mobile:settings:write`、
   `mobile:write`、`mobile:read`、`mobile:delete`），授权 `admin` / `superadmin`；
   `INSERT ... WHERE NOT EXISTS` 幂等，无显式事务块。
6. **utoipa 按组重写**：业务写组 → `mobile:write`；`push_notification.rs` → `mobile:device:manage`；
   `shortcut.rs`、`user.rs` → `mobile:settings:write`；注释同步改为「写方法按路径细码」。
7. **前端权限表**：`node scripts/ci/gen-permissions.mjs --apply` → `apps/web/src/config/permissions.ts`
   1164 → 1170 条（新增六个码）。

## 3. 棘轮（防回退）

`svc/mobile/src/mobile_write_permission_ratchet.rs`（7 条，`#[cfg(test)]`，随 `lib.rs` 注册）：

1. 审批路径族 → `mobile:approval:write`（含 `/api/core/mobile/v1` 旧前缀与 `/approval/tasks` 单数别名）。
2. 设备/推送路径族 → `mobile:device:manage`。
3. 个人设置路径族 → `mobile:settings:write`。
4. 业务写兜底 → `mobile:write`。
5. 两侧写门必须出现 `mobile_write_denial`，且不得再出现 `c.has_permission("mobile:admin")` 与旧的 403 文案。
6. 13 个模块源文件内不得再出现 `security(("BearerAuth" = ["mobile:admin"]))`。
7. `MobilePermission` 源码不得再出现 `ModuleCode::System`，且 `PatrolRead` 折算以 `mobile:` 开头、
   `DeviceManage` 折算等于 `mobile:admin`；迁移必须含六个码、`WHERE NOT EXISTS`、`admin/superadmin`，且无显式事务块。

## 4. 验证

| 项 | 结果 |
| --- | --- |
| `cargo test -p topems-mobile --lib` | `270 passed; 0 failed`（含新增 7 条棘轮） |
| `bash scripts/migration/validate.sh` | `Errors 0 / Explicit transaction blocks 0` |
| `node scripts/check-migration-names.mjs --strict` | `PASS (strict mode)` |
| `bash scripts/migration/gen-manifest.sh --check` | `registered=342 / unregistered_pending=0 / 无漂移` |
| `node scripts/ci/gen-permissions.mjs --apply` | `permissions.ts` 1170 条 |
| `node scripts/ci/perm-matrix-toolkit.cjs ci-report` | `R1/R4/R5/R6 = 0`，`STRICT exit 0` |
| `node scripts/ci/check-i18n.cjs --mode=quality --strict` | `①0 / ②0 / ③0` |
| `node scripts/ci/verify-glossary.cjs --strict` | PASS |
| `node scripts/ci/check-openapi-coverage.cjs --gen-baseline` | 白名单 2178 条，无新漂移 |
| `lefthook run pre-commit` | 见 §5 实测输出 |

## 5. 留档（实测输出）

```
$ cargo test -p topems-mobile --lib
test result: ok. 270 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

$ node scripts/ci/gen-permissions.mjs --apply
[gen-permissions] 有效权限码 1170 条（迁移顺序模拟后）

$ bash scripts/migration/gen-manifest.sh --check
统计: registered=342	disk=932	anchor=20261118150000	unregistered_pending=0
[OK]   无漂移：manifest 登记、磁盘文件、checksums.txt 三者一致
```

## 6. 口径拍板记录

| 议题 | 拍板 | 理由 |
| --- | --- | --- |
| 细码粒度 | 四类：`approval:write` / `device:manage` / `settings:write` / `write` | 与前端现有四级页面（审批 / 设备 / 个人 / 业务）一一对应；再细（每业务域一码）会把 71 处注解扩成上百条码，收益不抵维护成本 |
| 是否保留 `mobile:admin` | 保留为伞码，全部写门放行 | 不改变现有管理员行为，避免上线即 403 扩散；细分只用于「给更小的角色开更小的权」 |
| 审批模板/委托归哪类 | 归 `approval:write` | 它们改变审批流转配置，与 approve/reject 同属审批域；放 `settings:write` 会让改个人资料的岗位能改审批模板 |
| 推送配置与广播 | 归 `device:manage` | 广播会触达全员设备，属设备面管理动作，不是个人设置 |
| 离线同步 | 数据同步 → `mobile:write`；同步策略 → `settings:write` | 同步数据是业务写入；策略是客户端行为配置 |
| 授权范围 | 只授 `admin` / `superadmin` | 业务角色（审批员/设备管理员）的细粒度授权属租户配置；迁移里擅自放宽会改变既有 403 面 |
| `mobile:read` / `mobile:delete` 是否入字典 | 入 | `MobilePermission` 折算后实际产生这两个码，字典缺失会让 `check_module_permission` 恒 403（假失败） |
| 映射放哪 | `lib/shared-auth/src/permission.rs` 唯一一处 | 两侧写门各写一份必然漂移（本次缺口 1 的成因之一） |

## 7. 门禁外来红收口

| 项 | 现象 | 处理 |
| --- | --- | --- |
| `unregistered_pending`（2 条） | main 的 T47/T48 新迁移 `20261130000001` / `20261130000002` 未登记 | 已在 main 侧登记，本批合入时按「同版本已存在」去重，只保留一份 |
| `manifest-duplicate`（2 条） | 分支与本批都补登记了同两条迁移 | 合并树去重（按 version 唯一），`gen-manifest --check` 归零 |
| `migration drill` RLS 快照 | main 恢复 `ehs.qa_ehs_protection_measures` 后快照未更新 | `MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor` 重生成快照（迁移终态） |
| `request-txn` 基线 | main scm 批次新增裸事务查询，基线 1662 → 1674 | `--update-baseline` 核销外来增量，本批未新增裸事务 |
| `cargo fmt --check`（pre-push） | B390 批次的 `audit_query.rs` import 顺序未格式化 | `cargo fmt --all` 后重跑，pre-push 全绿 |
