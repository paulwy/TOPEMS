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

## 6. 对 A/B 对照基线的影响

回填迁移会自带 `set_config('app.rls_system','on',true)`（事务内）。在 A/B 脚本「每语句自动提交」
的重放语义下，文件内的局部设置不生效：A 侧仍读不到 `core_roles` → 回填只落在 B 侧。
因此 B 侧上升约 25 条、A 侧不动，差值 442 → 约 467。**属合法上调**，按脚本注释里的规则人工改数，
不为保持绿色而调参。若实现时改用会话级 `set_config(…, false)`，A 侧也会落库、差值不变，
但会话级设置会溢出到同一连接上的后续迁移（含 sqlx 单连接场景），需单独评估，本规则不预先定死。

## 7. 待拍板（三项）

1. **`monitor:` 是否仍算平台码**：现生产 `tenant_admin` 持 13 条 monitor（threshold/SLO/settings/read），
   是 11-08 回收之后由多批授权加回的（12-02 阈值监控批次 `20261202000700`、12-05 批次、
   12-09 `20261209130000` 导航码迁移）。若 monitor 已降级为租户可见，排除清单应去掉 `monitor:`，
   否则回填会把这 13 条删掉；若仍算平台码，则 §5 的 B 侧断言现在就是红，需要连 13 条一起回收。
2. ②的落点：租户创建事务内同步授予（强一致、失败可见），还是异步后置（建租户快、失败要补）。
3. 谓词与集合函数放在哪个 schema（`public` 还是 `shared`），以及是否 `SECURITY DEFINER`
   （`core_permissions` 无 RLS，`SECURITY INVOKER` 足够，可少一处越权面）。
