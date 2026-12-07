# to_bind P1 待决清单（v76 池，88 条）

> 来源：`scripts/rebuild-to-bind-pool.py --tag v76`（后端 5787 条路由 × 前端 7078 条 api 调用，未定位 0）。
> 口径：P1 = 写端点（非 GET，函数体命中写标记）+ 前端 api 层无任何调用。**已排除**扫描盲区（API 工厂、泛型包装、blob 下载、流式 fetch、子客户端 baseURL 前缀）与「未定位」的 183 条 Router 相对路径——见 `fe-bind-pool-to-bind-332.md` 口径 ⑬–⑯。
> 结论：这 88 条前端确实没有调用（测试文件里的 mock 断言已不计入，见口径 ⑱）。剩下的问题不是「扫描器能不能看见」，而是「这个功能要不要做」。

## 建议类型

| 类型 | 含义 |
|---|---|
| A 补前端 | 后端能力完整、前端页面/封装没做，属功能缺口 |
| B 契约对齐 | 前端有等价调用但路径/方法不同（双实现或改过名），应先统一再判断 |
| C 后端下线 | 能力已被别的端点覆盖、或纯内部/运维用，前端不该绑 |
| D 待业务 | 需要产品/业务确认是否建设，判断依据不在代码里 |

## 汇总

| svc | 条数 | 主导建议 |
|---|---|---|
| erp | 23 | A（通讯录分组/收藏/标签未建设）+ D |
| unified-core | 25 | B/A 混合（flow 域路径族不一致）+ D（tenant、business-tools）+ C（`iam/auth/verify` 四方法） |
| finance | 6 | A（报表审批/锁定流未做前端） |
| rd | 4 | A（专利/研发费用只有列表详情） |
| gis | 4 | B（前端 `/factory-maps`，后端 `/maps`） |
| scm | 4 | A/B（MRP 建议缺改删、配额缺自动均衡） |
| qms | 5 | B（审计任务/发现走了另一套路径） |
| mobile | 3 | B/C（`/offline/sync` 双实现、双路径删除） |
| lims | 5 | A（打印/绑码/校准记录） |
| crm | 2 | A（客户档案标签增删） |
| communication | 2 | A（通知单条取消归档、IM 位置消息） |
| ai | 1 | A（FAQ 删除，前端只有列表） |
| mes | 1 | B（`/orders/{id}/resume` vs 前端 `/work-orders/{id}/resume`） |
| wms | 1 | A（盘点单取消） |
| hrm | 1 | A（薪酬明细创建） |

## 逐服务说明

### erp（23）

- **addressbook 18 条**：`groups`（create/move/copy/sort/sort-batch/contacts 增删/批量）、`favorites`（add/sort）、`tags`（create/contacts/add_contact_tags/clear_contact_tags/batch_tags/batch_groups）、`import/validate`、`export/contacts`。前端 `apps/web/src/api/erp/addressbook.ts` 只有 `/addressbook/export`（同步导出）和 `/addressbook/batch/delete`，`writeOps2.ts` 只有 `import/execute`。**通讯录的分组、收藏、标签、批量打标、导入预校验、异步导出任务整体未实现**。→ 要么建设通讯录模块（A），要么这 18 条按「预留能力」下线或标 deprecated（C/D）。
- **company-settings 3 条**：PUT `/system/company-settings/{key}`、PUT `/system/company-settings`（批量）、DELETE `/{key}`。前端只有 GET。→ A（公司配置页应可编辑），若产品定「只读」则 C。
- **consolidation 2 条**：`internal-transactions/{id}/confirm`、`/dispute`。前端只有列表与详情 GET，内部往来对账缺确认/争议动作。→ A。

### unified-core（25）

- **tenant 4 条**：`POST /tenant/onboard`、`tenants/{id}/modules/{code}/activate|deactivate`。前端租户管理页未接。→ D（多租户上线节奏由产品定）。
- **`POST /internal/usage/collect`**：内部用量采集。→ C（或进非前端豁免）。
- **`PUT /iam/users/{id}/company-scopes`**：前端只有 GET company-scopes。→ A。
- **`POST /login-log/logs`、`POST /login-log/logs/batch-delete`**：登录日志由后端登录流程写入，前端有列表 GET 但无写入口。→ C（写入归后端）+ A（批量删除要管理页入口）。
- **automation 5 条**：`variables/{key}` PUT/DELETE、`designer/canvas/{id}` PUT、`canvas/{id}/validate`、`canvas/{id}/sync-to-rule`。前端只有 `/automation/rules` 读。→ D（画布设计器未建设）。
- **flow 5 条**：`monitor/instances/{id}/complete`（前端有 `force-complete`）、`instances/{id}/approve|reject`（前端审批走 `approvals/{id}/approve` 另一族）、`workflows/{id}/publish|unpublish`（前端只有 deploy/activate/deactivate）。→ B（先对齐路径族，再判断是否补动作）。
- **business-tools 4 条**：`permissions/bulk`、`permissions/import`、`permissions/batch`、`audit-logs/retention/policy` PUT。→ D。
- **`iam/auth/verify` 的 PUT/PATCH/DELETE/POST 4 条**：同一个 handler（`verify_token_*`）挂了四种写方法，verify 只该走 GET/POST，其余是路由兜底挂载。→ C（清理，不是业务缺口）。此前被 `apps/web/src/api/__tests__` 的 mock 断言盖住，排除测试文件后才露出来。

### finance（6）

`POST /reports/cash-flow/generate`、`/reports/submit-approval`、`/reports/approve`、`/reports/reject`、`/reports/lock`、`/reports/unlock`。前端 `api/finance/report.ts` 只做生成与导出，**报表审批与锁定流程（提交→审批→锁定）没有前端入口**。→ A（财务合规链路的必要环节）。

### rd（4）

`PUT|DELETE /patents/{id}`、`PUT|DELETE /research-costs/{id}`。前端只有 `/patents`、`/research-costs` 的列表与详情 GET。→ A（专利与研发费用维护）。

### gis（4）

`POST /locations/create`、`POST /maps/create`、`PUT|DELETE /maps/{id}`。前端 `api/gis/map.ts` 用的是 `/factory-maps`（REST 风格：GET/POST/PUT/DELETE）。→ B（后端 `/maps` 与前端 `/factory-maps` 是两套命名；`/create` 后缀也不符合 REST）。

### scm（4）

- `PUT|DELETE /mrp/suggestions/{id}`：前端有 POST 创建、confirm/reject/to-requisition，缺改与删。→ A。
- `POST /supplier-quota/materials/{code}/auto-balance`：前端只有单条配额 PUT。→ A。
- `POST /dashboard/replenishment-snapshots`：前端无。→ D（补货看板快照是否由前端生成，需产品确认；也可能该由定时任务生成 → C）。

### qms（5）

- `POST /audit-plans/{id}/schedule`：前端只有 start/complete。→ A。
- `POST /audit-plans/{plan_id}/tasks`：前端用 `POST /audit-tasks` 创建。→ B。
- `POST /audit-tasks/{task_id}/findings`：前端用 `POST /audit-findings`（独立资源）创建。→ B。
- `POST /api/qms/api/internal/qms/actions/integration`、`POST /api/qms/api/internal/qms/inspections/{inspection_no}/result`：**内部服务间集成端点**（路径自带双前缀 `/api/qms/api/internal`），前端不该直连。→ C，补进非前端豁免清单。

### mobile（3）

- `POST /offline/sync`（`sync_offline_data`）与前端在用的 `POST /offline/sync-data`（`sync_data`）是两个 handler 并存。→ C（留一个）。
- `DELETE /api/mobile/mobile-tasks/{id}` 与 `DELETE /task/{id}` 同 handler `delete_task`，双路径但非后缀关系（未被别名规则吸收）。→ C（保留一条）。
- `DELETE /approvals/delegations/{id}`：前端只实现 GET/POST。→ A。

### lims（5）/ hrm（1）

`POST /barcodes/{id}/print`（前端只有集合版 `/barcodes/print`）、`POST /rfid-tags/{tag_id}/assign/{sample_id}`（前端 `/rfid-tags/assign` 走请求体）、`POST /lims/calibration-records`（无创建）、`POST /payroll-details`（报表页只弱引用 id）。→ A/B 混合，前三者优先对齐打印与绑码的路径语义。另有 `POST /api/lims/api/internal/lims/samples/integration`、`POST /api/lims/api/internal/lims/tasks/integration` 两条内部集成端点，同样归 C（豁免清单）。

### 其余

- **crm 2**：`POST|DELETE /customers/{id}/profile/tags`，前端客户档案无标签增删。→ A。
- **communication 2**：`POST /notification/notifications/{id}/unarchive`（前端只有 `bulk-unarchive`）、`POST /im/locations/message`（IM 未做位置消息）。→ A。
- **ai 1**：`DELETE /dsh/copilot/admin/faqs/{id}`，前端只有 FAQ 列表 GET。→ A。
- **mes 1**：`PUT /api/mes/orders/{id}/resume`，前端调的是 `/work-orders/{id}/resume`。→ B。
- **wms 1**：`POST /stock-takes/{id}/cancel`，前端有 CRUD 与 items，缺取消。→ A。

## 下一步怎么用这张表

1. **B 类（路径族不一致，约 9 条）**：先和后端确认哪个是准的，统一后池会自动收敛，不用产品决策。
2. **C 类（双实现/内部用/多方法兜底，约 10 条）**：可以直接下线或进非前端豁免清单。
3. **A 类（功能缺口，约 50 条）**：按业务优先级排期补前端，这是真正的「存量债」主体。
4. **D 类（约 14 条）**：需要产品确认，确认后转 A 或 C。
