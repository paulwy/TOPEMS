# 模块权限统一口径：现状、方案对比与推荐（2026-11-07）

> 范围：只读分析 + 方案，不改代码、不改迁移、不触 prod 数据。
> 数据基线：prod 只读探针（`public.core_permissions` 1109 / `%:admin` 40 / `core_role_permissions` 854 / `core_user_roles` 0），叠加本轮代码扫描。

## 0. 结论（TL;DR）

1. **今天线上不存在「普通角色走模块门」的真实流量**：prod 只有 1 个 `is_superuser=true` 账号，1374 条 session 全属它，`core_user_roles=0`。所以统一口径的收益是「正式开用前把路修平」，不是修当前故障。
2. **唯一必须现在处理的硬缺口是 `finance:admin`**：它是 BFF 生效入口的模块门（`svc/server/src/modules/finance_real_module.rs:92-94`），但迁移链从未定义、prod 0 授权；非超管即便有 `finance:read` 也进不来，财务审批/执行 5 个 handler 也一样。
3. 其余「12 个模块缺 `xxx:admin`」里，9 个根本不存在独立服务/路由（aps、asset、automation、bi、oa、report、admin、system、tenant、plugin、migration 中的多数），属于**设计上不需要**，补齐只是制造死码。
4. **推荐方案 C（混合）**：模块门统一走 `require_module_access`，仅对确实承载「模块管理员」语义的码（finance、subscription 写、portal、ai、IAM/租户管理）保留/补齐 `xxx:admin`。改动约 7 个文件 + 1 条幂等迁移。
5. **38 条零授权 `*:admin` 中，判定为「漏配」的只有 5 条**（finance/search/mobile/ticket/subscription，均为 BFF 实际门禁）；另有 8 条属「仅独立服务直连才需要」，其余约 25 条是历史伞码，设计上就该空着。

---

## 1. 现状盘点

### 1.1 哪条路径是「生效入口」

| 入口 | 地址 | 结论 |
|---|---|---|
| nginx `/api/*` | → `topems-server`（BFF，`:8099`） | **外部用户真实入口**；BFF 内嵌各业务模块 |
| `topems-unified-core` | `:8000`（`/api/core/*`） | IAM / 租户 / 文件 / 通信 / 插件 / 迁移等；nginx 另有直通规则 |
| 独立服务（hrm、finance、qms…） | 各自端口 | systemd 部署，但 nginx 未把业务流量分发到它们；BFF 已内嵌同名模块 |

因此「模块门」要分两层看：**BFF 外层门（对外生效）** 与 **独立服务内层门（当前基本不对外）**。两套写法不一致是历史遗留，不是当前用户能感知的差异。

### 1.2 按模式归类

#### A. BFF：`require_module_access("<module>")`（15+1）

| 模块 | 文件:行 | 依赖权限前缀 | 说明 |
|---|---|---|---|
| tms | `svc/server/src/modules/tms_real_module.rs:90` | `tms:` | 任一前缀码放行 |
| qms | `qms_real_module.rs:96` | `qms:` | 同上 |
| ehs | `ehs_real_module.rs:111` | `ehs:` | 同上 |
| master-data | `master_data_real_module.rs:78` | `master-data:` | 同上 |
| scm | `scm_real_module.rs:103` | `scm:` | 同上 |
| erp | `erp_real_module.rs:150` | `erp:` | 同上 |
| hrm | `hrm_real_module.rs:115` | `hrm:` | 同上 |
| lims | `lims_real_module.rs:110` | `lims:` | 同上 |
| crm | `crm_real_module.rs:143` | `crm:` | 同上 |
| rd | `rd_real_module.rs:76` | `rd:` | 同上 |
| pdm | `pdm_real_module.rs:85` | `pdm:` | 同上 |
| srm | `srm_real_module.rs:112` | `srm:` | 同上 |
| mes | `mes_real_module.rs:99` | `mes:` | 同上 |
| wms | `wms_real_module.rs:123` | `wms:` | 同上 |
| pm | `pm_real_module.rs:92` | `pm:` | 同上 |
| analytics | `analytics_real_module.rs`（内层路由） | `analytics:` | 经 `routes` 挂载 |

#### B. BFF：`require_permission("<module>:admin")`（5）

| 模块 | 文件:行 | 门禁码 | 迁移链是否有码 | prod 授权 | 非超管可用 |
|---|---|---|---|---|---|
| finance | `finance_real_module.rs:92-94` | `finance:admin` | **无**（仅 `init/03_init_permissions.sql:174`、`plugin.yaml:30`） | 0 | **否** |
| search | `search_real_module.rs:76-78` | `search:admin` | 有 | 0 | 否 |
| mobile | `mobile_real_module.rs:80-82` | `mobile:admin` | 有 | 0 | 否 |
| ticket | `ticket_real_module.rs:65-67` | `ticket:admin` | 有 | 0 | 否 |
| subscription | `subscription_module.rs:267,273` | `subscription:admin`（写） | 有 | 0 | 否（读层另有 `subscription:read`） |

补注：`finance` 内层还有 5 个 `has_permission("finance:admin")`（预算/付款审批/执行等）与 settlement 的逐端点细码；BFF 外层用同一码，等于把整个财务模块收成「超级用户 + 服务令牌」。

#### C. BFF：无模块级门（9）

| 模块 | 文件 | 内层是否还有守卫 | 风险 |
|---|---|---|---|
| communication | `communication_real_module.rs` | 多数为 stub / 空路由 | 低 |
| integration | `integration_real_module.rs` | 转发独立服务，独立服务有 `integration:admin` | 依赖后端 |
| ai | `ai_real_module.rs` | 转发；`ai:admin` 已有授权 | 低 |
| portal | `portal_real_module.rs` → `svc/portal/src/embedded.rs` | 管理写端点 `portal:admin`；个人端点仅认证 | 低 |
| gis | `gis_real_module.rs` | 转发；独立服务有 `gis:admin` | 依赖后端 |
| monitor | `monitor_real_module.rs` | 只读聚合 | 中（无门） |
| plugin_registry | `plugin_registry_real_module.rs` | 转发；内层细码 | 依赖后端 |
| unified_core | `unified_core_real_module.rs` | 转发 unified-core 的逐端点细码 | 低 |
| dashboard | `dashboard_module.rs` | 聚合只读 | 中（无门） |

#### D. 独立服务：两套写法并存

- `require_module_access`：tms、qms、ehs、master-data、scm、erp、hrm、lims、crm、rd、pdm、srm、mes、wms、pm。
- `require_permission("<module>:admin")`：pdm、rd、srm、crm、hrm、pm、gis、integration（各自 `main.rs`/`routes.rs`）。
- 结论：同一模块在 BFF 与独立服务里可能是**两种门**；当前外部流量走 BFF，独立服务门只在直连/服务间调用时生效。

#### E. unified-core（无模块门，逐端点细码）

- IAM：`iam:read` / `admin:iam:write` / `admin:iam:delete` / `admin:iam:tenant:write`
- 租户：`iam:tenant:read` / `admin:iam:tenant:write`
- 系统：`system:read` / `system:write` / `system:audit` / `system:migration`
- 文件：`file:read` / `file:write` / `file:delete`
- 工作流：`workflow:read` / `workflow:write`
- 插件：`plugin:*` 细码
- 通信：`communication:*` 细码

这些域**不需要** `iam:admin` / `system:admin` / `tenant:admin`；缺 `xxx:admin` 属正常设计。

#### F. 12 个「没有自己的 `xxx:admin`」逐个判定

| 模块 | 是否存在服务/路由 | 现用替代码 | 是否需要 `xxx:admin` 语义 | 结论 |
|---|---|---|---|---|
| admin | 否（管理域用 `admin:*` + `admin:iam:*`） | `admin:*` | 否 | 设计空置 |
| aps | 否（无 svc 目录） | `aps:*` 细码（菜单） | 否 | 设计空置 |
| asset | 否（无 svc 目录） | `asset:*` | 否 | 设计空置 |
| automation | 否（无 svc 目录） | `automation:*` | 否 | 设计空置 |
| bi | 否（无 svc 目录） | `bi:*` | 否 | 设计空置 |
| finance | 是（BFF + 独立） | `finance:read/write` + settlement 细码 | **是**（审批/执行/配置） | **漏配，补码+授权** |
| migration | 否（`migration-sdk` 工具链） | `system:migration` | 否 | 设计空置 |
| oa | 否（无 svc 目录） | `oa:*` | 否 | 设计空置 |
| plugin | 是（plugin-registry + unified-core） | `plugin:*` 细码 | 否 | 设计空置 |
| report | 否（无 svc 目录） | `report:*` | 否 | 设计空置 |
| system | 是（unified-core） | `system:read/write/audit/migration` | 否（mobile 内 `system:admin` fallback 应改引用） | 设计空置，清引用 |
| tenant | 是（unified-core） | `iam:tenant:read` + `admin:iam:tenant:write` | 否 | 设计空置 |

---

## 2. 方案对比

### A. 全部改走 `require_module_access("<module>")`，不再要求 `xxx:admin`

| 维度 | 评估 |
|---|---|
| 改动文件 | **约 14 个**：BFF 5（finance/search/mobile/ticket/subscription）+ 独立服务 8（pdm/rd/srm/crm/hrm/pm/gis/integration）+ portal 0 |
| 迁移 | **0** |
| 对 854 条授权的影响 | 无人失去访问权；语义**放宽**：拥有任意 `<module>:` 前缀（哪怕只读）即可穿过模块门 |
| 空档期风险 | 无（不新增码） |
| 主要风险 | **模块内越权**：finance 外层从 admin 放宽到「任意 finance 前缀」，若内层没有逐端点守卫，`finance:read` 用户可触发写/审批。实际 finance 的 5 个敏感 handler 有内层 `finance:admin`，但其余写端点未必全覆盖 |
| 适用性 | 只适合作为「粗门」；必须先确认内层细粒度覆盖 |

### B. 全部要求 `xxx:admin` 存在，补齐 12 个缺失模块

| 维度 | 评估 |
|---|---|
| 改动文件 | **约 15–20 个**：12 条 gate 改造 + 5 个 BFF 已有 admin 门保留 + unified-core 域新增模块门 |
| 迁移 | **2 条**：补 12 个码（幂等 INSERT）+ 角色授权（15 个角色 × 模块）；建议同一条迁移内完成，避免空档 |
| 对 854 条授权的影响 | **会「突然失去访问权」**：现有 854 条是 `finance:read` 这类细码，不是 admin 伞码；切到 admin 门后，非超管在所有模块 403，直到补发 admin 授权 |
| 空档期风险 | **高**：码先加、授权后加会形成全模块 403；授权先加、码后加则迁移失败。必须同迁移原子完成，且代码发布与迁移顺序严格 |
| 其他 | 制造 9 个「没有服务/路由」的死码；`system:admin` 还需清理 mobile fallback 的错误引用 |
| 适用性 | 组织上想要「一模块一管理员」时成立，但当前系统并未按此设计 |

### C. 混合：模块门统一 + 仅保留真实「模块管理员」语义（推荐）

| 维度 | 评估 |
|---|---|
| 改动文件 | **约 7 个**：BFF 4–5 个 admin 门改 `require_module_access`；finance 内层保留 `finance:admin`；mobile `system:admin` fallback 改为 `mobile:*` 或删除 |
| 迁移 | **1 条**（幂等、只增不减）：补 `finance:admin`（唯一迁移链缺口）+ 授予 `finance_manager`（若角色存在）；可选补 `system:admin` 仅当决定保留 mobile fallback |
| 对 854 条授权的影响 | **无人失去访问权**：模块门放宽不动细码；`finance:admin` 只增授权，不改既有绑定 |
| 空档期风险 | **低**：先上迁移（码 + 授权），再改门；即使同版本发布，最坏情况只是 finance 管理员暂时多点权限，无 403 窗口 |
| 适用性 | 符合现状：粗门用前缀、敏感动作保留 admin 码、unified-core 继续逐端点细码 |

| 对比项 | A | B | C |
|---|---|---|---|
| 改动文件 | ~14 | ~15–20 | ~7 |
| 新增迁移 | 0 | 2 | 1 |
| 854 授权影响 | 放宽，无失权 | **可能全员失权** | 无失权 |
| 空档期风险 | 无 | 高 | 低 |
| 模块内越权风险 | 中 | 低（但全模块 403） | 低（敏感动作仍 admin） |
| 死码 | 无 | +12 | 0 |
| 与现有设计一致度 | 中 | 低 | **高** |

---

## 3. 超管短路：本轮讨论会不会失去意义？

**代码层确认（是短路）**

- `lib/shared-auth/src/auth.rs:49-50`：`has_permission = is_superuser || permissions.contains(...)`
- `lib/shared-auth/src/auth.rs:69-77`：`has_module_permission` 同样先判 `is_superuser`
- `lib/shared-auth/src/auth.rs:79-87`：`has_all_permissions` 同上
- 登录签发：`svc/unified-core/src/modules/iam/auth.rs:319-322` 超管分支 `permissions = ["*"]`
- 前端：`apps/web/src/store/authStore.ts:81-96` 超管绕过菜单/按钮权限

**数据层确认（线上确实只有超管）**

- `iam.users` 5 行，其中 `is_superuser=true` 1 行（id 前缀 `56f4256f`，2026-10-26 创建，1374 sessions）；
- `core_user_roles=0` → 没有任何用户绑定角色，854 条角色授权**从未通过用户路径生效**；
- 因此：40 条 `*:admin` 的 0 授权、12 个缺 `xxx:admin`，**在当前线上都不会造成用户可见故障**。

**但有两条非超管路径要走权限判定，不能完全忽视：**

1. **服务令牌**：`svc/portal` 用 `finance:admin` 服务令牌访问财务（`svc/portal/src/graphql/*`），任何服务 token 只要携带该码就能穿过 `require_permission`；这类调用不走用户角色表。
2. **将来开用**：一旦给真实用户绑角色（`core_user_roles` 非空），B 方案会立刻把全部模块打成 403；A 方案会把「只读角色」放进写路由。统一口径的价值在**开用日**，不在今天。

结论：超管短路让统一口径**当前无运行时收益**，但也正因如此，现在改是零风险窗口；等问题在开用日暴露，代价会高得多。

---

## 4. 推荐与执行顺序

**推荐 C。** 理由一句话：模块门只需要回答「能不能进这个模块」，敏感动作才需要回答「是不是模块管理员」；把两者混成一个码，是当前 finance 死锁和数据面 0 授权的根源。

### 执行顺序（建议）

| 步骤 | 动作 | 风险/回滚 |
|---|---|---|
| 0 | 只读固化清单：用第 5 节 SQL 生成「被路由引用但 0 授权的码」矩阵 | 无 |
| 1 | 新增幂等迁移：`finance:admin` INSERT（若不存在）；授予 `finance_manager`（若角色存在；不存在则跳过并记录） | 只增；回滚=DELETE 该授权 |
| 2 | BFF `finance_real_module` 外层改 `require_module_access("finance")`；保留 5 个内层 `finance:admin` 与 settlement 细码 | 代码回滚即可 |
| 3 | BFF `search/mobile/ticket` 外层改 `require_module_access`；`subscription` 写层保留 `subscription:admin`（先按步骤 1 同样补授权），读层保持 `subscription:read` | 逐个发布，灰度可回滚 |
| 4 | 清理 mobile 的 `system:admin` fallback → 改 `system:*` 或 `mobile:*`（避免继续引用不存在的码） | 代码回滚 |
| 5 | 独立服务：确认 nginx 不直连后，把 `require_permission(x:admin)` 统一改 `require_module_access(x)`；若暂不动，标注「非外部路径」 | 不影响线上 |
| 6 | 长期：逐端点细粒度化（当前 unified-core 已具备），并把「路由引用码 ↔ 授权」纳入 CI 检查 | 后续迭代 |

**不做的事**（本轮清单）：不补 9 个无服务模块的 `xxx:admin`；不改 854 条既有绑定；不对 prod 执行任何迁移。

---

## 5. 38 条零授权 `*:admin` 的判据

### 判据（按优先级）

1. **是否有已注册路由/中间件引用**（`require_permission("x:admin")` / `has_permission("x:admin")`）→ 有引用且 0 授权 = 漏配。
2. **是否有前端菜单/按钮依赖**（`core_menus.permissions` 中出现该码）→ 有 = 漏配（否则功能可见但必 403）。
3. **是否有角色模板覆盖该模块**（某角色已有该模块细码，但不含 admin 伞码）→ 说明设计走细粒度，admin 伞码 = 设计空置。
4. **是否只有服务令牌/定时任务使用**（portal、mobile fallback）→ 单独评估，不算用户漏配。

### 分类结果

| 类别 | 数量 | 代表码 | 判定 |
|---|---|---|---|
| **漏配（活跃门禁 + 0 授权）** | **5** | `finance:admin`、`search:admin`、`mobile:admin`、`ticket:admin`、`subscription:admin` | 必须补授权（或按 C 改门后保留敏感子集） |
| 条件性漏配（仅独立服务直连） | 8 | `pdm:admin`、`rd:admin`、`srm:admin`、`crm:admin`、`hrm:admin`、`pm:admin`、`gis:admin`、`integration:admin` | nginx 未直连 → 当前无影响；若恢复直连需补 |
| 设计空置（历史伞码） | ~25 | 其余 `*:admin` | 不补；后续可清理或保留为预留 |
| 已授权（对照） | 2 | `ai:admin`、`portal:admin` | 不动 |

> **注意**：`role.rs:189-196 / 426-434` 的 `INSERT core_role_permissions` 失败被 `let _ =` 吞掉，会让「本应授权的码」表现为 0 授权。在把任何码判定为「漏配」前，先用第 6 节 SQL 核对角色模板与授权是否一致，避免把写失败误判成设计缺失。

### 判据落地 SQL（只读，prod 可执行）

```sql
-- 1) 每个权限前缀：码数 / admin 码数 / 被角色授权数
SELECT split_part(p.code, ':', 1) AS module,
       count(*) AS codes,
       count(*) FILTER (WHERE p.code LIKE '%:admin') AS admin_codes,
       count(DISTINCT rp.permission_id) AS granted_codes
FROM public.core_permissions p
LEFT JOIN public.core_role_permissions rp ON rp.permission_id = p.id
GROUP BY 1 ORDER BY 1;

-- 2) 零授权 admin 码
SELECT p.code
FROM public.core_permissions p
LEFT JOIN public.core_role_permissions rp ON rp.permission_id = p.id
WHERE p.code LIKE '%:admin' AND rp.permission_id IS NULL
ORDER BY p.code;

-- 3) 菜单是否引用 admin 码（有依赖即不能空着）
SELECT code, permissions
FROM public.core_menus
WHERE permissions::text LIKE '%:admin%';
```

---

## 6. 附：本轮涉及的关键文件

| 文件 | 作用 |
|---|---|
| `svc/server/src/modules/*_real_module.rs` | BFF 模块门（生效入口） |
| `svc/*/src/main.rs` / `routes.rs` | 独立服务模块门（当前非外部路径） |
| `lib/shared-auth/src/middleware/permission.rs` | `require_permission` / `require_module_access` 实现 |
| `lib/shared-auth/src/auth.rs:49-84` | 超管短路 |
| `svc/unified-core/src/modules/iam/role.rs:189-196,426-434` | 角色授权静默写失败 |
| `database/migrations/20260724000004_seed_module_permissions.sql` | 仅有 `finance:read`，无 `finance:admin` |
| `database/init/03_init_permissions.sql:174` | `finance:admin` 只存在于装机脚本 |
