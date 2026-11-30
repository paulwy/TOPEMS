# 权限码使用面分级（B4）

> 自动生成：`python3 scripts/audit-permission-usage.py --write-report`（2026-11-30）
> 口径：BE = 字面量实参 + `&XxxPermission::Y` 枚举（经 to_shared 还原成码）；菜单 = core_menus.permissions->>permission；
> FE = apps/web/src 字符串字面量（排除 config/permissions.ts 常量表，含注释噪声）。

## 结论

库内 1174 条权限码，按"谁在用"只有三类值得动作：

| 分类 | 条数 | 怎么处理 |
| --- | ---: | --- |
| `be` 后端强制点 | 124 | 正常，是鉴权真源 |
| `menu_only` 仅菜单 | 319 | 正常，别删（删了菜单就藏了） |
| `module_config` 仅模块配置 | 70 | 合规：module-configs 是能力声明，不是运行时判断 |
| `fe_only` 页面运行时 | 8 | 前后端粒度不一致：前端按资源细码藏按钮，后端只校验模块粗码。要么统一到粗码，要么后端补细码校验（需拍板） |
| `unused` 零引用 | 653 | 退役候选，删前确认没有动态拼接 |

## fe_only（前后端粒度不一致）

这些码被前端页面用来判断"要不要显示"，但后端对应端点校验的是**模块级粗码**
（如 `mes:write`），不认资源级细码。后果是双向的：

- 只有 `mes:write` 的账号：后端放行，但界面按细码把按钮藏了 → 功能不可达
- 只有 `mes:equipment:create` 的账号：界面显示按钮，后端 403 → 点了报错

这不是补一行 `require_permission` 就能修的：后端 MES/WMS/SCM 全域只有
`read/write/admin/approve` 四档，前端却按 342 个资源动作细码渲染。
要么后端下沉到资源级（改动面大），要么前端统一用模块级码（损失按钮级控制），
中间态也可以只对高风险资源（合同、盘点、工单）补细码校验。属架构拍板项。

- `mes:equipment:create` — apps/web/src/components/mes/EquipmentManagementPage.tsx
- `mes:equipment:delete` — apps/web/src/components/mes/EquipmentManagementPage.tsx
- `mes:equipment:update` — apps/web/src/components/mes/EquipmentManagementPage.tsx
- `mes:work_order:write` — apps/web/src/components/mes/MesWorkOrderPage.tsx
- `scm:contract:create` — apps/web/src/components/scm/ScmPurchaseContractPage.tsx
- `scm:contract:delete` — apps/web/src/components/scm/ScmPurchaseContractPage.tsx
- `scm:contract:update` — apps/web/src/components/scm/ScmPurchaseContractPage.tsx
- `wms:stocktake:write` — apps/web/src/components/wms/StockTakePage.tsx

## unused（退役候选，前 60 条）

- `admin:dashboard:write`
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
- `bi:drilldown:read`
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
- `crm:interaction:create`
- `crm:interaction:delete`
- `crm:interaction:update`
- … 其余 593 条见 `--json`

## 复跑

```bash
python3 scripts/audit-permission-usage.py --write-report
python3 scripts/audit-permission-usage.py --json > /tmp/perm-usage.json
```
