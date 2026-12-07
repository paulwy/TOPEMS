# 闲置能力清单（v95，主池 P1 共 92 条）

这些端点是「后端已实现、前端无调用」的写端点，**不是缺口**（反向核对为 0）。收口只有两条路：
前端接线，或业务确认后下线。本清单给业务拍板用，不代表可以删除。

生成方式：`python3 scripts/rebuild-to-bind-pool.py --tag v95` 后的 `artifacts/audit/orphan-review/v95-rebuild-master.csv` 中 `priority=P1` 行。
分类依据是路径语义，D/E 两类的取舍需要业务判断。

## A 网关兼容（4 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| unified-core | DELETE | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | PATCH | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | POST | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | PUT | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |

## B 内部/服务间（5 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| lims | POST | `/api/lims/api/internal/lims/samples/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| lims | POST | `/api/lims/api/internal/lims/tasks/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| qms | POST | `/api/qms/api/internal/qms/actions/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| qms | POST | `/api/qms/api/internal/qms/inspections/{inspection_no}/result` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| unified-core | POST | `/internal/usage/collect` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |

## C 平台运营（10 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| unified-core | POST | `/api/core/business-tools/permissions/batch` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/api/core/business-tools/permissions/bulk` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/api/core/business-tools/permissions/import` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/login-log/logs` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/login-log/logs/batch-delete` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/onboard` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/tenants/{tenant_id}/modules/{module_code}/activate` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/tenants/{tenant_id}/modules/{module_code}/deactivate` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | PUT | `/api/core/business-tools/audit-logs/retention/policy` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | PUT | `/api/core/business-tools/permissions/{tenant_id}/{user_id}` | 平台管理 UI 未接：待接线，或业务确认后下线 |

## D 通讯录批量能力（18 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| erp | DELETE | `/erp/addressbook/contacts/{id}/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | DELETE | `/erp/addressbook/groups/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/batch/groups` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/batch/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/contacts/{id}/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/export/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/favorites` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/favorites/sort` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/move` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/sort-batch` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/contacts/batch` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/copy` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/import/validate` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/tags/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | PUT | `/erp/addressbook/groups/{id}/sort` | 前端仅用单项接口：待接线，或确认不需要批量操作 |

## E 业务功能未接（55 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| ai | DELETE | `/dsh/copilot/admin/faqs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| analytics | POST | `/drilldown/drill-down` | 待前端接线；若产品无此计划则业务确认后下线 |
| communication | POST | `/im/locations/message` | 待前端接线；若产品无此计划则业务确认后下线 |
| communication | POST | `/notification/notifications/{id}/unarchive` | 待前端接线；若产品无此计划则业务确认后下线 |
| crm | DELETE | `/customers/{id}/profile/tags` | 待前端接线；若产品无此计划则业务确认后下线 |
| crm | POST | `/customers/{id}/profile/tags` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | DELETE | `/erp/system/company-settings/{key}` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/confirm` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/dispute` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | PUT | `/erp/system/company-settings` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | PUT | `/erp/system/company-settings/{key}` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/approve` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/cash-flow/generate` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/lock` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/reject` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/submit-approval` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/unlock` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | DELETE | `/maps/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | POST | `/locations/create` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | POST | `/maps/create` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | PUT | `/maps/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| hrm | POST | `/payroll-details` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/connections/{id}/company-mappings` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/connections/{id}/mappings/{entity}/batch` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/sync/{entity}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/toggle` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/barcodes/{id}/print` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/lims/calibration-records` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/rfid-tags/{tag_id}/assign/{sample_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| master-data | POST | `/api/master-data/metadata` | 待前端接线；若产品无此计划则业务确认后下线 |
| mes | PUT | `/api/mes/orders/{id}/resume` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | DELETE | `/api/mobile/mobile-tasks/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | DELETE | `/approvals/delegations/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | POST | `/offline/sync` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-plans/{id}/schedule` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-plans/{plan_id}/tasks` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-tasks/{task_id}/findings` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | DELETE | `/patents/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | DELETE | `/research-costs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | PUT | `/patents/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | PUT | `/research-costs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | DELETE | `/mrp/suggestions/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | POST | `/dashboard/replenishment-snapshots` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | PUT | `/mrp/suggestions/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/instances/{id}/approve` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/instances/{id}/reject` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/monitor/instances/{id}/complete` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/workflows/{id}/publish` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/workflows/{id}/unpublish` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | PUT | `/iam/users/{user_id}/company-scopes` | 待前端接线；若产品无此计划则业务确认后下线 |
| wms | POST | `/api/wms/stock-takes/{id}/cancel` | 待前端接线；若产品无此计划则业务确认后下线 |

