-- 20261205010000: hrm.contracts 合同类型 CHECK 约束收敛到标准枚举（与 shared/enums.rs CONTRACT_TYPES 对齐）
--
-- 背景：contract_type 列此前仅应用层判空，DB 层无 CHECK；非法自由文本可直接落库。
-- 标准值集（kebab-case）：labor / probation / part-time / project / consulting。
-- 幂等：pg_constraint 存在性守卫；ADD ... NOT VALID 只拿 ACCESS EXCLUSIVE 一瞬，
--       VALIDATE 以 SHARE UPDATE EXCLUSIVE 扫存量（演练镜像整表 0 行，校验必过）。
-- 不删除数据、不改列类型；历史归档行若含旧值，NOT VALID 阶段不回填拦截，待按租户核对后再收紧。

DO $$
BEGIN
    IF to_regclass('hrm.contracts') IS NULL THEN
        RAISE NOTICE 'skip hrm.contracts: 表不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'hrm.contracts'::regclass
          AND conname = 'ck_hrm_contracts_type_standard'
    ) THEN
        RETURN;
    END IF;

    ALTER TABLE hrm.contracts
        ADD CONSTRAINT ck_hrm_contracts_type_standard
        CHECK (contract_type IS NULL OR contract_type IN (
            'labor', 'probation', 'part-time', 'project', 'consulting'
        )) NOT VALID;

    ALTER TABLE hrm.contracts VALIDATE CONSTRAINT ck_hrm_contracts_type_standard;
END $$;
