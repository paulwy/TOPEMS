# 状态值域确认单（2026-11-30）

共 19 列需要业务给口径，全部是「勾选 + 填空」，不需要描述业务背景。

为什么只剩这些：其余列要么已经能从代码里推出完整词表（39 列已进候选，只需签字），要么根本没有消费者在读（40 列转开发侧入参校验）。这 19 列是**有人会看到或代码会依赖**的部分。

确认方式：每行打勾，需要填值集的写出全部允许值。填完把这份文档交回，对应列就能生成 `NOT VALID` 约束候选。

---

## BI 分析（3 列）

### 1. 数据同步记录 · 状态

- 数据位置：`bi.analytics_sync_records.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。

代码在判断分支里用了 `running`。业务允许的**完整**状态集是什么？（必须包含 `running`）
答：◇ 允许的全部状态 = ____________________

### 2. 数据集 · 状态

- 数据位置：`bi.analytics_datasets.status`
- 谁在写：svc/analytics/src/modules/bi/dataset.rs:598 `publish_dataset`
- 相关页面：`apps/web/src/components/bi/DatasetPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 3. 数据源 · 状态

- 数据位置：`bi.analytics_datasources.status`
- 谁在写：svc/analytics/src/modules/bi/datasource.rs:925 `test_datasource`
- 相关页面：`apps/web/src/components/__tests__/BIDataSourcePage.test.tsx`（该列目前未在页面渲染）

代码在判断分支里用了 `running`。业务允许的**完整**状态集是什么？（必须包含 `running`）
答：◇ 允许的全部状态 = ____________________

## GIS 空间（1 列）

### 1. 设备 · 状态

- 数据位置：`gis.devices.status`
- 谁在写：svc/gis/src/modules/device.rs:311 `update_device`
- 相关页面：`apps/web/src/components/__tests__/DevicePage.test.tsx`（该列目前未在页面渲染）

代码在判断分支里用了 `active`。业务允许的**完整**状态集是什么？（必须包含 `active`）
答：◇ 允许的全部状态 = ____________________

## 人力（2 列）

### 1. 员工档案 · 婚姻状况

- 数据位置：`hrm.employees.marital_status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/hrm/HrmEmployeeRedesignPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 2. 薪资调整单 · 审批状态

- 数据位置：`hrm.salary_adjustments.approval_status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/hrm/HrmSalaryAdjustmentPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

## 实验室 LIMS（7 列）

### 1. 实验室流程配置 · 状态

- 数据位置：`lims.qa_lab_processes.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/lims/LimsProcessPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 2. 试剂 · 状态

- 数据位置：`lims.qa_lab_reagents.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/lims/ReagentPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 3. 分析物 · 状态

- 数据位置：`lims.qa_lims_analytes.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/lims/AnalytePage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 4. 实验室审计日志 · 状态

- 数据位置：`lims.qa_lims_audit_logs.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/admin/AuditLogPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 5. 检测方法分类 · 状态

- 数据位置：`lims.qa_lims_method_categories.status`
- 谁在写：svc/lims/src/modules/test_method.rs:890 `create_category`
- 相关页面：`apps/web/src/components/lims/MethodCategoryPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 6. 检测方法 · 状态

- 数据位置：`lims.qa_lims_test_methods.status`
- 谁在写：svc/lims/src/modules/test_method.rs:369 `create_method`
- 相关页面：`apps/web/src/components/lims/LimsTestMethodPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 7. 样品 · 状态

- 数据位置：`lims.samples.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/lims/LimsSampleDetailPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

## 仓储 WMS（4 列）

### 1. 入库单明细 · 质量判定

- 数据位置：`wms.inbound_order_items.quality_status`
- 谁在写：svc/wms/src/modules/inbound_order.rs:1090 `update_inbound_order_item`

代码在判断分支里用了 `qualified`。业务允许的**完整**状态集是什么？（必须包含 `qualified`）
答：◇ 允许的全部状态 = ____________________

### 2. 入库单 · 检验状态

- 数据位置：`wms.inbound_orders.inspection_status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/wms/InboundOrderPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 3. 出库单 · 打包状态

- 数据位置：`wms.outbound_orders.packing_status`
- 谁在写：svc/wms/src/modules/outbound_order.rs:1471 `pack_outbound_order`
- 相关页面：`apps/web/src/components/wms/OutboundOrderPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

### 4. 出库单 · 发运状态

- 数据位置：`wms.outbound_orders.shipping_status`
- 谁在写：svc/wms/src/modules/outbound_order.rs:1471 `pack_outbound_order`
- 相关页面：`apps/web/src/components/wms/OutboundOrderPage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

## 财务插件（1 列）

### 1. 会计科目 · 状态

- 数据位置：`plugin_finance.accounting_subjects.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/schemas/finance/accountingSubject.ts`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

## 平台核心（1 列）

### 1. 知识库 · 状态

- 数据位置：`core.knowledge_bases.status`
- 谁在写：**没有找到写这一列的 UPDATE/INSERT 语句**——它目前只在插入时由数据库默认值填充，没有任何代码在推进。这意味着业务定下词表后直接加约束是安全的，不会挡住现有逻辑。
- 相关页面：`apps/web/src/components/ai/AiKnowledgeBasePage.tsx`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

---

## 回收之后

这份表填回来，每列按答案走两条路：

1. 给了完整状态集 → 进 `migrations_deferred/` 生成 `ADD CONSTRAINT ... NOT VALID`，与已有 39 列候选同批签字
2. 答「不展示、归为内部字段」 → 从字典治理里剔除，改为该 handler 的入参校验任务

## 复跑

```bash
python3 scripts/gen-status-business-confirm.py --write
python3 scripts/gen-status-business-confirm.py --check
```
