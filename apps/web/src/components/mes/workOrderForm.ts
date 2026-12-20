import type { CreateWorkOrderRequest } from '@/api/mes/types';

/**
 * MES 工单新建表单 → 后端 `POST /api/mes/work-orders` 入参的纯映射。
 *
 * 抽成纯函数是为了能单测「哪些字段必填、枚举怎么落到整数口径」，
 * 不必整页挂载；后端 handler 也会做同样的必填兜底（空串在库里能落，必须服务端拦）。
 */

export type WorkOrderPriority = 'high' | 'medium' | 'low';

/**
 * 前端优先级 → 后端整数字符串。
 * 口径来自 `mes.work_orders.priority`：0=常规/未设置，1=高，2=低
 * （与列表页 `normalizePriority` 的读回映射互为反向）。
 */
export const PRIORITY_TO_BACKEND: Record<WorkOrderPriority, string> = {
  high: '1',
  medium: '0',
  low: '2',
};

export interface WorkOrderCreateForm {
  workOrderNo: string;
  productName: string;
  productCode: string;
  /** 保持字符串，避免受控 number 输入在清空时变成 0 */
  plannedQuantity: string;
  priority: WorkOrderPriority;
  /** 工位 id（空串=不指定） */
  workStationId: string;
  remark: string;
}

export type WorkOrderFormField = 'workOrderNo' | 'productName' | 'productCode' | 'plannedQuantity';

export const FIELD_LABEL_KEY: Record<WorkOrderFormField, string> = {
  workOrderNo: 'mes.work_order_page.work_order_no',
  productName: 'mes.work_order_page.product_name',
  productCode: 'mes.work_order_page.product_code',
  plannedQuantity: 'mes.work_order_page.quantity',
};

export const emptyWorkOrderCreateForm = (): WorkOrderCreateForm => ({
  workOrderNo: '',
  productName: '',
  productCode: '',
  plannedQuantity: '',
  priority: 'medium',
  workStationId: '',
  remark: '',
});

/**
 * 建议工单号：`WO-<yyyyMMdd>-<4 位随机>`，可编辑。
 * 只做「打开弹窗时给一个不撞车的初值」，真唯一性由库上 UNIQUE 兜底，
 * 撞号时后端返回错误、页面原样展示（不静默改号）。
 */
export const suggestWorkOrderNo = (now: Date = new Date()): string => {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  const suffix = String(Math.floor(Math.random() * 9000) + 1000);
  return `WO-${y}${m}${d}-${suffix}`;
};

export type BuildCreatePayloadResult =
  { ok: true; payload: CreateWorkOrderRequest } | { ok: false; missing: WorkOrderFormField[] };

export const buildCreateWorkOrderPayload = (
  form: WorkOrderCreateForm
): BuildCreatePayloadResult => {
  const workOrderNo = form.workOrderNo.trim();
  const productName = form.productName.trim();
  const productCode = form.productCode.trim();
  const quantity = Number(form.plannedQuantity);

  const missing: WorkOrderFormField[] = [];
  if (!workOrderNo) missing.push('workOrderNo');
  if (!productName) missing.push('productName');
  if (!productCode) missing.push('productCode');
  if (!form.plannedQuantity.trim() || !Number.isFinite(quantity) || quantity <= 0) {
    missing.push('plannedQuantity');
  }
  if (missing.length > 0) return { ok: false, missing };

  return {
    ok: true,
    payload: {
      work_order_no: workOrderNo,
      product_name: productName,
      product_code: productCode,
      planned_quantity: quantity,
      priority: PRIORITY_TO_BACKEND[form.priority],
      ...(form.workStationId ? { work_station_id: form.workStationId } : {}),
      ...(form.remark.trim() ? { remark: form.remark.trim() } : {}),
    },
  };
};
