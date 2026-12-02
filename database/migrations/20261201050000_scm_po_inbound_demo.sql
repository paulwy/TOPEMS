-- 采购订单「转入库单」链路的演示数据（T57）。
--
-- 背景：`POST /api/scm/sync/purchase-order/{id}/to-inbound` 要求采购单
-- `status = 'approved'`，但本环境 68 条订单全是 draft(65) 与 pending(3)，
-- 一条 approved 都没有 —— 即使前端把入口接上，也没有任何一单能点。
--
-- 本迁移补 3 张已批准的采购订单（挂 T56 的框架合同 HT-DEMO-T56），
-- 让「可转入库」这一状态真实存在，页面卡片与行操作才有对象可操作。
-- 不预生成入库单：转单动作留给界面实际执行，保证链路被真正走通。
--
-- 幂等：按 po_no + tenant_id 判重，重复执行不会重复插入。

INSERT INTO scm.purchase_orders (
    id, po_no, supplier_id, order_date, expected_date, total_amount, currency,
    status, remarks, contract_id, is_synced_to_wms, sync_retry_count,
    created_at, updated_at, tenant_id
)
SELECT
    v.id, v.po_no, '7118c7e2-d47b-4cc4-98ec-865f81a079af'::uuid,
    now() - (v.age_days || ' days')::interval,
    now() + (v.lead_days || ' days')::interval,
    v.amount, 'CNY', 'approved', v.remarks,
    'c0de0000-0000-4000-8000-000000000056'::uuid,
    FALSE, 0, now(), now(),
    '00000000-0000-0000-0000-000000000001'::uuid
FROM (
    VALUES
        ('c0de0000-0000-4000-8000-0000000002b1'::uuid, 'PO-INB-T57-001', 12, 12, 12000.00::numeric, '钢板首批到货'),
        ('c0de0000-0000-4000-8000-0000000002b2'::uuid, 'PO-INB-T57-002', 8, 15, 8640.00::numeric, '电机组件补货'),
        ('c0de0000-0000-4000-8000-0000000002b3'::uuid, 'PO-INB-T57-003', 3, 20, 4300.00::numeric, '样品与小批量试产')
) AS v(id, po_no, age_days, lead_days, amount, remarks)
WHERE NOT EXISTS (
    SELECT 1 FROM scm.purchase_orders
    WHERE po_no = v.po_no
      AND tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
);
