import { describe, expect, it, vi } from 'vitest';
import {
  PRIORITY_TO_BACKEND,
  buildCreateWorkOrderPayload,
  buildUpdateWorkOrderPayload,
  datetimeLocalToIso,
  editFormFromWorkOrder,
  emptyWorkOrderCreateForm,
  isoToDatetimeLocal,
  priorityFromBackend,
  suggestWorkOrderNo,
} from '../workOrderForm';
import type { WorkOrder } from '@/api/mes/types';

describe('workOrderForm', () => {
  it('空表单把所有必填项都报出来', () => {
    const result = buildCreateWorkOrderPayload(emptyWorkOrderCreateForm());
    expect(result.ok).toBe(false);
    if (result.ok) return;
    expect(result.missing).toEqual([
      'workOrderNo',
      'productName',
      'productCode',
      'plannedQuantity',
    ]);
  });

  it('数量必须大于 0，不能靠 Number("") 变 0 混过去', () => {
    const base = {
      ...emptyWorkOrderCreateForm(),
      workOrderNo: 'WO-1',
      productName: 'A',
      productCode: 'P1',
    };
    for (const qty of ['', '0', '-3', 'abc']) {
      const result = buildCreateWorkOrderPayload({ ...base, plannedQuantity: qty });
      expect(result.ok).toBe(false);
    }
    const ok = buildCreateWorkOrderPayload({ ...base, plannedQuantity: ' 12.5 ' });
    expect(ok.ok).toBe(true);
    if (ok.ok) expect(ok.payload.planned_quantity).toBe(12.5);
  });

  it('提交字段与后端 CreateWorkOrderRequest 对齐（work_order_no / planned_quantity）', () => {
    const result = buildCreateWorkOrderPayload({
      ...emptyWorkOrderCreateForm(),
      workOrderNo: '  WO-20261218-0001 ',
      productName: ' 前门总成 ',
      productCode: ' P-100 ',
      plannedQuantity: '100',
      priority: 'high',
      workStationId: 'st-1',
      remark: ' 加急 ',
    });
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload).toEqual({
      work_order_no: 'WO-20261218-0001',
      product_name: '前门总成',
      product_code: 'P-100',
      planned_quantity: 100,
      priority: '1',
      work_station_id: 'st-1',
      remark: '加急',
    });
    // 旧版手写类型里的字段不该再出现在请求体里
    expect(result.payload).not.toHaveProperty('quantity');
    expect(result.payload).not.toHaveProperty('order_id');
  });

  it('可选字段为空时不进请求体', () => {
    const result = buildCreateWorkOrderPayload({
      ...emptyWorkOrderCreateForm(),
      workOrderNo: 'WO-1',
      productName: 'A',
      productCode: 'P1',
      plannedQuantity: '1',
      workStationId: '',
      remark: '   ',
    });
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload).not.toHaveProperty('work_station_id');
    expect(result.payload).not.toHaveProperty('remark');
  });

  it('优先级映射与列表页读回口径互为反向', () => {
    expect(PRIORITY_TO_BACKEND).toEqual({ high: '1', medium: '0', low: '2' });
  });

  it('建议工单号带日期前缀且可被用户改写', () => {
    vi.spyOn(Math, 'random').mockReturnValue(0.1234);
    expect(suggestWorkOrderNo(new Date('2026-12-18T10:00:00+08:00'))).toBe('WO-20261218-2110');
    vi.restoreAllMocks();
  });
});

describe('workOrderForm 编辑口径', () => {
  const apiOrder = {
    id: 'o-1',
    work_order_no: 'WO-20261219-0001',
    product_name: ' 齿轮 ',
    product_code: 'PG-001',
    quantity: 500,
    completed_quantity: 120,
    status: 'in_progress',
    priority: '1',
    work_station_id: 'ws-1',
    planned_start_time: '2026-12-19T08:00:00.000Z',
    planned_end_time: '2026-12-20T10:00:00.000Z',
    remark: '加急',
    created_at: '',
    updated_at: '',
  } as unknown as WorkOrder;

  it('回填：后端行 → 表单，数量转字符串、优先级转枚举、时间转本地 datetime-local', () => {
    const form = editFormFromWorkOrder(apiOrder);
    expect(form.workOrderNo).toBe('WO-20261219-0001');
    expect(form.plannedQuantity).toBe('500');
    expect(form.priority).toBe('high');
    expect(form.workStationId).toBe('ws-1');
    expect(form.remark).toBe('加急');
    // TZ 无关：只断言「回填后再转回 ISO 与原值等值」
    expect(form.plannedStart).not.toBe('');
    expect(datetimeLocalToIso(form.plannedStart)).toBe('2026-12-19T08:00:00.000Z');
    expect(datetimeLocalToIso(form.plannedEnd)).toBe('2026-12-20T10:00:00.000Z');
  });

  it('优先级读回与提交互为反向，脏值回落 medium', () => {
    expect(priorityFromBackend('1')).toBe('high');
    expect(priorityFromBackend('2')).toBe('low');
    expect(priorityFromBackend('0')).toBe('medium');
    expect(priorityFromBackend(undefined)).toBe('medium');
    expect(priorityFromBackend('x')).toBe('medium');
  });

  it('编辑提交：必填校验与新建同口径，计划时间一起进 plan_start_date/plan_end_date', () => {
    const form = { ...editFormFromWorkOrder(apiOrder), plannedStart: '2026-12-21T09:30' };
    const result = buildUpdateWorkOrderPayload(form);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload.work_order_no).toBe('WO-20261219-0001');
    expect(result.payload.planned_quantity).toBe(500);
    expect(result.payload.priority).toBe('1');
    expect(result.payload.plan_start_date).toBe(datetimeLocalToIso('2026-12-21T09:30'));
    expect(result.payload.plan_end_date).toBe('2026-12-20T10:00:00.000Z');
  });

  it('编辑提交：计划时间留空=不改该字段（后端 COALESCE，不回写 NULL）', () => {
    const result = buildUpdateWorkOrderPayload(
      editFormFromWorkOrder({
        ...apiOrder,
        planned_start_time: undefined,
        planned_end_time: undefined,
      })
    );
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.payload).not.toHaveProperty('plan_start_date');
    expect(result.payload).not.toHaveProperty('plan_end_date');
  });

  it('编辑提交：清空工单号/数量仍被前端拦下', () => {
    const form = { ...editFormFromWorkOrder(apiOrder), workOrderNo: '  ', plannedQuantity: '' };
    const result = buildUpdateWorkOrderPayload(form);
    expect(result.ok).toBe(false);
    if (result.ok) return;
    expect(result.missing).toEqual(['workOrderNo', 'plannedQuantity']);
  });

  it('时间互转：非法输入不抛错、返回空/undefined', () => {
    expect(isoToDatetimeLocal('not-a-date')).toBe('');
    expect(isoToDatetimeLocal(undefined)).toBe('');
    expect(datetimeLocalToIso('  ')).toBeUndefined();
    expect(datetimeLocalToIso('2026-13-45T99:99')).toBeUndefined();
  });
});
