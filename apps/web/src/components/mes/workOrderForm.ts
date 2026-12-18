import type { CreateWorkOrderRequest, UpdateWorkOrderRequest, WorkOrder } from '@/api/mes/types';

/**
 * MES 工单新建表单 → 后端 `POST /api/mes/work-orders` 入参的纯映射。
 *
 * 抽成纯函数是为了能单测「哪些字段必填、枚举怎么落到整数口径」，
 * 不必整页挂载；后端 handler 也会做同样的必填兜底（空串在库里能落，必须服务端拦）。
 */

export type WorkOrderPriority = 'high' | 'medium' | 'low';

/** 两位补零：`datetime-local` 与 RFC3339 互转共用 */
const pad2 = (n: number): string => String(n).padStart(2, '0');

/** RFC3339 → `<input type="datetime-local">`（本地时区，分钟精度） */
export const isoToDatetimeLocal = (value?: string | null): string => {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '';
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(
    date.getHours()
  )}:${pad2(date.getMinutes())}`;
};

/** `datetime-local`（本地时区）→ RFC3339；空/解析失败返回 undefined（=不改该字段） */
export const datetimeLocalToIso = (value: string): string | undefined => {
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  const date = new Date(trimmed);
  if (Number.isNaN(date.getTime())) return undefined;
  return date.toISOString();
};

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
  /** 计划开始：`datetime-local` 值（本地时区；空串=不设/不修改） */
  plannedStart: string;
  /** 计划结束：同上 */
  plannedEnd: string;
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
  plannedStart: '',
  plannedEnd: '',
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

  const plannedStart = datetimeLocalToIso(form.plannedStart);
  const plannedEnd = datetimeLocalToIso(form.plannedEnd);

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
      ...(plannedStart ? { plan_start_date: plannedStart } : {}),
      ...(plannedEnd ? { plan_end_date: plannedEnd } : {}),
    },
  };
};

// ============================================================================
// 编辑：`WorkOrder`（后端 WorkOrderResponse）→ 表单 → `PUT /work-orders/{id}` 入参
// ============================================================================

/**
 * 后端优先级整数字符串 → 表单枚举。
 * 与 `PRIORITY_TO_BACKEND` 互为反向；未知值一律回落 `medium`（0=常规），
 * 与列表页读回口径一致（不把脏数据当成「高优先级」）。
 */
export const priorityFromBackend = (value?: string | null): WorkOrderPriority => {
  const normalized = (value ?? '').trim();
  if (normalized === PRIORITY_TO_BACKEND.high) return 'high';
  if (normalized === PRIORITY_TO_BACKEND.low) return 'low';
  return 'medium';
};

/** 编辑弹窗回填：只取后端已返回的字段，不用列表页展示用的占位 `—` 污染表单 */
export const editFormFromWorkOrder = (order: WorkOrder): WorkOrderCreateForm => ({
  workOrderNo: order.work_order_no ?? '',
  productName: order.product_name ?? '',
  productCode: order.product_code ?? '',
  plannedQuantity: typeof order.quantity === 'number' ? String(order.quantity) : '',
  priority: priorityFromBackend(order.priority),
  workStationId: order.work_station_id ?? '',
  remark: order.remark ?? '',
  plannedStart: isoToDatetimeLocal(order.planned_start_time),
  plannedEnd: isoToDatetimeLocal(order.planned_end_time),
});

export type BuildUpdatePayloadResult =
  { ok: true; payload: UpdateWorkOrderRequest } | { ok: false; missing: WorkOrderFormField[] };

/**
 * 编辑提交入参。必填校验与新建同口径（后端 COALESCE 半更新，
 * 但工单号/产品/数量留空没有业务意义，仍在前端先拦）。
 * 计划时间留空 = 不修改（后端同样 COALESCE，不回写 NULL）。
 */
export const buildUpdateWorkOrderPayload = (
  form: WorkOrderCreateForm
): BuildUpdatePayloadResult => {
  const built = buildCreateWorkOrderPayload(form);
  if (!built.ok) return built;

  const plannedStart = datetimeLocalToIso(form.plannedStart);
  const plannedEnd = datetimeLocalToIso(form.plannedEnd);
  const payload: UpdateWorkOrderRequest = {
    ...built.payload,
    ...(plannedStart ? { plan_start_date: plannedStart } : {}),
    ...(plannedEnd ? { plan_end_date: plannedEnd } : {}),
  };
  return { ok: true, payload };
};
