# 规则：`tenant_admin` 默认码集 = 全部码 − 平台码（2026-12-09）

> 本文件只定规则，不含实施。①回填迁移与 ②租户初始化都必须引用同一来源，不允许各写一套。

## 1. 语义

`tenant_admin` 是「租户管理员的默认角色」。它应当持有**当时全部租户级权限码**，
并**排除平台级码**。这是白名单式全集，不是逐条维护的 scoped 清单 ——
后者的必然结果是每新增一个码就要再写一条补种迁移，975 条缺失会不断重新长出来。

## 2. 唯一来源：一个谓词 + 一个集合函数

```
-- 谓词：平台码判定（唯一来源，其他地方不得再抄一份前缀表）
fn_platform_code_excluded(code text) RETURNS boolean

-- 集合：tenant_admin 应有码集
fn_tenant_admin_default_codes() RETURNS SETOF text   -- STABLE
  ==> SELECT code FROM core_permissions WHERE NOT fn_platform_code_excluded(code)
```

- 排除口径**直接派生自** `20261108120000_tenant_admin_revoke_platform_iam_codes`：
  `iam:` / `admin:` / `system:` / `migration:` / `plugin:` / `subscription:` / `monitor:`，
  以及 `tenant:*` 中除 `tenant:iam:*` 之外的部分。
- 该迁移是历史已应用文件，**不改正文**；它的 8 个前缀是口径来源，谓词函数是它的可执行投影。
  今后口径若调整，只改谓词 + 加一条迁移，不在两处各改一份。
- `STABLE` 而非 `IMMUTABLE`（依赖表数据）；`core_permissions` 无 RLS，函数内读取无需额外上下文。

## 3. 两处引用

| 位置 | 写法 | 约束 |
|------|------|------|
| ① 回填迁移 | `INSERT INTO core_role_permissions SELECT r.id, p.id FROM core_roles r JOIN core_permissions p ON p.code IN (SELECT fn_tenant_admin_default_codes()) WHERE r.name='tenant_admin' AND NOT EXISTS (…)` | 幂等、可回滚、带 `set_config('app.rls_system','on',true)` + 系统租户 `app.tenant_id` |
| ② 租户初始化 | 建租户时 `SELECT code FROM fn_tenant_admin_default_codes()`（或一条 INSERT…SELECT），**不在 Rust 里硬编码码表** | 与 ① 同集合；函数动态，新增码自动覆盖 |

## 4. 回填范围：按角色名，不按租户

实测（生产只读）：

```
select r.id, r.tenant_id, count(*) from core_roles r left join core_role_permissions p
  on p.role_id=r.id where r.name='tenant_admin' group by 1,2;
-- 0c000000-…-0001 | 00000000-0000-0000-0000-000000000000 | 1539
```

- **全库只有 1 条 `tenant_admin`，在系统租户，持 1539 对授权**；另一个租户只有 2 个角色，没有 `tenant_admin`。
- 所以「回填范围」不是「系统租户 vs 所有租户」的二选一：现在的 1539 全属同一角色，
  但规则必须按 `r.name='tenant_admin'` 匹配（不是固定 `tenant_id`），否则新租户的 `tenant_admin` 永远不会被覆盖。
- 1539 对里含 **26 条平台码**（monitor 13 / system 10 / iam 3），是 11-08 回收之后又被后续批次加回来的
  —— 说明现状已经违反口径，回填不能只做加法，还要按谓词做减法（或在回填里 `DELETE` 违规行）。

## 5. 校验（真正的修复）

两条只读断言，建议放夜间（需要库，不进 pre-commit）：

```sql
-- A. 应授未授 = 0（非平台码全被 tenant_admin 持有）
with plat as (select id, code from core_permissions where fn_platform_code_excluded(code))
select count(*) from core_permissions c
 where c.id not in (select id from plat)
   and not exists (select 1 from core_role_permissions p join core_roles r on r.id=p.role_id
                    where p.permission_id=c.id and r.name='tenant_admin');

-- B. 不应授却授 = 0（tenant_admin 不持平台码）
with plat as (select id from core_permissions where fn_platform_code_excluded(code))
select count(*) from core_role_permissions p join core_roles r on r.id=p.role_id
 where r.name='tenant_admin' and p.permission_id in (select id from plat);
```

**当前实测（2026-12-09，用于立项立项）**：B 侧 **26**、A 侧 **25** —— 都不是 0。
A 侧 25 条按域分布：`mobile:*` 7、`plugin-registry:*` 7、`erp:consolidation-*` 3、
`qms:defect|quality_task` 3、`erp:financial_*` 2、`finance:audit|risk` 2、`scm:purchase-order|supplier` 2。
其中 `erp:financial_analysis:read` / `erp:financial_statement:read` 两条正好是链条独有、生产缺失的那 2 条。

## 6. 对 A/B 对照基线的影响（结论已被实测推翻，A/B 指标已删除）

> **2026-12-09 复测结论**：A（只设 `tenant_id`）=4656、B（含 `app.rls_system`）=4656、
> A′（连 `tenant_id` 都不设）=4656，`tenant_admin` 授权三组均 1569。任何上下文组合下差值都是 0，
> A/B 差值指标**没有区分力**，已从 `scripts/ci/check-rls-grant-replay.sh` 删除，不再维护基线数字。
> 原因：`core_role_permissions` 本身无 RLS；取角色的语句都发生在「自己 `set_config(..., true)`」
> 的文件事务里，外部注不注入都一样落库。旧读数 438/442/1447 都是逐语句自动提交语义造出来的。
> 现行判据改为「单次无上下文重放 + 授权落库断言」，并带负控（移除文件内 `set_config` 后必须变红）。

回填迁移会自带 `set_config('app.rls_system','on',true)`（事务内）。在 A/B 脚本「每语句自动提交」
的重放语义下，文件内的局部设置不生效：A 侧仍读不到 `core_roles` → 回填只落在 B 侧。
因此 B 侧上升约 25 条、A 侧不动，差值 442 → 约 467。**属合法上调**，按脚本注释里的规则人工改数，
不为保持绿色而调参。若实现时改用会话级 `set_config(…, false)`，A 侧也会落库、差值不变，
但会话级设置会溢出到同一连接上的后续迁移（含 sqlx 单连接场景），需单独评估，本规则不预先定死。

## 7. 三条裁决（2026-12-09）

1. **`monitor:` 移出排除清单**。理由不是「生产已授 13 条」，而是口径过期：
   `20261108120000`（11-08）收回 `monitor:%` 时 `public.monitor_thresholds` 还没有租户归属；
   `20261202000600`（12-02）才补 `tenant_id NOT NULL` + FORCE RLS + 三条策略，注释写明
   「全零 UUID = 平台全局阈值，仅平台 / 超管可维护」。平台行的限制改由数据层（RLS + 全零租户行）承担，
   不再需要权限码阻挡。11-08 的清单比这次语义变更早三个多星期。
2. **② 同步授予 + 同事务内断言**：租户创建事务里授予后立即跑 §5 两条断言（差集为 0）才提交，
   不依赖夜间门禁 —— 夜间发现时这批租户已经带着缺口上线一整夜。
3. **`public` + `SECURITY INVOKER`**：函数体表名全限定 `public.core_permissions`，
   `EXECUTE` 显式授给应用角色，不留 `PUBLIC` 默认。

## 8. 减法清单：13 条，不是 26 条

26 条被回收码按 `monitor:` 移出后剩 13 条，全部是 `system:` 10 + `iam:` 3。逐条核页面归属后，
**没有一条是租户页**：

| 码 | 前端引用点 | 后端检查点 | 归属 |
|---|---|---|---|
| `system:audit-log:read/write` | `module-configs/admin/config.ts` → `/admin/audit-log` | `/api/business-tools/permissions/audit-logs` | 平台业务工具 |
| `system:permission:read/write` | 同上 | `/api/business-tools/permissions/*` | 平台业务工具 |
| `system:automation:read/write` | 仅 `config/permissions.ts` 字典 | `/admin` 模块 | 平台控制台 |
| `system:business-tool:read/write` | 同上 | 同上 | 平台控制台 |
| `system:rate-limit:read/write` | 同上 | 同上 | 平台控制台 |
| `iam:resource_acl:read/write/delete` | `module-configs/iam/config.ts` → `/iam` | 平台 IAM 端点 | 平台 IAM |

生产实测：这 13 条的持有者都是 `admin,tenant_admin` 两方；`system:` 另有 9 条
（`system:read/write/audit/center:read/dictionary/migration/monitor/plugin/settings`）只有 `admin` 持有，
`tenant_admin` 本就没有，不在回收范围。**因此不需要把 `system:%` 拆到 `system:migration` 那种粒度**：
租户侧「系统中心」并不使用 `system:*` 前缀，`system:*` 整段是平台台面。
减法只删这 13 条，DELETE 清单本身就是审计证据（写进 destructive-gate 的 note）。

## 9. 未闭环：Rust 侧已经有第二份前缀表

`svc/unified-core/src/modules/iam/tenant_scope.rs` 的 `is_platform_code()` 现有 **10 个前缀**：
`iam / admin / system / migration / plugin / plugin-registry / subscription / monitor` + `tenant:`
（除 `tenant:iam:`）。与本规则按迁移派生的 8 前缀有实质差异：

- `plugin-registry:` 在 Rust 里是平台码，在 11-08 的迁移口径里**不是** —— 那 7 条正落在差里；
  若只按 SQL 谓词回填，`tenant_admin` 会拿到 Rust 认为它不该有的码，此后 `can_grant_codes` 又拒授。
- `monitor:` 按本次裁决两侧都要移出，Rust 那份也得改。

所以「唯一来源」不能停在 SQL 函数：`is_platform_code` 是请求内热路径，不能每调用一次查库。
建议一份清单存 `public.core_platform_code_prefixes(prefix, note, reviewed_at)`，
SQL 谓词读它、Rust 启动时加载进缓存（`OnceLock` + 重载接口），再加一条门禁比对 Rust 缓存与表内容，
差异即红。这样「新增一个码 / 调整一个前缀」只有一处可改。

## 10. 基线按最终状态定

- 加法（回填）在 A/B 脚本的逐语句重放里只落 B 侧：A 3209 不动，B 3651 + 约 25 → 约 3676。
- 减法（删 13 条）在链条两侧都命中 0 行（链条的 `tenant_admin` 从未持有平台码），不改变 B。
- ~~预期差值 442 → 约 467~~ **已作废**：A/B 差值不再作为判据（见 §6 复测结论）。
- 现行基线只有一条：`scripts/ci/rls-tenant-guc-baseline.txt` 记录「无上下文重放时硬依赖
  `app.tenant_id`」的 87 个存量文件；新增文件落到该清单之外即红。授权落库用断言验，
  不用常数比对：`tenant_admin` 非平台码 == `count(fn_tenant_admin_default_codes())`、
  平台码残留 0、`(role_id, permission_id)` 无重复、每个角色至少 1 条。

## 11. 不变量：角色模型是全局的

schema 事实（`\d public.core_roles`）：

- `core_roles_name_key` 是 **UNIQUE (name)**，全库唯一，不按租户分区；
- `core_user_roles` 只有 `(user_id, role_id)`，没有 `tenant_id` 列。

因此「每个租户一个自己的 `tenant_admin` 角色」在当前模型里做不到，只能复用同一行，
把它当作**全局权限模板**。由此定三条不变量：

1. **鉴权解析权限只按 `role_id`，不得按 `role.tenant_id` 过滤。** 否则挂了全局模板的新租户
   管理员会被解析成「系统租户的角色」，跨租户语义随即走样。
2. `core_roles.tenant_id = 00000000-…` 这一行同时是「系统租户角色」和「全局模板」，
   **双重身份要写在文档里**，后续建议加 `is_template` 之类标记显式表达，别让下一批人再猜。
3. 若将来真要按租户隔离角色，先改唯一键为 `(name, tenant_id)` 并补 `core_user_roles.tenant_id`，
   这是一次 schema 变更，不能靠改代码绕过。

对应实现：`seed_tenant_defaults` 里的 `ensure_tenant_admin_default_codes` 只「缺则建、缺则补授」，
不尝试克隆角色；校验用「默认码集条数 == 实授条数」，同一事务内跑，不等即回滚。

## 12. 2026-12-30 更新：IAM 菜单入口对租户管理员开放

- 菜单是全局基线（`core_menus.tenant_id IS NULL`，见 `[Gate CMT]`），此前 `iam-user` /
  `iam-role` 只声明平台码 `iam:user:read` / `iam:role:read`，与 §1 的码集规则冲突：
  后端 `/iam/users`、`/iam/roles` 已按 `tenant:iam:*` 放行，租户管理员侧边栏却没有入口。
- 迁移 `20261230092258_iam_tenant_menu_codes.sql` 把两行菜单的 `permissions` 改成
  `{"permission": 平台码, "permissions":[平台码, 租户域码]}`；后端 `menu_visible_to_claims`
  先看 `permissions` 数组（任一命中即可见），再回退 `permission` 单码。
- 前端 `usePermission.resolvePermissionAliases` 对 `iam:dashboard:read` / `iam:user:read` /
  `iam:role:read` 做「平台码 → `tenant:iam:*`」单向等价，菜单、导航、路由三处声明不用改；
  反向不成立，平台管理员行为不变。
- 仍属平台专属、租户管理员不放行的 IAM 入口：权限管理（`iam:permission:read`）、
  组织架构（`iam:structure:read`）、资源 ACL（`iam:resource_acl:*`）、身份仪表盘
  （`iam:dashboard:read` 作为页面，仅模块入口借用别名）；用户页里的岗位分配入口在
  前端按原始权限码隐藏，避免调用 `/iam/positions` 才 403。