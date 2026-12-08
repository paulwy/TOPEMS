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
