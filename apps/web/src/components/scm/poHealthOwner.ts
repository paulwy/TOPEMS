/**
 * SCM 采购健康度各接口的「责任人」字段约定。
 *
 * 后端现在只返回码值：没有责任人时统一是 `unassigned`（不再返回「未指派」中文），
 * 展示文案由前端 i18n 负责，避免中文重新渗回数据层。
 * 因此凡是把 owner / ownerName 直接渲染到界面的地方，都要过 ownerLabel()。
 */

export const OWNER_UNASSIGNED = 'unassigned';

/** 是否是「没有责任人」这个码值（大小写、空白都容错）。 */
export function isUnassignedOwner(v?: string | null): boolean {
  return (v ?? '').trim().toLowerCase() === OWNER_UNASSIGNED;
}

/**
 * 渲染用：空值给 '-'，unassigned 换成调用方传入的译名，真实姓名原样返回。
 * 例：ownerLabel(r.owner, t('scm.po_health_owner.unassigned_label'))
 */
export function ownerLabel(v: string | null | undefined, unassignedLabel: string): string {
  const raw = (v ?? '').trim();
  if (raw === '') return '-';
  return isUnassignedOwner(raw) ? unassignedLabel : raw;
}
