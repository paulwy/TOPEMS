import { describe, expect, it, vi } from 'vitest';
import {
  PRIORITY_TO_BACKEND,
  buildCreateWorkOrderPayload,
  emptyWorkOrderCreateForm,
  suggestWorkOrderNo,
} from '../workOrderForm';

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
