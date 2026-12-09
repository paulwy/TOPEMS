# 权限码使用面分级（B4）

> 状态：BI 权限码补种已入库（迁移 + manifest + checksums），但**未在生产验证**。待非超管 `bi_manager` 账号重新登录、确认 `/bi/drilldown` 执行按钮出现后，才算真正闭环。
>
> 自动生成：`python3 scripts/audit-permission-usage.py --write-report`（2026-12-09）
> 口径：BE = 字面量实参 + `&XxxPermission::Y` 枚举（经 to_shared 还原成码）；菜单 = core_menus.permissions->>permission；
> FE = apps/web/src 字符串字面量（排除 config/permissions.ts 常量表，含注释噪声）。

## 结论

库内 1628 条权限码，按"谁在用"只有三类值得动作：

| 分类 | 条数 | 怎么处理 |
| --- | ---: | --- |
| `be` 后端强制点 | 129 | 正常，是鉴权真源 |
| `menu_only` 仅菜单 | 332 | 正常，别删（删了菜单就藏了） |
| `module_config` 仅模块配置 | 69 | 合规：module-configs 是能力声明，不是运行时判断 |
| `fe_only` 页面运行时 | 6 | 前后端粒度不一致：前端按资源细码藏按钮，后端只校验模块粗码。要么统一到粗码，要么后端补细码校验（需拍板） |
| `unused` 零引用 | 1092 | 退役候选，删前确认没有动态拼接 |

## fe_only（前后端粒度不一致）

这些码被前端页面用来判断"要不要显示"，但后端对应端点校验的是**模块级粗码**
（如 `mes:write`），不认资源级细码。后果是双向的：

- 只有 `mes:write` 的账号：后端放行，但界面按细码把按钮藏了 → 功能不可达
- 只有 `mes:equipment:create` 的账号：界面显示按钮，后端 403 → 点了报错

这不是补一行 `require_permission` 就能修的：后端 MES/WMS/SCM 全域只有
`read/write/admin/approve` 四档，前端却按 342 个资源动作细码渲染。
要么后端下沉到资源级（改动面大），要么前端统一用模块级码（损失按钮级控制），
中间态也可以只对高风险资源（合同、盘点、工单）补细码校验。属架构拍板项。

- `erp:consolidation-ledger:approve` — apps/web/src/components/finance/InternalTransactionsPage.tsx
- `erp:consolidation-ledger:write` — apps/web/src/components/finance/InternalTransactionsPage.tsx
- `erp:system_settings:update` — apps/web/src/components/erp/ErpCompanySettingsPage.tsx
- `mobile:approval:write` — apps/web/src/components/mobile/MobileDelegationPage.tsx
- `scm:dashboard:write` — apps/web/src/components/scm/DashboardPage.tsx
- `scm:write` — apps/web/src/components/scm/ScmSupplierQuotePage.tsx, apps/web/src/components/scm/ScmPurchaseContractPage.tsx, apps/web/src/components/scm/ScmPurchaseInquiryPage.tsx

## unused（退役候选，前 60 条）

- `admin:bank:read`
- `admin:dashboard:write`
- `admin:iam:read`
- `ai:delete`
- `ai:write`
- `analytics:admin`
- `aps:capacity:create`
- `aps:capacity:delete`
- `aps:capacity:update`
- `aps:forecast:create`
- `aps:forecast:delete`
- `aps:forecast:update`
- `aps:material_plan:create`
- `aps:material_plan:delete`
- `aps:material_plan:update`
- `aps:production_plan:create`
- `aps:production_plan:delete`
- `aps:production_plan:update`
- `aps:schedule:create`
- `aps:schedule:delete`
- `aps:schedule:update`
- `bi:comparison:write`
- `bi:dashboard:write`
- `bi:data_source:create`
- `bi:data_source:delete`
- `bi:data_source:update`
- `bi:data_source:write`
- `bi:dataset:write`
- `bi:drilldown:write`
- `bi:multidim:read`
- `bi:multidim:write`
- `bi:permission_rule:read`
- `bi:permission_rule:write`
- `bi:prediction:read`
- `bi:prediction:write`
- `bi:report:create`
- `bi:report:delete`
- `bi:report:update`
- `bi:sync_record:read`
- `bi:sync_record:write`
- `bi:visualization:write`
- `bi:widget:read`
- `bi:widget:write`
- `crm:billing:create`
- `crm:billing:delete`
- `crm:billing:update`
- `crm:contact:create`
- `crm:contact:delete`
- `crm:contact:update`
- `crm:customer:delete`
- `crm:customer_scoring:create`
- `crm:customer_scoring:delete`
- `crm:customer_scoring:update`
- `crm:customer_segmentation:create`
- `crm:customer_segmentation:delete`
- `crm:customer_segmentation:update`
- `crm:dashboard:write`
- `crm:delete`
- `crm:forecast:create`
- `crm:interaction:create`
- … 其余 1032 条见 `--json`

## 复跑

```bash
python3 scripts/audit-permission-usage.py --write-report
python3 scripts/audit-permission-usage.py --json > /tmp/perm-usage.json
```
# permission-code-usage-2026-12-09 补充章节

> 追加在脚本自动生成的正文之后。正文用 `--write-report` 出，这一节是人写的复核与对比。

## 本轮补充（2026-12-09，生产库实测）

### 库与口径

- 库：`topems_prod`（418 MB / 1628 条）
- 线上服务确认：`~/Library/LaunchAgents/com.topems.server.plist`，`PROFILE=production`；活进程的 `DATABASE_URL` 指向 `topems_prod`
- 同机另一个库 `topems`（87 MB / 362 条）没有线上消费者，不作为口径

### 与 11-30 的对比

| 分类 | 11-30 | 12-09 | 差 |
| --- | ---: | ---: | ---: |
| `be` 后端强制点 | 124 | 129 | +5 |
| `menu_only` 仅菜单 | 319 | 332 | +13 |
| `module_config` 仅模块配置 | 70 | 69 | -1 |
| `fe_only` 页面运行时 | 8 | 6 | -2 |
| `unused` 零引用 | 653 | 1092 | +439 |
| 合计 | 1174 | 1628 | +454 |

增量主要在 `unused`：两个月里权限字典净增 454 条，多数新增码还没接线。这不等于使用面退化，但意味着"待接线积压"在扩大。`fe_only` 从 8 降到 6，具体哪两条转出、转到哪一类，用 `--json` 逐条对，不在本文猜。

### 字典漏种：`analytics:viz`

这一条不属于 `fe_only`，因为码本身不在库里。

- 前端：`apps/web/src/components/bi/DrilldownPathPage.tsx:62` 调 `checkPermission('analytics:viz:write')`
- 后端：`svc/analytics/src/modules/bi/visualization.rs` 与 `data_drilldown.rs` 以 `security(("BearerAuth" = ["analytics:viz:read|write"]))` 声明，全仓 `read` 9 处、`write` 15 处
- 库内：`analytics:viz:*` 两条都不存在，`analytics:%` 只有 `analytics:admin`；`database/` 下没有任何播种
- 佐证：`docs/quality/permission-codes-snapshot-20261120.json` 早就登记了这两条，属"快照认了、字典漏种"

影响面要说准：那些 `security(...)` 只是 OpenAPI 注解，`svc/analytics` 内没有 `check_permission` 运行时校验（唯一一处是 `row_level_permission` 的 501 占位），所以接口不会因为缺码返回 403。真正的损失是两处——前端入口恒隐藏（下钻页只剩"仅可查看路径"），以及 swagger 声明了一个字典里不存在的 scope。

处理：`database/migrations/20261209120000_analytics_viz_scope_permissions.sql` 补 `analytics:viz:read` / `analytics:viz:write` 两条，授 `bi_manager` / `tenant_admin` / `admin`。

### 口径说明

`scripts/audit-permission-usage.py` 没有基线比对逻辑（`grep baseline` 无命中），本文即人读基线。要看漂移只能拿本文件对比，或用 `--json` 做结构化 diff；别指望脚本自己报警。
