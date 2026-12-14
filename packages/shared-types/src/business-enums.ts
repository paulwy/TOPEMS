/**
 * 业务枚举的统一出口。
 *
 * 约定：数据库和 API 只存/只回码值，展示文案一律由前端 i18n 提供。
 * 新增业务枚举时在这里登记「码值 + i18n key」，不要在 Rust 常量、前端 union、
 * 组件里的 switch 各写一份——上一轮 SCM 责任人和发票类型就踩过这个坑。
 */

/** SCM 采购健康度：没有责任人的聚合键。真实姓名原样使用，不走码值。 */
export const SCM_OWNER_UNASSIGNED = 'unassigned';

/** SCM 采购健康度「没有责任人」的展示文案 key。 */
export const SCM_OWNER_UNASSIGNED_LABEL_KEY = 'scm.po_health_owner.unassigned_label';

/** 发票类型：DB CHECK 只允许这三个码值（migration 20261208200000）。 */
export const INVOICE_TYPE_CODES = ['tax', 'vat_general', 'vat_special'] as const;

export type InvoiceTypeCode = (typeof INVOICE_TYPE_CODES)[number];

/** 发票类型码值 → i18n key。 */
export const INVOICE_TYPE_LABEL_KEY: Record<InvoiceTypeCode, string> = {
  tax: 'finance.invoice.type_tax',
  vat_general: 'finance.invoice.type_vat_general',
  vat_special: 'finance.invoice.type_vat_special',
};

/** 是否是合法的发票类型码值。 */
export function isInvoiceTypeCode(v: unknown): v is InvoiceTypeCode {
  return typeof v === 'string' && (INVOICE_TYPE_CODES as readonly string[]).includes(v);
}

/**
 * LIMS 样品状态：与后端 `svc/lims/src/modules/sample_status.rs` 的
 * `LabSampleStatus` 一一对应（生命周期只许相邻前进）。
 * 前端此前自造的中文接收流程态（待登记/待接收/待确认/已确认）不在其中，已随本轮收口删除。
 */
export const LIMS_SAMPLE_STATUS_CODES = [
  'received',
  'registered',
  'testing',
  'completed',
  'stored',
  'retrieved',
  'disposed',
  'destroyed',
] as const;

export type LimsSampleStatusCode = (typeof LIMS_SAMPLE_STATUS_CODES)[number];

/** 样品状态码值 → i18n key。 */
export const LIMS_SAMPLE_STATUS_LABEL_KEY: Record<LimsSampleStatusCode, string> = {
  received: 'lims.sample.k31',
  registered: 'lims.sample.status_registered',
  testing: 'lims.sample.k34',
  completed: 'lims.sample.k35',
  stored: 'lims.sample.status_stored',
  retrieved: 'lims.sample.status_retrieved',
  disposed: 'lims.sample.status_disposed',
  destroyed: 'lims.sample.status_destroyed',
};

/** 是否是合法的样品状态码值。 */
export function isLimsSampleStatusCode(v: unknown): v is LimsSampleStatusCode {
  return typeof v === 'string' && (LIMS_SAMPLE_STATUS_CODES as readonly string[]).includes(v);
}

/**
 * LIMS 检验结论：与后端 `svc/lims/src/modules/conclusion.rs` 的
 * `LabConclusion` 一一对应。空串表示「未出结论」，由后端按可选值放行。
 */
export const LIMS_CONCLUSION_CODES = ['qualified', 'unqualified', 'pending'] as const;

export type LimsConclusionCode = (typeof LIMS_CONCLUSION_CODES)[number];

/** 检验结论码值 → i18n key。 */
export const LIMS_CONCLUSION_LABEL_KEY: Record<LimsConclusionCode, string> = {
  qualified: 'lims.conclusion.qualified',
  unqualified: 'lims.conclusion.unqualified',
  pending: 'lims.conclusion.pending',
};

/** 是否是合法的检验结论码值（空串代表未出结论，不算码值）。 */
export function isLimsConclusionCode(v: unknown): v is LimsConclusionCode {
  return typeof v === 'string' && (LIMS_CONCLUSION_CODES as readonly string[]).includes(v);
}
