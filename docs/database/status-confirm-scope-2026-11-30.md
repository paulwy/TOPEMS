# 剩余列按「谁看得见」分层（2026-11-30）

第六轮之后有 56 列找不到任何词表参照。它们值都来自接口入参，所以不是「值不知道」，而是「该允许哪些值」没人定义过。

其中 14 列后来已经被冻结候选/候选迁移定掉了（见末节），这里只谈剩下 42 列。

但还有另一半问题没问：**这一列的值有谁在看**。没人读的列，DB 层加 `CHECK` 只是把没人校验的东西换个地方锁死；该治的是接口入参。

## 一、逻辑依赖（logic_read）：2 列

代码里确实拿这个值和常量做过比较。值不对会直接导致分支走错。

| 列 | 读取处用到的值 | 依据 |
| --- | --- | --- |
| `wms.inbound_order_items.quality_status` | `qualified` | 代码里按值做了比较：qualified |
| `gis.devices.status` | `active` | 代码里按值做了比较：active |

## 二、用户可见（user_visible）：0 列

页面真的渲染了这一列。这类必须由业务定义词表——用户会直接看到错值。

本轮无此类列。

## 三、页面待定（page_pending）：10 列

表有页面，但这一列没在页面上出现。它不是「内部字段」，也不是「已经展示」。这属于产品要回答的问题：这个状态要不要给用户看。

- 要展示 → 按业务词表定义，再补 UI
- 不展示 → 降级成内部字段，按下节处理

| 列 | 页面 | 建议 |
| --- | --- | --- |
| `bi.analytics_datasets.status` | `apps/web/src/components/bi/DatasetPage.tsx` | 产品确认是否展示 |
| `core.knowledge_bases.status` | `apps/web/src/components/ai/AiKnowledgeBasePage.tsx` | 产品确认是否展示 |
| `hrm.employees.marital_status` | `apps/web/src/components/hrm/HrmEmployeeRedesignPage.tsx` | 产品确认是否展示 |
| `lims.qa_lab_reagents.status` | `apps/web/src/components/lims/ReagentPage.tsx` | 产品确认是否展示 |
| `lims.qa_lims_audit_logs.status` | `apps/web/src/components/admin/AuditLogPage.tsx` | 产品确认是否展示 |
| `lims.qa_lims_method_categories.status` | `apps/web/src/components/lims/MethodCategoryPage.tsx` | 产品确认是否展示 |
| `lims.qa_lims_test_methods.status` | `apps/web/src/components/lims/LimsTestMethodPage.tsx` | 产品确认是否展示 |
| `lims.samples.status` | `apps/web/src/components/lims/LimsSampleDetailPage.tsx` | 产品确认是否展示 |
| `plugin_finance.accounting_subjects.status` | `apps/web/src/schemas/finance/accountingSubject.ts` | 产品确认是否展示 |
| `wms.inbound_orders.inspection_status` | `apps/web/src/components/wms/InboundOrderPage.tsx` | 产品确认是否展示 |

## 四、纯内部（internal）：30 列

既没有被代码读取比较，也没有出现在任何页面。只有写入、没有读取。

**这 30 列不需要业务从零给词表**。正确的治理位置是接口入参校验：在写这一列的那个 handler 里限定允许值，而不是在 DB 加 `CHECK`。DB 层加约束只能拦住「代码写了错值」，拦不住「调用方传了错值」——而后者才是真实风险，因为这一列没有别的消费者会暴露问题。

| 列 | 归属服务 |
| --- | --- |
| `bi.analytics_comparison_results.status` | `analytics` |
| `communication.notification_channels.status` | `master-data` |
| `ehs.qa_ehs_disease_cases.compensation_status` | `ehs` |
| `gis.business_locations.status` | `gis` |
| `gis.device_locations.status` | `gis` |
| `gis.geodata.status` | `gis` |
| `gis.geofences.status` | `gis` |
| `gis.maps.status` | `gis` |
| `gis.pipelines.status` | `gis` |
| `gis.warehouse_locations.status` | `gis` |
| `lims.inspection_processes.status` | `lims` |
| `lims.lims_inspection_records.status` | `lims` |
| `lims.qa_lab_inspection_reports.status` | `—` |
| `lims.qa_lims_collection_tasks.status` | `lims` |
| `lims.qa_lims_instrument_data.status` | `lims` |
| `lims.qa_lims_method_validations.status` | `—` |
| `lims.qa_lims_parse_rules.status` | `lims` |
| `lims.qa_lims_pt_corrective_actions.status` | `lims` |
| `lims.qa_lims_pt_samples.sample_status` | `lims` |
| `lims.qa_lims_sample_barcodes.status` | `lims` |
| `lims.qa_lims_sync_records.status` | `lims` |
| `lims.qa_lims_uncertainty_projects.status` | `lims` |
| `mobile.offline_operations.sync_status` | `mobile` |
| `pm.contract_milestones.payment_status` | `pm` |
| `public.approval_records.new_status` | `unified-core` |
| `public.approval_records.previous_status` | `unified-core` |
| `qms.qa_fmea_items.action_status` | `qms` |
| `rs.project_milestones.acceptance_status` | `rd` |
| `unified_core.inter_module_sync.status` | `wms` |
| `wms.inbound_order_items.inspection_status` | `wms` |

## 五、已定，不再询问（14 列）

这几列在本轮分层之后又被冻结候选与候选迁移处理过。列在这里是为了让这份文档与`status-frozen-candidates` / `status-check-candidates` 对得上——同一列不该在两份清单里给出相反的结论。

| 列 | 归入 | 说明 |
| --- | --- | --- |
| `ai.document_chunks.embedding_status` | transient | 不是终点态，加 `CHECK` 会锁死流转，待补流转代码 |
| `bi.analytics_sync_records.status` | transient | 不是终点态，加 `CHECK` 会锁死流转，待补流转代码 |
| `communication.core_notification_deliveries.status` | closure | 生产代码写读闭合，已进候选迁移，不必再问业务值集 |
| `finance.core_finance_payment_items.write_off_status` | transient | 不是终点态，加 `CHECK` 会锁死流转，待补流转代码 |
| `gis.factory_maps.status` | terminal | 已冻结并应用（`20261202000015`），状态集不可再增 |
| `gis.spatial_analysis.status` | misdefault | 默认值本身是错的（默认已完成），待改起点值 |
| `lims.inspection_records.status` | landed | 已落地 CHECK 约束（空表 NOT VALID + VALIDATE），不再是待签项 |
| `lims.maintenance_records.status` | transient | 不是终点态，加 `CHECK` 会锁死流转，待补流转代码 |
| `mobile.photo_uploads.upload_status` | transient | 不是终点态，加 `CHECK` 会锁死流转，待补流转代码 |
| `rd.test_cases.status` | terminal | 已冻结并应用（`20261202000015`），状态集不可再增 |
| `bi.analytics_datasources.status` | closure | 生产代码写读闭合，已进候选迁移，不必再问业务值集 |
| `hrm.salary_adjustments.approval_status` | landed | 已落地 CHECK 约束（空表 NOT VALID + VALIDATE），不再是待签项 |
| `lims.qa_lab_processes.status` | terminal | 已冻结并应用（`20261202000015`），状态集不可再增 |
| `lims.qa_lims_analytes.status` | terminal | 已冻结并应用（`20261202000015`），状态集不可再增 |

## 口径

56 列 = 已定 14 + 待分层 42（逻辑依赖 2 + 用户可见 0 + 页面待定 10 + 纯内部 30）。

**需要业务给口径的只有 12 列**（逻辑依赖 + 用户可见 + 页面待定），其余编入开发侧的入参校验任务。

## 复跑

```bash
python3 scripts/gen-status-confirm-scope.py --write
python3 scripts/gen-status-confirm-scope.py --check
```
