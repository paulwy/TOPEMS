-- 仪器维护记录的外键原先指向已废弃的 lims.instruments（全库无数据、无任何写入方），
-- 而仪器主数据实际存放在 lims.qa_lab_instruments（/api/lims/instruments 读写的就是它）。
-- 结果是"新建维护记录"只要填任何真实仪器都会触发
--   violates foreign key constraint "maintenance_records_instrument_id_fkey"
-- 永久 500。此处把外键改挂到真实主表。

ALTER TABLE lims.maintenance_records
    DROP CONSTRAINT IF EXISTS maintenance_records_instrument_id_fkey;

ALTER TABLE lims.maintenance_records
    ADD CONSTRAINT maintenance_records_instrument_id_fkey
    FOREIGN KEY (instrument_id) REFERENCES lims.qa_lab_instruments(id) ON DELETE CASCADE;
