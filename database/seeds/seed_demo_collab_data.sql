-- ============================================================================
-- 演示种子数据：协同办公域（OA 公文 + OA 会议）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键（title）+ tenant_id 判重，重复执行不产生重复行，
--             也不会误判其他租户的同标题数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 覆盖范围（首批，写链路已在巡检中验证 200）：
--   · erp.documents        3 条 OA 公文（制度 / 通知 / 报告）
--   · mobile.oa_meetings    3 条 OA 会议（例会 / 对外对接 / 周期评审）
--
-- 状态口径（对齐前端 / 后端权威字典）：
--   · 公文 doc_type : general / official / notice / report
--   · 公文 status    : active / archived（后端默认 active）
--   · 会议 type      : internal / external / recurring（后端默认 internal）
--   · 会议 status    : scheduled / in_progress / completed / cancelled
--
-- 关联说明：测试/演示库通常无员工基线，参会人以 attendees(jsonb) 文本数组落库，
--           organizer / organizer_name 为文本列，不关联员工表主键。
--
-- 执行顺序：无前置种子依赖；建议在标准基线（部门/角色/字典）之后执行。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_collab_data.sql
--
-- 后续批次（二期，单列排期）：流程定义/实例/审批、文档库、通知、IM 会话与消息。
-- ============================================================================

BEGIN;

DO $$
BEGIN
    IF current_database() ~* '(prod|production)' THEN
        RAISE EXCEPTION '演示种子禁止在生产库 "%" 执行（请改用测试/演示库）', current_database();
    END IF;
END $$;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- 1) OA 公文（3 条；id / created_at / updated_at 走列默认值）
INSERT INTO erp.documents
    (tenant_id, title, doc_type, status, uploader, file_url, file_size,
     mime_type, tags, processed_at)
SELECT '00000000-0000-0000-0000-000000000001',
       '2026 年度经营计划纲要', 'official', 'active', '行政部',
       '/demo/docs/annual-plan-2026.pdf', 245760, 'application/pdf',
       ARRAY['经营计划', '年度']::text[], NOW()
WHERE NOT EXISTS (
    SELECT 1 FROM erp.documents
    WHERE title = '2026 年度经营计划纲要'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.documents
    (tenant_id, title, doc_type, status, uploader, file_url, file_size,
     mime_type, tags, processed_at)
SELECT '00000000-0000-0000-0000-000000000001',
       '信息安全管理制度（试行）', 'notice', 'active', '安全办',
       '/demo/docs/info-security-policy.pdf', 153600, 'application/pdf',
       ARRAY['安全', '制度']::text[], NOW()
WHERE NOT EXISTS (
    SELECT 1 FROM erp.documents
    WHERE title = '信息安全管理制度（试行）'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.documents
    (tenant_id, title, doc_type, status, uploader, file_url, file_size,
     mime_type, tags, processed_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'Q3 重点项目复盘报告', 'report', 'archived', '项目管理部',
       '/demo/docs/q3-project-review.pdf', 312320, 'application/pdf',
       ARRAY['复盘', '项目']::text[], NOW()
WHERE NOT EXISTS (
    SELECT 1 FROM erp.documents
    WHERE title = 'Q3 重点项目复盘报告'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) OA 会议（3 条；id / created_at / updated_at 走列默认值）
INSERT INTO mobile.oa_meetings
    (tenant_id, title, description, "type", status, start_time, end_time,
     location, organizer, organizer_name, attendees)
SELECT '00000000-0000-0000-0000-000000000001',
       '部门周例会', '同步本周进度、风险与下周计划。', 'internal', 'scheduled',
       CURRENT_DATE + interval '1 day' + interval '10 hours',
       CURRENT_DATE + interval '1 day' + interval '11 hours',
       '三楼会议室 A', 'zhangwei', '张伟',
       '["张伟", "李娜", "王强"]'::jsonb
WHERE NOT EXISTS (
    SELECT 1 FROM mobile.oa_meetings
    WHERE title = '部门周例会'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO mobile.oa_meetings
    (tenant_id, title, description, "type", status, start_time, end_time,
     location, organizer, organizer_name, attendees)
SELECT '00000000-0000-0000-0000-000000000001',
       '客户项目对接会', '与客户确认里程碑交付节点与验收口径。', 'external', 'in_progress',
       CURRENT_DATE + interval '2 hours',
       CURRENT_DATE + interval '2 hours' + interval '1 hour',
       '四楼会议室', 'li na', '李娜',
       '["李娜", "客户·陈经理"]'::jsonb
WHERE NOT EXISTS (
    SELECT 1 FROM mobile.oa_meetings
    WHERE title = '客户项目对接会'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO mobile.oa_meetings
    (tenant_id, title, description, "type", status, start_time, end_time,
     location, organizer, organizer_name, attendees)
SELECT '00000000-0000-0000-0000-000000000001',
       '季度复盘评审会', '季度目标达成情况复盘与改进项评审。', 'recurring', 'completed',
       CURRENT_DATE - interval '3 days' + interval '14 hours',
       CURRENT_DATE - interval '3 days' + interval '16 hours',
       '视频会议', 'wangqiang', '王强',
       '["张伟", "李娜", "王强", "赵磊"]'::jsonb
WHERE NOT EXISTS (
    SELECT 1 FROM mobile.oa_meetings
    WHERE title = '季度复盘评审会'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 校验：3 公文 / 3 会议；状态与类型值必须在合法集合内
DO $$
DECLARE
    doc_cnt   INTEGER;
    mtg_cnt   INTEGER;
    bad_doc_s INTEGER;
    bad_doc_t INTEGER;
    bad_mtg_s INTEGER;
    bad_mtg_t INTEGER;
BEGIN
    SELECT count(*) INTO doc_cnt FROM erp.documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('2026 年度经营计划纲要','信息安全管理制度（试行）','Q3 重点项目复盘报告');
    SELECT count(*) INTO mtg_cnt FROM mobile.oa_meetings
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('部门周例会','客户项目对接会','季度复盘评审会');

    IF doc_cnt < 3 OR mtg_cnt < 3 THEN
        RAISE EXCEPTION '协同演示数据不完整（公文=% 会议=%）', doc_cnt, mtg_cnt;
    END IF;

    SELECT count(*) INTO bad_doc_s FROM erp.documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('2026 年度经营计划纲要','信息安全管理制度（试行）','Q3 重点项目复盘报告')
       AND status NOT IN ('active','archived');
    SELECT count(*) INTO bad_doc_t FROM erp.documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('2026 年度经营计划纲要','信息安全管理制度（试行）','Q3 重点项目复盘报告')
       AND doc_type NOT IN ('general','official','notice','report');
    SELECT count(*) INTO bad_mtg_s FROM mobile.oa_meetings
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('部门周例会','客户项目对接会','季度复盘评审会')
       AND status NOT IN ('scheduled','in_progress','completed','cancelled');
    SELECT count(*) INTO bad_mtg_t FROM mobile.oa_meetings
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND title IN ('部门周例会','客户项目对接会','季度复盘评审会')
       AND "type" NOT IN ('internal','external','recurring');

    IF bad_doc_s > 0 OR bad_doc_t > 0 OR bad_mtg_s > 0 OR bad_mtg_t > 0 THEN
        RAISE EXCEPTION '协同演示单据存在非法状态/类型（公文状态=% 公文类型=% 会议状态=% 会议类型=%）',
            bad_doc_s, bad_doc_t, bad_mtg_s, bad_mtg_t;
    END IF;

    RAISE NOTICE '协同 seed 校验通过（公文 % / 会议 %）', doc_cnt, mtg_cnt;
END $$;

COMMIT;
