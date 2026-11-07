# 角色权限漏绑只读核对（2026-11-07）

> 范围：prod `topems_prod` 只读查询 + 本地 `topems` 交叉验证；本轮**未修改 prod 数据**。
> 触发问题：`svc/unified-core/src/modules/iam/role.rs` 两处 `INSERT core_role_permissions`
> 用 `let _ =` 静默吞错，怀疑历史上有角色绑定丢失。

## 0. 预期基线的来源（先说明判据）

- **代码里没有角色模板**：全仓 grep `role_template / RoleTemplate / ROLE_TEMPLATES` 无命中；
  `create_role` / `update_role` 的权限集合完全由调用方传入的 `permission_ids` 决定。
  因此不存在“代码模板定义”可作预期。
- **唯一可机读的“设计预期”是迁移里的种子与授权清单**。核对方法：
  1. 读取 prod `_sqlx_migrations`（**已应用到 `20261107000018`**；19/20/21/27/28 未应用）；
  2. 按 version 顺序重放所有涉及 `core_role_permissions` 的已应用迁移（26 个文件，其中真正的授权语句集中在
     `20260724000004`、`20260908000014`、`20261023000002`、`2026102400001x`、
     `20261107000005/06/07/09/10/11`）；
  3. `LIKE 'x:%'` 只覆盖该迁移执行时**已存在**的码（用 `core_permissions.created_at <= installed_on` 判定）；
     `CROSS JOIN`（admin/superadmin 全量授权）按“当时全量”展开；
     显式 `DELETE` 视为设计内撤销（如 `20261023000002` 清理 scm↔wms 跨域绑定）；
  4. 与 prod 实际绑定逐对取差。

## 1. prod 现状

- 角色 15 个、绑定 854 条、用户 5 个、**`core_user_roles` = 0**（当前无人被分配角色，实际访问全部走 `is_superuser`）。
- 每角色绑定数：

| 角色 | 绑定数 | 设计应有（可解析部分） | 缺绑 |
| --- | --- | --- | --- |
| admin | 214 | 1109（CROSS JOIN 语义） | 895 |
| crm_manager | 37 | 37 | 0 |
| ehs_manager | 51 | 51 | 0 |
| erp_manager | 42 | 3（另有未建模增量） | 0 |
| finance_manager | 66 | 60 | 0 |
| hrm_manager | 52 | 52 | 0 |
| lims_manager | 39 | 39 | 0 |
| mes_manager | 75 | 66 | 0 |
| pdm_manager | 51 | 51 | 0 |
| pm_manager | 17 | 17 | 0 |
| qms_manager | 37 | 34 | 0 |
| report_manager | 8 | 8 | 0 |
| scm_manager | 59 | 53 | 0 |
| srm_manager | 55 | 55 | 0 |
| wms_manager | 51 | 48 | 0 |

> “实际 > 设计应有”的角色，差额来自未被解析器建模的增量授权语句，属于“多绑”，不影响漏绑结论。

## 2. 三类结论

### 2.1 本来就没设计（无需补）

13 个 manager 角色共有 **90 个“后加码未授权”**（码在角色域内、但从未被任何已应用迁移授予）：

- 63 个：只出现在“权限码定义/前端同步”迁移里，从未出现在授权语句（如 `crm:contract:read`）；
- 21 个：在所有迁移里都找不到，属运行时自动注册（如 `crm:write`）；
- 6 个：已被**未应用**的 `20261107000022/23_domain_*_batch28.sql` 覆盖（pdm/lims/srm）。

### 2.2 设计有但没绑（存在，但根因不是 `role.rs` 吞错）

- **admin：895 个未绑**。根因是**迁移时序**：`20260908000014` 的
  `CROSS JOIN ... WHERE r.name IN ('superadmin','admin')` 于 `2026-10-26 14:01:30` 执行，
  而 `admin` 角色 `2026-10-26 14:03:20` 才创建 → 该语句匹配 0 行（不是吞错，也不是部分失败）。
  admin 现有 214 条绑定全部来自后续显式授予（14:03:20 2 条、11-06 20:35 212 条）；
  CROSS JOIN 时点前已存在的 761 个码，admin 实际绑定 0 个。
- **superadmin：1109 个未绑**。prod **没有 superadmin 角色**（无迁移创建它；本地/dev 才有）。
  属“角色形态本来就没设计”，超管语义由 `is_superuser` 承担。
- 13 个 manager 角色：**缺绑 0**。种子设计内（含显式撤销后）的绑定全部在位。

### 2.3 绑了但码已不存在（孤儿授权）

- 指向不存在权限行的绑定：**0**（FK 完整）。
- 指向 `deleted_at` 非空的软删码的绑定：**0**。

## 3. `role.rs` 静默吞错的真实风险（本轮未改）

- `create_role` L189-196、`update_role` L426-434：逐条 `let _ = INSERT ...`。
- 失败形态一：非法 UUID → `if let Ok` 直接跳过，事务正常提交 → **部分绑定**，接口仍返回成功。
- 失败形态二：DB 级错误（FK/约束）→ 事务进入 aborted，`COMMIT` 实际回滚 → **整次修改未生效**，
  但接口仍可能返回成功（`tx.commit()` 不报错）。
- prod 证据：所有绑定的 `created_at` 都精确落在迁移安装时点（10-26 14:01/14:03/14:19、11-06 20:35），
  没有 API 修改角色产生的散点；`core_user_roles = 0`，运行期未走过 create/update role。
  **因此“历史漏绑”在本轮数据中不成立**，但该风险仍是真实存量缺陷。

## 4. 补齐方案（本轮不执行）

| 优先级 | 对象 | 方案 |
| --- | --- | --- |
| P0 | admin | 二选一，需产品确认：① 守卫式 `CROSS JOIN` 全量授权（恢复“admin=全量”语义）；② 改为“每模块至少一个读码”的最小授权（权限面更小）。注意 prod 当前 0 个用户分配角色。 |
| P1 | superadmin | 若继续用 `is_superuser`，不建角色；若需要角色形态，先建角色再做全量守卫授权。 |
| P2 | 13 manager 的 90 个后加码 | 先应用未应用迁移（19/20/21/27/28），再逐条确认“设计新增”并授权，或明确不授权。 |
| P3 | role.rs | 写失败必须传播：逐条 insert 检查错误并 `rollback` + 返回 500；非法 UUID 返回 400；update 的 delete+insert 必须整体原子。 |
| P4 | 复核 | 迁移补齐后，用同一重放脚本再跑一次，确认 admin/superadmin 差额清零。 |

## 5. 附：模块门改造对上述角色的影响

- 本次 C 方案只放宽模块门（`require_module_access`），**不收回任何既有绑定**，因此不会让任何角色“掉权限”。
- 但 admin 角色在 prod **21 个模块前缀下完全没有任何码**（admin/analytics/asset/automation/crm/ehs/hrm/oa/pdm/pm/report/search/subscription/system 等）。
  改造前这些模块要求 `x:admin`、改造后要求任一 `x:` 前缀，admin 两种条件都不满足 → 仍是进不去；
  **属既有授权缺口，非本次改造引入**。若将来把 admin 角色分配给普通用户，需要按 P0 补齐。
- `search` 在 prod 只有 1 个权限码且 **0 角色授权**：C 方案后仍只有超管能进，与改造前一致；
  若要开放给普通角色，需单独补 `search:read` 授权（本轮未做）。
