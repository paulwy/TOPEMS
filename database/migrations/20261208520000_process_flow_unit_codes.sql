-- 第 14 批：工艺流程（mes.process_flows）产能单位码值入约束
--
-- 背景：mes.process_flows.unit 原为自由文本，前端下拉曾把「件/小时」这类中文译名
-- 当值提交。本批前端改码值、后端 normalize_process_flow_unit 校验，本迁移补库内
-- CHECK（NOT VALID，不校验存量行；该表当前 0 行）。
--
-- unit : pcs_per_hour / units_per_hour / sets_per_hour（均表示「…/小时」产能）

DO $$
BEGIN
    IF to_regclass('mes.process_flows') IS NULL THEN
        RAISE NOTICE 'skip ck_process_flows_unit_codes: table mes.process_flows 不存在';
        RETURN;
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'mes.process_flows'::regclass
          AND conname = 'ck_process_flows_unit_codes'
    ) THEN
        ALTER TABLE mes.process_flows
            ADD CONSTRAINT ck_process_flows_unit_codes
            CHECK (
                unit IS NULL
                OR unit IN ('pcs_per_hour','units_per_hour','sets_per_hour')
            )
            NOT VALID;
    END IF;
END $$;
