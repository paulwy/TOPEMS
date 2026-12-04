-- ============================================================================
-- 演示种子数据：流程定义 / 版本 / 实例 / 审批任务（协同审批域）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：
--   · 定义：按 (tenant_id, name) 判重；版本：按 (workflow_id, version) 判重；
--   · 实例：按 (tenant_id, title) 判重；任务：按 (instance_id, node_id, assignee_id) 判重。
-- 租户：00000000-0000-0000-0000-000000000001（RLS 租户标识）
--
-- 前置：seed_demo_users_data.sql 已执行（演示用户基线）。
--   · u1 c1000000-0000-4000-8000-000000000001  zhangwei   张伟  部门经理（审批人）
--   · u2 c1000000-0000-4000-8000-000000000002  lina       李娜  发起人
--   · u3 c1000000-0000-4000-8000-000000000003  wangqiang 王强  发起人
--
-- 覆盖（public schema，后端 unified-core flow 运行时读写表）：
--   · public.core_workflows          1 个已发布流程定义（请假审批流程）
--   · public.core_workflow_versions   1 个激活版本（节点名解析依赖此表）
--   · public.core_workflow_instances 3 个实例：running / completed / rejected
--   · public.core_workflow_tasks     3 个任务：pending / approved / rejected
--
-- 枚举口径（以后端状态枚举为唯一值源）：
--   · workflow.status  : draft / published / active / inactive / deployed
--   · instance.status  : pending / running / approved / rejected / cancelled / suspended / completed / error
--   · task.status      : pending / claimed / approved / rejected / completed / delegated / error
--
-- definition 契约（前端 WorkflowDefinition；节点元素同时带 id 与 node_id 兼容后端解析）：
--   { version, startnode, endnodes, nodes: [{ id, node_id, name, approvers, approval_type, nextnodes }] }
--
-- 执行顺序：seed_demo_users_data → 本脚本。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_workflow_data.sql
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

-- ---------------------------------------------------------------------------
-- 1. 流程定义：请假审批流程（active，版本 1）
-- ---------------------------------------------------------------------------
INSERT INTO public.core_workflows
    (id, tenant_id, name, name_en, code, description, definition, status, version,
     created_by, published_at)
SELECT 'd1000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001',
       '请假审批流程', 'Leave Approval', 'LEAVE_APPROVAL',
       '员工提交请假申请，部门经理审批后归档（演示流程）。',
       '{
          "version": 1,
          "startnode": "node_submit",
          "endnodes": ["node_finish"],
          "nodes": [
            {"id": "node_submit", "node_id": "node_submit", "name": "提交申请", "approvers": [], "approval_type": "single", "nextnodes": ["node_manager"]},
            {"id": "node_manager", "node_id": "node_manager", "name": "部门经理审批", "approvers": ["c1000000-0000-4000-8000-000000000001"], "approval_type": "single", "nextnodes": ["node_finish"]},
            {"id": "node_finish", "node_id": "node_finish", "name": "结束", "approvers": [], "approval_type": "single"}
          ]
        }'::jsonb,
       'active', 1,
       'c1000000-0000-4000-8000-000000000001', NOW() - interval '7 days'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflows
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND name = '请假审批流程'
);

-- 1.1 激活版本（任务列表节点名经 versions.definition->'nodes' 解析）
INSERT INTO public.core_workflow_versions
    (id, tenant_id, workflow_id, version, definition, isactive, created_by, change_description)
SELECT 'd1000000-0000-4000-8000-000000000002',
       '00000000-0000-0000-0000-000000000001',
       'd1000000-0000-4000-8000-000000000001', 1,
       '{
          "version": 1,
          "startnode": "node_submit",
          "endnodes": ["node_finish"],
          "nodes": [
            {"id": "node_submit", "node_id": "node_submit", "name": "提交申请", "approvers": [], "approval_type": "single", "nextnodes": ["node_manager"]},
            {"id": "node_manager", "node_id": "node_manager", "name": "部门经理审批", "approvers": ["c1000000-0000-4000-8000-000000000001"], "approval_type": "single", "nextnodes": ["node_finish"]},
            {"id": "node_finish", "node_id": "node_finish", "name": "结束", "approvers": [], "approval_type": "single"}
          ]
        }'::jsonb,
       true, 'c1000000-0000-4000-8000-000000000001', '初始发布版本'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_versions
    WHERE workflow_id = 'd1000000-0000-4000-8000-000000000001'
      AND version = 1
);

-- ---------------------------------------------------------------------------
-- 2. 流程实例
-- ---------------------------------------------------------------------------

-- i1：审批中（running），当前停在部门经理审批节点
INSERT INTO public.core_workflow_instances
    (id, tenant_id, workflow_id, title, initiator_id, current_node_id, status,
     variables, started_at)
SELECT 'd2000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001',
       'd1000000-0000-4000-8000-000000000001',
       '李娜：年假申请（2026-12-08 至 12-09）',
       'c1000000-0000-4000-8000-000000000002', 'node_manager', 'running',
       '{"leave_type":"annual","days":2,"reason":"返乡探亲"}'::jsonb,
       NOW() - interval '3 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_instances
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND title = '李娜：年假申请（2026-12-08 至 12-09）'
);

-- i2：已通过（completed）
INSERT INTO public.core_workflow_instances
    (id, tenant_id, workflow_id, title, initiator_id, current_node_id, status,
     variables, started_at, completed_at)
SELECT 'd2000000-0000-4000-8000-000000000002',
       '00000000-0000-0000-0000-000000000001',
       'd1000000-0000-4000-8000-000000000001',
       '王强：调休申请（2026-12-03）',
       'c1000000-0000-4000-8000-000000000003', 'node_finish', 'completed',
       '{"leave_type":"compensatory","days":1,"reason":"项目攻坚调休"}'::jsonb,
       NOW() - interval '2 days', NOW() - interval '1 day'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_instances
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND title = '王强：调休申请（2026-12-03）'
);

-- i3：已驳回（rejected）
INSERT INTO public.core_workflow_instances
    (id, tenant_id, workflow_id, title, initiator_id, current_node_id, status,
     variables, started_at, completed_at)
SELECT 'd2000000-0000-4000-8000-000000000003',
       '00000000-0000-0000-0000-000000000001',
       'd1000000-0000-4000-8000-000000000001',
       '李娜：事假申请（2026-12-02）',
       'c1000000-0000-4000-8000-000000000002', 'node_manager', 'rejected',
       '{"leave_type":"personal","days":1,"reason":"家中事务"}'::jsonb,
       NOW() - interval '3 days', NOW() - interval '2 days'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_instances
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND title = '李娜：事假申请（2026-12-02）'
);

-- ---------------------------------------------------------------------------
-- 3. 审批任务
-- ---------------------------------------------------------------------------

-- t1：待审批（pending）→ 归属实例 i1，审批人张伟
INSERT INTO public.core_workflow_tasks
    (id, tenant_id, instance_id, node_id, assignee_id, status, priority, comment, created_at)
SELECT 'd3000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001',
       'd2000000-0000-4000-8000-000000000001', 'node_manager',
       'c1000000-0000-4000-8000-000000000001', 'pending', 'medium', NULL,
       NOW() - interval '3 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_tasks
    WHERE instance_id = 'd2000000-0000-4000-8000-000000000001'
      AND node_id = 'node_manager'
      AND assignee_id = 'c1000000-0000-4000-8000-000000000001'
);

-- t2：已通过（approved）→ 归属实例 i2
INSERT INTO public.core_workflow_tasks
    (id, tenant_id, instance_id, node_id, assignee_id, status, priority, comment, completed_at, created_at)
SELECT 'd3000000-0000-4000-8000-000000000002',
       '00000000-0000-0000-0000-000000000001',
       'd2000000-0000-4000-8000-000000000002', 'node_manager',
       'c1000000-0000-4000-8000-000000000001', 'approved', 'medium', '同意调休。',
       NOW() - interval '1 day', NOW() - interval '2 days'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_tasks
    WHERE instance_id = 'd2000000-0000-4000-8000-000000000002'
      AND node_id = 'node_manager'
      AND assignee_id = 'c1000000-0000-4000-8000-000000000001'
);

-- t3：已驳回（rejected）→ 归属实例 i3
INSERT INTO public.core_workflow_tasks
    (id, tenant_id, instance_id, node_id, assignee_id, status, priority, comment, completed_at, created_at)
SELECT 'd3000000-0000-4000-8000-000000000003',
       '00000000-0000-0000-0000-000000000001',
       'd2000000-0000-4000-8000-000000000003', 'node_manager',
       'c1000000-0000-4000-8000-000000000001', 'rejected', 'medium', '本周排班紧张，建议改期。',
       NOW() - interval '2 days', NOW() - interval '3 days'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_workflow_tasks
    WHERE instance_id = 'd2000000-0000-4000-8000-000000000003'
      AND node_id = 'node_manager'
      AND assignee_id = 'c1000000-0000-4000-8000-000000000001'
);

-- ---------------------------------------------------------------------------
-- 校验：定义/版本/实例/任务行数、状态枚举合法、无孤儿关联
-- ---------------------------------------------------------------------------
DO $$
DECLARE
    wf_cnt    INTEGER;
    ver_cnt   INTEGER;
    inst_cnt  INTEGER;
    task_cnt  INTEGER;
    bad_wf    INTEGER;
    bad_inst  INTEGER;
    bad_task  INTEGER;
    orphan_inst INTEGER;
    orphan_task  INTEGER;
BEGIN
    SELECT count(*) INTO wf_cnt FROM public.core_workflows
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';
    SELECT count(*) INTO ver_cnt FROM public.core_workflow_versions
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';
    SELECT count(*) INTO inst_cnt FROM public.core_workflow_instances
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';
    SELECT count(*) INTO task_cnt FROM public.core_workflow_tasks
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001';

    SELECT count(*) INTO bad_wf FROM public.core_workflows
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND status NOT IN ('draft', 'published', 'active', 'inactive', 'deployed');
    SELECT count(*) INTO bad_inst FROM public.core_workflow_instances
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND status NOT IN ('pending', 'running', 'approved', 'rejected', 'cancelled', 'suspended', 'completed', 'error');
    SELECT count(*) INTO bad_task FROM public.core_workflow_tasks
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND status NOT IN ('pending', 'claimed', 'approved', 'rejected', 'completed', 'delegated', 'error');

    SELECT count(*) INTO orphan_inst FROM public.core_workflow_instances i
     WHERE i.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND NOT EXISTS (SELECT 1 FROM public.core_workflows w WHERE w.id = i.workflow_id);
    SELECT count(*) INTO orphan_task FROM public.core_workflow_tasks t
     WHERE t.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND NOT EXISTS (SELECT 1 FROM public.core_workflow_instances i WHERE i.id = t.instance_id);

    IF wf_cnt < 1 OR ver_cnt < 1 OR inst_cnt < 3 OR task_cnt < 3 THEN
        RAISE EXCEPTION '流程演示数据不完整（定义=% 版本=% 实例=% 任务=%）',
            wf_cnt, ver_cnt, inst_cnt, task_cnt;
    END IF;
    IF bad_wf > 0 OR bad_inst > 0 OR bad_task > 0 THEN
        RAISE EXCEPTION '存在非法流程状态（定义=% 实例=% 任务=%）', bad_wf, bad_inst, bad_task;
    END IF;
    IF orphan_inst > 0 OR orphan_task > 0 THEN
        RAISE EXCEPTION '存在孤儿实例/任务（实例=% 任务=%）', orphan_inst, orphan_task;
    END IF;

    RAISE NOTICE '流程 seed 校验通过（定义 % / 版本 % / 实例 % / 任务 %）',
        wf_cnt, ver_cnt, inst_cnt, task_cnt;
END $$;

COMMIT;
