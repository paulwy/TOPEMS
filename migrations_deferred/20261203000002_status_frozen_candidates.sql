-- 冻结候选（未应用）：代码从不写、DB 有 DEFAULT 的状态列
-- 生成：python3 scripts/gen-status-frozen-candidates.py --write
-- 依据：docs/database/status-undecided-2026-11-30.md（11 列）+ pg_attrdef 实测
--
-- 本文件只含 terminal 列：表里没有任何过程痕迹列，这一列只是「配置是否生效」，
-- 默认值就是终点，加单值约束不会挡住任何本该发生的流转。
-- transient / misdefault 列不在此文件产生语句，见 md 第二节。
--
-- 什么时候用：把本文件挪进 database/migrations/ 并按账本版本号应用。
-- 什么时候别用：业务改口要让它流转，就先补流转代码、反过来删掉这个约束。

-- gis.factory_maps.status  已于 20261202000015 应用单值约束，此处不再重复生成

-- lims.qa_lab_processes.status  已于 20261202000015 应用单值约束，此处不再重复生成

-- lims.qa_lims_analytes.status  已于 20261202000015 应用单值约束，此处不再重复生成

-- rd.test_cases.status  已于 20261202000015 应用单值约束，此处不再重复生成

-- ====================================================================
-- 以下列有 DEFAULT，但表里画了生命周期：默认值只是起点，不能冻结
-- 加了单值约束就再也写不进推进值，等于把「流转没写」固化成契约。
-- 这些列不进本文件，改列在 md 的「必须补流转代码」段。
-- ====================================================================
-- 不冻结  ai.document_chunks.embedding_status  DEFAULT 'pending'  <- 表内存在过程痕迹列 embedding, embedding_model，默认值 'pending' 只是起点
-- 不冻结  bi.analytics_sync_records.status  DEFAULT 'pending'  <- 表内存在过程痕迹列 completed_at, duration_ms, error_message, started_at，默认值 'pending' 只是起点
-- 不冻结  finance.core_finance_payment_items.write_off_status  DEFAULT （无）  <- 表内存在过程痕迹列 write_off_by, write_off_date，且该列无 DEFAULT（连起点都没定义），先补 DEFAULT 再谈流转
-- 默认值错位  gis.spatial_analysis.status  DEFAULT 'completed'  <- 表内存在过程痕迹列 execution_time_ms, result_data, result_geometry，但默认值是完成态 'completed'，默认值设反了
-- 不冻结  lims.maintenance_records.status  DEFAULT 'pending'  <- 表内存在过程痕迹列 actual_end_date, actual_start_date, conclusion, next_maintenance_date…，默认值 'pending' 只是起点
-- 不冻结  mobile.photo_uploads.upload_status  DEFAULT 'uploading'  <- 表内存在过程痕迹列 upload_progress, uploaded_at，默认值 'uploading' 只是起点
-- 不冻结  portal.portal_todos.status  DEFAULT 'pending'  <- 表内存在过程痕迹列 completed_at, due_date，默认值 'pending' 只是起点

-- terminal 列走冻结，无 DEFAULT 的走删列，两类都带断言，不会静默生效；
-- transient / misdefault 列不产生任何语句，见 md 第二节。
