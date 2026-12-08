-- 样品状态收口：只允许后端 LabSampleStatus 的 8 个码值。
--
-- 背景：前端曾把「待登记/待接收/已接收/待确认/已确认/检测中/已完成」等中文标签
-- 直接当 value 提交，与 svc/lims/src/modules/sample_status.rs 里
-- received→registered→testing→completed→stored→retrieved→disposed→destroyed
-- 的生命周期词表并行，一行两套语义。前端已改为只发码值（#本轮 PR）。
--
-- 生产 public.qa_lab_samples 实测 0 行，因此这里只加约束、不做数据回填；
-- 其它环境若存有中文旧值，本迁移会因 CHECK 失败而显式报错，需先人工归一。

ALTER TABLE public.qa_lab_samples
  ADD CONSTRAINT qa_lab_samples_status_check
  CHECK (
    status IS NULL
    OR status IN ('received','registered','testing','completed','stored','retrieved','disposed','destroyed')
  );
