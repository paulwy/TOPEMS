-- pm_projects_status_vocabulary：给 pm.projects 建状态词表约束，并把存量状态归一到代码词表
--
-- 背景（本仓三处口径对不上，2026-12-28 实测）：
--   1. 代码：svc/pm/src/models/project.rs 的 ProjectStatus::DB_VALUES =
--      [draft, pending_approval, active, paused, completed, cancelled, rejected]，
--      from_db_str() 对其它值一律返回 None（接口读回状态为空）。
--   2. 20260918000067 / 20260918000068 里的 ck_projects_status_standard 段落字面量是
--      [active, inactive, archived, draft, pending, completed, cancelled]——那是「同 scm 模式」
--      复制过来的通用模板值（不是项目语义）；而且两段都包在
--      `IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname=...)` 里，即「约束已存在才重建」，
--      于是从来没有被建过。
--   3. 实际库（生产 topems_prod 实测）：
--      pm.projects 上没有任何 CHECK 约束（pg_constraint contype='c' 为空集）。
--   后果：种子/接口写入 in_progress、planning 这类「流程图术语」不报错，但读回是空状态；
--   反之代码写入 paused / pending_approval / rejected 也没有任何库侧兜底。
--
-- 本迁移做两件事，且只做这两件：
--   a) 存量状态按确定映射归一（映射表写死在下方，不猜）：
--        inactive    → paused             （停用/暂不推进）
--        archived    → cancelled          （退出/不再维护；completed 只由真实完成流转产生）
--        pending     → pending_approval   （通用模板的「待生效」= 本项目流的「待审批」）
--        in_progress → active             （执行中）
--        planning    → draft              （已立项未开工；代码无 planned，draft 是唯一未开工起点态）
--      前三个来自 067/068 的通用模板值，后两个来自 #2294 之前的老种子（dev/演示库确有残留：
--      2026-12-29 实测本机 dev 库 in_progress 2 行、planning 1 行）。生产当前只有 draft（325 行），
--      五条映射在生产上均为空。
--   b) 建 ck_projects_status_standard 约束，取值集 = 代码 DB_VALUES，先 NOT VALID 再 VALIDATE。
--      归一后仍存在词表外的值就 RAISE EXCEPTION 停住——宁可迁移失败，也不让约束把脏值「截断隐藏」。
--
-- 幂等：UPDATE 带 WHERE 限定（重放不再命中）；DROP CONSTRAINT IF EXISTS 后重建同名约束；
-- 可安全重放。回滚见 database/rollback/20261228230453_pm_projects_status_vocabulary.rollback.sql。

DO $$
DECLARE
    unknown_values text;
BEGIN
    IF to_regclass('pm.projects') IS NULL THEN
        RAISE NOTICE 'skip pm.projects: 表不存在';
        RETURN;
    END IF;

    -- a) 存量归一：只改「旧模板值」与「老种子值」这两类已知残留，不动代码词表内的值
    UPDATE pm.projects SET status = 'paused',           updated_at = NOW() WHERE status = 'inactive';
    UPDATE pm.projects SET status = 'cancelled',        updated_at = NOW() WHERE status = 'archived';
    UPDATE pm.projects SET status = 'pending_approval', updated_at = NOW() WHERE status = 'pending';
    UPDATE pm.projects SET status = 'active',           updated_at = NOW() WHERE status = 'in_progress';
    UPDATE pm.projects SET status = 'draft',            updated_at = NOW() WHERE status = 'planning';

    -- a') 归一后仍越界就停住（NULL 允许，与代码 DEFAULT draft 不冲突）
    SELECT string_agg(DISTINCT status, ', ' ORDER BY status) INTO unknown_values
      FROM pm.projects
     WHERE status IS NOT NULL
       AND status NOT IN ('draft', 'pending_approval', 'active', 'paused', 'completed', 'cancelled', 'rejected');
    IF unknown_values IS NOT NULL THEN
        RAISE EXCEPTION 'pm.projects 存在词表外状态（%），拒绝建约束；先人工定映射再重放本迁移', unknown_values;
    END IF;

    -- b) 约束：取值集与 ProjectStatus::DB_VALUES 逐字一致
    ALTER TABLE pm.projects DROP CONSTRAINT IF EXISTS ck_projects_status_standard;
    ALTER TABLE pm.projects
        ADD CONSTRAINT ck_projects_status_standard
        CHECK (status IS NULL OR status IN ('draft', 'pending_approval', 'active', 'paused', 'completed', 'cancelled', 'rejected'))
        NOT VALID;
    ALTER TABLE pm.projects VALIDATE CONSTRAINT ck_projects_status_standard;

    -- COMMENT 也必须留在 DO 里：表不存在时上面的分支 RETURN，裸 COMMENT 会炸
    EXECUTE $c$COMMENT ON CONSTRAINT ck_projects_status_standard ON pm.projects IS
        '状态词表 = svc/pm/src/models/project.rs 的 ProjectStatus::DB_VALUES；改词表必须同步改本约束（20261228230453 建）'$c$;
END $$;
