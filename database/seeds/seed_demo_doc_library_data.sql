-- ============================================================================
-- 演示种子数据：文档库（目录 + 知识文档）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：目录按 名称 + parent_id + tenant_id 判重，文档按 标题 + tenant_id 判重，
--             重复执行不产生重复行，也不会误判其他租户的同标题数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
--
-- 落点表：
--   · public.core_doc_folders    5 个目录（4 个一级目录 + 1 个子目录）
--   · public.core_doc_documents  8 篇典型文档（含正文 markdown、标签、发布/草稿状态）
--
-- 口径（对齐 unified-core 文档模块）：
--   · status       : draft / published / archived
--   · content_type : html / markdown
--   · tags         : text[]
--
-- 目录使用固定 UUID，便于文档 folder_id 稳定关联；文档主键走列默认 gen_random_uuid()。
-- 本批为纯文档记录（正文入库），不挂载物理附件；file_path/file_size/mime_type 留空。
--
-- 执行顺序：无前置种子依赖；建议在标准基线之后执行。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_doc_library_data.sql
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

-- 1) 目录（固定 UUID；parent_id 为子目录归属）
INSERT INTO public.core_doc_folders
    (id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
SELECT 'b0000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001',
       '产品手册', NULL, '产品功能介绍与使用指南', 1, true, 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_folders
    WHERE name = '产品手册' AND parent_id IS NULL
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_folders
    (id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
SELECT 'b0000000-0000-4000-8000-000000000002',
       '00000000-0000-0000-0000-000000000001',
       '技术文档', NULL, '技术架构、接口文档与开发指南', 2, true, 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_folders
    WHERE name = '技术文档' AND parent_id IS NULL
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_folders
    (id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
SELECT 'b0000000-0000-4000-8000-000000000003',
       '00000000-0000-0000-0000-000000000001',
       '培训资料', NULL, '新员工培训与技能提升资料', 3, true, 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_folders
    WHERE name = '培训资料' AND parent_id IS NULL
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_folders
    (id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
SELECT 'b0000000-0000-4000-8000-000000000004',
       '00000000-0000-0000-0000-000000000001',
       '规章制度', NULL, '公司制度与管理规范', 4, true, 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_folders
    WHERE name = '规章制度' AND parent_id IS NULL
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_folders
    (id, tenant_id, name, parent_id, description, sort_order, is_enabled, created_by)
SELECT 'b0000000-0000-4000-8000-000000000005',
       '00000000-0000-0000-0000-000000000001',
       '制度汇编', 'b0000000-0000-4000-8000-000000000004',
       '各类管理制度的汇编集合', 1, true, 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_folders
    WHERE name = '制度汇编'
      AND parent_id = 'b0000000-0000-4000-8000-000000000004'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 文档（正文入库；folder_id 关联固定目录 UUID）
INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '产品快速入门指南',
       'b0000000-0000-4000-8000-000000000001',
       '# 产品快速入门指南\n\n本指南面向首次接触产品的用户，介绍登录、工作台导航与核心业务流程的基本操作。\n\n1. 使用账号登录系统；\n2. 在工作台查看待办与概览；\n3. 按业务模块进入对应功能页面。',
       'markdown', 'published', 1, ARRAY['入门', '产品']::text[],
       '帮助新用户快速上手产品的基础操作说明', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '产品快速入门指南'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '核心功能操作手册',
       'b0000000-0000-4000-8000-000000000001',
       '# 核心功能操作手册\n\n按模块逐一说明单据录入、查询、审批与导出等常用功能的操作步骤与注意事项。',
       'markdown', 'published', 1, ARRAY['操作手册', '功能']::text[],
       '各业务模块核心功能的详细操作说明', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '核心功能操作手册'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '系统架构设计文档',
       'b0000000-0000-4000-8000-000000000002',
       '# 系统架构设计文档\n\n描述系统分层、服务划分、数据流转与关键技术选型，供研发与架构评审参考。',
       'markdown', 'published', 1, ARRAY['架构', '技术']::text[],
       '系统整体架构与服务划分说明', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '系统架构设计文档'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by)
SELECT '00000000-0000-0000-0000-000000000001',
       'API 对接指南 v2.0',
       'b0000000-0000-4000-8000-000000000002',
       '# API 对接指南 v2.0\n\n说明接口鉴权、请求/响应约定、分页与错误码，供外部系统对接使用（草稿，待评审）。',
       'markdown', 'draft', 1, ARRAY['接口', '对接']::text[],
       '外部系统对接的接口约定说明（草稿）', 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = 'API 对接指南 v2.0'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '新员工入职培训手册',
       'b0000000-0000-4000-8000-000000000003',
       '# 新员工入职培训手册\n\n涵盖企业文化、系统权限、协作规范与岗位基础技能的入职培训内容。',
       'markdown', 'published', 1, ARRAY['培训', '入职']::text[],
       '新员工入职阶段的培训材料', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '新员工入职培训手册'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '销售沟通技巧',
       'b0000000-0000-4000-8000-000000000003',
       '# 销售沟通技巧\n\n客户需求挖掘、方案陈述与异议处理的常用方法与话术要点（草稿）。',
       'markdown', 'draft', 1, ARRAY['销售', '技能']::text[],
       '销售岗位沟通与谈判技巧资料（草稿）', 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '销售沟通技巧'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '员工行为规范',
       'b0000000-0000-4000-8000-000000000004',
       '# 员工行为规范\n\n明确考勤纪律、着装礼仪、保密要求与日常协作中的行为准则。',
       'markdown', 'published', 1, ARRAY['规范', '制度']::text[],
       '全员适用的员工行为准则', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '员工行为规范'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO public.core_doc_documents
    (tenant_id, title, folder_id, content, content_type, status, version, tags,
     description, created_by, published_at, published_by)
SELECT '00000000-0000-0000-0000-000000000001',
       '考勤与休假管理制度',
       'b0000000-0000-4000-8000-000000000005',
       '# 考勤与休假管理制度\n\n规定上下班考勤、请假类型、审批流程与各类假期的核算口径。',
       'markdown', 'published', 1, ARRAY['考勤', '休假', '制度']::text[],
       '考勤与休假的审批与核算制度', 'admin', NOW(), 'admin'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_doc_documents
    WHERE title = '考勤与休假管理制度'
      AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 3) 校验：目录 ≥5 / 文档 ≥8；状态与类型合法；文档不得挂载到不存在的目录
DO $$
DECLARE
    folder_cnt  INTEGER;
    doc_cnt     INTEGER;
    bad_status  INTEGER;
    bad_type    INTEGER;
    orphan_doc  INTEGER;
BEGIN
    SELECT count(*) INTO folder_cnt FROM public.core_doc_folders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';
    SELECT count(*) INTO doc_cnt FROM public.core_doc_documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';

    IF folder_cnt < 5 OR doc_cnt < 8 THEN
        RAISE EXCEPTION '文档库演示数据不完整（目录=% 文档=%）', folder_cnt, doc_cnt;
    END IF;

    SELECT count(*) INTO bad_status FROM public.core_doc_documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND COALESCE(status, 'draft') NOT IN ('draft', 'published', 'archived');
    SELECT count(*) INTO bad_type FROM public.core_doc_documents
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND COALESCE(content_type, 'html') NOT IN ('html', 'markdown');
    SELECT count(*) INTO orphan_doc FROM public.core_doc_documents d
     WHERE d.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND d.folder_id IS NOT NULL
       AND NOT EXISTS (
           SELECT 1 FROM public.core_doc_folders f
           WHERE f.id = d.folder_id
             AND f.tenant_id = d.tenant_id
       );

    IF bad_status > 0 OR bad_type > 0 OR orphan_doc > 0 THEN
        RAISE EXCEPTION '文档库数据存在非法状态/类型或孤儿目录引用（状态=% 类型=% 孤儿=%）',
            bad_status, bad_type, orphan_doc;
    END IF;

    RAISE NOTICE '文档库 seed 校验通过（目录 % / 文档 %）', folder_cnt, doc_cnt;
END $$;

COMMIT;
