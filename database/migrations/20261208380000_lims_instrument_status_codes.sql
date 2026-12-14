-- 仪器状态码值化：前端此前把「正常 / 校准中 / 维修中 / 停用」当值提交，
-- status 列无任何约束，后端写死 'normal'（创建）与 'calibrated'（校准动作），
-- 于是同一个状态列混着码值和中文，列表徽章、状态过滤都对不上。
--
-- 现固定词表：
--   normal      正常（创建默认）
--   calibrated  已校准（「校准」动作写入）
--   calibrating 校准中
--   maintenance 维修中
--   disabled    停用
--
-- 现有数据为 0 行（lims.qa_lab_instruments 全新表），无需回填。
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'ck_qa_lab_instruments_status_sc'
  ) THEN
    ALTER TABLE lims.qa_lab_instruments
      ADD CONSTRAINT ck_qa_lab_instruments_status_sc
      CHECK (status IN ('normal', 'calibrated', 'calibrating', 'maintenance', 'disabled'));
  END IF;
END $$;

-- 创建接口写死 'normal'，把列默认值也对齐，避免其它入口插入 NULL 状态
ALTER TABLE lims.qa_lab_instruments
  ALTER COLUMN status SET DEFAULT 'normal';
